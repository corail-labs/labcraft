//! `node.add` and `constant.add` (commands.md 6.7): a new line in the body of the function, named at once (N-14), with
//! its required inputs unwired (`LC2101`, 9.1), and an entry of `layout` when it is given a place.

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_format::{is_name, read};
use labcraft_graph::{
    Arg, Attached, Call, FieldInit, Label, Layout, Numeral, NumeralKind, Operand, Path, Rhs, Statement, StatementKind, StructLit, Target, Use,
};
use labcraft_types::Name;

use crate::model::Edit;
use crate::names::{fresh, given, of_output, refused, taken, taken_for_a_value};
use crate::refs::NodeName;
use crate::scope::{self, Step};
use crate::wire::FORMAT;
use crate::{EditError, Edited, Judge, Kind, Lookup, MAX_COORDINATE, Point};

pub(crate) fn node(
    edit: &mut Edit,
    judge: &dyn Judge,
    call: &str,
    at: Option<Point>,
    name: Option<&str>,
    body: &[Step],
    edited: &mut Edited,
) -> Result<(), EditError> {
    let (call, type_text) = crate::type_args::split(call)?;
    // A name of the library of the file is in scope without `use` (spec 4).
    let own = judge.own_name(&edit.path, call);
    let call = own.as_deref().unwrap_or(call);
    let segments: Vec<&str> = call.split('.').collect();
    if call.is_empty() || !segments.iter().all(|segment| is_name(segment)) {
        return Err(EditError::invalid("call", format!("`{call}` is not the name of a function, a struct type or a variant: names joined by `.`")));
    }
    let callable = match judge.callable(&edit.path, call) {
        Lookup::Found(callable) => callable,
        Lookup::Unknown(nearest) => {
            return Err(EditError::new("edit.unknown", format!("`{call}` names no function, struct type or variant with values here"))
                .of("call")
                .expecting(nearest));
        }
    };
    // Its type arguments (spec 3.5), with the `use` of their libraries, before the names are chosen.
    let type_args: Box<[labcraft_graph::TypeExpr]> = match type_text {
        Some(text) => crate::type_args::of_added(edit, judge, &callable, call, text, name, edited)?.into_boxed_slice(),
        None => Box::new([]),
    };
    // The `use` that this command adds takes the name of its library too (R-1), as one already in the file does.
    let mut taken = taken(edit);
    taken.extend(callable.library.clone());
    let for_a_value = |edit: &Edit| -> BTreeSet<String> { taken.union(&refused(edit, judge)).cloned().collect() };
    let path = path_of(edit, &segments);
    let id = edit.id();
    let mut statement = Statement {
        id,
        comments: Attached::default(),
        label: None,
        kind: StatementKind::Call(Box::new(Call { id, callee: path.clone(), type_args: type_args.clone(), args: Box::new([]) })),
    };
    let named = match callable.kind {
        Kind::Function => {
            let mut args = Vec::new();
            if call == FORMAT {
                let id = edit.id();
                args.push(Arg::Value { id, name: None, value: Operand::Text(id, "".into()) });
            }
            // Joining starts at two values: a variadic parameter gets two holes by position,
            // after a hole for each parameter before it (spec 5.4).
            if let Some(before) = callable.inputs.iter().position(|input| input.variadic) {
                for _ in 0..before + 2 {
                    let id = edit.id();
                    args.push(Arg::Value { id, name: None, value: Operand::Hole(id) });
                }
            }
            let call_node = Box::new(Call { id, callee: path, type_args, args: args.into_boxed_slice() });
            if callable.outputs.is_empty() {
                // A node with no output is named by a label (N-14).
                let label = match name {
                    Some(text) => given(text, &taken, "name")?,
                    None => fresh(segments.last().copied().unwrap_or("node"), &taken),
                };
                let label_name = edit.intern(&label);
                let label_id = edit.id();
                statement.label = Some(Label { id: label_id, name: label_name });
                statement.kind = StatementKind::Call(call_node);
                format!("#{label}")
            } else {
                let first = match name {
                    Some(text) => given(text, &taken, "name")?,
                    None => fresh(&of_output(&callable, call, 0).unwrap_or_else(|| "node".to_owned()), &for_a_value(edit)),
                };
                let mut targets = Vec::with_capacity(callable.outputs.len());
                let first_name = edit.intern(&first);
                targets.push(Target::Name(edit.id(), first_name));
                for _ in 1..callable.outputs.len() {
                    targets.push(Target::Skip(edit.id()));
                }
                statement.kind = StatementKind::Binding { targets: targets.into_boxed_slice(), value: Rhs::Call(call_node) };
                first
            }
        }
        Kind::Struct | Kind::Variant => {
            let first = match name {
                Some(text) => given(text, &taken, "name")?,
                None => fresh(&of_output(&callable, call, 0).unwrap_or_else(|| "value".to_owned()), &for_a_value(edit)),
            };
            let value = if callable.kind == Kind::Struct {
                let mut fields = Vec::with_capacity(callable.inputs.len());
                for input in &callable.inputs {
                    let field = edit.intern(&input.name);
                    let id = edit.id();
                    fields.push(FieldInit { id, name: field, value: Operand::Hole(id) });
                }
                Rhs::Struct(Box::new(StructLit { id, path, fields }))
            } else {
                // Each value of a variant gets a hole: the text cannot leave one out (9.1).
                let mut args = Vec::with_capacity(callable.inputs.len());
                for _ in &callable.inputs {
                    let id = edit.id();
                    args.push(Arg::Value { id, name: None, value: Operand::Hole(id) });
                }
                Rhs::Call(Box::new(Call { id, callee: path, type_args: Box::new([]), args: args.into_boxed_slice() }))
            };
            let first_name = edit.intern(&first);
            statement.kind = StatementKind::Binding { targets: Box::new([Target::Name(edit.id(), first_name)]), value };
            first
        }
    };
    if let Some(library) = &callable.library {
        add_use(edit, library);
    }
    push(edit, body, statement)?;
    if let Some(at) = at {
        place(edit, &named, at)?;
    }
    edited.names.insert("node", named);
    Ok(())
}

