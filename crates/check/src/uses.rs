//! Where the files of a check use a type, or one of its members, a field or a variant (commands.md 6.7,
//! `type.rename_member` and `type.uses`), a function or an element of a panel (6.2, `project.uses`): from what passes 3 and 4 found out about each path, never from the text, so
//! that a member of the same name in another type is left alone (architecture 15.2).
//!
//! Where pass 4 gave a value no type, what the text says of it is asked (`uses/values.rs`). A path that names the member
//! after a value that nothing tells is unresolved: it is given apart, and never taken for a use.
//!
//! One walk of each file, whatever the type holds: the fields of a struct are looked up in a table made once for each
//! struct that a path goes through. It recurses on the model, as `Clone` and `Eq` do: the nesting limit bounds it.

use std::collections::{HashMap, HashSet, VecDeque};

use labcraft_graph::{
    Arg, Arm, Body, Call, Clause, ClauseKind, Constant, Decl, Id, LayoutKind, Operand, OrderRef, Path, Pattern, Rhs, Signature, Statement,
    StatementKind, StructLit, Target, TypeExpr,
};
use labcraft_types::{Interner, LibraryId, Name, Span, Ty, TyId};

use crate::primitives::{PrimitiveLibrary, primitive};
use crate::{Checked, CheckedFile, DeclaredLibrary, Meaning, Resolved};

mod values;
mod words;

use values::{Held, Types, Values};
pub use words::{Said, Wanted, Word};

/// A type that a library of the check declares: its library, by its index in [`Checked::libraries`], and its name there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeName {
    pub library: u32,
    pub name: Name,
}

/// Where the text of one file names a member of a type, by the ids of its model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberPlaces {
    /// By the id of a path, the place of the member among its segments, from 0: 2 for `limit` in `bench.source.limit`.
    pub segments: HashMap<Id, usize>,
    /// The fields of a construction (`Step { limit: 1 V }`), by the id of the field.
    pub fields: HashSet<Id>,
    /// The `wire` entries of `layout` that end at that input of a construction (`wire v -> step.limit`, spec 11), by the id
    /// of their end.
    pub inputs: HashSet<Id>,
}

impl MemberPlaces {
    pub fn len(&self) -> usize {
        self.segments.len() + self.fields.len() + self.inputs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What uses a type, a function or an element in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum User {
    /// A node, as an editing command names it (commands.md 9.2): the name of its line, or its label; `@N` for a node with no
    /// name, or whose name several lines have.
    Node(String),
    /// A line that reads a field and draws no node (`k = step.low`, spec 11), by the value that it names.
    Value(Name),
    /// An input of the function: its type or its default, a function given as one included.
    Input(Name),
    /// An output of the function: its type, or what a line gives it without a node (`y = step.low`).
    Output(Name),
    /// An element of the panel, by its `default:`.
    Element(Name),
    /// A type that names it.
    Type,
    /// The function whole: for a word alone ([`Checked::words`]), such as one of its documentation.
    Function,
}

/// One use: its file, by its index in [`Checked::files`], and the line where what uses it starts, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub file: u32,
    pub user: User,
    pub line: u32,
    /// Where the text of what uses it is.
    pub span: Option<Span>,
}

/// What uses a function or an element of a panel, file by file, each node once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    pub uses: Vec<Use>,
    /// There are more than the limit asked.
    pub truncated: bool,
}

/// The places that name a member after a value whose type nothing tells, or in a construction or a variant of a type that
/// nothing tells: each its file, by its index in [`Checked::files`], and its line, from 1.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnresolvedPlaces {
    pub places: Vec<(u32, u32)>,
    /// There are more than the limit asked.
    pub truncated: bool,
}

/// What uses a type, or one of its members.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeUses {
    /// File by file, each node once.
    pub uses: Vec<Use>,
    /// There are more than the limit asked.
    pub truncated: bool,
    /// Of a member alone, and none while there are more uses than the limit.
    pub unresolved: UnresolvedPlaces,
}

impl Checked {
    /// The type that the file at this index declares; `None` for a function, and for a second declaration of a name, which
    /// no program reaches (`LC2013`).
    pub fn type_of_file(&self, file: usize) -> Option<TypeName> {
        let found = self.files.get(file)?;
        let Decl::Type(declared) = &found.file.decl else { return None };
        let kept = *self.libraries.get(found.library as usize)?.type_files.get(&declared.name)?;
        (kept as usize == file).then_some(TypeName { library: found.library, name: declared.name })
    }

    /// Whether the uses of the members of this type can be told: not those of a type with an error, its own or that of a
    /// type that it holds, whose values have no type at all.
    pub fn knows_members_of(&self, of: TypeName) -> bool {
        self.own_type(of).is_some()
    }

