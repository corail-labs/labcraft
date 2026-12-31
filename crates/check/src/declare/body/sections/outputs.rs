//! The outputs that the `layout` section places on the right edge of a structure, `output scaled.latest at 152` (spec 11): the structure that
//! each entry names, and which of its outputs. The function is walked once, and only when an entry asks; the outputs of a structure are
//! read once, however many entries name it.

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Body, Clause, ClauseKind, Function, Id, Layout, LayoutKind, NodeRef, Rhs, Statement, StatementKind, Target};
use labcraft_types::Name;

use super::designation;
use crate::resolved::{PlacedOutput, Resolved};

/// What an entry names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    Found(PlacedOutput),
    /// No node bears the name of the structure.
    NoNode,
    /// The node of that name is no structure.
    NoStructure,
    /// Nodes of several bodies bear that name.
    Several,
    /// The line of the structure gives no output of that name.
    NotGiven,
    /// A carry, by its name or by that of the output that gives its last value: its two squares have one height.
    Carry,
    /// The error that a structure of arms gives, on the bottom line of its frame.
    BottomError,
}

/// What a structure gives by each name.
enum Given {
    Output(PlacedOutput),
    Carry,
    BottomError,
}

/// What each entry of an output names, by the id of the item, in the order of the section. `is_error`: whether the value that an id defines
/// is an `error`.
pub(super) fn outputs(layout: &Layout, function: &Function, resolved: &Resolved, is_error: impl Fn(Id) -> bool) -> Vec<(Id, Output)> {
    let entries: Vec<(Id, NodeRef, Name)> = layout
        .items
        .iter()
        .filter_map(|item| match item.kind {
            LayoutKind::Output { node, output, .. } => Some((item.id, node, output)),
            _ => None,
        })
        .collect();
    if entries.is_empty() {
        return Vec::new();
    }
    let structures: HashSet<(Name, bool)> = entries.iter().map(|(_, node, _)| (node.name, node.is_label)).collect();
    let nodes = nodes_named(function, resolved, &structures);
    let mut given: HashMap<Id, Option<HashMap<Name, Given>>> = HashMap::new();
    let mut named = |node: NodeRef, output: Name| {
        let statement = match nodes.get(&(node.name, node.is_label)).map(Vec::as_slice) {
            None | Some([]) => return Output::NoNode,
            Some([only]) => *only,
            Some(_) => return Output::Several,
        };
        let Some(given) = given.entry(statement.id).or_insert_with(|| given_by(statement, &is_error)) else { return Output::NoStructure };
        match given.get(&output) {
            Some(Given::Output(found)) => Output::Found(*found),
            Some(Given::Carry) => Output::Carry,
            Some(Given::BottomError) => Output::BottomError,
            None => Output::NotGiven,
        }
    };
    entries.into_iter().map(|(item, node, output)| (item, named(node, output))).collect()
}

/// The nodes that bear each of `names`, by an explicit stack.
fn nodes_named<'a>(function: &'a Function, resolved: &Resolved, names: &HashSet<(Name, bool)>) -> HashMap<(Name, bool), Vec<&'a Statement>> {
    let mut found: HashMap<(Name, bool), Vec<&'a Statement>> = HashMap::new();
    let mut pending: Vec<&'a Body> = vec![&function.body];
    while let Some(body) = pending.pop() {
        for statement in &body.statements {
            if let Some(name) = designation(resolved, statement).filter(|name| names.contains(name)) {
                found.entry(name).or_default().push(statement);
            }
            let StatementKind::Binding { value, .. } = &statement.kind else { continue };
            match value {
                Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => pending.extend(value.arms().iter().map(|arm| &arm.body)),
                Rhs::For(structure) => pending.push(&structure.body),
                Rhs::Loop(structure) => pending.push(&structure.body),
                Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => {}
            }
        }
    }
    found
}

/// What the line of a structure gives by each name: its outputs, and the carries of a loop; none for a line that is no structure. Of two
/// outputs of one name, an error of its own, the first counts.
fn given_by(statement: &Statement, is_error: impl Fn(Id) -> bool) -> Option<HashMap<Name, Given>> {
    let StatementKind::Binding { targets, value } = &statement.kind else { return None };
    let (clauses, of_arms): (&[Clause], bool) = match value {
        Rhs::For(structure) => (&structure.clauses, false),
        Rhs::Loop(structure) => (&structure.clauses, false),
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => (&[], true),
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => return None,
    };
    let carries: Vec<Name> = clauses
        .iter()
        .filter_map(|clause| match &clause.kind {
            ClauseKind::Carry(carry) => Some(carry.name),
            ClauseKind::In(_) => None,
        })
        .collect();
    // The first error that the arms give makes the error pair, a `_` too (visual notation 2.1).
    let bottom = targets.iter().position(|target| {
        let (Target::Name(id, _) | Target::Next(id, _) | Target::Skip(id)) = target;
        of_arms && is_error(*id)
    });
    let mut given = HashMap::with_capacity(targets.len() + carries.len());
    for (place, target) in targets.iter().enumerate() {
        let Target::Name(id, name) = target else { continue };
        given.entry(*name).or_insert_with(|| match place {
            // The last values of the carries come first (6.2).
            _ if place < carries.len() => Given::Carry,
            _ if Some(place) == bottom => Given::BottomError,
            _ => Given::Output(PlacedOutput { structure: statement.id, value: *id, place }),
        });
    }
    for carry in carries {
        given.entry(carry).or_insert(Given::Carry);
    }
    Some(given)
}
