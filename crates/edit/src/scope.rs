//! Where things are in a function: the bodies, nested in their structures, the statements in them, the values they bind
//! and who can see them (spec 6: a value is seen in its body and in the bodies inside it; a name bound inside hides it).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Body, Clause, ClauseKind, Function, Id, Operand, Rhs, Statement, StatementKind, Target};
use labcraft_types::Name;

/// One step down from a body: the statement `stmt` of it, and the body `sub` of that statement (an arm, or the body of a
/// loop).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Step {
    pub stmt: usize,
    pub sub: usize,
}

/// A body, by the steps from the body of the function.
pub(crate) type BodyPath = Vec<Step>;

/// A statement: its body and its index there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Loc {
    pub body: BodyPath,
    pub index: usize,
}

impl Loc {
    /// The path of a body of this statement.
    pub fn sub(&self, sub: usize) -> BodyPath {
        let mut path = self.body.clone();
        path.push(Step { stmt: self.index, sub });
        path
    }
}

/// What kind of structure holds a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// An arm of a `match`, a `handle` or an `events`.
    Arm,
    /// The body of a `for` or a `loop`.
    Loop,
}

/// The bodies of a statement, in order: the arms of a `match` or a `handle`, the body of a `for` or a `loop`.
pub(crate) fn subs(statement: &Statement) -> Vec<(&Body, Frame)> {
    match &statement.kind {
        StatementKind::Binding { value, .. } => match value {
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => value.arms().iter().map(|arm| (&arm.body, Frame::Arm)).collect(),
            Rhs::For(each) => vec![(&each.body, Frame::Loop)],
            Rhs::Loop(repeat) => vec![(&repeat.body, Frame::Loop)],
            Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => Vec::new(),
        },
        StatementKind::Call(_) | StatementKind::Gather(_, _) | StatementKind::Until(_) => Vec::new(),
    }
}

pub(crate) fn sub_mut(statement: &mut Statement, sub: usize) -> Option<&mut Body> {
    match &mut statement.kind {
        StatementKind::Binding { value, .. } => match value {
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => value.arms_mut().get_mut(sub).map(|arm| &mut arm.body),
            Rhs::For(each) if sub == 0 => Some(&mut each.body),
            Rhs::Loop(repeat) if sub == 0 => Some(&mut repeat.body),
            _ => None,
        },
        StatementKind::Call(_) | StatementKind::Gather(_, _) | StatementKind::Until(_) => None,
    }
}

pub(crate) fn body<'f>(function: &'f Function, path: &[Step]) -> Option<&'f Body> {
    let mut body = &function.body;
    for step in path {
        let statement = body.statements.get(step.stmt)?;
        body = subs(statement).into_iter().nth(step.sub)?.0;
    }
    Some(body)
}

pub(crate) fn body_mut<'f>(function: &'f mut Function, path: &[Step]) -> Option<&'f mut Body> {
    let mut body = &mut function.body;
    for step in path {
        let statement = body.statements.get_mut(step.stmt)?;
        body = sub_mut(statement, step.sub)?;
    }
    Some(body)
}

pub(crate) fn statement<'f>(function: &'f Function, loc: &Loc) -> Option<&'f Statement> {
    body(function, &loc.body)?.statements.get(loc.index)
}

pub(crate) fn statement_mut<'f>(function: &'f mut Function, loc: &Loc) -> Option<&'f mut Statement> {
    body_mut(function, &loc.body)?.statements.get_mut(loc.index)
}

/// The frame of the body at `path`: what kind of structure holds it, `None` for the body of the function.
pub(crate) fn frame(function: &Function, path: &[Step]) -> Option<Frame> {
    let (last, outer) = path.split_last()?;
    let statement = body(function, outer)?.statements.get(last.stmt)?;
    subs(statement).get(last.sub).map(|(_, frame)| *frame)
}

/// Every statement of the function, outer ones first.
pub(crate) fn all(function: &Function) -> Vec<Loc> {
    let mut found = Vec::new();
    let mut pending: Vec<BodyPath> = vec![Vec::new()];
    while let Some(path) = pending.pop() {
        let Some(body) = body(function, &path) else { continue };
        for (index, statement) in body.statements.iter().enumerate() {
            let loc = Loc { body: path.clone(), index };
            for sub in 0..subs(statement).len() {
                pending.push(loc.sub(sub));
            }
            found.push(loc);
        }
    }
    found.sort();
    found
}