    /// Where the error of the type of this file is, when it has one: its own file, or that of a type that it holds,
    /// directly or not. `None` when no file that the check read has it.
    pub fn fault_of_type(&self, names: &Interner, file: usize) -> Option<usize> {
        let types = Types::new(self, names);
        let mut seen = HashSet::from([file]);
        let mut pending = VecDeque::from([file]);
        while let Some(index) = pending.pop_front() {
            let Some(found) = self.files.get(index) else { continue };
            if found.counts.errors > 0 {
                return Some(index);
            }
            let Decl::Type(declared) = &found.file.decl else { continue };
            for path in paths_of(&declared.ty) {
                let held = types.named(found.library, path.first, &path.rest);
                let held = held.and_then(|held| self.libraries.get(held.library as usize)?.type_files.get(&held.name));
                if let Some(held) = held
                    && seen.insert(*held as usize)
                {
                    pending.push_back(*held as usize);
                }
            }
        }
        None
    }

    /// The type that a declared `struct` or `enum` makes (spec 3.2); `None` for an alias, an opaque type, and a type with an
    /// error.
    fn own_type(&self, of: TypeName) -> Option<TyId> {
        let declared = self.libraries.get(of.library as usize)?.types.get(&of.name)?;
        let made = declared.ty != TyId::ERROR && declared.ty != declared.definition;
        (made && matches!(self.types.get(declared.definition), Ty::Struct(_) | Ty::Enum(_))).then_some(declared.ty)
    }

    /// Every place that names the member `member` of this type, by the index of its file: one entry per file that names it.
    pub fn places_of_member(&self, names: &Interner, of: TypeName, member: Name) -> Vec<(u32, MemberPlaces)> {
        let mut found = Vec::new();
        let mut search = Search::of_type(self, names, of, Some(member), Asked::Places, 0);
        for (index, file) in self.files.iter().enumerate() {
            search.file(index, file);
            let places = std::mem::take(&mut search.places);
            if !places.is_empty()
                && let Ok(index) = u32::try_from(index)
            {
                found.push((index, places));
            }
        }
        found
    }

    /// What uses this type, or its member `member`, file by file, each node once: at most `limit`, and as many unresolved
    /// places.
    pub fn uses_of_type(&self, names: &Interner, of: TypeName, member: Option<Name>, limit: usize) -> TypeUses {
        let mut search = Search::of_type(self, names, of, member, Asked::Users, limit);
        search.files(&self.files);
        TypeUses { uses: search.uses, truncated: search.full, unresolved: search.unresolved }
    }

    /// The function that a call from a file of the root names `name`: `settle`, `bench.width`, `core.add`. `None` when no
    /// library that the check read declares it, and it is no primitive.
    pub fn function_called(&self, names: &Interner, name: &str) -> Option<Meaning> {
        let (library, own) = name.rsplit_once('.').unwrap_or(("", name));
        let own = names.find(own)?;
        if let Some(primitives) = PrimitiveLibrary::from_name(library).filter(|primitives| !self.replaces(*primitives)) {
            return primitive(primitives, names.resolve(own)).map(|_| Meaning::Primitive { library: primitives, name: own });
        }
        let (index, found) = self.library_called(library)?;
        found.functions.contains_key(&own).then_some(Meaning::Function { library: index, name: own })
    }

    /// The type that a file of the root names `name`: `Step`, `bench.Step`. `None` when no library that the check read declares it.
    pub fn type_called(&self, names: &Interner, name: &str) -> Option<TypeName> {
        let (library, own) = name.rsplit_once('.').unwrap_or(("", name));
        let own = names.find(own)?;
        let (index, found) = self.library_called(library)?;
        found.types.contains_key(&own).then_some(TypeName { library: index, name: own })
    }

    /// The library that a file of the root names `library`: one of the project takes the name of a dependency, and of a primitive
    /// library that gives way (`docs/cli.md`, section 3). Then the one that a run and a diagram name so, by its folders: `raw`,
    /// which the files of `meas` opened alone name `meas.raw` (spec 4.2).
    pub fn library_called(&self, library: &str) -> Option<(u32, &DeclaredLibrary)> {
        let named = || self.libraries.iter().enumerate().filter(|(_, found)| found.seen && found.called == library);
        let by_its_folders = || self.libraries.iter().enumerate().find(|(_, found)| found.checked && found.name == library);
        let (index, found) = named().find(|(_, found)| found.checked).or_else(|| named().next()).or_else(by_its_folders)?;
        Some((u32::try_from(index).ok()?, found))
    }

    /// The library that a file of the library `from` names `library`: what a `use` of it found, or, when it has none, what a file
    /// of the root would.
    pub fn library_from(&self, from: u32, library: &str) -> Option<(u32, &DeclaredLibrary)> {
        let imported = self.libraries.get(from as usize).and_then(|from| from.imports.get(library)).copied();
        let imported = imported.and_then(|index| Some((index, self.libraries.get(index as usize)?)));
        imported.or_else(|| self.library_called(library))
    }