pub(crate) fn constant(
    edit: &mut Edit,
    judge: &dyn Judge,
    value: &str,
    at: Option<Point>,
    name: Option<&str>,
    body: &[Step],
    edited: &mut Edited,
) -> Result<(), EditError> {
    // A hole with a name, which a wire fills later (9.1).
    let operand = if value.trim() == labcraft_graph::HOLE { Operand::Hole(edit.id()) } else { read_named_constant(edit, judge, value)? };
    crate::imports::import_operand(edit, judge, &operand, name, edited)?;
    let named = match name {
        Some(text) => given(text, &taken(edit), "name")?,
        None => fresh("constant", &taken_for_a_value(edit, judge)),
    };
    let target = edit.intern(&named);
    let id = edit.id();
    let statement = Statement {
        id,
        comments: Attached::default(),
        label: None,
        kind: StatementKind::Binding { targets: Box::new([Target::Name(edit.id(), target)]), value: Rhs::Operand(operand) },
    };
    push(edit, body, statement)?;
    if let Some(at) = at {
        place(edit, &named, at)?;
    }
    edited.names.insert("node", named);
    Ok(())
}

/// The line of the named constant that `constant`, the parameter `parameter` of a command, names (9.2).
pub(crate) fn named_constant(
    edit: &Edit,
    judge: &dyn Judge,
    function: &labcraft_graph::Function,
    constant: &str,
    parameter: &'static str,
) -> Result<scope::Loc, EditError> {
    let shown = crate::cut(constant.trim());
    let name = NodeName::parse(constant.trim());
    if name.text.is_empty() {
        return Err(EditError::invalid(parameter, "a named constant is named as a node: the name of its line, its label, or `@N`"));
    }
    let loc = crate::refs::node(edit, function, &name, parameter)?;
    let statement = scope::statement(function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    // A line `limit = 240 V` of one name, whose value reads no value of the function; a hole is a constant not written yet,
    // and a function reference is a constant (`measure = one`, spec 4). A line that binds an output of the function to a
    // constant makes no node (R-4).
    let is_named_constant = match &statement.kind {
        StatementKind::Binding { targets, value: Rhs::Operand(held) } => match targets.as_ref() {
            [Target::Name(_, bound)] => {
                let output = loc.body.is_empty() && function.signature.outputs.iter().any(|output| output.name == *bound);
                let constant = is_constant(held) || matches!(held, Operand::Hole(_)) || names_a_function(edit, judge, held);
                !output && constant && crate::constant::values_read(function, held, &loc.body).is_empty()
            }
            _ => false,
        },
        _ => false,
    };
    if !is_named_constant {
        return Err(EditError::invalid(
            parameter,
            format!(
                "`{shown}` is not a named constant: a line whose value is a call, a wire or a value read keeps its value; `constant.add` makes one"
            ),
        ));
    }
    Ok(loc)
}

/// `constant.set` (commands.md 6.7): the value of the named constant that `constant` names (9.2), in place of the old
/// one, read as `constant.add` reads it. Its name, its wires and its entry of `layout` stay. Its type is not judged: a
/// named constant takes its type at each terminal it reaches (spec 3.4), and `check` reports a mismatch.
pub(crate) fn set_constant(edit: &mut Edit, judge: &dyn Judge, constant: &str, value: &str, edited: &mut Edited) -> Result<(), EditError> {
    if value.trim() == labcraft_graph::HOLE {
        return Err(EditError::invalid("value", "a constant is never `?`: delete the node to take it out"));
    }
    let function = edit.body_function()?.clone();
    let loc = named_constant(edit, judge, &function, constant, "constant")?;
    let operand = read_named_constant(edit, judge, value)?;
    crate::imports::import_operand(edit, judge, &operand, None, edited)?;
    if crate::constant::reads_a_value(edit.body_function()?, &operand) {
        return Err(EditError::invalid(
            "value",
            format!("`{}` reads a value of the function: a named constant holds a constant", crate::cut(value.trim())),
        ));
    }
    let function_mut = edit.body_function_mut()?;
    match scope::statement_mut(function_mut, &loc).map(|statement| &mut statement.kind) {
        Some(StatementKind::Binding { value: Rhs::Operand(held), .. }) => {
            *held = operand;
            Ok(())
        }
        _ => Err(EditError::internal("a named constant that went")),
    }
}

/// Which nodes of a function can have a size (spec 11): a named constant that is a text or an array of constants. A name in an
/// array is one when it is that of a named constant (5.1), as `check` judges it. One value for all the nodes of a command, so
/// that constants that name one another are walked once.
pub(crate) struct Sizes<'f> {
    function: &'f labcraft_graph::Function,
    values: HashMap<Name, Vec<scope::Value>>,
    /// The lines already judged: whether each is a named constant.
    known: HashMap<scope::Loc, bool>,
}

