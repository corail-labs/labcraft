//! Pass 3 (`docs/architecture.md`, section 5): names resolved in scopes, calls bound to signatures, labels and `after:`.
//! A function is checked against the signatures of the others, never by following a call. Pass 4, in `types`, reads what this
//! one found: a field of a value, the values of a variant and the fields of a `string.format` template wait for it.
//!
//! It lives under `declare` since it reads a type or a function as that pass does, with its reports and its `use` lines.
//!
//! Walking a body recurses, as far as the nesting that `format::read` let through. What a body binds costs the same at any
//! depth: a name read looks at what it means now, and leaving a body puts back what it hid.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use labcraft_format::{write_line, write_pattern};
use labcraft_graph::{
    Arg, Arm, Binding, Body, Call, Clause, ClauseKind, Constant, Decl, Events, For, ForIn, Function, Id, IntBound, Loop, Numeral, NumeralKind,
    Operand, OrderRef, PanelDirection, Path, Pattern, Rhs, Signature, Statement, StatementKind, StructLit, Target as Line, TypeExpr, UnitExpr,
    UnitTerm,
};
use labcraft_types::{Code, Diagnostic, Edit, Fix, Interner, LibraryId, MAX_TEXT, Name, Node, Related, Report, Ty, TyId, cut_text, normalize};

use super::{DeclaredFunction, DeclaredLibrary, DeclaredType, Pass, Scope, add_use, path_text, unit_mistake, unit_of};
use crate::load::{Target, at, cycles, last_resort};
use crate::nearest::{fix_for, nearest_name};

use crate::primitives::{PRIMITIVES, ParamKind, Primitive, PrimitiveLibrary};
use crate::resolved::{Meaning, Resolved, ResolvedCall, Terminal};
pub use sections::{
    ICON_GRIDS, ICON_STROKE, ICON_WIDTHS, MAX_ICON_SHAPES, PathSegment, icon_box, icon_grid, icon_refused, icon_width, path_segments,
};

mod elements;
pub(super) mod flow;
mod outlines;
mod reads;
pub(super) mod sections;
#[cfg(test)]
mod tests;
mod waits;

/// What only passes 5 and 6 say: the programs that test the passes before them are written for what those judge.
#[cfg(test)]
pub(in crate::declare) fn later_pass(code: Code) -> bool {
    flow::only_this_pass(code) || sections::only_this_pass(code)
}
mod types;

pub use types::{Align, Format, Piece};
pub(crate) use types::{format_mistake, format_unit, read_escapes, template_fields, template_pieces, template_read};

/// What a call binds to, made once for each function: a hostile file can hold a million parameters and a million calls.
struct Callable {
    params: Vec<(Name, ParamKind)>,
    by_name: HashMap<Name, u32>,
    /// The parameters that a call must wire, in order.
    required: Vec<u32>,
    variadic: Option<u32>,
    /// `None` when only the function it runs can say.
    outputs: Option<Box<[Name]>>,
    /// It takes more than its parameters (5.4).
    open: bool,
    /// How many type arguments a call can write. `None` for a generic function of the user, which has its `LC4006`.
    generics: Option<usize>,
    /// Its signature has an error of its own, and a call says nothing more about it.
    faulty: bool,
    /// A function written in LabCraft, whose element parameters take an element of the caller (10.1), not a primitive.
    written: bool,
    /// A function written in LabCraft with an element parameter, which cannot be a value (10.1): said once, for every reference.
    passes_elements: bool,
}

impl Callable {
    fn new(params: Vec<(Name, ParamKind, bool, bool)>, outputs: Option<Box<[Name]>>, open: bool, generics: Option<usize>, faulty: bool) -> Self {
        let mut by_name = HashMap::with_capacity(params.len());
        let mut required = Vec::new();
        let mut variadic = None;
        for (position, (name, _, has_default, is_variadic)) in params.iter().enumerate() {
            let position = u32::try_from(position).unwrap_or(u32::MAX);
            by_name.entry(*name).or_insert(position);
            if *is_variadic {
                variadic = variadic.or(Some(position));
            } else if !has_default {
                required.push(position);
            }
        }
        let params = params.into_iter().map(|(name, kind, _, _)| (name, kind)).collect();
        Callable { params, by_name, required, variadic, outputs, open, generics, faulty, written: false, passes_elements: false }
    }

    fn of_function(function: &DeclaredFunction) -> Self {
        let params = function
            .params
            .iter()
            .map(|param| (param.name, if param.element { ParamKind::Element } else { ParamKind::Value }, param.has_default, param.variadic))
            .collect();
        let generics = if function.generic { None } else { Some(0) };
        let passes_elements = function.params.iter().any(|param| param.element);
        let outputs = function.outputs.iter().map(|output| output.name).collect();
        Callable { written: true, passes_elements, ..Callable::new(params, Some(outputs), false, generics, function.faulty) }
    }
}

/// The signatures of the primitives, with their names interned. Made once for a run.
pub(super) struct Primitives {
    table: HashMap<(PrimitiveLibrary, Name), Rc<Callable>>,
    signatures: HashMap<(PrimitiveLibrary, Name), &'static Primitive>,
    by_library: HashMap<PrimitiveLibrary, Vec<&'static str>>,
    core: HashSet<Name>,
}

impl Primitives {
    pub(super) fn new(names: &mut Interner) -> Self {
        let mut table = HashMap::with_capacity(PRIMITIVES.len());
        let mut signatures = HashMap::with_capacity(PRIMITIVES.len());
        let mut by_library: HashMap<PrimitiveLibrary, Vec<&'static str>> = HashMap::new();
        let mut core = HashSet::new();
        for primitive in PRIMITIVES {
            let name = names.intern(primitive.name);
            let params =
                primitive.params.iter().map(|param| (names.intern(param.name), param.kind, param.default.is_some(), param.variadic)).collect();
            let outputs = primitive.outputs.map(|outputs| outputs.iter().map(|output| names.intern(output)).collect());
            let callable = Callable::new(params, outputs, primitive.open, Some(primitive.variables.names.len()), false);
            table.insert((primitive.library, name), Rc::new(callable));
            signatures.insert((primitive.library, name), primitive);
            by_library.entry(primitive.library).or_default().push(primitive.name);
            if primitive.library == PrimitiveLibrary::Core {
                core.insert(name);
            }
        }
        Primitives { table, signatures, by_library, core }
    }

    fn names_in(&self, library: PrimitiveLibrary) -> &[&'static str] {
        self.by_library.get(&library).map_or(&[], Vec::as_slice)
    }

    fn get(&self, library: PrimitiveLibrary, name: Name) -> Option<Rc<Callable>> {
        self.table.get(&(library, name)).cloned()
    }

    fn signature(&self, library: PrimitiveLibrary, name: Name) -> Option<&'static Primitive> {
        self.signatures.get(&(library, name)).copied()
    }

    fn is_in_core(&self, name: Name) -> bool {
        self.core.contains(&name)
    }
}

/// What a named type stands for, made once for each: an enumeration can hold a million variants and be named a million times.
#[derive(Default)]
struct TypeFacts {
    /// From `Checked::libraries` by `LibraryId`.
    libraries: HashMap<LibraryId, usize>,
    /// Through the aliases: `type A = Verdict` stands for the `enum` of `Verdict`.
    definitions: HashMap<TyId, TyId>,
    /// The variants of an enumeration, or the fields of a struct, by the id of its type.
    members: HashMap<TyId, HashSet<Name>>,
    /// The fields of a struct, with their types, by the id of its type.
    fields: HashMap<TyId, HashMap<Name, TyId>>,
    /// The values of each variant of an enumeration, by the id of its type.
    variants: HashMap<TyId, HashMap<Name, Vec<TyId>>>,
    /// The type of a reference to a function of a library, by that library and its name.
    references: HashMap<(u32, Name), TyId>,
    /// The names of a function type, by the id of that type: a call must not walk them each time, in any file of a run.
    reference_names: HashMap<TyId, Rc<HashMap<Name, u32>>>,
    /// What a field of a template can make of a type, by the id of that type: a struct can have a million fields, and be shown a million times.
    shown: HashMap<TyId, types::Shown>,
    /// The types that a manifest declares as resources (8.1).
    resources: HashSet<TyId>,
    /// Whether a type holds one, once for each: a struct can have a million fields, and be read a million times.
    holds: HashMap<TyId, bool>,
    /// Whether a kind of the panel shows a type, by the name of the kind and the id of the type: a `graph` walks the fields of a
    /// struct, a `dropdown` the variants of an enumeration, and a million `ui.set` can write it.
    accepted: HashMap<(&'static str, TyId), bool>,
}

/// What a value is, and in which body.
#[derive(Clone, Copy)]
struct Value {
    id: Id,
    body: u32,
    carry: bool,
}

/// What a path names, apart from a value.
enum Named {
    Function(Meaning, Rc<Callable>),
    /// `Meaning::Variant`
    Variant(Meaning),
    /// `State.Nowhere`, with the name of the type.
    NoVariant(String),
    /// A library that exists, with no such function.
    NoFunction(String),
    /// A type where a function or a value is expected.
    IsType,
    /// A library that the file does not import, by the name that it would take. `known` when something says that it is
    /// one: otherwise, the first name may be a typo in the name of a value or of a type.
    NotImported {
        library: String,
        known: bool,
    },
    Unknown,
    /// An error that has its own diagnostic may be the cause.
    AlreadySaid,
}

/// A function of a checked library, for `LC2016`: the first call to each function of its library.
struct FunctionCalls<'a> {
    name: Name,
    file: &'a str,
    calls: HashMap<Name, Id>,
    source_map: &'a labcraft_graph::SourceMap,
}

/// Where the body before this one stood.
#[derive(Clone, Copy)]
struct Mark {
    body: u32,
    values: usize,
    labels: usize,
}

/// What pass 3 reads throughout a run.
struct Context<'w, 'a> {
    declared: &'w [DeclaredLibrary],
    primitives: &'w Primitives,
    callables: HashMap<(usize, Name), Rc<Callable>>,
    facts: TypeFacts,
    /// The libraries being checked, by name: what a path can be known to name, whatever the other files of the run import.
    known_libraries: HashSet<&'a str>,
}

struct Walker<'p, 'w, 'a> {
    pass: &'p mut Pass<'a>,
    context: &'p mut Context<'w, 'a>,
    scope: Scope<'a>,
    /// What each name means now.
    values: HashMap<Name, Value>,
    /// What each name of the bodies open now has hidden.
    hidden_values: Vec<(Name, Option<Value>)>,
    labels: HashMap<Name, Id>,
    hidden_labels: Vec<(Name, Option<Id>)>,
    /// Every label of the function, the first one of each name: a label is unique in its function (R-17).
    all_labels: HashMap<Name, Id>,
    /// The output of each name: a line of the body of the function binds it (R-2).
    outputs: HashMap<Name, Id>,
    /// The panel elements of the function by name, and those that are neither an input nor an output.
    elements: HashMap<Name, Id>,
    /// The element parameters of the function's own signature (spec 10.1), which cannot be read as values.
    element_params: HashSet<Name>,
    live: HashMap<Name, Id>,
    body: u32,
    last_body: u32,
    statement: Option<&'a Statement>,
    /// What `statement` gives a diagnostic, made once, since a line of 16 MiB can have a million mistakes.
    node: Option<Node>,
    resolved: Resolved,
    calls: HashMap<Name, Id>,
    /// The first segments of the `use` lines that found nothing, which have their diagnostic: what starts with one says nothing.
    missing: HashSet<Name>,
    /// Value ids of the outputs of the statement being written and of enclosing structures, which cannot be read here.
    writing: HashSet<Id>,
    writing_stack: Vec<Id>,
    /// The line read now, a statement or the `yield` of an arm with lines, and how many comments stand over it: where a fix adds a line.
    line: Option<(Id, usize)>,
    /// The names of the function, once a fix needs a free one.
    taken: Option<BTreeSet<String>>,
    /// The name that a fix gives the value read from an element parameter, by that parameter: a free one is looked for once.
    now: HashMap<Name, String>,
}