    /// The name that a file of the library `from` gives to the library `of`: that of its `use`, or what a file of the root writes.
    /// The folder given has none, but that of its manifest.
    pub fn name_from(&self, from: LibraryId, of: LibraryId) -> Option<&str> {
        let (index, found) = self.libraries.iter().enumerate().find(|(_, found)| found.id == of)?;
        let from = self.libraries.iter().find(|found| found.id == from);
        let imported = from.and_then(|from| from.imports.iter().filter(|(_, to)| **to as usize == index).map(|(name, _)| name.as_str()).min());
        Some(imported.unwrap_or_else(|| found.own_name.as_deref().unwrap_or(&found.called)))
    }

    /// The names that a file of the folder `from` can write in a `use` for the library of the folder `to`, both by their folders from the
    /// one given, separated by `.`, the best first (spec 4.2, `docs/cli.md` 3): that of a library above it which names itself, the nearest
    /// first, then the path from the folder given. None for a folder given without a name. `to` may hold no library yet.
    pub fn names_between(&self, from: &str, to: &str) -> Vec<String> {
        let given = |folder: &str| self.libraries.iter().find(|found| found.checked && found.name == folder)?.given_name.as_deref();
        let (mut found, mut seen) = (Vec::new(), HashSet::new());
        let mut above = Some(from);
        while let Some(folder) = above {
            let below = if folder.is_empty() { Some(to) } else { to.strip_prefix(folder).filter(|rest| rest.is_empty() || rest.starts_with('.')) };
            // The nearest of those that give one name is meant.
            if let Some(name) = given(folder).filter(|name| seen.insert(*name))
                && let Some(below) = below
            {
                let below = below.trim_start_matches('.');
                found.push(if below.is_empty() { name.to_owned() } else { format!("{name}.{below}") });
            }
            above = (!folder.is_empty()).then(|| folder.rsplit_once('.').map_or("", |(above, _)| above));
        }
        if !to.is_empty() && given("").is_none() {
            found.push(to.to_owned());
        }
        found
    }

    /// What calls this function or passes it by its name, at most `limit`: `function` is a [`Meaning::Function`] or a
    /// [`Meaning::Primitive`].
    pub fn uses_of_function(&self, names: &Interner, function: Meaning, limit: usize) -> Uses {
        let mut search = Search::new(self, names, Asked::Users, limit);
        search.meant = Some(function);
        let declared = match function {
            Meaning::Function { library, name } => self.libraries.get(library as usize).map(|found| (library, name, found.called.as_str())),
            Meaning::Primitive { library, name } => Some((u32::MAX, name, library.as_str())),
            _ => None,
        };
        if let Some((library, name, prefix)) = declared {
            search.of = Some(TypeName { library, name });
            search.prefix = segments(prefix);
        }
        search.files(&self.files);
        Uses { uses: search.uses, truncated: search.full }
    }

    /// What names the element `element` of the panel of the function of this file, at most `limit`: `ui.get`, `ui.set`, an
    /// argument, an arm of an `events`. `None` when the panel has no such element.
    pub fn uses_of_element(&self, names: &Interner, file: usize, element: Name, limit: usize) -> Option<Uses> {
        let found = self.files.get(file)?;
        let item = found.file.panel.iter().flat_map(|panel| &panel.items).find(|item| item.name == element)?;
        let mut search = Search::new(self, names, Asked::Users, limit);
        search.meant = Some(Meaning::Element(item.id));
        search.file(file, found);
        Some(Uses { uses: search.uses, truncated: search.full })
    }
}

/// What a search is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// Every place of a member, its `wire` entries included: what a rename rewrites.
    Places,
    /// What holds each place, up to a limit.
    Users,
}

/// How a construction stands to the type searched.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Builds {
    This,
    Another,
    /// Nothing tells what it builds.
    Unknown,
}

/// What holds the place that the walk is at.
#[derive(Clone, Copy)]
enum Holder<'a> {
    Type(Id),
    Function(Id),
    Input(Id, Name),
    Output(Id, Name),
    Element(Id, Name),
    Value(Id, Name),
    Node(&'a Statement),
}

impl Holder<'_> {
    fn id(self) -> Id {
        match self {
            Holder::Type(id)
            | Holder::Function(id)
            | Holder::Input(id, _)
            | Holder::Output(id, _)
            | Holder::Element(id, _)
            | Holder::Value(id, _) => id,
            Holder::Node(statement) => statement.id,
        }
    }
}

/// What a holder of this file is to a caller. `line_names`: how many lines of its function have each name, once one was asked.
fn use_of(names: &Interner, index: u32, file: &CheckedFile, line_names: &mut Option<LineNames>, holder: Holder<'_>) -> Use {
    let span = file.source_map.span(holder.id());
    let line = span.map_or(0, |span| span.start.line);
    let user = match holder {
        Holder::Type(_) => User::Type,
        Holder::Function(_) => User::Function,
        Holder::Input(_, name) => User::Input(name),
        Holder::Output(_, name) => User::Output(name),
        Holder::Element(_, name) => User::Element(name),
        Holder::Value(_, name) => User::Value(name),
        Holder::Node(statement) => User::Node(node_name(names, file, line_names, statement, line)),
    };
    Use { file: index, user, line, span }
}