impl<'f> Sizes<'f> {
    pub fn of(function: &'f labcraft_graph::Function) -> Self {
        let mut values: HashMap<Name, Vec<scope::Value>> = HashMap::new();
        for value in scope::values(function) {
            values.entry(value.name).or_default().push(value);
        }
        Sizes { function, values, known: HashMap::new() }
    }

    /// Whether the node at `loc` can have one.
    pub fn has(&mut self, loc: &scope::Loc) -> bool {
        match self.held_by(loc) {
            Some(Operand::Text(..)) => true,
            Some(held @ (Operand::Array(..) | Operand::Bracket(..))) => {
                self.needs(held, &loc.body).is_some_and(|needed| needed.iter().all(|needed| self.is_constant(needed)))
            }
            _ => false,
        }
    }

    /// The value of a line `limit = 240 V`, of one name and no call; none when the line binds an output of the function, which
    /// makes no node (R-4).
    fn held_by(&self, loc: &scope::Loc) -> Option<&'f Operand> {
        let StatementKind::Binding { targets, value: Rhs::Operand(held) } = &scope::statement(self.function, loc)?.kind else { return None };
        let [Target::Name(_, name)] = targets.as_ref() else { return None };
        let output = loc.body.is_empty() && self.function.signature.outputs.iter().any(|output| output.name == *name);
        (!output).then_some(held)
    }

    /// The lines that must be constants for `held`, read in the body at `seen_in`, to hold no wire; none when it holds one
    /// whatever they are: a field, or a value that no line binds.
    fn needs(&self, held: &Operand, seen_in: &[Step]) -> Option<Vec<scope::Loc>> {
        let mut names = Vec::new();
        crate::wire::names_in(held, &mut names);
        let mut read: HashSet<Name> = HashSet::new();
        // A variant such as `Verdict.Pass` names a type, not a value.
        read.extend(names.into_iter().filter(|name| self.values.contains_key(name)));
        if reads_a_field(held, &read) {
            return None;
        }
        read.into_iter()
            .map(|name| {
                let seen = self.values.get(&name)?.iter().find(|value| scope::sees(self.function, value, seen_in))?;
                match &seen.bound {
                    scope::Bound::Line(loc, _) => Some(loc.clone()),
                    scope::Bound::Input | scope::Bound::Head(..) => None,
                }
            })
            .collect()
    }

    /// Whether the line at `loc` is a named constant, through new names and arrays of constants. With an explicit stack: a file can
    /// chain a hundred thousand of them. A line met again before its answer, an array that names itself, is none.
    fn is_constant(&mut self, loc: &scope::Loc) -> bool {
        let mut needed: HashMap<scope::Loc, Vec<scope::Loc>> = HashMap::new();
        let mut stack = vec![(loc.clone(), false)];
        while let Some((current, leaving)) = stack.pop() {
            if self.known.contains_key(&current) {
                continue;
            }
            if leaving {
                let found = needed.remove(&current).unwrap_or_default();
                let answer = found.iter().all(|need| self.known.get(need).copied().unwrap_or(false));
                self.known.insert(current, answer);
                continue;
            }
            if needed.contains_key(&current) {
                continue;
            }
            let needs = match self.held_by(&current) {
                Some(Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_)) => Some(Vec::new()),
                Some(held @ Operand::Array(..)) => self.needs(held, &current.body),
                // A new name of a constant; another path names a variant.
                Some(held @ Operand::Path(_)) => self.needs(held, &current.body).filter(|needs| !needs.is_empty()),
                Some(Operand::Bracket(..) | Operand::Hole(_)) | None => None,
            };
            let Some(needs) = needs else {
                self.known.insert(current, false);
                continue;
            };
            stack.push((current.clone(), true));
            stack.extend(needs.iter().map(|need| (need.clone(), false)));
            needed.insert(current, needs);
        }
        self.known.get(loc).copied().unwrap_or(false)
    }
}

