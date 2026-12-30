//! The types of the values that pass 4 left without one (a generic function, a cycle, a node whose targets do not match),
//! as far as the text says them: an input and an output have the type of the signature, a line that binds a construction
//! or a variant has that type, and what only passes a value on has the type of that value. For the uses of a member alone
//! (`uses.rs`): nothing here is reported, and what it cannot tell stays unknown.
//!
//! A value is asked for, then what it comes from, with an explicit stack: a chain of lines is as long as the file. The
//! types that the text writes nest no deeper than the nesting limit.

use std::collections::{HashMap, HashSet};

use labcraft_graph::{
    Arg, Body, Call, Clause, ClauseKind, Decl, Function, Gather, Id, Operand, Path, Pattern, Rhs, StatementKind, StructLit, Target, TypeExpr,
};
use labcraft_types::{Interner, LibraryId, Name, NumberKind, Ty, TyId};

use super::TypeName;
use crate::primitives::{PrimitiveOutput, PrimitiveTy, primitive};
use crate::{Checked, CheckedFile, Meaning, Terminal};

/// What the types of the check say to a walk: the fields of a struct, and the type that a path names.
pub(super) struct Types<'a> {
    checked: &'a Checked,
    names: &'a Interner,
    by_id: HashMap<LibraryId, usize>,
    /// Of two libraries of one name, that of the folder given, which the files of the project see.
    by_name: HashMap<&'a str, usize>,
    /// The type of each field, by the definition of its struct.
    fields: HashMap<TyId, HashMap<Name, TyId>>,
    /// The types of the values of each variant, by the definition of its enumeration.
    variants: HashMap<TyId, HashMap<Name, &'a [TyId]>>,
}

impl<'a> Types<'a> {
    pub fn new(checked: &'a Checked, names: &'a Interner) -> Self {
        let mut by_name = HashMap::new();
        for (index, library) in checked.libraries.iter().enumerate() {
            if !library.seen {
                continue;
            }
            if library.checked {
                by_name.insert(library.called.as_str(), index);
            } else {
                by_name.entry(library.called.as_str()).or_insert(index);
            }
        }
        let by_id = checked.libraries.iter().enumerate().map(|(index, library)| (library.id, index)).collect();
        Types { checked, names, by_id, by_name, fields: HashMap::new(), variants: HashMap::new() }
    }

    /// The type of a field of a struct; `None` when it has no such field.
    pub fn field(&mut self, ty: TyId, field: Name) -> Option<TyId> {
        let definition = self.definition_of(ty);
        let Ty::Struct(fields) = self.checked.types.get(definition) else { return None };
        // Of two fields of one name (`LC2013`), the first, as pass 4 reads them.
        let table = self.fields.entry(definition).or_insert_with(|| fields.iter().rev().copied().collect());
        table.get(&field).copied()
    }

    /// What a declared type stands for (spec 3.2): the `struct` of its declaration. An alias has the type it names already.
    fn definition_of(&self, ty: TyId) -> TyId {
        let Ty::Named { library, name } = self.checked.types.get(ty) else { return ty };
        let library = self.by_id.get(library).and_then(|index| self.checked.libraries.get(*index));
        library.and_then(|library| library.types.get(name)).map_or(TyId::ERROR, |declared| declared.definition)
    }

    /// The type that a path names, written in a file of `library`: `Step` in its own library, `lib.Step`, `a.b.Step` of
    /// another, whether the file imports it or not.
    pub fn named(&self, library: u32, first: Name, rest: &[Name]) -> Option<TypeName> {
        let (index, name) = match rest.split_last() {
            None => (library as usize, first),
            Some((name, middle)) => {
                let mut prefix = self.names.resolve(first).to_owned();
                for part in middle {
                    prefix.push('.');
                    prefix.push_str(self.names.resolve(*part));
                }
                let imported = self.checked.libraries.get(library as usize).and_then(|from| from.imports.get(&prefix));
                let index = imported.map(|index| *index as usize).or_else(|| self.by_name.get(prefix.as_str()).copied());
                (index?, *name)
            }
        };
        self.checked.libraries.get(index)?.types.get(&name)?;
        Some(TypeName { library: u32::try_from(index).ok()?, name })
    }