/// What a call has wired so far.
#[derive(Default)]
struct Wiring {
    named: HashSet<u32>,
    /// The names that are not parameters, for `string.format` and `core.call`.
    free: HashSet<Name>,
    /// It has a mistake of its own, and what seems to be missing may be its cause.
    mistaken: bool,
}

/// What a named argument wires.
enum Wired {
    Param(u32),
    Free,
    Mistake,
}

/// What a `waveform` has (3.2).
const WAVEFORM_FIELDS: [&str; 3] = ["t0", "dt", "samples"];

fn unknown_waveform_field(field: &str) -> String {
    format!("unknown field `{}`: a `waveform` has `t0`, `dt` and `samples`", cut_text(field))
}

const SIGNATURE_BODY: u32 = 0;
const FUNCTION_BODY: u32 = 1;

/// Whether an integer fits `i64` or `u64` (`LC1006`). Beyond them no type could hold it.
fn integer_fits(negative: bool, digits: &str) -> bool {
    labcraft_types::integer::magnitude(digits).is_some_and(|value| value <= u128::from(u64::MAX) && (!negative || value <= 1 << 63))
}

/// Whether a decimal literal fits `f64`. One too small to tell from zero reads as zero.
fn float_fits(digits: &str) -> bool {
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    digits.parse::<f64>().is_ok_and(f64::is_finite)
}

/// What a diagnostic says of this line: the name of its first target, or else its label, and its text in canonical form.
/// Cut here, not by the report: each diagnostic of a line copies it.
fn node_of(statement: &Statement, names: &Interner) -> Node {
    let line = targets_of(statement).iter().find_map(|target| match target {
        Line::Name(_, name) => Some(*name),
        Line::Skip(_) | Line::Next(..) => None,
    });
    let name = line.or(statement.label.map(|label| label.name)).map(|name| cut_text(names.resolve(name)).into_owned());
    Node { name, text: cut_text(&write_line(statement, names)).into_owned() }
}

/// `1 target`, `2 targets`.
fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// `a`, `b`, each in backquotes: no more of them than a cut text can show.
fn listed(outputs: &[Name], names: &Interner) -> String {
    let shown = outputs.iter().take(MAX_TEXT / 4).map(|name| format!("`{}`", cut_text(names.resolve(*name))));
    shown.collect::<Vec<_>>().join(", ")
}

/// The line of a binding with a `_` after its targets for each output that has none.
fn with_skips(statement: &Statement, missing: usize, names: &Interner) -> String {
    let mut whole = statement.clone();
    if let StatementKind::Binding { targets, .. } = &mut whole.kind {
        // A text is cut long before this many.
        let skips = std::iter::repeat_n(Line::Skip(statement.id), missing.min(MAX_TEXT));
        *targets = targets.iter().cloned().chain(skips).collect();
    }
    write_line(&whole, names)
}

fn targets_of(statement: &Statement) -> &[Line] {
    match &statement.kind {
        StatementKind::Binding { targets, .. } => targets,
        _ => &[],
    }
}

/// What a type stands for, through the aliases, each link once: a chain of `.lct` files is as long as the program wants.
fn definition_of(pass: &Pass<'_>, context: &mut Context<'_, '_>, start: TyId) -> TyId {
    let declared = context.declared;
    let mut chain = Vec::new();
    let mut current = start;
    let end = loop {
        if let Some(known) = context.facts.definitions.get(&current) {
            break *known;
        }
        let Ty::Named { library, name } = pass.table.get(current) else { break current };
        let library = context.facts.libraries.get(library).and_then(|index| declared.get(*index));
        let next = library.and_then(|library| library.types.get(name)).map(|ty| ty.definition);
        match next {
            Some(next) if next == current => break current,
            Some(next) if chain.len() <= pass.types.len() => {
                chain.push(current);
                current = next;
            }
            _ => break TyId::ERROR,
        }
    };
    for member in chain {
        context.facts.definitions.insert(member, end);
    }
    end
}

impl<'a> Pass<'a> {
    /// What each file of each library resolves to, parallel to the files of each library: something only for the libraries that
    /// are checked, and for a run for every library. What the bodies of the dependencies say goes to `bodies`, apart: a run
    /// says it only of what it reaches (`docs/cli.md`, 6.1).
    pub(super) fn check_bodies(&mut self, declared: &[DeclaredLibrary], primitives: &Primitives) -> Vec<Vec<Resolved>> {
        let loaded = self.loaded;
        let mut resources = HashSet::new();
        for (library, source) in loaded.iter().enumerate() {
            let Some(types) = declared.get(library).map(|library| &library.types) else { continue };
            for (name, ty) in types {
                let text = self.names.resolve(*name);
                if ty.opaque && source.manifest.resources.iter().any(|resource| normalize(resource).as_ref() == text) {
                    resources.insert(ty.ty);
                }
            }
        }
        let facts = TypeFacts { libraries: self.ids.iter().enumerate().map(|(index, id)| (*id, index)).collect(), resources, ..TypeFacts::default() };
        let known_libraries =
            loaded.iter().filter(|library| library.checked).map(crate::load::Library::names_itself).filter(|name| !name.is_empty()).collect();
        let mut context = Context { declared, primitives, callables: HashMap::new(), facts, known_libraries };
        let atomic = self.judge_atomic(declared, &mut context);
        let mut all = Vec::with_capacity(loaded.len());
        for (library, source) in loaded.iter().enumerate() {
            let mut resolved = Vec::with_capacity(source.files.len());
            let mut functions = Vec::new();
            let apart = !source.checked;
            for file in &source.files {
                let Some(model) = file.model.as_ref().filter(|_| source.checked || self.for_run) else {
                    resolved.push(Resolved::default());
                    continue;
                };
                let (name, signature, function) = match &model.file.decl {
                    Decl::Function(function) => (function.name, &function.signature, Some(function)),
                    Decl::Extern(function) => (function.name, &function.signature, None),
                    Decl::Type(_) => {
                        resolved.push(Resolved::default());
                        continue;
                    }
                };
                // The body of a dependency says what it has to say apart, to the run that reaches it; and what a budget of
                // it leaves unsaid is nothing that `check` would say.
                let library_report = apart.then(|| self.set_aside(library));
                let cut_short = self.cut_short;
                self.leaned = false;
                self.leaned_on = None;
                self.begin_declaration(model);
                self.current.not_imported = self.said.remove(file.shown.as_str()).unwrap_or_default();
                self.function_errors = self.reports.get(library).map_or(0, labcraft_types::Report::errors);
                let scope = Scope { library, file, model, generic: !signature.generics.is_empty(), function: Some(self.names.resolve(name)) };
                let mut walker = Walker::new(self, &mut context, scope);
                let outcome = last_resort(|| walker.function(signature, function));
                let (mut done, calls) = (std::mem::take(&mut walker.resolved), std::mem::take(&mut walker.calls));
                match (outcome, function) {
                    (Err(payload), _) => self.report_a_panic(library, &file.shown, payload),
                    (Ok(()), function) => {
                        let typed = last_resort(|| types::type_function(self, &mut context, scope, &mut done, name, signature, function));
                        match typed {
                            Err(payload) => self.report_a_panic(library, &file.shown, payload),
                            Ok(sources) => {
                                if let Some(function) = function {
                                    let judged = last_resort(|| flow::judge_function(self, &mut context, scope, &done, name, signature, function));
                                    if let Err(payload) = judged {
                                        self.report_a_panic(library, &file.shown, payload);
                                    }
                                }
                                let judged =
                                    last_resort(|| sections::judge_sections(self, &context, scope, &mut done, name, signature, function, &sources));
                                if let Err(payload) = judged {
                                    self.report_a_panic(library, &file.shown, payload);
                                }
                            }
                        }
                    }
                }
                if let Some(report) = library_report {
                    self.set_aside_back(library, report);
                    self.cut_short = cut_short;
                }
                if self.leaned {
                    done.lean_elsewhere(self.leaned_on.take());
                }
                // An `extern` has no calls, and a call can reach it.
                functions.push(FunctionCalls { name, file: &file.shown, calls, source_map: &model.source_map });
                resolved.push(done);
            }
            if source.checked {
                self.report_recursion(library, functions);
            }
            all.push(resolved);
        }
        self.judge_blocks(declared, &all);
        self.judge_waits(&all, &atomic);
        all
    }

    /// What the manifests say of `atomic` (spec 8.1), which only the types can judge: it marks a function of its library
    /// written in LabCraft that receives a resource, and anything else is `LC0105`. The manifest of a user library that
    /// could not be read is `LC0105` in a library that has such a function, which it may mark, and `LC0106` elsewhere
    /// (cli.md 3; decision of the owner, 2026-11-29). A library whose `atomic` says something wrong, or whose manifest is
    /// lost where `atomic` could mark, refuses a run that reaches it (`atomic_refused`), so that no run goes on without its
    /// `atomic` and without a word. Returns the functions that the manifests mark rightly, by library and name.
    fn judge_atomic(&mut self, declared: &[DeclaredLibrary], context: &mut Context<'_, 'a>) -> Vec<(usize, Name)> {
        let loaded = self.loaded;
        let mut marked = Vec::new();
        for (library, source) in loaded.iter().enumerate() {
            let Some(found) = declared.get(library) else { continue };
            if source.manifest.atomic_wrong {
                self.atomic_refused.insert(library);
            }
            if source.manifest.atomic.is_empty() && source.manifest.lost.is_none() {
                continue;
            }
            let path = crate::manifest::shown(&source.shown);
            let mut said = Vec::new();
            for text in &source.manifest.atomic {
                let name = self.names.find(&normalize(text));
                let function = name.and_then(|name| found.functions.get(&name));
                let why = match function {
                    // A file that did not read has its own diagnostic, and may declare the function named here.
                    None if found.broken => continue,
                    None => "is no function of it",
                    Some(function) if function.external => "is a native function, whose library says what its calls guarantee",
                    Some(function) if function.faulty || self.receives_a_resource(context, function) => {
                        marked.extend(name.map(|name| (library, name)));
                        continue;
                    }
                    Some(_) => "receives no resource",
                };
                let message = format!(
                    "`atomic` can only mark a function of this library written in LabCraft that receives a resource, and `{}` {why} (spec 8.1)",
                    cut_text(text)
                );
                said.push(Diagnostic::new(Code::Lc0105, message, path.as_str()));
            }
            if let Some(lost) = &source.manifest.lost {
                // Judged on the functions that read: one in a file that does not read cannot be called, and that file has
                // its own diagnostic.
                let atomic_able =
                    found.functions.values().any(|function| !function.external && !function.faulty && self.receives_a_resource(context, function));
                let diagnostic = if atomic_able {
                    let message =
                        format!("{lost}; this library has a function written in LabCraft that receives a resource, which it may mark `atomic`");
                    Diagnostic::new(Code::Lc0105, message, path.as_str())
                } else {
                    let message = format!("{lost}; neither its `always`, nor its `atomic`, nor its `resources`, nor its `[mask]` is read");
                    Diagnostic::new(Code::Lc0106, message, path.as_str())
                };
                // A dependency says its errors, not its warnings (cli.md 3).
                if source.checked || atomic_able {
                    said.push(diagnostic);
                }
            }
            if said.iter().any(|diagnostic| diagnostic.code() == Code::Lc0105) {
                self.atomic_refused.insert(library);
            }
            if let Some(report) = self.reports.get_mut(library) {
                for diagnostic in said {
                    report.push(diagnostic);
                }
            }
        }
        marked
    }

    /// Whether an input of the function is or holds a resource (spec 8.1).
    fn receives_a_resource(&self, context: &mut Context<'_, 'a>, function: &DeclaredFunction) -> bool {
        function.params.iter().any(|param| flow::holds_resource(self, context, param.ty))
    }