/// How the drawing names a node to the commands (`command_names` of `labcraft-diagram`, commands.md 9.2): the name of
/// its line, else its label, and `@N` when several lines of the function have that name.
fn node_name(names: &Interner, file: &CheckedFile, line_names: &mut Option<LineNames>, statement: &Statement, line: u32) -> String {
    if line_names.is_none()
        && let Decl::Function(function) = &file.file.decl
    {
        *line_names = Some(LineNames::of(&function.body));
    }
    match line_names.as_ref().and_then(|lines| lines.alone(statement)) {
        Some((name, true)) => format!("#{}", names.resolve(name)),
        Some((name, false)) => names.resolve(name).to_owned(),
        None => format!("@{line}"),
    }
}

/// What reads the operand of a line that draws no node (spec 5.1, 11): the output that it gives, the value that it
/// names, or the loop whose `next` it gives.
fn holder_of_line<'a>(file: &CheckedFile, targets: &[Target], operand: &Operand, node: Holder<'a>, outer: Holder<'a>) -> Holder<'a> {
    match (targets, operand) {
        ([Target::Next(..)], _) => outer,
        // A line that binds an output has the id of that output (R-2). An array of wires is a node of its own there.
        ([Target::Name(id, name)], Operand::Path(path)) => match (file.resolved.of(*id), file.resolved.of(path.id)) {
            (Meaning::Value(output), _) => Holder::Output(output, *name),
            (_, Meaning::Value(_)) => Holder::Value(*id, *name),
            _ => node,
        },
        _ => node,
    }
}

/// How `layout` and the commands name a node: the name, and whether it is a label.
type NodeKey = (Name, bool);

/// The constructions of the type in a function, for the `wire` entries of `layout` that end at them: by their name, the
/// values that they give to the member, each the first of its wire. And the names of the other nodes.
#[derive(Default)]
struct Constructions {
    made: HashMap<NodeKey, HashSet<Id>>,
    others: HashSet<NodeKey>,
}

struct Search<'a> {
    names: &'a Interner,
    /// Where the type or the function searched is declared; `None` for an element, and the library of no file for a primitive.
    of: Option<TypeName>,
    /// The function or the element searched, as a path that names it means it; `None` for a type.
    meant: Option<Meaning>,
    member: Option<Name>,
    /// The type that its values have; `None` for an alias or an opaque type, which only its name uses.
    own: Option<TyId>,
    /// It is a struct, whose members are fields.
    is_struct: bool,
    /// The name of its library, segment by segment, as a path writes it before the type.
    prefix: Vec<&'a str>,
    types: Types<'a>,
    asked: Asked,
    /// The most uses, and the most unresolved places.
    limit: usize,
    /// More uses than `limit`.
    full: bool,
    uses: Vec<Use>,
    places: MemberPlaces,
    unresolved: UnresolvedPlaces,
    unresolved_seen: HashSet<(u32, u32)>,
    /// Of the file walked.
    index: u32,
    file: Option<&'a CheckedFile>,
    generics: HashSet<Name>,
    said: HashSet<Id>,
    /// How many lines of its function have each name, once one was asked.
    line_names: Option<LineNames>,
    constructions: Constructions,
    /// The values of its function, once one was asked.
    values: Option<Values<'a>>,
}

impl<'a> Search<'a> {
    fn of_type(checked: &'a Checked, names: &'a Interner, of: TypeName, member: Option<Name>, asked: Asked, limit: usize) -> Self {
        let library = checked.libraries.get(of.library as usize);
        Search {
            of: Some(of),
            member,
            own: checked.own_type(of),
            is_struct: library
                .and_then(|library| library.types.get(&of.name))
                .is_some_and(|declared| matches!(checked.types.get(declared.definition), Ty::Struct(_))),
            prefix: segments(library.map_or("", |library| library.called.as_str())),
            ..Search::new(checked, names, asked, limit)
        }
    }

    /// A search of nothing yet.
    fn new(checked: &'a Checked, names: &'a Interner, asked: Asked, limit: usize) -> Self {
        Search {
            names,
            of: None,
            meant: None,
            member: None,
            own: None,
            is_struct: false,
            prefix: Vec::new(),
            types: Types::new(checked, names),
            asked,
            limit,
            full: false,
            uses: Vec::new(),
            places: MemberPlaces::default(),
            unresolved: UnresolvedPlaces::default(),
            unresolved_seen: HashSet::new(),
            index: 0,
            file: None,
            generics: HashSet::new(),
            said: HashSet::new(),
            line_names: None,
            constructions: Constructions::default(),
            values: None,
        }
    }