    /// The type of the values of a declared type. One with an error has none: its fields are read from its definition.
    fn held_by(&self, of: TypeName) -> Option<Held> {
        let declared = self.checked.libraries.get(of.library as usize)?.types.get(&of.name)?;
        [declared.ty, declared.definition].into_iter().find(|ty| *ty != TyId::ERROR).map(Held::Is)
    }

    /// The types of the values that a variant holds; `None` when the type has no such variant.
    fn values_of(&mut self, ty: TyId, variant: Name) -> Option<&'a [TyId]> {
        let definition = self.definition_of(ty);
        let checked = self.checked;
        let Ty::Enum(variants) = checked.types.get(definition) else { return None };
        let table =
            self.variants.entry(definition).or_insert_with(|| variants.iter().rev().map(|found| (found.name, found.values.as_slice())).collect());
        table.get(&variant).copied()
    }

    /// `Verdict.Pass`, `lib.Verdict.Pass`: the enumeration and the variant that a path names, whatever the file imports.
    fn variant(&mut self, library: u32, path: &Path) -> Option<(TyId, Name)> {
        let (variant, head) = path.rest.split_last()?;
        let Held::Is(ty) = self.named(library, path.first, head).and_then(|of| self.held_by(of))? else { return None };
        self.values_of(ty, *variant).map(|_| (ty, *variant))
    }

    /// The type that the fields of a path read from a value; `None` when one of them has no type.
    fn follow(&mut self, held: Held, fields: &[Name]) -> Option<Held> {
        let mut held = held;
        for field in fields {
            // What has no such field is told, and reads nothing.
            let Held::Is(ty) = held else { return Some(Held::Other) };
            let Some(next) = self.field(ty, *field) else { return Some(Held::Other) };
            held = Held::of(next)?;
        }
        Some(held)
    }

    /// What an array, a queue or a notifier holds.
    fn inside(&self, held: Held) -> Option<Held> {
        match held {
            Held::Array(ty) | Held::Queue(ty) | Held::Notifier(ty) => Some(Held::Is(ty)),
            Held::Is(ty) => match self.checked.types.get(self.definition_of(ty)) {
                Ty::Array { element, dimensions: 1 } | Ty::Queue(element) | Ty::Notifier(element) => Held::of(*element),
                // A row of it.
                Ty::Array { element, dimensions: 2 } => Held::of(*element).map(|_| Held::Array(*element)),
                _ => None,
            },
            Held::Other => Some(Held::Other),
        }
    }

    /// The type that the text writes, in a file of `library` whose generic variables are `generics`.
    fn written(&self, library: u32, generics: &HashSet<Name>, ty: &TypeExpr) -> Option<Held> {
        match ty {
            TypeExpr::Named(named) => {
                let path = &named.path;
                if path.rest.is_empty() && generics.contains(&path.first) {
                    return Some(Held::Other);
                }
                if let Some(of) = self.named(library, path.first, &path.rest) {
                    return self.held_by(of);
                }
                if !path.rest.is_empty() {
                    return None;
                }
                let inner = |wrap: fn(TyId) -> Held| match named.args.as_slice() {
                    [held] => self.written(library, generics, held).and_then(|held| held.wrapped(wrap)),
                    _ => None,
                };
                match self.names.resolve(path.first) {
                    "queue" => inner(Held::Queue),
                    "notifier" => inner(Held::Notifier),
                    "bool" | "string" | "bytes" | "timestamp" | "duration" | "error" | "waveform" => Some(Held::Other),
                    text => NumberKind::from_name(text).map(|_| Held::Other),
                }
            }
            TypeExpr::Array(array) => {
                let element = self.written(library, generics, &array.element)?;
                if array.dimensions.is_none() { element.wrapped(Held::Array) } else { (element == Held::Other).then_some(Held::Other) }
            }
            // One written in place has fields of its own, whose types no table holds here.
            TypeExpr::Struct(_) => None,
            TypeExpr::Enum(_) | TypeExpr::Fn(_) => Some(Held::Other),
        }
    }
}

/// The type of a value, as far as the fields read from it need it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// A type of the table.
    Is(TyId),
    /// An array, a queue or a notifier of that type.
    Array(TyId),
    Queue(TyId),
    Notifier(TyId),
    /// It is told, and it has no field of a declared type: a number, a text, a generic variable.
    Other,
}