/// The values that a statement binds where it stands: its targets that are names (spec 5.1). `next x` binds no new value.
pub(crate) fn targets(statement: &Statement) -> Vec<Name> {
    match &statement.kind {
        StatementKind::Binding { targets, .. } => targets
            .iter()
            .filter_map(|target| match target {
                Target::Name(_, name) => Some(*name),
                Target::Skip(_) | Target::Next(..) => None,
            })
            .collect(),
        StatementKind::Call(_) | StatementKind::Gather(_, _) | StatementKind::Until(_) => Vec::new(),
    }
}

/// The name of a line (spec 5.2): its first output that is neither `_` nor `next x`, the first of its [`targets`], found
/// without making their list, since a node looked for by its name asks it of each node.
pub(crate) fn line_name(statement: &Statement) -> Option<Name> {
    match &statement.kind {
        StatementKind::Binding { targets, .. } => targets.iter().find_map(|target| match target {
            Target::Name(_, name) => Some(*name),
            Target::Skip(_) | Target::Next(..) => None,
        }),
        StatementKind::Call(_) | StatementKind::Gather(_, _) | StatementKind::Until(_) => None,
    }
}

/// The names that a body of a statement binds for itself, at its head: the bindings of the patterns of an arm, the `in`
/// clauses and the carries of a loop. They hide an outer value of the same name (R-3).
pub(crate) fn head_names(statement: &Statement, sub: usize) -> Vec<Name> {
    head(statement, sub).into_iter().map(|(name, _)| name).collect()
}

/// The [`head_names`], each with the id of what binds it.
fn head(statement: &Statement, sub: usize) -> Vec<(Name, Id)> {
    let StatementKind::Binding { value, .. } = &statement.kind else { return Vec::new() };
    let clauses = |clauses: &[Clause]| {
        let name = |clause: &Clause| match &clause.kind {
            ClauseKind::In(clause) => (clause.name, clause.id),
            ClauseKind::Carry(carry) => (carry.name, carry.id),
        };
        clauses.iter().map(name).collect()
    };
    match value {
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
            let patterns = value.arms().get(sub).into_iter().flat_map(|arm| arm.patterns());
            patterns.flat_map(|pattern| pattern.bindings()).map(|binding| (binding.name, binding.id)).collect()
        }
        Rhs::For(each) => clauses(&each.clauses),
        Rhs::Loop(repeat) => clauses(&repeat.clauses),
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => Vec::new(),
    }
}

/// Where a value is bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Bound {
    /// An input of the function.
    Input,
    /// A target of a line, at this place among its targets.
    Line(Loc, usize),
    /// The head of a body of a structure: a pattern, an `in` clause, a carry.
    Head(Loc, usize),
}

/// A value of the function by its name, with the body where it is seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Value {
    pub name: Name,
    pub bound: Bound,
    /// The body in which it is seen, and the bodies inside it.
    pub seen_in: BodyPath,
}

/// Every value of the function.
pub(crate) fn values(function: &Function) -> Vec<Value> {
    values_by_id(function).into_iter().map(|(_, value)| value).collect()
}

/// The [`values`], each with the id of what binds it: the input, the target of the line, the clause or the name of the pattern.
pub(crate) fn values_by_id(function: &Function) -> Vec<(Id, Value)> {
    // An element parameter is no value (spec 10.1).
    let mut found: Vec<(Id, Value)> = function
        .signature
        .params
        .iter()
        .filter(|param| !param.element)
        .map(|param| (param.id, Value { name: param.name, bound: Bound::Input, seen_in: Vec::new() }))
        .collect();
    for loc in all(function) {
        let Some(statement) = statement(function, &loc) else { continue };
        if let StatementKind::Binding { targets, .. } = &statement.kind {
            for (index, target) in targets.iter().enumerate() {
                if let Target::Name(id, name) = target {
                    found.push((*id, Value { name: *name, bound: Bound::Line(loc.clone(), index), seen_in: loc.body.clone() }));
                }
            }
        }
        for sub in 0..subs(statement).len() {
            for (name, id) in head(statement, sub) {
                found.push((id, Value { name, bound: Bound::Head(loc.clone(), sub), seen_in: loc.sub(sub) }));
            }
        }
    }
    found
}

/// The names of the values of the function, for [`only_names`] and [`is_no_node`].
pub(crate) fn value_names(function: &Function) -> HashSet<Name> {
    values(function).into_iter().map(|value| value.name).collect()
}