/// Whether an operand reads a field of one of `names`, `p.volts`.
fn reads_a_field(held: &Operand, names: &HashSet<Name>) -> bool {
    match held {
        Operand::Path(path) => !path.rest.is_empty() && names.contains(&path.first),
        Operand::Array(_, values) => values.iter().any(|value| reads_a_field(value, names)),
        _ => false,
    }
}

/// Adds a statement at the end of the body at `body`, before its `yield` when it is an arm.
pub(crate) fn push(edit: &mut Edit, body: &[Step], statement: Statement) -> Result<(), EditError> {
    let function = edit.body_function_mut()?;
    let found = scope::body_mut(function, body).ok_or_else(|| EditError::internal("a frame that went"))?;
    found.statements.push(statement);
    Ok(())
}

/// A constant written as in a file, read by the grammar (commands.md 9.2): a literal, an array of them, or a variant
/// without values. A bare name is a value, not a constant.
pub(crate) fn read_constant(edit: &mut Edit, value: &str) -> Result<Operand, EditError> {
    let text = format!("labcraft 1\n\nfn f() -> () {{\n    x = {value}\n}}\n");
    let limits = edit.limits().clone();
    let reading = read(text.as_bytes(), &mut edit.names, &limits);
    let shown = crate::cut(value);
    let not_one = || EditError::invalid("value", format!("`{shown}` is not one constant of the language"));
    let Some(file) = reading.file else {
        let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
        return Err(EditError::invalid("value", format!("`{shown}` does not read: {why}")));
    };
    let labcraft_graph::Decl::Function(function) = file.decl else { return Err(not_one()) };
    let [statement] = function.body.statements.as_slice() else { return Err(not_one()) };
    if !function.body.end.is_empty() || statement.comments != Attached::default() || statement.label.is_some() {
        return Err(not_one());
    }
    let StatementKind::Binding { value: Rhs::Operand(operand), targets } = &statement.kind else {
        return Err(EditError::invalid("value", format!("`{shown}` is not a constant: a struct or a variant with values is a node (`node.add`)")));
    };
    if targets.len() != 1 {
        return Err(not_one());
    }
    if !is_constant(operand) {
        return Err(EditError::invalid(
            "value",
            format!("`{shown}` is a value, not a constant: a literal, an array of them, or a variant such as `Verdict.Pass`"),
        ));
    }
    Ok(operand.clone())
}

/// A constant that `read_constant` reads, a name of the library of the file written short
/// (spec 4). Refused when a value of the function bears the short name, which it would read.
pub(crate) fn read_short_constant(edit: &mut Edit, judge: &dyn Judge, value: &str) -> Result<Operand, EditError> {
    let mut operand = read_constant(edit, value)?;
    if crate::imports::shorten_operand(edit, judge, &mut operand) && crate::constant::reads_a_value(edit.body_function()?, &operand) {
        return Err(EditError::invalid("value", format!("`{}` names something that a value of the function hides", crate::cut(value.trim()))));
    }
    Ok(operand)
}