    /// Gives the library the report of the bodies of the dependencies for one body, and returns its own: one report for all of
    /// them, so that it is bounded as one, whatever the number of files.
    fn set_aside(&mut self, library: usize) -> Report {
        let bodies = std::mem::replace(&mut self.bodies, Report::new(0));
        self.reports.get_mut(library).map_or_else(|| Report::new(0), |report| std::mem::replace(report, bodies))
    }

    /// Puts the report of the library back, and the report of the bodies where it was.
    fn set_aside_back(&mut self, library: usize, report: Report) {
        if let Some(slot) = self.reports.get_mut(library) {
            self.bodies = std::mem::replace(slot, report);
        }
    }

    /// `LC2016`, once per cycle: on the first file in the order of the paths, with the others in `related`. Only calls within
    /// a library count, since a cycle through a `use` has its `LC2021`.
    fn report_recursion(&mut self, library: usize, mut functions: Vec<FunctionCalls<'a>>) {
        functions.sort_by(|a, b| a.file.cmp(b.file));
        // Of two functions of one name, which have their `LC2013`, a call reaches the first one.
        let mut index: HashMap<Name, usize> = HashMap::new();
        for (position, function) in functions.iter().enumerate() {
            index.entry(function.name).or_insert(position);
        }
        let edges: Vec<Vec<usize>> =
            functions.iter().map(|function| function.calls.keys().filter_map(|name| index.get(name).copied()).collect()).collect();
        for component in cycles(&edges) {
            let members: HashSet<usize> = component.iter().copied().collect();
            let mut sorted = component;
            sorted.sort_unstable();
            let call_in_cycle = |function: &FunctionCalls<'_>| {
                let mut calls: Vec<Id> = function
                    .calls
                    .iter()
                    .filter(|(name, _)| index.get(*name).is_some_and(|callee| members.contains(callee)))
                    .map(|(_, id)| *id)
                    .collect();
                calls.sort_unstable();
                calls.first().copied()
            };
            let mut places =
                sorted.iter().filter_map(|member| functions.get(*member)).filter_map(|function| Some((function, call_in_cycle(function)?)));
            let Some((first, call)) = places.next() else { continue };
            let name = self.names.resolve(first.name);
            let message =
                format!("the function `{name}` calls itself, directly or through other functions: a run stops at the limit of call depth (8.2)");
            let mut diagnostic = at(Code::Lc2016, message, first.file, first.source_map, call);
            diagnostic.function = Some(cut_text(name).into_owned());
            diagnostic.related = places
                .map(|(function, call)| Related {
                    message: format!("`{}` is part of this cycle", self.names.resolve(function.name)),
                    file: function.file.to_owned(),
                    span: function.source_map.span(call),
                })
                .collect();
            self.push(library, diagnostic);
        }
    }
}

impl<'p, 'w, 'a> Walker<'p, 'w, 'a> {
    fn new(pass: &'p mut Pass<'a>, context: &'p mut Context<'w, 'a>, scope: Scope<'a>) -> Self {
        Walker {
            pass,
            context,
            scope,
            values: HashMap::new(),
            hidden_values: Vec::new(),
            labels: HashMap::new(),
            hidden_labels: Vec::new(),
            all_labels: HashMap::new(),
            outputs: HashMap::new(),
            elements: HashMap::new(),
            element_params: HashSet::new(),
            live: HashMap::new(),
            body: SIGNATURE_BODY,
            last_body: SIGNATURE_BODY,
            statement: None,
            node: None,
            resolved: Resolved::new(scope.model.source_map.len()),
            calls: HashMap::new(),
            missing: HashSet::new(),
            writing: HashSet::new(),
            writing_stack: Vec::new(),
            line: None,
            taken: None,
            now: HashMap::new(),
        }
    }