    /// Each file, until there are more uses than the limit.
    fn files(&mut self, files: &'a [CheckedFile]) {
        for (index, file) in files.iter().enumerate() {
            if self.full {
                break;
            }
            self.file(index, file);
        }
    }

    fn file(&mut self, index: usize, file: &'a CheckedFile) {
        self.index = u32::try_from(index).unwrap_or(u32::MAX);
        self.file = Some(file);
        self.generics.clear();
        self.said.clear();
        self.line_names = None;
        self.constructions = Constructions::default();
        self.values = None;
        match &file.file.decl {
            Decl::Function(function) => {
                self.signature(&function.signature);
                self.body(&function.body, None);
            }
            Decl::Extern(function) => self.signature(&function.signature),
            Decl::Type(declared) => {
                self.generics.extend(declared.generics.iter().map(|generic| generic.name));
                self.type_expr(&declared.ty, Holder::Type(declared.id));
            }
        }
        for item in file.file.panel.iter().flat_map(|panel| &panel.items) {
            self.args(item.args.as_deref().unwrap_or_default(), Holder::Element(item.id, item.name));
        }
        self.entries(file);
    }

    fn signature(&mut self, signature: &'a Signature) {
        self.generics.extend(signature.generics.iter().map(|generic| generic.name));
        for param in &signature.params {
            let holder = Holder::Input(param.id, param.name);
            self.type_expr(&param.ty, holder);
            match &param.default {
                Some(Constant::Operand(operand)) => self.operand(operand, holder),
                Some(Constant::Call(call)) => self.call(call, holder),
                Some(Constant::Struct(literal)) => self.construction(literal, holder),
                None => {}
            }
        }
        for output in &signature.outputs {
            self.type_expr(&output.ty, Holder::Output(output.id, output.name));
        }
    }

    /// `structure` is the statement of the structure that holds this body: what its `yield`, its `until` and its `next` read
    /// is read by it (spec 11).
    fn body(&mut self, body: &'a Body, structure: Option<&'a Statement>) {
        for statement in &body.statements {
            if self.full {
                return;
            }
            let outer = Holder::Node(structure.unwrap_or(statement));
            let node = Holder::Node(statement);
            match &statement.kind {
                StatementKind::Call(call) => {
                    self.other_node(statement);
                    self.call(call, node);
                }
                StatementKind::Gather(_, operand) | StatementKind::Until(operand) => self.operand(operand, outer),
                StatementKind::Binding { targets, value } => {
                    match value {
                        Rhs::Struct(literal) if self.builds(literal) == Builds::This => self.constructed(statement, literal),
                        _ => self.other_node(statement),
                    }
                    match value {
                        Rhs::Call(call) => self.call(call, node),
                        Rhs::Struct(literal) => self.construction(literal, node),
                        Rhs::Operand(operand) => {
                            self.operand(operand, self.file.map_or(node, |file| holder_of_line(file, targets, operand, node, outer)))
                        }
                        Rhs::Match(branching) | Rhs::Handle(branching) => {
                            self.operand(&branching.selector, node);
                            self.arms(&branching.arms, statement);
                        }
                        Rhs::Events(events) => self.arms(&events.arms, statement),
                        Rhs::For(each) => {
                            self.clauses(&each.clauses, node);
                            self.body(&each.body, Some(statement));
                        }
                        Rhs::Loop(repeat) => {
                            self.clauses(&repeat.clauses, node);
                            self.body(&repeat.body, Some(statement));
                        }
                    }
                }
            }
        }
    }

    fn arms(&mut self, arms: &'a [Arm], statement: &'a Statement) {
        let node = Holder::Node(statement);
        for arm in arms {
            for pattern in arm.patterns() {
                match pattern {
                    Pattern::Literal(operand) | Pattern::Timeout { duration: operand, .. } => self.operand(operand, node),
                    Pattern::Variant { path, .. } | Pattern::Source { source: path, .. } => self.path(path, node),
                    Pattern::Range { .. } | Pattern::Wildcard { .. } | Pattern::Ok { .. } | Pattern::Category { .. } | Pattern::Code { .. } => {}
                }
            }
            self.body(&arm.body, Some(statement));
            for value in &arm.yields.values {
                self.operand(value, node);
            }
        }
    }

    fn clauses(&mut self, clauses: &'a [Clause], holder: Holder<'a>) {
        for clause in clauses {
            match &clause.kind {
                ClauseKind::In(clause) => {
                    self.operand(&clause.source, holder);
                    if let Some(end) = &clause.end {
                        self.operand(end, holder);
                    }
                }
                ClauseKind::Carry(carry) => {
                    if let Some(ty) = &carry.ty {
                        self.type_expr(ty, holder);
                    }
                    self.operand(&carry.value, holder);
                }
            }
        }
    }

