//! The errors that a run lost (spec 7.5, commands.md 7, `lost_errors`): those that came out of an `err` output wired nowhere, the case that
//! `LC4101` warns of. An error is said once, at the first node that lost it: a node that only passes it on after that says nothing, nor does
//! any when the run ends with it.

use std::collections::HashMap;
use std::sync::Arc;

use labcraft_graph::Id;
use labcraft_ir::{FunctionId, Node, NodeKind, Program};
use labcraft_types::{Interner, Name};

use crate::native::LogBudget;
use crate::value::{ErrorData, error_size};

/// The errors lost that a run keeps, and a report shows *(proposed)*: past them, `lost_errors_more`.
pub const LOST_MAX: usize = 1000;

/// An error that a node lost.
#[derive(Clone, Debug)]
pub struct LostAt {
    pub function: FunctionId,
    pub node: Name,
    /// What it calls, for a node that has no name but its line, `@7`.
    pub calls: Option<Box<str>>,
    /// The statement of the node, in the file of its function.
    pub origin: Id,
    /// The first of them.
    pub error: Arc<ErrorData>,
    /// How many times the node lost it: those of the same category, code and message.
    pub count: u64,
}

/// The errors that a run lost, in the order it first lost each.
#[derive(Clone, Debug, Default)]
pub struct Lost {
    pub errors: Vec<LostAt>,
    /// Errors counted, not kept.
    pub more: u64,
}

/// What an error says: its category, its code and its message.
type Says = (Arc<str>, i64, Arc<str>);

/// What a run keeps of the errors it loses, as it goes.
#[derive(Default)]
pub(super) struct Losses {
    lost: Lost,
    /// By what an error says: where it is among `lost.errors`, once for each node that lost it.
    places: HashMap<Says, Vec<usize>>,
}

/// Whether two errors are one, whatever `errors.merge` added to it.
fn same(a: &ErrorData, b: &ErrorData) -> bool {
    (&a.category, a.code, &a.message, &a.origin) == (&b.category, b.code, &b.message, &b.origin)
}

/// The function that `node` calls, as reports name one, when the node has no name but its line.
fn called(node: &Node, (program, names): (&Program, &Interner)) -> Option<Box<str>> {
    if !names.resolve(node.name).starts_with('@') {
        return None;
    }
    match &node.kind {
        NodeKind::Native { function, .. } | NodeKind::Call { function, .. } => Some(program.functions.get(function.0 as usize)?.shown.clone()),
        NodeKind::Primitive { library, name, .. } => Some(format!("{}.{}", library.as_str(), names.resolve(*name)).into()),
        _ => None,
    }
}

impl Losses {
    /// `node`, of `function`, lost `error`. What is kept takes from `budget`, which the logs of the run share.
    pub(super) fn add(&mut self, function: FunctionId, node: &Node, error: &Arc<ErrorData>, budget: &LogBudget, of: (&Program, &Interner)) {
        let says = (Arc::clone(&error.category), error.code, Arc::clone(&error.message));
        let places = self.places.get(&says).map_or(&[][..], Vec::as_slice);
        let here = |at: &LostAt| at.function == function && at.origin == node.origin;
        if let Some(at) = places.iter().copied().find(|at| self.lost.errors.get(*at).is_some_and(here)) {
            if let Some(found) = self.lost.errors.get_mut(at) {
                found.count = found.count.saturating_add(1);
            }
            return;
        }
        if places.iter().any(|at| self.lost.errors.get(*at).is_some_and(|at| same(&at.error, error))) {
            return;
        }
        if self.lost.errors.len() >= LOST_MAX || !budget.take(error_size(error)) {
            self.lost.more = self.lost.more.saturating_add(1);
            return;
        }
        self.places.entry(says).or_default().push(self.lost.errors.len());
        let calls = called(node, of);
        self.lost.errors.push(LostAt { function, node: node.name, calls, origin: node.origin, error: Arc::clone(error), count: 1 });
    }

    /// The errors lost, without those that the run ends with, which `reported` holds with what was merged into it: another path took them
    /// to the `err` output of the function.
    pub(super) fn end(self, reported: Option<&ErrorData>) -> Lost {
        let mut lost = self.lost;
        for error in reported.into_iter().flat_map(|error| std::iter::once(error).chain(error.others.iter().map(Arc::as_ref))) {
            if let Some(at) = lost.errors.iter().position(|at| same(&at.error, error)) {
                let left = lost.errors.get_mut(at).map_or(0, |found| {
                    found.count = found.count.saturating_sub(1);
                    found.count
                });
                if left == 0 {
                    lost.errors.remove(at);
                }
            }
        }
        lost
    }
}