/// A constant as `constant.add` and `constant.set` read it: one that `read_constant` reads, or the name of a function of
/// the library of the file, a function reference (commands.md 9.11, spec 4: `measure = one`). One of another library is a
/// path, which `read_constant` reads. A value of the function comes first, as `check` reads a name (a value can bear the
/// name of a function), and keeps the refusal of `read_constant`, as does any other bare name.
pub(crate) fn read_named_constant(edit: &mut Edit, judge: &dyn Judge, value: &str) -> Result<Operand, EditError> {
    let refusal = match read_short_constant(edit, judge, value) {
        Ok(operand) => return Ok(operand),
        Err(refusal) => refusal,
    };
    let text = value.trim();
    if !is_name(text) {
        return Err(refusal);
    }
    let id = edit.id();
    let operand = Operand::Path(Path { id, first: edit.intern(text), rest: Box::default() });
    if crate::constant::reads_a_value(edit.body_function()?, &operand) || !names_a_function(edit, judge, &operand) {
        return Err(refusal);
    }
    Ok(operand)
}

/// Whether an operand is a bare name that names a function, seen from the file (spec 4): what a line `measure = one`
/// holds when `one` is no value of the function.
pub(crate) fn names_a_function(edit: &Edit, judge: &dyn Judge, operand: &Operand) -> bool {
    let Operand::Path(path) = operand else { return false };
    path.rest.is_empty() && matches!(judge.callable(&edit.path, edit.text(path.first)), Lookup::Found(found) if found.kind == Kind::Function)
}

pub(crate) fn is_constant(operand: &Operand) -> bool {
    match operand {
        Operand::Path(path) => !path.rest.is_empty(),
        Operand::Array(_, values) => values.iter().all(is_constant),
        Operand::Hole(_) => false,
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Bracket(..) => true,
    }
}

fn path_of(edit: &mut Edit, segments: &[&str]) -> Path {
    let id = edit.id();
    let mut names: Vec<Name> = segments.iter().map(|segment| edit.intern(segment)).collect();
    let first = if names.is_empty() { edit.intern("node") } else { names.remove(0) };
    Path { id, first, rest: names.into_boxed_slice() }
}

/// The `use` line that a call of another library needs, `library` as a `use` writes it (`visa`, `a.b`). Whether the file
/// did not have it.
pub(crate) fn add_use(edit: &mut Edit, library: &str) -> bool {
    let mut names = library.split('.').map(|name| edit.intern(name));
    let Some(first) = names.next() else { return false };
    let rest: Box<[Name]> = names.collect();
    if edit.file.uses.iter().any(|used| used.path.first == first && used.path.rest == rest) {
        return false;
    }
    let id = edit.id();
    let path_id = edit.id();
    edit.file.uses.push(Use { id, path: Path { id: path_id, first, rest }, line: None });
    true
}

/// A coordinate as `layout` writes it.
pub(crate) fn coordinate(edit: &mut Edit, value: i64) -> Numeral {
    Numeral { negative: value < 0, kind: NumeralKind::Int(edit.intern(&value.unsigned_abs().to_string())) }
}

/// A point of `layout` within the bounds of a coordinate (spec 11), or `params.invalid` of `parameter`.
pub(crate) fn in_range(at: Point, parameter: &'static str) -> Result<(), EditError> {
    let range = -MAX_COORDINATE..=MAX_COORDINATE;
    if !range.contains(&at.x) || !range.contains(&at.y) {
        return Err(EditError::invalid(parameter, format!("a coordinate is between -{MAX_COORDINATE} and {MAX_COORDINATE}")));
    }
    Ok(())
}

/// Fixes a node where it is given: its `node … at` entry (spec 11).
pub(crate) fn place(edit: &mut Edit, named: &str, at: Point) -> Result<(), EditError> {
    in_range(at, "at")?;
    let (is_label, text) = match named.strip_prefix('#') {
        Some(label) => (true, label),
        None => (false, named),
    };
    let name = edit.intern(text);
    let item = crate::layout::node_item(edit, crate::layout::Designation { is_label, name }, at, crate::layout::Look::default());
    match &mut edit.file.layout {
        Some(layout) => layout.items.push(item),
        None => {
            let id = edit.id();
            edit.file.layout = Some(Layout { id, comments: Attached::default(), items: vec![item], end: Vec::new() });
        }
    }
    Ok(())
}