impl Held {
    fn of(ty: TyId) -> Option<Held> {
        (ty != TyId::ERROR).then_some(Held::Is(ty))
    }

    /// An array, a queue or a notifier of it; unknown for one inside another, which nothing here holds.
    fn wrapped(self, wrap: fn(TyId) -> Held) -> Option<Held> {
        match self {
            Held::Is(ty) => Some(wrap(ty)),
            Held::Other => Some(Held::Other),
            Held::Array(_) | Held::Queue(_) | Held::Notifier(_) => None,
        }
    }
}

/// What a value comes from.
#[derive(Clone, Copy)]
enum Source<'a> {
    /// An input, an output or a carry with its type; `true` for a variadic parameter, an array of it.
    Written(&'a TypeExpr, bool),
    Operand(&'a Operand),
    /// `collect x`: an array of what it reads.
    Collected(&'a Operand),
    /// `x in xs`.
    Element(&'a Operand),
    Construction(&'a StructLit),
    /// The output at this place of a call that has this many targets.
    Call(&'a Call, usize, usize),
    /// The value at this place of the `yield` of each arm, for this many targets.
    Arms(&'a Rhs, usize, usize),
    /// The value at this place that the pattern of a variant binds.
    Bound(&'a Path, usize),
    /// The value of an event of a notifier.
    Heard(&'a Path),
    /// The `i` of `i in 0..n`.
    Count,
}

/// What reading the source of a value gives.
enum Outcome {
    Done(Option<Held>),
    /// The type of that value first.
    Needs(Id),
    /// This candidate says nothing: the next one.
    Next,
}

impl Outcome {
    /// The type that `then` makes of the one found.
    fn then(self, then: impl FnOnce(Held) -> Option<Held>) -> Outcome {
        match self {
            Outcome::Done(held) => Outcome::Done(held.and_then(then)),
            other => other,
        }
    }

    /// The next candidate, when this one says nothing.
    fn or_next(self) -> Outcome {
        match self {
            Outcome::Done(None) => Outcome::Next,
            other => other,
        }
    }
}

/// The values of one function, by the id of what binds them.
pub(super) struct Values<'a> {
    file: &'a CheckedFile,
    generics: HashSet<Name>,
    sources: HashMap<Id, Source<'a>>,
    /// `x = y`, which gives the wire of `y` a second name (spec 5.1).
    second_names: HashMap<Id, Id>,
    /// The values of each name.
    bearers: HashMap<Name, Vec<Id>>,
    /// Those asked for: `None` for a value that nothing tells, or one that waits for itself.
    found: HashMap<Id, Option<Held>>,
    /// The first value of each chain of second names followed, and of each name.
    roots: HashMap<Id, Id>,
    named: HashMap<Name, HashSet<Id>>,
}

impl<'a> Values<'a> {
    pub fn new(file: &'a CheckedFile) -> Self {
        let mut values = Values {
            file,
            generics: HashSet::new(),
            sources: HashMap::new(),
            second_names: HashMap::new(),
            bearers: HashMap::new(),
            found: HashMap::new(),
            roots: HashMap::new(),
            named: HashMap::new(),
        };
        if let Decl::Function(function) = &file.file.decl {
            values.function(function);
        }
        values
    }

    fn function(&mut self, function: &'a Function) {
        self.generics = function.signature.generics.iter().map(|generic| generic.name).collect();
        for param in function.signature.params.iter().filter(|param| !param.element) {
            self.bind(param.id, param.name, Some(Source::Written(&param.ty, param.variadic)));
        }
        for output in &function.signature.outputs {
            self.bind(output.id, output.name, Some(Source::Written(&output.ty, false)));
        }
        self.body(&function.body);
    }

    fn bind(&mut self, id: Id, name: Name, source: Option<Source<'a>>) {
        self.bearers.entry(name).or_default().push(id);
        if let Some(source) = source {
            self.sources.insert(id, source);
        }
    }

    fn body(&mut self, body: &'a Body) {
        for statement in &body.statements {
            let StatementKind::Binding { targets, value } = &statement.kind else { continue };
            let count = targets.len();
            let of_loop = match value {
                Rhs::For(each) => gives(&each.clauses, &each.body),
                Rhs::Loop(repeat) => gives(&repeat.clauses, &repeat.body),
                _ => Vec::new(),
            };
            for (place, target) in targets.iter().enumerate() {
                let Target::Name(id, name) = target else { continue };
                // A line that binds an output gives it its value, and the signature its type (R-2).
                let output = match self.file.resolved.of(*id) {
                    Meaning::Value(output) => Some(output),
                    _ => None,
                };
                if let (Rhs::Operand(Operand::Path(path)), 1) = (value, count)
                    && path.rest.is_empty()
                    && let Meaning::Value(read) = self.file.resolved.of(path.id)
                {
                    self.second_names.insert(output.unwrap_or(*id), read);
                }
                if output.is_some() {
                    continue;
                }
                let source = match value {
                    Rhs::Operand(operand) => (count == 1).then_some(Source::Operand(operand)),
                    Rhs::Struct(literal) => (count == 1).then_some(Source::Construction(literal)),
                    Rhs::Call(call) => Some(Source::Call(call, place, count)),
                    Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => Some(Source::Arms(value, place, count)),
                    Rhs::For(_) | Rhs::Loop(_) => of_loop.get(place).copied().filter(|_| of_loop.len() == count),
                };
                self.bind(*id, *name, source);
            }
            match value {
                Rhs::For(each) => {
                    self.clauses(&each.clauses);
                    self.body(&each.body);
                }
                Rhs::Loop(repeat) => {
                    self.clauses(&repeat.clauses);
                    self.body(&repeat.body);
                }
                _ => {
                    for arm in value.arms() {
                        for pattern in arm.patterns() {
                            for (place, binding) in pattern.bindings().iter().enumerate() {
                                let source = match pattern {
                                    Pattern::Variant { path, .. } => Some(Source::Bound(path, place)),
                                    Pattern::Source { source, .. } => Some(Source::Heard(source)),
                                    _ => None,
                                };
                                self.bind(binding.id, binding.name, source);
                            }
                        }
                        self.body(&arm.body);
                    }
                }
            }
        }
    }

    fn clauses(&mut self, clauses: &'a [Clause]) {
        for clause in clauses {
            match &clause.kind {
                ClauseKind::In(each) => {
                    let source = if each.end.is_some() { Source::Count } else { Source::Element(&each.source) };
                    self.bind(each.id, each.name, Some(source));
                }
                ClauseKind::Carry(carry) => {
                    let source = carry.ty.as_ref().map_or(Source::Operand(&carry.value), |ty| Source::Written(ty, false));
                    self.bind(carry.id, carry.name, Some(source));
                }
            }
        }
    }

    /// The first value of a wire that has several names: `v` for `v2`, after `v2 = v`.
    pub fn root_of(&mut self, value: Id) -> Id {
        let mut chain = Vec::new();
        let mut current = value;
        while let Some(next) = self.second_names.get(&current).copied() {
            if let Some(known) = self.roots.get(&current).copied() {
                current = known;
                break;
            }
            // Lines that name one another in a ring have no first value: any of them stands for it.
            if chain.len() > self.second_names.len() {
                break;
            }
            chain.push(current);
            current = next;
        }
        for member in chain {
            self.roots.insert(member, current);
        }
        current
    }

    /// The first values of the wires that this name designates.
    pub fn roots_named(&mut self, name: Name) -> &HashSet<Id> {
        if !self.named.contains_key(&name) {
            let bearers = self.bearers.get(&name).cloned().unwrap_or_default();
            let roots = bearers.into_iter().map(|id| self.root_of(id)).collect();
            self.named.insert(name, roots);
        }
        self.named.entry(name).or_default()
    }

    /// The type of a value: that of pass 4, else what the text says.
    pub fn type_of(&mut self, types: &mut Types<'a>, value: Id) -> Option<Held> {
        if let Some(known) = self.known(value) {
            return known;
        }
        // Each value with the place of the candidate that may say its type. One that waits here is unknown to the others.
        let mut pending = vec![(value, 0_usize)];
        self.found.insert(value, None);
        while let Some((id, candidate)) = pending.last().copied() {
            let outcome = match self.sources.get(&id).copied() {
                Some(source) => self.read(types, source, candidate),
                None => Outcome::Done(None),
            };
            match outcome {
                Outcome::Done(held) => {
                    self.found.insert(id, held);
                    pending.pop();
                }
                Outcome::Next => {
                    if let Some(last) = pending.last_mut() {
                        last.1 += 1;
                    }
                }
                Outcome::Needs(other) => {
                    self.found.insert(other, None);
                    pending.push((other, 0));
                }
            }
        }
        self.known(value).flatten()
    }

    /// `Some(None)` for a value that was asked for and that nothing tells.
    fn known(&self, value: Id) -> Option<Option<Held>> {
        Held::of(self.file.resolved.ty(value)).map(Some).or_else(|| self.found.get(&value).copied())
    }

    fn read(&self, types: &mut Types<'a>, source: Source<'a>, candidate: usize) -> Outcome {
        match source {
            Source::Written(ty, variadic) => {
                let held = types.written(self.file.library, &self.generics, ty);
                Outcome::Done(if variadic { held.and_then(|held| held.wrapped(Held::Array)) } else { held })
            }
            Source::Operand(Operand::Array(_, values)) => match values.get(candidate) {
                None => Outcome::Done(None),
                Some(value) => self.operand(types, value).then(|held| held.wrapped(Held::Array)).or_next(),
            },
            Source::Operand(operand) => self.operand(types, operand),
            Source::Collected(operand) => self.operand(types, operand).then(|held| held.wrapped(Held::Array)),
            Source::Element(operand) => self.operand(types, operand).then(|held| types.inside(held)),
            Source::Construction(literal) => Outcome::Done(match self.file.resolved.of(literal.id) {
                Meaning::Type(ty) if ty != TyId::ERROR => Some(Held::Is(ty)),
                Meaning::Waveform => Some(Held::Other),
                _ => types.named(self.file.library, literal.path.first, &literal.path.rest).and_then(|of| types.held_by(of)),
            }),
            Source::Call(call, place, count) => self.call(types, call, (place, count), candidate),
            Source::Arms(value, place, count) => match value.arms().get(candidate) {
                None => Outcome::Done(None),
                Some(arm) => match arm.yields.values.get(place).filter(|_| arm.yields.values.len() == count) {
                    None => Outcome::Next,
                    Some(operand) => self.operand(types, operand).or_next(),
                },
            },
            Source::Bound(path, place) => {
                let of = match self.file.resolved.of(path.id) {
                    Meaning::Variant { ty, variant } if ty != TyId::ERROR => Some((ty, variant)),
                    _ => types.variant(self.file.library, path),
                };
                let value = of.and_then(|(ty, variant)| types.values_of(ty, variant)).and_then(|values| values.get(place));
                Outcome::Done(value.copied().and_then(Held::of))
            }
            Source::Heard(path) => match self.file.resolved.of(path.id) {
                Meaning::Value(value) => self.value(value).then(|held| types.inside(held)),
                _ => Outcome::Done(None),
            },
            Source::Count => Outcome::Done(Some(Held::Other)),
        }
    }

    fn value(&self, value: Id) -> Outcome {
        self.known(value).map_or(Outcome::Needs(value), Outcome::Done)
    }

    fn operand(&self, types: &mut Types<'a>, operand: &Operand) -> Outcome {
        match operand {
            Operand::Path(path) => match self.file.resolved.of(path.id) {
                Meaning::Value(value) => self.value(value).then(|held| types.follow(held, &path.rest)),
                Meaning::Variant { ty, .. } if ty != TyId::ERROR => Outcome::Done(Some(Held::Is(ty))),
                Meaning::Function { .. } | Meaning::Primitive { .. } => Outcome::Done(Some(Held::Other)),
                _ => Outcome::Done(types.variant(self.file.library, path).map(|(ty, _)| Held::Is(ty))),
            },
            Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) => Outcome::Done(Some(Held::Other)),
            Operand::Bracket(id, _) => match self.file.resolved.of(*id) {
                Meaning::ArrayOfValue(value) => self.value(value).then(|held| held.wrapped(Held::Array)),
                _ => Outcome::Done(Some(Held::Other)),
            },
            Operand::Array(..) | Operand::Hole(_) => Outcome::Done(None),
        }
    }

    /// What a call gives at `place` to `count` targets: nothing is told of a node that gives another number of values.
    fn call(&self, types: &mut Types<'a>, call: &Call, (place, count): (usize, usize), candidate: usize) -> Outcome {
        let resolved = self.file.resolved.call(call.id);
        let (library, name) = match resolved.map_or(Meaning::None, |resolved| resolved.callee) {
            Meaning::Variant { ty, .. } => return Outcome::Done(Held::of(ty).filter(|_| count == 1)),
            Meaning::Function { library, name } => {
                let function = types.checked.libraries.get(library as usize).and_then(|library| library.functions.get(&name));
                let output = function.filter(|function| function.outputs.len() == count).and_then(|function| function.outputs.get(place));
                return Outcome::Done(output.and_then(|output| Held::of(output.ty)));
            }
            Meaning::Primitive { library, name } => (library, name),
            _ => return Outcome::Done(types.variant(self.file.library, &call.callee).filter(|_| count == 1).map(|(ty, _)| Held::Is(ty))),
        };
        let Some(called) = primitive(library, types.names.resolve(name)).filter(|called| called.results.len() == count) else {
            return Outcome::Done(None);
        };
        // The type variable that the output has, and what is around it.
        let (variable, wrap) = match called.results.get(place) {
            Some(PrimitiveOutput::Is(ty)) => match variable_in(*ty) {
                Some(found) => found,
                None => return Outcome::Done((!matches!(ty, PrimitiveTy::Rows(_) | PrimitiveTy::Rectangle(_))).then_some(Held::Other)),
            },
            Some(PrimitiveOutput::Slice) => (0, Some(Held::Array as fn(TyId) -> Held)),
            Some(_) => return Outcome::Done(Some(Held::Other)),
            None => return Outcome::Done(None),
        };
        let around = |held: Held| wrap.map_or(Some(held), |wrap| held.wrapped(wrap));
        // `queue.new<Step>(8)` writes it.
        if !call.type_args.is_empty() {
            let written = call.type_args.get(variable).and_then(|ty| types.written(self.file.library, &self.generics, ty));
            return Outcome::Done(written.and_then(around));
        }
        // Else an argument that has it says it.
        let Some(arg) = call.args.get(candidate) else { return Outcome::Done(None) };
        let terminal = resolved.and_then(|resolved| resolved.terminals.get(candidate));
        let (Arg::Value { value, .. }, Some(Terminal::Param(param))) = (arg, terminal) else { return Outcome::Next };
        match called.params.get(*param as usize).and_then(|param| variable_in(param.ty)) {
            Some((of, wrapped)) if of == variable => {
                let held = self.operand(types, value);
                held.then(|held| if wrapped.is_some() { types.inside(held) } else { Some(held) }).then(around).or_next()
            }
            _ => Outcome::Next,
        }
    }
}

/// What is around a type variable in a type: nothing, or an array, a queue or a notifier of it.
type Wrap = Option<fn(TyId) -> Held>;

/// The type variable of a type of appendix A, by its position, and what is around it.
fn variable_in(ty: PrimitiveTy) -> Option<(usize, Wrap)> {
    match ty {
        PrimitiveTy::Var(index) => Some((index, None)),
        PrimitiveTy::ArrayOf(index) => Some((index, Some(Held::Array))),
        PrimitiveTy::QueueOf(index) => Some((index, Some(Held::Queue))),
        PrimitiveTy::NotifierOf(index) => Some((index, Some(Held::Notifier))),
        _ => None,
    }
}

/// What a loop gives, in order: its carries, then its `collect` and `last` (spec 6.2).
fn gives<'a>(clauses: &'a [Clause], body: &'a Body) -> Vec<Source<'a>> {
    let carries = clauses.iter().filter_map(|clause| match &clause.kind {
        ClauseKind::Carry(carry) => Some(carry.ty.as_ref().map_or(Source::Operand(&carry.value), |ty| Source::Written(ty, false))),
        ClauseKind::In(_) => None,
    });
    let gathered = body.statements.iter().filter_map(|statement| match &statement.kind {
        StatementKind::Gather(Gather::Collect, operand) => Some(Source::Collected(operand)),
        StatementKind::Gather(Gather::Last, operand) => Some(Source::Operand(operand)),
        _ => None,
    });
    carries.chain(gathered).collect()
}