    fn operand(&mut self, operand: &Operand, holder: Holder<'a>) {
        match operand {
            Operand::Path(path) => self.path(path, holder),
            Operand::Array(_, values) => {
                for value in values {
                    self.operand(value, holder);
                }
            }
            // `[f]`, an array of one function.
            Operand::Bracket(id, _) => {
                if let Some(Meaning::ArrayOfFunction { library, name }) = self.file.map(|file| file.resolved.of(*id))
                    && self.meant == Some(Meaning::Function { library, name })
                {
                    self.used(holder);
                }
            }
            Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
        }
    }

    fn args(&mut self, args: &[Arg], holder: Holder<'a>) {
        for arg in args {
            match arg {
                Arg::Value { value, .. } => self.operand(value, holder),
                Arg::After { refs, .. } => {
                    for order in refs {
                        if let OrderRef::Value(operand) = order {
                            self.operand(operand, holder);
                        }
                    }
                }
            }
        }
    }

    fn call(&mut self, call: &Call, holder: Holder<'a>) {
        let Some(file) = self.file else { return };
        let callee = file.resolved.call(call.id).map_or(Meaning::None, |resolved| resolved.callee);
        self.named(&call.callee, callee, true, holder);
        for ty in &call.type_args {
            self.type_expr(ty, holder);
        }
        self.args(&call.args, holder);
    }

    /// Whether a construction builds this type, by its name or by an alias.
    fn builds(&self, literal: &StructLit) -> Builds {
        let Some(file) = self.file else { return Builds::Another };
        match file.resolved.of(literal.id) {
            Meaning::Type(ty) if ty != TyId::ERROR => return if Some(ty) == self.own { Builds::This } else { Builds::Another },
            Meaning::Type(_) | Meaning::None => {}
            _ => return Builds::Another,
        }
        // A type of a library that the file does not import, or one with an error: its name says which it is.
        match self.types.named(file.library, literal.path.first, &literal.path.rest) {
            Some(named) if Some(named) == self.of && self.own.is_some() => Builds::This,
            Some(_) => Builds::Another,
            None => Builds::Unknown,
        }
    }

    fn construction(&mut self, literal: &StructLit, holder: Holder<'a>) {
        let builds = self.builds(literal);
        if self.member.is_none() && (builds == Builds::This || self.writes_type(&literal.path)) {
            self.used(holder);
        }
        for field in &literal.fields {
            if self.member == Some(field.name) {
                match builds {
                    Builds::This => {
                        self.places.fields.insert(field.id);
                        self.used(holder);
                    }
                    Builds::Unknown if self.is_struct => self.unresolved_at(field.id),
                    Builds::Unknown | Builds::Another => {}
                }
            }
            self.operand(&field.value, holder);
        }
    }

    fn type_expr(&mut self, ty: &TypeExpr, holder: Holder<'a>) {
        // A type written names no member, no function and no element.
        if self.member.is_some() || self.meant.is_some() {
            return;
        }
        match ty {
            TypeExpr::Named(named) => {
                if !(named.path.rest.is_empty() && self.generics.contains(&named.path.first)) && self.writes_type(&named.path) {
                    self.used(holder);
                }
                for arg in &named.args {
                    self.type_expr(arg, holder);
                }
            }
            TypeExpr::Array(array) => self.type_expr(&array.element, holder),
            TypeExpr::Struct(structure) => {
                for field in &structure.fields {
                    self.type_expr(&field.ty, holder);
                }
            }
            TypeExpr::Enum(enumeration) => {
                for value in enumeration.variants.iter().flat_map(|variant| &variant.payload) {
                    self.type_expr(value, holder);
                }
            }
            TypeExpr::Fn(function) => {
                for part in function.params.iter().map(|param| &param.ty).chain(&function.outputs) {
                    self.type_expr(part, holder);
                }
            }
        }
    }

    fn path(&mut self, path: &Path, holder: Holder<'a>) {
        let meaning = self.file.map_or(Meaning::None, |file| file.resolved.of(path.id));
        self.named(path, meaning, false, holder);
    }