    fn names(&self) -> &'a Interner {
        self.pass.names
    }

    fn text(&self, name: Name) -> &'a str {
        self.pass.names.resolve(name)
    }

    fn node(&mut self) -> Option<Node> {
        let statement = self.statement?;
        if self.node.is_none() {
            self.node = Some(node_of(statement, self.names()));
        }
        self.node.clone()
    }

    fn say(&mut self, code: Code, message: String, id: Id) {
        self.say_with(code, message, id, Vec::new(), Vec::new());
    }

    fn say_with(&mut self, code: Code, message: String, id: Id, related: Vec<Related>, fixes: Vec<Fix>) {
        let mut diagnostic: Diagnostic = at(code, message, &self.scope.file.shown, &self.scope.model.source_map, id);
        // Cut here, not by the report: a name of 8 MiB and millions of diagnostics would copy it each time.
        diagnostic.function = self.scope.function.map(|name| cut_text(name).into_owned());
        diagnostic.node = self.node();
        diagnostic.related = related;
        diagnostic.fixes = fixes;
        self.pass.push(self.scope.library, diagnostic);
    }

    fn here(&self, message: String, id: Id) -> Related {
        Related { message, file: self.scope.file.shown.clone(), span: self.scope.model.source_map.span(id) }
    }

    /// Nothing to say here: the cause, a file that did not read or a declaration with an error, has its diagnostic
    /// elsewhere. A run cannot lower what this leaves unknown, so the file is marked ([`Resolved::leans_elsewhere`]).
    fn said_elsewhere(&mut self) -> Named {
        self.pass.leaned = true;
        Named::AlreadySaid
    }

    /// Whether a file of the library of this body that did not read may declare this name.
    fn own_library_may_declare(&self, name: Name) -> bool {
        self.pass.may_be_broken(self.scope.library, name)
    }

    fn read(&self, name: Name) -> Option<Value> {
        self.values.get(&name).copied()
    }

    // Scopes.

    fn enter(&mut self) -> Mark {
        let mark = Mark { body: self.body, values: self.hidden_values.len(), labels: self.hidden_labels.len() };
        self.last_body = self.last_body.saturating_add(1);
        self.body = self.last_body;
        mark
    }

    fn leave(&mut self, mark: Mark) {
        self.body = mark.body;
        // In reverse: a name that a body bound twice has its `LC2012`, and is bound once, but a mistake must not leave it.
        for (name, hidden) in self.hidden_values.drain(mark.values..).rev() {
            match hidden {
                Some(value) => self.values.insert(name, value),
                None => self.values.remove(&name),
            };
        }
        for (name, hidden) in self.hidden_labels.drain(mark.labels..).rev() {
            match hidden {
                Some(id) => self.labels.insert(name, id),
                None => self.labels.remove(&name),
            };
        }
    }

    /// `LC2012` when this body already has the name, and R-1 otherwise. A sub-body can hide a name from outside it.
    fn bind(&mut self, name: Name, id: Id, carry: bool) {
        let body = self.body;
        if let Some(first) = self.read(name).filter(|value| value.body == body || (body == FUNCTION_BODY && value.body == SIGNATURE_BODY)) {
            let text = self.text(name);
            let related = vec![self.here(format!("`{text}` is first defined here"), first.id)];
            self.say_with(Code::Lc2012, format!("`{text}` is defined twice in this body"), id, related, Vec::new());
            return;
        }
        let hidden = self.values.insert(name, Value { id, body, carry });
        self.hidden_values.push((name, hidden));
        self.judge_the_name(name, id);
    }

    /// R-1: what a value in a body cannot be named.
    fn judge_the_name(&mut self, name: Name, id: Id) {
        if let Some((message, related)) = self.pass.value_name_conflict(name, &self.scope) {
            self.say_with(Code::Lc2014, message, id, vec![related], Vec::new());
        } else if let Some(element) = self.live.get(&name).copied() {
            let text = self.text(name);
            let related = vec![self.here(format!("the element `{text}` is declared here"), element)];
            let message = format!(
                "a value cannot bear the name `{text}`: this function has an element of that name, an element parameter or an element of its panel that is neither an input nor an output (R-1, 10.1)"
            );
            self.say_with(Code::Lc2014, message, id, related, Vec::new());
        }
    }

    /// The names of a body, before anything in it reads them: the order of lines has no meaning (5.2).
    fn declare_lines(&mut self, body: &'a Body) {
        let saved = (self.statement, self.node.take());
        for statement in &body.statements {
            self.statement = Some(statement);
            self.node = None;
            if let Some(label) = &statement.label {
                self.declare_label(label.name, label.id);
            }
            for target in targets_of(statement) {
                if let Line::Name(id, name) = target {
                    self.declare_line(*name, *id);
                }
            }
        }
        (self.statement, self.node) = saved;
    }

    fn declare_label(&mut self, name: Name, id: Id) {
        if let Some(first) = self.all_labels.get(&name).copied() {
            let text = self.text(name);
            let related = vec![self.here(format!("`#{text}` is first used here"), first)];
            self.say_with(Code::Lc2015, format!("the label `#{text}` is used twice in this function"), id, related, Vec::new());
        } else {
            self.all_labels.insert(name, id);
        }
        // Even the second one: an `after:` beside it reads it, and that is no second mistake.
        let hidden = self.labels.insert(name, id);
        self.hidden_labels.push((name, hidden));
    }

    /// In the body of the function, the name of an output binds that output (R-2), which pass 5 counts (`LC4002`).
    fn declare_line(&mut self, name: Name, id: Id) {
        if self.body == FUNCTION_BODY
            && let Some(output) = self.outputs.get(&name).copied()
        {
            self.resolved.set(id, Meaning::Value(output));
            return;
        }
        self.bind(name, id, false);
    }

    // The function.

    fn function(&mut self, signature: &'a Signature, function: Option<&'a Function>) {
        for line in &self.scope.model.file.uses {
            let target = self.scope.file.imports.get(&path_text(&line.path, self.names()));
            if matches!(target, Some(Target::Missing | Target::Unreadable)) {
                self.missing.insert(line.path.first);
            }
        }
        // Before the values of the signature are known, since a default reads none of them.
        for param in &signature.params {
            if let Some(default) = &param.default {
                self.judge_constant(default);
            }
        }
        self.panel_defaults(signature);
        self.holes_outside_a_body();
        let Some(function) = function else { return };
        self.declare_signature(signature);
        let mark = self.enter();
        self.declare_lines(&function.body);
        self.walk_statements(&function.body);
        self.leave(mark);
    }

    /// A `default:` is for an element that exists only live: an input has its default in the signature, with the one field that the
    /// IDE shows for both, and an output shows nothing before it is produced (10). Like the default of a parameter, it is a constant.
    fn panel_defaults(&mut self, signature: &'a Signature) {
        let Some(panel) = &self.scope.model.file.panel else { return };
        let inputs: HashMap<Name, bool> = signature.params.iter().map(|param| (param.name, param.default.is_some())).collect();
        let outputs: HashSet<Name> = signature.outputs.iter().map(|output| output.name).collect();
        // A name given twice has its `LC5001`, and which item counts would depend on their order, which `fmt` changes.
        let twice = types::panel::names_given_twice(&panel.items);
        for item in panel.items.iter().filter(|item| !twice.contains(&item.name)) {
            let mut given = false;
            for arg in item.args.iter().flatten() {
                let Arg::Value { id, name: Some(name), value } = arg else { continue };
                if self.text(*name) != "default" {
                    continue;
                }
                let element = cut_text(self.text(item.name)).into_owned();
                // Of an input and an output of one name, an indicator shows the output (10).
                let shows_output = outputs.contains(&item.name) && (item.direction == PanelDirection::Indicator || !inputs.contains_key(&item.name));
                if given {
                    self.say(Code::Lc5012, format!("`{element}` is given two `default:`"), *id);
                } else if shows_output {
                    let why = "a value shown before the output is produced would read as a result";
                    self.say(Code::Lc5012, format!("`{element}` is an output, so it has no `default:`: {why} (10)"), *id);
                } else if let Some(has_one) = inputs.get(&item.name) {
                    let why = if *has_one {
                        "it already has one in the signature of the function"
                    } else {
                        "its default belongs to the signature, or an input would be optional here and required for who calls the function"
                    };
                    self.say(Code::Lc5012, format!("`{element}` is an input, so a `default:` cannot go here: {why} (10)"), *id);
                } else {
                    self.panel_constant(value);
                }
                given = true;
            }
        }
    }

    /// A hole belongs in a body (spec 5.1): in an argument of `extern` or of an element of the panel, it is `LC2101` too.
    /// A `default:` has its own, with `LC3017`.
    fn holes_outside_a_body(&mut self) {
        let mut holes = Vec::new();
        if let Decl::Extern(external) = &self.scope.model.file.decl {
            for arg in &external.args {
                if let Arg::Value { value, .. } = arg {
                    holes_in(value, &mut holes);
                }
            }
        }
        if let Some(panel) = &self.scope.model.file.panel {
            for item in &panel.items {
                for arg in item.args.iter().flatten() {
                    if let Arg::Value { value, name, .. } = arg
                        && !name.is_some_and(|name| self.text(name) == "default")
                    {
                        holes_in(value, &mut holes);
                    }
                }
            }
        }
        for id in holes {
            self.hole(id);
        }
    }

    /// What a `default:` holds (10).
    fn panel_constant(&mut self, value: &'a Operand) {
        self.constant_operand(value);
        if types::panel::refused_constant(value, &self.resolved) {
            self.say(
                Code::Lc3017,
                "a `default:` holds a number, a text, a boolean, a variant without values, or an array of those (10)".to_owned(),
                value.id(),
            );
        }
    }

    fn declare_signature(&mut self, signature: &'a Signature) {
        let mut own: HashSet<Name> = HashSet::with_capacity(signature.params.len() + signature.outputs.len());
        for param in &signature.params {
            if param.element {
                // Before the items of the panel: it names the parameter, and an item of its name has its `LC5001` (10.1).
                self.elements.entry(param.name).or_insert(param.id);
                self.element_params.insert(param.name);
                self.live.entry(param.name).or_insert(param.id);
            } else if own.insert(param.name) {
                self.values.insert(param.name, Value { id: param.id, body: SIGNATURE_BODY, carry: false });
            }
        }
        for output in &signature.outputs {
            if let Some(element) = self.elements.get(&output.name).copied() {
                let text = self.text(output.name);
                let related = vec![self.here(format!("the element parameter `{text}` is declared here"), element)];
                let message = format!("an output cannot bear the name `{text}`: it is the name of an element parameter of this function (R-1, 10.1)");
                self.say_with(Code::Lc2014, message, output.id, related, Vec::new());
            }
            if self.outputs.insert(output.name, output.id).is_none() && own.insert(output.name) {
                self.values.insert(output.name, Value { id: output.id, body: SIGNATURE_BODY, carry: false });
            }
        }
        if let Some(panel) = &self.scope.model.file.panel {
            for item in &panel.items {
                self.elements.entry(item.name).or_insert(item.id);
                if !own.contains(&item.name) {
                    self.live.entry(item.name).or_insert(item.id);
                }
            }
        }
    }

    fn walk_statements(&mut self, body: &'a Body) {
        for statement in &body.statements {
            self.walk_statement(statement);
        }
    }

    fn walk_statement(&mut self, statement: &'a Statement) {
        let saved = (self.statement.replace(statement), self.node.take(), self.line.replace((statement.id, statement.comments.before.len())));
        let writing_mark = self.writing_stack.len();
        for target in targets_of(statement) {
            match target {
                Line::Next(id, name) => self.judge_next(*id, *name),
                Line::Name(id, _) => {
                    let value = match self.resolved.of(*id) {
                        Meaning::Value(output) => output,
                        _ => *id,
                    };
                    if self.writing.insert(value) {
                        self.writing_stack.push(value);
                    }
                }
                Line::Skip(_) => {}
            }
        }
        match &statement.kind {
            StatementKind::Binding { targets, value } => self.walk_rhs(targets.len(), value, statement.id),
            StatementKind::Call(call) => self.walk_call(call, None),
            StatementKind::Gather(_, value) => self.value_operand(value),
            StatementKind::Until(value) => {
                self.value_in_place(value, |_| "the `until` of this loop is not wired: it takes a `bool` that says when to stop".to_owned())
            }
        }
        for value in self.writing_stack.drain(writing_mark..) {
            self.writing.remove(&value);
        }
        (self.statement, self.node, self.line) = saved;
    }

    /// `LC2018`: a carry of this very loop. `next` appears only directly in a loop body (R-6).
    fn judge_next(&mut self, id: Id, name: Name) {
        match self.read(name) {
            Some(value) if value.carry && value.body == self.body => self.resolved.set(id, Meaning::Value(value.id)),
            _ => {
                let text = self.text(name);
                self.say(Code::Lc2018, format!("`next {text}`: `{text}` is not a carry of this loop (R-6)"), id);
            }
        }
    }

    fn judge_targets(&mut self, id: Id, targets: usize, outputs: usize, what: &str) {
        if targets != outputs {
            let (targets, outputs) = (counted(targets, "target"), counted(outputs, "value"));
            self.say(Code::Lc2103, format!("{targets} for {what}, which gives {outputs}"), id);
        }
    }

    /// `judge_targets`, for a call whose outputs have names.
    fn judge_named_targets(&mut self, id: Id, targets: usize, callee: &Path, outputs: &[Name]) {
        if targets == outputs.len() {
            return;
        }
        let names = self.names();
        let callee = path_text(callee, names);
        let mut message = format!("{} for `{}`, which gives {}", counted(targets, "target"), cut_text(&callee), counted(outputs.len(), "value"));
        if !outputs.is_empty() {
            message = format!("{message}: {}", listed(outputs, names));
        }
        let missing = outputs.get(targets..).unwrap_or_default();
        let mut fixes = Vec::new();
        if let (Some(statement), false) = (self.statement, missing.is_empty()) {
            let line = with_skips(statement, missing.len(), names);
            let title = format!("write `{line}`, or a name in place of `_` to use {}", listed(missing, names));
            fixes.push(Fix { title: cut_text(&title).into_owned(), edits: Vec::new() });
        }
        self.say_with(Code::Lc2103, cut_text(&message).into_owned(), id, Vec::new(), fixes);
    }

    fn walk_rhs(&mut self, targets: usize, rhs: &'a Rhs, id: Id) {
        match rhs {
            Rhs::Call(call) => self.walk_call(call, Some((targets, id))),
            Rhs::Match(branching) | Rhs::Handle(branching) => {
                let keyword = if matches!(rhs, Rhs::Match(_)) { "match" } else { "handle" };
                self.value_in_place(&branching.selector, |_| format!("the selector of this `{keyword}` is not wired"));
                self.walk_arms(&branching.arms, targets, id);
            }
            Rhs::Events(events) => {
                self.judge_sources(events, id);
                self.walk_arms(&events.arms, targets, id);
            }
            Rhs::For(structure) => self.walk_for(structure, targets, id),
            Rhs::Loop(structure) => self.walk_loop(structure, targets, id),
            Rhs::Struct(literal) => {
                self.walk_struct(literal);
                self.judge_targets(id, targets, 1, "a struct construction");
            }
            Rhs::Operand(operand) => {
                if let Some([Line::Next(_, name)]) = self.statement.map(targets_of) {
                    self.value_in_place(operand, |walk| format!("the `next` of the carry `{}` is not wired", cut_text(walk.text(*name))));
                } else {
                    self.value_operand(operand);
                }
                self.judge_targets(id, targets, 1, "one value");
            }
        }
    }

    /// `LC4011`, of what the names of the sources tell (R-23): a source named twice, a second `timeout`, no arm, and an
    /// element that is an indicator or bears the name of an input or an output of the function. The type of a value is
    /// judged by pass 4.
    fn judge_sources(&mut self, events: &'a Events, id: Id) {
        if events.arms.is_empty() {
            self.say(Code::Lc4011, "an `events` has one arm at least: an element, a notifier or `timeout` (6.5)".to_owned(), id);
        }
        let mut named: HashMap<Name, Id> = HashMap::new();
        let mut timeout: Option<Id> = None;
        for arm in &events.arms {
            match &arm.pattern {
                Pattern::Source { source, .. } => {
                    if let Some(first) = named.get(&source.first).copied() {
                        let text = self.text(source.first);
                        let related = vec![self.here(format!("`{text}` has an arm here"), first)];
                        let message = format!("`{text}` is the source of two arms of this `events`: one arm per source (6.5)");
                        self.say_with(Code::Lc4011, message, arm.id, related, Vec::new());
                    } else {
                        named.insert(source.first, arm.id);
                        self.judge_element_source(source, arm.id);
                    }
                }
                Pattern::Timeout { .. } => match timeout {
                    Some(first) => {
                        let related = vec![self.here("the first `timeout` arm is here".to_owned(), first)];
                        self.say_with(Code::Lc4011, "an `events` has one `timeout` arm at most (6.5)".to_owned(), arm.id, related, Vec::new());
                    }
                    None => timeout = Some(arm.id),
                },
                _ => {}
            }
        }
    }

    /// An element source is a control of the panel, or an element parameter (R-23), whatever value bears its name.
    fn judge_element_source(&mut self, source: &Path, arm: Id) {
        let Some(panel) = &self.scope.model.file.panel else { return };
        if self.element_params.contains(&source.first) {
            return;
        }
        let Some(item) = panel.items.iter().find(|item| item.name == source.first) else { return };
        let text = self.text(source.first);
        let why = if item.direction == PanelDirection::Indicator {
            "an indicator, which the function writes".to_owned()
        } else if self.outputs.contains_key(&source.first) {
            "the element of an output, which the function writes".to_owned()
        } else if !self.live.contains_key(&source.first) {
            // Outputs are out above, so an item that `live` does not hold has the name of an input.
            // A body changes `values`, not `live` (R-3).
            "the element of an input, read once as the call starts".to_owned()
        } else {
            return;
        };
        self.say(Code::Lc4011, format!("`{text}` cannot be the source of an arm: it is {why} (6.5, R-23)"), arm);
    }

    fn walk_arms(&mut self, arms: &'a [Arm], targets: usize, id: Id) {
        for arm in arms {
            let mark = self.enter();
            for pattern in arm.patterns() {
                self.walk_pattern(pattern);
            }
            self.declare_lines(&arm.body);
            self.walk_statements(&arm.body);
            let around = self.line;
            // An arm with a `yield` alone is one line (5.2), and what it reads is read before its structure.
            if !arm.body.statements.is_empty() {
                self.line = Some((arm.yields.id, arm.yields.comments.before.len()));
            }
            for (index, value) in arm.yields.values.iter().enumerate() {
                self.value_in_place(value, |walk| walk.yield_hole(arm, index));
            }
            self.line = around;
            self.leave(mark);
        }
        // Arms that disagree have their `LC3006` (pass 4).
        let mut counts = arms.iter().map(|arm| arm.yields.values.len());
        // A `match`, a `handle` or an `events` that gives nothing has `_` alone as its target, and no `yield` (6.1).
        let gives_nothing = matches!(self.statement.map(targets_of), Some([Line::Skip(_)]));
        if let Some(first) = counts.next()
            && counts.all(|count| count == first)
            && !(first == 0 && gives_nothing)
        {
            self.judge_targets(id, targets, first, "this structure");
        }
    }

    /// What a hole in the `yield` of an arm says: the arm, and the target that the value goes to.
    fn yield_hole(&self, arm: &Arm, index: usize) -> String {
        let arm = self.arm_text(arm);
        match self.statement.and_then(|statement| targets_of(statement).get(index)) {
            Some(Line::Name(_, name)) => {
                format!("the arm `{arm}` gives no value to the output `{}`", cut_text(self.text(*name)))
            }
            Some(Line::Next(_, name)) => {
                format!("the arm `{arm}` gives no value to the `next` of the carry `{}`", cut_text(self.text(*name)))
            }
            Some(Line::Skip(_)) | None => format!("a value of the arm `{arm}` is not wired"),
        }
    }

    /// The patterns of an arm as the text writes them, stopped early: the message still has to name the output.
    fn arm_text(&self, arm: &Arm) -> String {
        const LIMIT: usize = 60;
        let mut text = String::new();
        for pattern in arm.patterns() {
            if !text.is_empty() {
                text.push_str(", ");
            }
            if text.len() >= LIMIT {
                text.push('\u{2026}');
                break;
            }
            text.push_str(&write_pattern(pattern, self.names(), LIMIT - text.len()));
        }
        text
    }

    fn walk_pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::Literal(operand) => self.value_operand(operand),
            Pattern::Range { id, low, high, .. } => {
                self.judge_bound(*low, *id);
                self.judge_bound(*high, *id);
            }
            Pattern::Variant { path, bindings, .. } => {
                self.walk_variant_pattern(path);
                for binding in bindings {
                    self.bind(binding.name, binding.id, false);
                }
            }
            Pattern::Wildcard { binding, .. } => self.bind_optional(binding.as_ref()),
            Pattern::Ok { .. } => {}
            Pattern::Category { path, binding, .. } => {
                self.resolved.set(path.id, Meaning::Category);
                self.bind_optional(binding.as_ref());
            }
            Pattern::Code { id, code, binding } => {
                self.judge_bound(*code, *id);
                self.bind_optional(binding.as_ref());
            }
            Pattern::Source { source, binding, .. } => {
                self.source(source);
                self.bind_optional(binding.as_ref());
            }
            Pattern::Timeout { duration, .. } => {
                self.value_in_place(duration, |_| "the `timeout` of this `events` has no duration".to_owned());
            }
        }
    }

    /// The source of an arm (R-23): an element of the panel or an element parameter, even if a value has its name; otherwise a value
    /// that the frame of the structure sees, whose type pass 4 judges.
    fn source(&mut self, source: &Path) {
        if self.elements.contains_key(&source.first) {
            self.panel_element(source);
        } else if let Some(value) = self.read(source.first) {
            self.resolved.set(source.id, Meaning::Value(value.id));
        } else {
            let text = self.text(source.first);
            let message = format!("unknown source `{text}`: neither a panel element of this function nor a value that the `events` sees (R-23)");
            self.say(Code::Lc2010, message, source.id);
        }
    }

    fn bind_optional(&mut self, binding: Option<&Binding>) {
        if let Some(binding) = binding {
            self.bind(binding.name, binding.id, false);
        }
    }

    fn walk_variant_pattern(&mut self, path: &'a Path) {
        match self.find_named(path) {
            Named::Variant(meaning) => self.resolved.set(path.id, meaning),
            Named::NoVariant(ty) => {
                let text = path_text(path, self.names());
                self.say(Code::Lc2007, format!("unknown variant `{text}`: `{ty}` has no such variant"), path.id);
            }
            Named::NotImported { library, known: true } => self.report_not_imported(library, path.id),
            Named::AlreadySaid => {}
            Named::Function(..) | Named::NoFunction(_) | Named::IsType | Named::Unknown | Named::NotImported { .. } => {
                let text = path_text(path, self.names());
                self.say(Code::Lc2007, format!("unknown variant `{text}`: a variant is written with its type, as in `State.Init`"), path.id);
            }
        }
    }

    fn walk_for(&mut self, structure: &'a For, targets: usize, id: Id) {
        self.walk_structure(&structure.clauses, &structure.body, targets, id);
    }

    fn walk_loop(&mut self, structure: &'a Loop, targets: usize, id: Id) {
        self.walk_structure(&structure.clauses, &structure.body, targets, id);
    }

    /// Its clauses read from outside the structure, even a name that a carry then hides (`carry err = err`, R-3).
    fn walk_structure(&mut self, clauses: &'a [Clause], body: &'a Body, targets: usize, id: Id) {
        for clause in clauses {
            match &clause.kind {
                ClauseKind::In(ForIn { source, end, .. }) => {
                    self.value_operand(source);
                    if let Some(end) = end {
                        self.value_operand(end);
                    }
                }
                ClauseKind::Carry(carry) => {
                    self.value_in_place(&carry.value, |walk| format!("the carry `{}` has no initial value", cut_text(walk.text(carry.name))));
                    if let Some(ty) = &carry.ty {
                        let ty = self.written_type(ty, carry.id);
                        self.resolved.set(carry.id, Meaning::Type(ty));
                    }
                }
            }
        }
        let mark = self.enter();
        let mut carries = 0;
        for clause in clauses {
            match &clause.kind {
                ClauseKind::In(clause) => self.bind(clause.name, clause.id, false),
                ClauseKind::Carry(carry) => {
                    carries += 1;
                    self.bind(carry.name, carry.id, true);
                }
            }
        }
        self.declare_lines(body);
        self.walk_statements(body);
        self.leave(mark);
        let collects = body.statements.iter().filter(|statement| matches!(statement.kind, StatementKind::Gather(_, _))).count();
        // A loop that gives nothing still needs a target, and `_` binds nothing (6.2).
        let gives_nothing = carries + collects == 0 && matches!(self.statement.map(targets_of), Some([Line::Skip(_)]));
        if !gives_nothing {
            self.judge_targets(id, targets, carries + collects, "this loop");
        }
    }

    fn walk_struct(&mut self, literal: &'a StructLit) {
        for field in &literal.fields {
            self.value_operand(&field.value);
        }
        self.struct_type(literal);
    }

    /// What a struct construction builds, and the names of its fields.
    fn struct_type(&mut self, literal: &'a StructLit) {
        let scope = self.scope;
        let lookup = self.pass.lookup(&scope, &literal.path);
        let declared = match lookup {
            super::Lookup::Declared(index) => {
                if let Some(info) = self.pass.types.get(index) {
                    let (library, name) = (info.library, info.decl.name);
                    self.judge_private(library, name, &literal.path);
                }
                self.pass.resolved.get(index).copied().flatten()
            }
            super::Lookup::Unknown => {
                let text = path_text(&literal.path, self.names());
                let fixes = self.pass.nearest_type_fix(&scope, &literal.path, true);
                self.say_with(Code::Lc2003, format!("unknown type `{text}`"), literal.path.id, Vec::new(), fixes);
                return;
            }
            super::Lookup::NotImported(library) => {
                self.report_not_imported(library, literal.path.id);
                return;
            }
            super::Lookup::Waveform => {
                self.resolved.set(literal.id, Meaning::Waveform);
                self.judge_waveform_fields(literal);
                return;
            }
            super::Lookup::Base(_) | super::Lookup::Channel(_) | super::Lookup::Later | super::Lookup::Opaque => {
                self.resolved.set(literal.id, Meaning::NotAStruct);
                return;
            }
            // What has its diagnostic, elsewhere.
            super::Lookup::AlreadySaid => {
                self.pass.leaned = true;
                self.pass.lean_on(&literal.path);
                return;
            }
        };
        let Some(declared) = declared else { return };
        self.resolved.set(literal.id, Meaning::Type(declared.ty));
        let definition = self.definition_of(declared.definition);
        let names = self.names();
        match self.pass.table.get(definition) {
            Ty::Struct(_) => {}
            Ty::Waveform(_) => {
                self.judge_waveform_fields(literal);
                return;
            }
            _ => return,
        }
        for field in &literal.fields {
            if !self.has_member(definition, field.name) {
                let (text, ty) = (names.resolve(field.name), path_text(&literal.path, names));
                self.say(Code::Lc2006, format!("unknown field `{text}`: `{ty}` has no such field"), field.id);
            }
        }
    }

    fn judge_waveform_fields(&mut self, literal: &StructLit) {
        for field in &literal.fields {
            let text = self.text(field.name);
            if !WAVEFORM_FIELDS.contains(&text) {
                self.say(Code::Lc2006, unknown_waveform_field(text), field.id);
            }
        }
    }

    /// A type written in a body says what it has to say with the line it is on.
    fn written_type(&mut self, ty: &TypeExpr, id: Id) -> TyId {
        self.pass.node = self.node();
        let scope = self.scope;
        let ty = self.pass.signature_type(ty, &scope, id);
        self.pass.node = None;
        ty
    }

    // What types stand for.

    fn definition_of(&mut self, start: TyId) -> TyId {
        definition_of(self.pass, self.context, start)
    }

    fn has_member(&mut self, definition: TyId, name: Name) -> bool {
        let table = &self.pass.table;
        let members = self.context.facts.members.entry(definition).or_insert_with(|| match table.get(definition) {
            Ty::Enum(variants) => variants.iter().map(|variant| variant.name).collect(),
            Ty::Struct(fields) => fields.iter().map(|(name, _)| *name).collect(),
            _ => HashSet::new(),
        });
        members.contains(&name)
    }

    // What a path names.

    /// `lib.function`, `lib.Type.Variant`, or `Type.Variant` and `function` of this library.
    fn find_named(&mut self, path: &Path) -> Named {
        let found = self.look_up(path);
        if matches!(found, Named::AlreadySaid) {
            self.pass.lean_on(path);
        }
        found
    }

    fn look_up(&mut self, path: &Path) -> Named {
        let own = self.scope.library;
        let Some((last, head)) = path.rest.split_last() else {
            return self.find_in(own, path.first, Named::Unknown);
        };
        let mut library_name = self.text(path.first).to_owned();
        for segment in head {
            library_name.push('.');
            library_name.push_str(self.text(*segment));
        }
        let file = self.scope.file;
        let imports = &file.imports;
        if let Some(target) = imports.get(&library_name).copied() {
            let named = self.find_in_target(target, *last, library_name);
            let Target::Library(target) = target else { return named };
            return match named {
                Named::Function(..) => {
                    self.judge_private(target, *last, path);
                    named
                }
                // What else is wrong with a name that cannot be written is not worth a second diagnostic.
                Named::IsType if self.judge_private(target, *last, path) => Named::AlreadySaid,
                named => named,
            };
        }
        if self.missing.contains(&path.first) {
            return self.said_elsewhere();
        }
        let Some((ty, library_head)) = head.split_last() else {
            // `Reading.Value`
            return self.find_own_variant(path.first, *last, library_name);
        };
        // `lib.Reading.Value`
        let mut owner = self.text(path.first).to_owned();
        for segment in library_head {
            owner.push('.');
            owner.push_str(self.text(*segment));
        }
        match imports.get(&owner).copied() {
            Some(Target::Library(target)) => match self.find_variant_in(target, *ty, *last, library_name) {
                Named::Variant(meaning) => {
                    self.judge_private(target, *ty, path);
                    Named::Variant(meaning)
                }
                Named::NoVariant(_) if self.judge_private(target, *ty, path) => Named::AlreadySaid,
                named => named,
            },
            Some(Target::Primitive) => Named::NoFunction(library_name),
            Some(Target::Missing | Target::Unreadable) => self.said_elsewhere(),
            None if self.is_known(&library_name) => Named::NotImported { library: library_name, known: true },
            None if self.is_known(&owner) => Named::NotImported { library: owner, known: true },
            None => Named::NotImported { library: library_name, known: false },
        }
    }

    /// `LC2027` when `path` names what `library` keeps for itself (spec 4.4). What it names stays bound: that it is private is the one
    /// thing wrong. Whether it said so.
    fn judge_private(&mut self, library: usize, name: Name, path: &Path) -> bool {
        let scope = self.scope;
        let Some((message, related)) = self.pass.kept_private(library, name, &scope, path) else { return false };
        self.say_with(Code::Lc2027, message, path.id, related, Vec::new());
        self.resolved.keep_private(path.id);
        true
    }

    fn is_known(&self, library: &str) -> bool {
        PrimitiveLibrary::from_name(library).is_some() || self.context.known_libraries.contains(library)
    }

    fn find_in_target(&mut self, target: Target, name: Name, library_name: String) -> Named {
        match target {
            Target::Primitive => {
                let primitive =
                    PrimitiveLibrary::from_name(&library_name).and_then(|library| Some((library, self.context.primitives.get(library, name)?)));
                match primitive {
                    Some((library, callable)) => Named::Function(Meaning::Primitive { library, name }, callable),
                    None => Named::NoFunction(library_name),
                }
            }
            Target::Library(target) => self.find_in(target, name, Named::NoFunction(library_name)),
            Target::Missing | Target::Unreadable => self.said_elsewhere(),
        }
    }

    fn find_in(&mut self, library: usize, name: Name, otherwise: Named) -> Named {
        let declared = self.context.declared;
        let Some(source) = declared.get(library) else { return self.said_elsewhere() };
        if let Some(function) = source.functions.get(&name) {
            let key = (library, name);
            let callable = self.context.callables.entry(key).or_insert_with(|| Rc::new(Callable::of_function(function)));
            let index = u32::try_from(library).unwrap_or(u32::MAX);
            return Named::Function(Meaning::Function { library: index, name }, Rc::clone(callable));
        }
        if source.types.contains_key(&name) {
            return Named::IsType;
        }
        if source.broken_names.may_declare(self.names().resolve(name)) || self.pass.is_refused(library, name) {
            self.said_elsewhere()
        } else {
            otherwise
        }
    }

    fn find_own_variant(&mut self, ty: Name, variant: Name, library_name: String) -> Named {
        let own = self.scope.library;
        let declared = self.context.declared;
        match declared.get(own).and_then(|source| source.types.get(&ty)).copied() {
            Some(declared) => self.variant_of(declared, ty, variant),
            None if self.own_library_may_declare(ty) || self.pass.is_refused(own, ty) => self.said_elsewhere(),
            // `g.h`, with a function `g`: the first name is known, and it is no library.
            None if declared.get(own).is_some_and(|source| source.functions.contains_key(&ty)) => Named::Unknown,
            None => {
                let known = self.is_known(&library_name);
                Named::NotImported { library: library_name, known }
            }
        }
    }

    fn find_variant_in(&mut self, library: usize, ty: Name, variant: Name, library_name: String) -> Named {
        let declared = self.context.declared;
        let Some(source) = declared.get(library) else { return self.said_elsewhere() };
        match source.types.get(&ty).copied() {
            Some(declared) => self.variant_of(declared, ty, variant),
            None if source.broken_names.may_declare(self.names().resolve(ty)) || self.pass.is_refused(library, ty) => self.said_elsewhere(),
            // `a.b.g`, with `use a`: the file does not import the sub-library that has `g`.
            None if self.is_known(&library_name) => Named::NotImported { library: library_name, known: true },
            None => Named::NoFunction(library_name),
        }
    }

    fn variant_of(&mut self, declared: DeclaredType, ty: Name, variant: Name) -> Named {
        if declared.ty == TyId::ERROR {
            return self.said_elsewhere();
        }
        let definition = self.definition_of(declared.definition);
        if matches!(self.pass.table.get(definition), Ty::Error) {
            return self.said_elsewhere();
        }
        let is_enum = matches!(self.pass.table.get(definition), Ty::Enum(_));
        if is_enum && self.has_member(definition, variant) {
            return Named::Variant(Meaning::Variant { ty: declared.ty, variant });
        }
        Named::NoVariant(self.text(ty).to_owned())
    }

    fn report_not_imported(&mut self, library: String, id: Id) {
        if self.pass.current.not_imported.contains(&library) {
            return;
        }
        let fix = add_use(&self.pass.current.sorted_uses, &library);
        let message = format!("the library `{library}` is used without a `use` line in this file");
        self.pass.current.not_imported.insert(library);
        self.say_with(Code::Lc2005, message, id, Vec::new(), vec![fix]);
    }

    // Operands.

    fn value_operand(&mut self, operand: &'a Operand) {
        match operand {
            Operand::Path(path) => self.value_path(path),
            Operand::Number(id, numeral, unit) => self.judge_number(*numeral, unit.as_deref(), *id),
            Operand::Array(_, values) => {
                for value in values {
                    self.value_operand(value);
                }
            }
            Operand::Bracket(id, unit) => self.bracket_as_value(*id, unit),
            Operand::Hole(id) => self.hole(*id),
            Operand::Text(..) | Operand::Bool(..) | Operand::None(_) => {}
        }
    }

    /// `LC5023`: a function with an element parameter referenced as a value (10.1), with that parameter in `related`.
    fn judge_reference(&mut self, callable: &Callable, meaning: Meaning, id: Id) {
        if callable.passes_elements {
            let message = "a function with an element parameter cannot be a value: `core.call` has no element of the panel to give it (10.1)";
            let related = match meaning {
                Meaning::Function { library, name } => self
                    .context
                    .declared
                    .get(library as usize)
                    .and_then(|source| source.functions.get(&name))
                    .and_then(|function| function.element_parameter.clone()),
                _ => None,
            };
            self.say_with(Code::Lc5023, message.to_owned(), id, related.into_iter().collect(), Vec::new());
        }
    }

    /// A value first, so a value can bear the name of a function; then a function reference, or a variant.
    fn value_path(&mut self, path: &'a Path) {
        if let Some(value) = self.read(path.first) {
            self.resolved.set(path.id, Meaning::Value(value.id));
            return;
        }
        if self.element_params.contains(&path.first) {
            self.element_read_as_a_value(path);
            return;
        }
        let names = self.names();
        let unknown =
            |path: &Path| format!("unknown value `{}`: nothing in this body, its signature or its library has this name", path_text(path, names));
        match self.find_named(path) {
            Named::Function(meaning, callable) => {
                self.judge_reference(&callable, meaning, path.id);
                self.resolved.set(path.id, meaning);
            }
            Named::Variant(meaning) => self.resolved.set(path.id, meaning),
            Named::NoVariant(ty) => {
                let text = path_text(path, names);
                self.say(Code::Lc2007, format!("unknown variant `{text}`: `{ty}` has no such variant"), path.id);
            }
            Named::NoFunction(library) => {
                let text = path_text(path, names);
                let fixes = self.nearest_function_fix(path, Some(&library));
                self.say_with(Code::Lc2002, self.no_function(&text, &library), path.id, Vec::new(), fixes);
            }
            Named::IsType => {
                let text = path_text(path, names);
                self.say(Code::Lc2001, format!("`{text}` is a type, and a value is expected here"), path.id);
            }
            Named::NotImported { library, known: true } => self.report_not_imported(library, path.id),
            Named::NotImported { library, known: false } => {
                let message = format!("{}, unless `{library}` is a library, which this file does not import", unknown(path));
                let fixes = self.nearest_value_fix(path.first, &path.rest, path.id);
                self.say_with(Code::Lc2001, message, path.id, Vec::new(), fixes);
            }
            Named::Unknown => {
                let fixes = self.nearest_value_fix(path.first, &path.rest, path.id);
                self.say_with(Code::Lc2001, unknown(path), path.id, Vec::new(), fixes);
            }
            Named::AlreadySaid => {}
        }
    }

    /// `[x]` is an array of one value and `[1]` of one number, for a parameter that takes a value (R-5).
    fn bracket_as_value(&mut self, id: Id, unit: &'a UnitExpr) {
        if unit.rest.is_empty() {
            match &unit.first {
                UnitTerm::Named { name, exponent: None } => {
                    if let Some(value) = self.read(*name) {
                        self.resolved.set(id, Meaning::ArrayOfValue(value.id));
                        return;
                    }
                    match self.find_in(self.scope.library, *name, Named::Unknown) {
                        Named::Function(Meaning::Function { library, name }, callable) => {
                            self.judge_reference(&callable, Meaning::Function { library, name }, id);
                            self.resolved.set(id, Meaning::ArrayOfFunction { library, name });
                        }
                        Named::AlreadySaid => {}
                        _ => {
                            let text = self.text(*name);
                            let fixes = self.nearest_value_fix(*name, &[], unit.id);
                            self.say_with(
                                Code::Lc2001,
                                format!("unknown value `{text}`: this parameter takes a value, so `[{text}]` is an array of one (R-5)"),
                                id,
                                Vec::new(),
                                fixes,
                            );
                        }
                    }
                    return;
                }
                UnitTerm::One { exponent: None } => {
                    self.resolved.set(id, Meaning::ArrayOfNumber);
                    return;
                }
                _ => {}
            }
        }
        self.say(
            Code::Lc3001,
            "this parameter takes a value, not a unit: a unit is written in brackets only for a parameter of kind unit (R-5)".to_owned(),
            id,
        );
    }

    // Default values: their form and their names (R-21). Their types are for pass 4.

    fn judge_constant(&mut self, constant: &'a Constant) {
        match constant {
            Constant::Operand(operand) => self.constant_operand(operand),
            Constant::Call(call) => self.constant_call(call),
            Constant::Struct(literal) => {
                for field in &literal.fields {
                    self.constant_operand(&field.value);
                }
                self.struct_type(literal);
            }
        }
    }

    fn not_a_constant(&mut self, id: Id, what: &str) {
        self.say(Code::Lc3017, format!("{what}: a default value is a constant, which reads nothing of the diagram (R-21)"), id);
    }

    fn constant_operand(&mut self, operand: &'a Operand) {
        match operand {
            Operand::Path(path) => self.constant_path(path),
            Operand::Number(id, numeral, unit) => self.judge_number(*numeral, unit.as_deref(), *id),
            Operand::Array(_, values) => {
                for value in values {
                    self.constant_operand(value);
                }
            }
            Operand::Bracket(id, unit) => self.constant_bracket(*id, unit),
            Operand::Hole(id) => {
                self.hole(*id);
                self.not_a_constant(*id, "`?`, a hole");
            }
            Operand::Text(..) | Operand::Bool(..) | Operand::None(_) => {}
        }
    }

    /// The value of a place that the message of a hole can name.
    fn value_in_place(&mut self, operand: &'a Operand, message: impl FnOnce(&Self) -> String) {
        if let Operand::Hole(id) = operand {
            let message = message(self);
            self.say(Code::Lc2101, message, *id);
        } else {
            self.value_operand(operand);
        }
    }

    /// `?`: a place that nothing feeds yet (spec 5.1), an error as an input not wired is. A place with a name
    /// says it with [`Self::value_in_place`].
    fn hole(&mut self, id: Id) {
        self.say(Code::Lc2101, "`?` is a hole: nothing feeds this place yet".to_owned(), id);
    }

    /// `[1]` and `[f]` are arrays of one, for a value of a variant (R-5). Nothing else in brackets is a constant.
    fn constant_bracket(&mut self, id: Id, unit: &UnitExpr) {
        if unit.rest.is_empty() {
            match &unit.first {
                UnitTerm::One { exponent: None } => {
                    self.resolved.set(id, Meaning::ArrayOfNumber);
                    return;
                }
                UnitTerm::Named { name, exponent: None } => match self.find_in(self.scope.library, *name, Named::Unknown) {
                    Named::Function(Meaning::Function { library, name }, callable) => {
                        self.judge_reference(&callable, Meaning::Function { library, name }, id);
                        self.resolved.set(id, Meaning::ArrayOfFunction { library, name });
                        return;
                    }
                    Named::AlreadySaid => return,
                    _ => {}
                },
                _ => {}
            }
        }
        self.not_a_constant(id, "this names neither a number nor a function of this library");
    }

    fn constant_path(&mut self, path: &'a Path) {
        let names = self.names();
        match self.find_named(path) {
            Named::Function(meaning, callable) => {
                self.judge_reference(&callable, meaning, path.id);
                self.resolved.set(path.id, meaning);
            }
            Named::Variant(meaning) => self.resolved.set(path.id, meaning),
            Named::NoVariant(ty) => {
                let text = path_text(path, names);
                self.say(Code::Lc2007, format!("unknown variant `{text}`: `{ty}` has no such variant"), path.id);
            }
            Named::NoFunction(library) => {
                let text = path_text(path, names);
                let fixes = self.nearest_function_fix(path, Some(&library));
                self.say_with(Code::Lc2002, self.no_function(&text, &library), path.id, Vec::new(), fixes);
            }
            Named::NotImported { library, known: true } => self.report_not_imported(library, path.id),
            Named::AlreadySaid => {}
            Named::IsType => {
                let text = path_text(path, names);
                self.not_a_constant(path.id, &format!("`{text}` is a type"));
            }
            Named::Unknown | Named::NotImported { .. } => {
                let text = path_text(path, names);
                self.not_a_constant(path.id, &format!("`{text}` is neither a variant nor a function"));
            }
        }
    }

    /// A variant with its values. What it holds says nothing if the call is the mistake.
    fn constant_call(&mut self, call: &'a Call) {
        let names = self.names();
        let meaning = match self.find_named(&call.callee) {
            Named::Variant(meaning) => meaning,
            Named::NoVariant(ty) => {
                let text = path_text(&call.callee, names);
                self.say(Code::Lc2007, format!("unknown variant `{text}`: `{ty}` has no such variant"), call.callee.id);
                return;
            }
            Named::NotImported { library, known: true } => {
                self.report_not_imported(library, call.callee.id);
                return;
            }
            Named::AlreadySaid => return,
            Named::Function(..) | Named::NoFunction(_) | Named::IsType | Named::Unknown | Named::NotImported { .. } => {
                let text = path_text(&call.callee, names);
                self.not_a_constant(call.id, &format!("`{text}(…)` is a call"));
                return;
            }
        };
        self.resolved.set(call.callee.id, meaning);
        if !call.type_args.is_empty() {
            self.not_a_constant(call.id, "a variant takes no type argument");
        }
        let mut position = 0_u32;
        let mut terminals = Vec::with_capacity(call.args.len());
        for arg in &call.args {
            match arg {
                Arg::After { id, .. } => {
                    self.not_a_constant(*id, "`after:` orders the nodes of a diagram");
                    terminals.push(Terminal::Order);
                }
                Arg::Value { id, name, value } => {
                    if let Some(name) = name {
                        let text = self.text(*name);
                        self.say(Code::Lc2009, format!("unknown named argument `{text}`: the values of a variant have no name"), *id);
                    }
                    self.constant_operand(value);
                    terminals.push(Terminal::Param(position));
                    position = position.saturating_add(1);
                }
            }
        }
        self.resolved.add_call(call.id, ResolvedCall { callee: meaning, terminals: terminals.into_boxed_slice(), type_args: Box::default() });
    }

    fn judge_number(&mut self, numeral: Numeral, unit: Option<&'a UnitExpr>, id: Id) {
        let names = self.names();
        match numeral.kind {
            NumeralKind::Int(digits) => {
                let text = names.resolve(digits);
                if !integer_fits(numeral.negative, text) {
                    self.say(Code::Lc1006, "this integer is out of bounds: no type holds it, beyond `i64` and `u64`".to_owned(), id);
                }
            }
            NumeralKind::Float(digits) => {
                if !float_fits(names.resolve(digits)) {
                    self.say(Code::Lc1006, "this number is out of bounds: it is too large for `f64`".to_owned(), id);
                }
            }
            NumeralKind::Inf | NumeralKind::Nan => {}
        }
        if let Some(unit) = unit {
            self.judge_unit(unit);
        }
    }

    fn judge_bound(&mut self, bound: IntBound, id: Id) {
        if !integer_fits(bound.negative, self.text(bound.digits)) {
            self.say(Code::Lc1006, "this integer is out of bounds: no type holds it, beyond `i64` and `u64`".to_owned(), id);
        }
    }

    fn judge_unit(&mut self, unit: &UnitExpr) {
        if let Err(error) = unit_of(unit, self.names()) {
            self.say(error.code(), unit_mistake(&error), unit.id);
        }
    }

    // Calls.

    fn walk_call(&mut self, call: &'a Call, targets: Option<(usize, Id)>) {
        let type_args: Box<[TyId]> = call.type_args.iter().map(|ty| self.written_type(ty, call.id)).collect();
        match self.find_named(&call.callee) {
            Named::Function(meaning, callable) => self.bind_function(call, meaning, &callable, type_args, targets),
            Named::Variant(meaning) => self.bind_variant(call, meaning, type_args, targets),
            Named::NoVariant(ty) => {
                let text = path_text(&call.callee, self.names());
                self.say(Code::Lc2007, format!("unknown variant `{text}`: `{ty}` has no such variant"), call.callee.id);
                self.bind_nothing(call, type_args);
            }
            Named::NoFunction(library) => {
                let text = path_text(&call.callee, self.names());
                let fixes = self.nearest_function_fix(&call.callee, Some(&library));
                self.say_with(Code::Lc2002, self.no_function(&text, &library), call.callee.id, Vec::new(), fixes);
                self.bind_nothing(call, type_args);
            }
            Named::IsType => {
                let text = path_text(&call.callee, self.names());
                self.say(
                    Code::Lc2002,
                    format!("`{text}` is a type, not a function: a struct is built with `{{ }}`, and an enumeration by a variant"),
                    call.callee.id,
                );
                self.bind_nothing(call, type_args);
            }
            Named::NotImported { library, .. } => {
                if self.read(call.callee.first).is_some() {
                    self.report_a_value_called(&call.callee);
                } else {
                    self.report_not_imported(library, call.callee.id);
                }
                self.bind_nothing(call, type_args);
            }
            Named::Unknown => {
                if self.read(call.callee.first).is_some() {
                    self.report_a_value_called(&call.callee);
                } else {
                    self.report_unknown_function(&call.callee);
                }
                self.bind_nothing(call, type_args);
            }
            Named::AlreadySaid => self.bind_nothing(call, type_args),
        }
    }

    /// Which library was read, when it is one of another folder (`docs/cli.md`, 3): its version may explain the mistake.
    fn no_function(&self, text: &str, library: &str) -> String {
        let target = match self.scope.file.imports.get(library) {
            Some(Target::Library(target)) => self.context.declared.get(*target),
            _ => None,
        };
        match target.and_then(|found| found.linked.as_ref()) {
            Some(linked) => {
                let version = linked.version.as_ref().map_or_else(String::new, |version| format!(" {}", cut_text(version)));
                let function = text.rsplit('.').next().unwrap_or(text);
                format!("unknown function `{text}`: the library `{library}`{version}, at `{}`, has no function `{function}`", cut_text(&linked.path))
            }
            None => format!("unknown function `{text}`: the library `{library}` has no such function"),
        }
    }

    fn report_a_value_called(&mut self, path: &Path) {
        let text = path_text(path, self.names());
        self.say(Code::Lc2002, format!("unknown function `{text}`: this is a value, and a function reference runs with `core.call` (4)"), path.id);
    }

    /// For a name of `core` written without its prefix, the fix qualifies it, with the `use` that it needs (`docs/cli.md`, 4.2).
    fn report_unknown_function(&mut self, path: &Path) {
        let text = path_text(path, self.names());
        let mut fixes = Vec::new();
        if self.context.primitives.is_in_core(path.first)
            && path.rest.is_empty()
            && let Some(span) = self.scope.model.source_map.span(path.id)
        {
            let qualified = format!("core.{text}");
            let mut edits = vec![Edit { span, text: qualified.clone() }];
            if !self.scope.file.imports.contains_key("core") {
                edits.extend(add_use(&self.pass.current.sorted_uses, "core").edits);
            }
            fixes.push(Fix { title: format!("Call `{qualified}`"), edits });
        }
        if path.rest.is_empty() {
            fixes.extend(self.nearest_function_fix(path, None));
        }
        self.say_with(Code::Lc2002, format!("unknown function `{text}`"), path.id, Vec::new(), fixes);
    }

    /// Nearest-name fix for an unknown value (`LC2001`), scanning only values readable at this point.
    fn nearest_value_fix(&mut self, first: Name, rest: &[Name], span_id: Id) -> Vec<Fix> {
        let names = self.pass.names;
        let query = names.resolve(first);
        let writing = &self.writing;
        let candidates = self.values.iter().filter(|(_, value)| !writing.contains(&value.id)).map(|(name, _)| names.resolve(*name));
        let Some(near) = nearest_name(query, candidates, self.values.len(), self.pass.nearest_budget) else {
            return Vec::new();
        };
        let suggested = if rest.is_empty() {
            near.to_owned()
        } else {
            let mut full = near.to_owned();
            for segment in rest {
                full.push('.');
                full.push_str(names.resolve(*segment));
            }
            full
        };
        vec![fix_for(suggested, self.scope.model.source_map.span(span_id))]
    }

    /// Nearest-name fix for an unknown function (`LC2002`), scanning the named library or the checked library.
    fn nearest_function_fix(&mut self, path: &Path, library: Option<&str>) -> Vec<Fix> {
        let names = self.pass.names;
        let span = self.scope.model.source_map.span(path.id);
        let suggested = match library {
            Some(library_name) => {
                let Some(last) = path.rest.last() else {
                    return Vec::new();
                };
                let query = names.resolve(*last);
                let near = match self.scope.file.imports.get(library_name).copied() {
                    Some(Target::Primitive) => PrimitiveLibrary::from_name(library_name).and_then(|primitive| {
                        let pool = self.context.primitives.names_in(primitive);
                        nearest_name(query, pool.iter().copied(), pool.len(), self.pass.nearest_budget)
                    }),
                    Some(Target::Library(target)) => self.context.declared.get(target).and_then(|declared| {
                        let own = self.pass.ids.get(self.scope.library).copied();
                        let candidates = declared.functions.keys().filter(|name| !declared.hides(**name, own)).map(|name| names.resolve(*name));
                        nearest_name(query, candidates, declared.functions.len(), self.pass.nearest_budget)
                    }),
                    _ => None,
                };
                near.map(|near| format!("{library_name}.{near}"))
            }
            None => self.context.declared.get(self.scope.library).and_then(|declared| {
                let query = names.resolve(path.first);
                let candidates = declared.functions.keys().map(|name| names.resolve(*name));
                nearest_name(query, candidates, declared.functions.len(), self.pass.nearest_budget).map(str::to_owned)
            }),
        };
        suggested.map(|name| fix_for(name, span)).into_iter().collect()
    }

    /// The arguments of a call that an error left unbound still read their names. A unit in brackets says nothing, as it
    /// may be a unit.
    fn bind_nothing(&mut self, call: &'a Call, type_args: Box<[TyId]>) {
        let mut after = false;
        let mut first_positional = true;
        let is_ui_access =
            self.text(call.callee.first) == "ui" && matches!(call.callee.rest.as_ref(), [name] if matches!(self.text(*name), "get" | "set"));
        let mut terminals = Vec::with_capacity(call.args.len());
        for arg in &call.args {
            match arg {
                Arg::After { id, refs } => {
                    self.walk_after(*id, refs, &mut after);
                    terminals.push(Terminal::Order);
                }
                Arg::Value { name, value, .. } => {
                    let element_slot = is_ui_access && name.map_or(first_positional, |name| self.text(name) == "element");
                    first_positional &= name.is_some();
                    if element_slot && matches!(value, Operand::Path(path) if path.rest.is_empty() && self.element_params.contains(&path.first)) {
                        self.element_argument(value);
                    } else {
                        self.argument_of_unknown_kind(value);
                    }
                    terminals.push(Terminal::Free);
                }
            }
        }
        self.resolved.add_call(call.id, ResolvedCall { callee: Meaning::None, terminals: terminals.into_boxed_slice(), type_args });
    }

    fn bind_variant(&mut self, call: &'a Call, meaning: Meaning, type_args: Box<[TyId]>, targets: Option<(usize, Id)>) {
        self.resolved.set(call.callee.id, meaning);
        if !call.type_args.is_empty() {
            self.say(Code::Lc3019, "a variant takes no type argument".to_owned(), call.id);
        }
        let mut after = false;
        let mut position = 0_u32;
        let mut terminals = Vec::with_capacity(call.args.len());
        for arg in &call.args {
            match arg {
                Arg::After { id, refs } => {
                    self.walk_after(*id, refs, &mut after);
                    terminals.push(Terminal::Order);
                }
                Arg::Value { id, name, value } => {
                    if let Some(name) = name {
                        let text = self.text(*name);
                        self.say(Code::Lc2009, format!("unknown named argument `{text}`: the values of a variant have no name"), *id);
                    } else if after {
                        self.say(Code::Lc2104, "a positional argument comes before the named ones (4)".to_owned(), *id);
                    }
                    self.value_operand(value);
                    terminals.push(Terminal::Param(position));
                    position = position.saturating_add(1);
                }
            }
        }
        self.resolved.add_call(call.id, ResolvedCall { callee: meaning, terminals: terminals.into_boxed_slice(), type_args });
        if let Some((count, id)) = targets {
            self.judge_targets(id, count, 1, "a variant construction");
        }
    }

    fn bind_function(&mut self, call: &'a Call, meaning: Meaning, callable: &Callable, type_args: Box<[TyId]>, targets: Option<(usize, Id)>) {
        self.resolved.set(call.callee.id, meaning);
        if let Meaning::Function { library, name } = meaning
            && library as usize == self.scope.library
        {
            self.calls.entry(name).or_insert(call.callee.id);
        }
        if let Some(generics) = callable.generics
            && !type_args.is_empty()
            && type_args.len() != generics
        {
            self.say(Code::Lc3019, format!("this function takes {generics} type arguments, and has {} here", type_args.len()), call.id);
        }
        let terminals = self.bind_arguments(call, callable);
        self.resolved.add_call(call.id, ResolvedCall { callee: meaning, terminals, type_args });
        if let (Some((count, id)), Some(outputs), false) = (targets, &callable.outputs, callable.faulty) {
            self.judge_named_targets(id, count, &call.callee, outputs);
        }
    }

    /// Positional, then named (spec 4). Parameters after a variadic one are wired by name only (R-11). One diagnostic for
    /// what is missing, and the work stays in the arguments that the call has.
    fn bind_arguments(&mut self, call: &'a Call, callable: &Callable) -> Box<[Terminal]> {
        let mut terminals = Vec::with_capacity(call.args.len());
        let mut wiring = Wiring::default();
        let (mut next_position, mut named_seen, mut after, mut too_many) = (0_u32, false, false, false);
        for arg in &call.args {
            match arg {
                Arg::After { id, refs } => {
                    self.walk_after(*id, refs, &mut after);
                    named_seen = true;
                    terminals.push(Terminal::Order);
                }
                Arg::Value { id, name: None, value } => {
                    if named_seen {
                        self.say(Code::Lc2104, "a positional argument comes before the named ones (4)".to_owned(), *id);
                        wiring.mistaken = true;
                        self.argument_of_unknown_kind(value);
                        terminals.push(Terminal::Free);
                        continue;
                    }
                    let position = match callable.variadic {
                        Some(variadic) if next_position >= variadic => Some(variadic),
                        _ if (next_position as usize) < callable.params.len() => Some(next_position),
                        _ => None,
                    };
                    match position {
                        Some(position) => {
                            next_position = next_position.saturating_add(1);
                            self.argument(position, callable, value);
                            terminals.push(Terminal::Param(position));
                        }
                        None if callable.open => {
                            self.value_operand(value);
                            terminals.push(Terminal::Free);
                        }
                        None => {
                            if !too_many && !callable.faulty {
                                let count = callable.params.len();
                                self.say(Code::Lc2102, format!("too many arguments: this function has {count} inputs"), *id);
                            }
                            too_many = true;
                            wiring.mistaken = true;
                            self.argument_of_unknown_kind(value);
                            terminals.push(Terminal::Free);
                        }
                    }
                }
                Arg::Value { id, name: Some(name), value } => {
                    named_seen = true;
                    match self.named_argument(*id, *name, callable, next_position, &mut wiring) {
                        Wired::Param(position) => {
                            self.argument(position, callable, value);
                            terminals.push(Terminal::Param(position));
                        }
                        Wired::Free => {
                            self.value_operand(value);
                            terminals.push(Terminal::Free);
                        }
                        Wired::Mistake => {
                            wiring.mistaken = true;
                            self.argument_of_unknown_kind(value);
                            terminals.push(Terminal::Free);
                        }
                    }
                }
            }
        }
        self.judge_missing(call, callable, next_position, &wiring);
        terminals.into_boxed_slice()
    }

    /// What this name wires. An open function takes any name that its signature does not have, once each.
    fn named_argument(&mut self, id: Id, name: Name, callable: &Callable, positional: u32, wiring: &mut Wiring) -> Wired {
        let text = self.text(name);
        let Some(position) = callable.by_name.get(&name).copied() else {
            if callable.open {
                if wiring.free.insert(name) {
                    return Wired::Free;
                }
                self.say(Code::Lc2102, format!("the input `{text}` is wired twice"), id);
                return Wired::Mistake;
            }
            if !callable.faulty {
                self.say(Code::Lc2009, format!("unknown named argument `{text}`: this function has no input of that name"), id);
            }
            return Wired::Mistake;
        };
        if callable.variadic == Some(position) {
            self.say(Code::Lc2009, format!("`{text}` is variadic, and takes positional arguments only (5.4)"), id);
            return Wired::Mistake;
        }
        let by_position = callable.variadic.is_none_or(|variadic| position < variadic) && position < positional;
        if by_position || !wiring.named.insert(position) {
            if !callable.faulty {
                self.say(Code::Lc2102, format!("the input `{text}` is wired twice"), id);
            }
            return Wired::Mistake;
        }
        Wired::Param(position)
    }

    /// `required` is in order, so this looks at no more than the arguments of the call, and one more.
    fn judge_missing(&mut self, call: &Call, callable: &Callable, positional: u32, wiring: &Wiring) {
        if callable.faulty || wiring.mistaken {
            return;
        }
        let is_wired = |position: u32| {
            wiring.named.contains(&position) || (position < positional && callable.variadic.is_none_or(|variadic| position < variadic))
        };
        let Some(first) = callable.required.iter().copied().find(|position| !is_wired(*position)) else { return };
        let name = callable.params.get(first as usize).map_or("", |(name, _)| self.text(*name));
        // Cut here: the name is not in the call, so a long one and many calls would copy it each time.
        self.say(Code::Lc2101, format!("the required input `{}` is not wired", cut_text(name)), call.id);
    }

    /// A unit in brackets says nothing here: what it would have been stays unknown.
    fn argument_of_unknown_kind(&mut self, value: &'a Operand) {
        if !matches!(value, Operand::Bracket(..)) {
            self.value_operand(value);
        }
    }

    /// What a hole in an argument says: for a required parameter, the message of [`Self::judge_missing`].
    fn argument_hole(&self, position: u32, callable: &Callable) -> String {
        let name = callable.params.get(position as usize).map_or("", |(name, _)| self.text(*name));
        let required = if callable.required.binary_search(&position).is_ok() { "required " } else { "" };
        format!("the {required}input `{}` is not wired", cut_text(name))
    }

    fn argument(&mut self, position: u32, callable: &Callable, value: &'a Operand) {
        let kind = callable.params.get(position as usize).map_or(ParamKind::Value, |(_, kind)| *kind);
        match kind {
            ParamKind::Value => self.value_in_place(value, |walk| walk.argument_hole(position, callable)),
            ParamKind::Unit => match value {
                Operand::Bracket(id, unit) => {
                    self.resolved.set(*id, Meaning::Unit);
                    self.judge_unit(unit);
                }
                other => self.say(Code::Lc3001, "this parameter takes a unit, written in brackets: `[V]` (R-5)".to_owned(), other.id()),
            },
            ParamKind::Category => match value {
                Operand::Path(path) => self.resolved.set(path.id, Meaning::Category),
                other => self.say(Code::Lc3001, "this parameter takes an error category, such as `io.timeout`".to_owned(), other.id()),
            },
            ParamKind::Element if callable.written => match value {
                Operand::Hole(_) => self.value_in_place(value, |walk| walk.argument_hole(position, callable)),
                _ => self.element_argument(value),
            },
            ParamKind::Element => match value {
                Operand::Path(path) => self.panel_element(path),
                other => self.say(Code::Lc3001, "this parameter takes the name of a panel element".to_owned(), other.id()),
            },
        }
    }

    /// The argument of an element parameter (10.1): an element of this function, by its name even if a value has it (R-1). A value,
    /// or a field of one, is resolved as a value, so that pass 4, which says what is wrong with the argument (`LC5023`, `LC2010`), gives
    /// its wire.
    fn element_argument(&mut self, value: &'a Operand) {
        match value {
            Operand::Path(path) if path.rest.is_empty() && self.elements.contains_key(&path.first) => self.panel_element(path),
            Operand::Path(path) => {
                if let Some(value) = self.read(path.first) {
                    self.resolved.set(path.id, Meaning::Value(value.id));
                } else if let Named::Function(meaning, _) | Named::Variant(meaning) = self.find_named(path) {
                    self.resolved.set(path.id, meaning);
                }
            }
            // A literal: what it holds is read as anywhere else.
            other => self.value_operand(other),
        }
    }

    fn panel_element(&mut self, path: &Path) {
        match self.elements.get(&path.first).copied().filter(|_| path.rest.is_empty()) {
            Some(element) => self.resolved.set(path.id, Meaning::Element(element)),
            None => {
                let text = path_text(path, self.names());
                let message = if self.value_read_as_an_element(path) {
                    format!("`{text}` is an input that is a value, not an element: read it without `ui.get`")
                } else {
                    format!("unknown panel element `{text}`: the `panel` section of this function does not declare it")
                };
                self.say(Code::Lc2010, message, path.id);
            }
        }
    }

    /// A value, a label, or a list of them (R-15).
    fn walk_after(&mut self, id: Id, refs: &'a [OrderRef], after: &mut bool) {
        if *after {
            self.say(Code::Lc2105, "a call has one `after:`, which can take a list: `after: (x, #label)` (R-15)".to_owned(), id);
        }
        *after = true;
        for order in refs {
            match order {
                OrderRef::Label(label) => match self.labels.get(&label.name).copied() {
                    Some(target) => self.resolved.set(label.id, Meaning::Label(target)),
                    None => {
                        let text = self.text(label.name);
                        let where_it_is =
                            if self.all_labels.contains_key(&label.name) { ": it is in a body that this one is not inside" } else { "" };
                        self.say(Code::Lc2011, format!("unknown label `#{text}` in `after:`{where_it_is}"), label.id);
                    }
                },
                // A value comes from this file, whatever the others hold.
                OrderRef::Value(Operand::Path(path)) => match self.read(path.first) {
                    Some(value) => self.resolved.set(path.id, Meaning::Value(value.id)),
                    None if self.element_params.contains(&path.first) => self.element_read_as_a_value(path),
                    None => {
                        let text = path_text(path, self.names());
                        let fixes = if path.rest.is_empty() { self.nearest_value_fix(path.first, &[], path.id) } else { Vec::new() };
                        self.say_with(Code::Lc2001, format!("unknown value `{text}` in `after:`"), path.id, Vec::new(), fixes);
                    }
                },
                OrderRef::Value(other) => {
                    if let Operand::Hole(id) = other {
                        self.hole(*id);
                    }
                    self.say(Code::Lc2105, "`after:` waits for a value or a label, not a literal (R-15)".to_owned(), other.id());
                }
            }
        }
    }
}

/// The holes of an operand, those of its elements included.
fn holes_in(operand: &Operand, found: &mut Vec<Id>) {
    match operand {
        Operand::Hole(id) => found.push(*id),
        Operand::Array(_, values) => values.iter().for_each(|value| holes_in(value, found)),
        Operand::Path(_) | Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Bracket(..) => {}
    }
}