/// Whether a line designates no node, since it only gives a new name (spec 11): a path of one name, whatever it names (`d = w`), as
/// `check` and canonical form judge it, or a field of one of `values` (`k = step.low`). A longer path that starts from another name
/// is a variant, a constant: R-1 refuses to a value the name of a type that has variants and that of a library.
pub(crate) fn only_names(statement: &Statement, values: &HashSet<Name>) -> bool {
    matches!(&statement.kind, StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. }
        if path.rest.is_empty() || values.contains(&path.first))
}

/// The names of the outputs of the function, for [`is_no_node`] and [`gives_an_output`].
pub(crate) fn output_names(function: &Function) -> HashSet<Name> {
    function.signature.outputs.iter().map(|output| output.name).collect()
}

/// Whether the line at `loc`, `statement`, designates no node (spec 11): it only gives a new name ([`only_names`]), or it gives an output of
/// the function what it holds ([`gives_an_output`]). `values` are the [`value_names`] of the function, and `outputs` its [`output_names`].
pub(crate) fn is_no_node(loc: &Loc, statement: &Statement, values: &HashSet<Name>, outputs: &HashSet<Name>) -> bool {
    only_names(statement, values) || gives_an_output(loc, statement, outputs)
}

/// Whether a line gives an output of the function a constant or an array, which makes no node (R-4). Only a line of the body of the function
/// binds an output (R-2): in an arm or a loop, a line of that name binds a value of its own (R-3).
pub(crate) fn gives_an_output(loc: &Loc, statement: &Statement, outputs: &HashSet<Name>) -> bool {
    loc.body.is_empty()
        && matches!(&statement.kind, StatementKind::Binding { value: Rhs::Operand(_), .. })
        && line_name(statement).is_some_and(|name| outputs.contains(&name))
}

/// How deep the bodies of two paths are the same: the body that both see, from the body of the function.
pub(crate) fn common_depth(a: &[Step], b: &[Step]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}

/// Whether the value is the output of an input of its name (R-2): a line of the body of the function that binds the name
/// of an input binds the output, and reading the name reads the input.
pub(crate) fn binds_the_output_of_an_input(function: &Function, value: &Value) -> bool {
    matches!(&value.bound, Bound::Line(loc, _) if loc.body.is_empty()) && function.signature.params.iter().any(|param| param.name == value.name)
}

/// Whether a value seen in `seen_in` reaches a reader in `reader`, with nothing of the same name between them.
pub(crate) fn sees(function: &Function, value: &Value, reader: &[Step]) -> bool {
    let mut between = (value.seen_in.len() + 1..=reader.len()).filter_map(|depth| reader.get(..depth));
    reader.starts_with(&value.seen_in) && !between.any(|path| hides(function, value.name, path))
}

/// Whether the body at `path` binds `name` for itself, at its head or by a line, and so hides an outer value of that name (R-3). A path
/// through a statement that does not exist hides every value.
fn hides(function: &Function, name: Name, path: &[Step]) -> bool {
    let Some((last, outer)) = path.split_last() else { return true };
    let Some(statement) = body(function, outer).and_then(|body| body.statements.get(last.stmt)) else { return true };
    head_names(statement, last.sub).contains(&name)
        || body(function, path).is_some_and(|inner| inner.statements.iter().any(|line| targets(line).contains(&name)))
}

/// [`sees`] for one value and many readers: each body is walked once.
pub(crate) struct Sight<'f> {
    function: &'f Function,
    value: &'f Value,
    /// Whether each body asked about, or around one, sees the value.
    known: RefCell<HashMap<BodyPath, bool>>,
}

impl<'f> Sight<'f> {
    pub fn of(function: &'f Function, value: &'f Value) -> Sight<'f> {
        Sight { function, value, known: RefCell::default() }
    }

    pub fn sees(&self, reader: &[Step]) -> bool {
        if !reader.starts_with(&self.value.seen_in) {
            return false;
        }
        let (own, mut known) = (self.value.seen_in.len(), self.known.borrow_mut());
        let nearest = (own + 1..=reader.len()).rev().find_map(|depth| Some((depth, *known.get(reader.get(..depth)?)?)));
        let (depth, mut seen) = nearest.unwrap_or((own, true));
        for path in (depth + 1..=reader.len()).filter_map(|depth| reader.get(..depth)) {
            seen = seen && !hides(self.function, self.value.name, path);
            known.insert(path.to_vec(), seen);
        }
        seen
    }
}

/// The labels of the function, with their statements.
pub(crate) fn labels(function: &Function) -> Vec<(Name, Loc)> {
    all(function)
        .into_iter()
        .filter_map(|loc| statement(function, &loc).and_then(|statement| statement.label).map(|label| (label.name, loc)))
        .collect()
}