    /// A path that reads a value and its fields, or that names a variant, by what it means; `called`, what a call calls.
    fn named(&mut self, path: &Path, meaning: Meaning, called: bool, holder: Holder<'a>) {
        if let Some(meant) = self.meant {
            // `lib.f` too, in a file that does not import `lib`.
            if meaning == meant || (meaning == Meaning::None && !path.rest.is_empty() && self.writes(path.first, &path.rest)) {
                self.used(holder);
            }
            return;
        }
        let Some((last, head)) = path.rest.split_last() else { return };
        match meaning {
            Meaning::Value(value) => self.fields_of(path, value, holder),
            Meaning::Variant { ty, variant } if Some(ty) == self.own => {
                if self.member.is_none_or(|member| member == variant) {
                    self.places.segments.insert(path.id, path.rest.len());
                    self.used(holder);
                }
            }
            Meaning::Variant { .. } | Meaning::None => match self.member {
                // The type by its name: an alias of an enumeration, or a variant that it does not have.
                None if self.writes(path.first, head) => self.used(holder),
                Some(member) if meaning == Meaning::None && path.rest.contains(&member) => {
                    let library = self.file.map_or(u32::MAX, |file| file.library);
                    match self.types.named(library, path.first, head) {
                        // `lib.Verdict.Pass`, in a file that does not import `lib`.
                        Some(named) if Some(named) == self.of && !self.is_struct && *last == member => {
                            self.places.segments.insert(path.id, path.rest.len());
                            self.used(holder);
                        }
                        Some(_) => {}
                        // A value that nothing defines, or a variant of a type that nothing declares. A call reads no field.
                        None if (self.is_struct && !called) || (!self.is_struct && *last == member) => self.unresolved_at(path.id),
                        None => {}
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// `bench.source.limit`: each field read, from the type of `bench`.
    fn fields_of(&mut self, path: &Path, value: Id, holder: Holder<'a>) {
        let Some(file) = self.file else { return };
        let known = file.resolved.ty(value);
        let mut held = if known == TyId::ERROR {
            let values = self.values.get_or_insert_with(|| Values::new(file));
            values.type_of(&mut self.types, value)
        } else {
            Some(Held::Is(known))
        };
        for (at, field) in path.rest.iter().enumerate() {
            let ty = match held {
                Some(Held::Is(ty)) if ty != TyId::ERROR => ty,
                Some(Held::Is(_)) | None => {
                    if self.is_struct && self.member.is_some_and(|member| path.rest.iter().skip(at).any(|field| *field == member)) {
                        self.unresolved_at(path.id);
                    }
                    return;
                }
                // It has no field: a mistake of the program, whatever the type is called.
                Some(_) => return,
            };
            let Some(next) = self.types.field(ty, *field) else { return };
            if Some(ty) == self.own && self.member.is_none_or(|member| member == *field) {
                self.places.segments.insert(path.id, at + 1);
                self.used(holder);
            }
            held = Some(Held::Is(next));
        }
    }

    fn unresolved_at(&mut self, id: Id) {
        if self.asked == Asked::Places {
            return;
        }
        let place = (self.index, self.line(id));
        if self.unresolved_seen.contains(&place) {
            return;
        }
        if self.unresolved.places.len() >= self.limit {
            self.unresolved.truncated = true;
            return;
        }
        self.unresolved_seen.insert(place);
        self.unresolved.places.push(place);
    }

    /// Whether a path written where a type goes names this one: `Step` in its library, `lib.Step`, `a.b.Step` elsewhere.
    fn writes_type(&self, path: &Path) -> bool {
        self.writes(path.first, &path.rest)
    }

    fn writes(&self, first: Name, rest: &[Name]) -> bool {
        let Some(of) = self.of else { return false };
        let (head, last) = match rest.split_last() {
            None => return first == of.name && self.file.is_some_and(|file| file.library == of.library),
            Some((last, middle)) => (middle, *last),
        };
        last == of.name
            && self.prefix.len() == head.len() + 1
            && std::iter::once(&first).chain(head).zip(&self.prefix).all(|(name, part)| self.names.resolve(*name) == *part)
    }

    fn used(&mut self, holder: Holder<'a>) {
        if self.asked == Asked::Places || self.full || !self.said.insert(holder.id()) {
            return;
        }
        if self.uses.len() >= self.limit {
            self.full = true;
            return;
        }
        let Some(file) = self.file else { return };
        self.uses.push(use_of(self.names, self.index, file, &mut self.line_names, holder));
    }

    fn line(&self, id: Id) -> u32 {
        self.file.and_then(|file| file.source_map.span(id)).map_or(0, |span| span.start.line)
    }

    fn constructed(&mut self, statement: &Statement, literal: &StructLit) {
        if !self.wants_entries() {
            return;
        }
        let Some(file) = self.file else { return };
        let mut read = Vec::new();
        for field in literal.fields.iter().filter(|field| Some(field.name) == self.member) {
            values_read(&field.value, &file.resolved, &mut read);
        }
        let values = self.values.get_or_insert_with(|| Values::new(file));
        let given: Vec<Id> = read.into_iter().map(|value| values.root_of(value)).collect();
        for key in keys(statement).into_iter().flatten() {
            self.constructions.made.entry(key).or_default().extend(&given);
        }
    }

    fn other_node(&mut self, statement: &Statement) {
        if self.wants_entries() {
            self.constructions.others.extend(keys(statement).into_iter().flatten());
        }
    }

    /// Whether the `wire` entries of `layout` are asked for: the places of a member, and not its uses, since an entry is
    /// the drawing of a wire that its construction holds already.
    fn wants_entries(&self) -> bool {
        self.member.is_some() && self.asked == Asked::Places
    }

    /// The `wire` entries that end at this field of a construction of the type. A name that another node bears too
    /// (two arms) is told by the value that the entry starts at, which the construction must give to that field, by any of
    /// the names of its wire (`v2 = v`, spec 5.1).
    fn entries(&mut self, file: &'a CheckedFile) {
        let Some(member) = self.member.filter(|_| self.wants_entries() && !self.constructions.made.is_empty()) else { return };
        let values = self.values.get_or_insert_with(|| Values::new(file));
        let mut joined: HashMap<(Name, NodeKey), bool> = HashMap::new();
        for item in file.file.layout.iter().flat_map(|layout| &layout.items) {
            let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
            if to.terminal.and_then(|terminal| terminal.name()) != Some(member) {
                continue;
            }
            let key = (to.node.name, to.node.is_label);
            let Some(given) = self.constructions.made.get(&key) else { continue };
            let mut joins = || {
                *joined.entry((from.node.name, key)).or_insert_with(|| {
                    let starts = values.roots_named(from.node.name);
                    let (few, many) = if starts.len() < given.len() { (starts, given) } else { (given, starts) };
                    few.iter().any(|value| many.contains(value))
                })
            };
            if !self.constructions.others.contains(&key) || (!from.node.is_label && joins()) {
                self.places.inputs.insert(to.id);
            }
        }
    }
}

/// The name of a library, segment by segment.
fn segments(library: &str) -> Vec<&str> {
    library.split('.').filter(|part| !part.is_empty()).collect()
}

/// The values that an operand reads, themselves or a field.
fn values_read(operand: &Operand, resolved: &Resolved, found: &mut Vec<Id>) {
    match operand {
        Operand::Path(path) => {
            if let Meaning::Value(value) = resolved.of(path.id) {
                found.push(value);
            }
        }
        Operand::Array(_, values) => values.iter().for_each(|operand| values_read(operand, resolved, found)),
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Bracket(..) | Operand::Hole(_) => {}
    }
}

/// The paths of a type written, those of what it holds included.
pub(crate) fn paths_of(ty: &TypeExpr) -> Vec<&Path> {
    let (mut found, mut pending) = (Vec::new(), vec![ty]);
    while let Some(ty) = pending.pop() {
        match ty {
            TypeExpr::Named(named) => {
                found.push(&named.path);
                pending.extend(&named.args);
            }
            TypeExpr::Array(array) => pending.push(&array.element),
            TypeExpr::Struct(structure) => pending.extend(structure.fields.iter().map(|field| &field.ty)),
            TypeExpr::Enum(enumeration) => pending.extend(enumeration.variants.iter().flat_map(|variant| &variant.payload)),
            TypeExpr::Fn(function) => pending.extend(function.params.iter().map(|param| &param.ty).chain(&function.outputs)),
        }
    }
    found
}

/// How a command names the node of a statement (commands.md 9.2): the name of its line, its label.
fn keys(statement: &Statement) -> [Option<NodeKey>; 2] {
    let line = match &statement.kind {
        StatementKind::Binding { targets, .. } => targets.iter().find_map(|target| match target {
            Target::Name(_, name) => Some((*name, false)),
            Target::Skip(_) | Target::Next(..) => None,
        }),
        StatementKind::Call(_) | StatementKind::Gather(..) | StatementKind::Until(_) => None,
    };
    [line, statement.label.map(|label| (label.name, true))]
}

/// How many lines of a function have each name by which a command names a node (commands.md 9.2): the name of the line, and its
/// label. A line that draws no node (`d = w`, `k = step.low`) counts too, since a command that looks for the name finds that
/// line.
pub struct LineNames(HashMap<NodeKey, usize>);

impl LineNames {
    /// The names of the lines of `body`, the body of the function, and of every body in it.
    pub fn of(body: &Body) -> LineNames {
        let mut counts = HashMap::new();
        let mut pending = vec![body];
        while let Some(body) = pending.pop() {
            for statement in &body.statements {
                for key in keys(statement).into_iter().flatten() {
                    *counts.entry(key).or_insert(0) += 1;
                }
                let StatementKind::Binding { value, .. } = &statement.kind else { continue };
                match value {
                    Rhs::For(each) => pending.push(&each.body),
                    Rhs::Loop(repeat) => pending.push(&repeat.body),
                    _ => pending.extend(value.arms().iter().map(|arm| &arm.body)),
                }
            }
        }
        LineNames(counts)
    }

    /// The name of the line of `statement`, else its label (`true`), when no other line has that name. Without one, a command
    /// names the node by its line, `@N`.
    pub fn alone(&self, statement: &Statement) -> Option<(Name, bool)> {
        keys(statement).into_iter().flatten().next().filter(|key| self.0.get(key) == Some(&1))
    }
}

#[cfg(test)]
mod tests;
