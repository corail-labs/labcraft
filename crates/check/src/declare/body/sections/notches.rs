//! The notches that the `layout` section places, `input total.k at 48` (spec 11): the structure that each entry names, the value that enters
//! it, and whether something inside reads that value. An entry that nothing reads makes its notch, so this is what the drawing asks too.
//!
//! The function is walked once, and only when an entry asks. What it costs beyond that is taken from one budget: an entry climbs the
//! bodies around its structure, and a value that depends on the structure is found by following lines.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use labcraft_graph::{Arg, Body, Function, Id, Layout, LayoutKind, NodeRef, Operand, OrderRef, Rhs, Statement, StatementKind};
use labcraft_types::Name;

use super::super::reads::{defined, own_reads, value_read};
use super::{arm_names, clause_names, designation};
use crate::resolved::{Meaning, PlacedNotch, Resolved};

/// The work allowed on the entries of a function, by line and entry and at least [`MIN_WORK`].
const WORK_PER_ITEM: u64 = 64;
const MIN_WORK: u64 = 1 << 24;

/// What an entry names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notch {
    Found(PlacedNotch),
    /// No node bears the name of the structure.
    NoNode,
    /// The node of that name is no structure.
    NoStructure,
    /// Nodes of several bodies bear that name.
    Several,
    /// No body binds the name of the value.
    NoValue,
    /// The value exists, and the frame around the structure does not see it.
    NotSeen,
    /// Each body of the structure binds the name for itself (R-3): for a loop, by a carry or an `in` clause when `by_a_clause`.
    Hidden {
        by_a_clause: bool,
    },
    /// The value is made by the structure, or depends on what it gives, through the notches of the entries before this one too.
    Cycle,
}

/// A body of the function.
struct BodyAt<'a> {
    body: &'a Body,
    /// The body that holds its structure, and the line of the structure there; none for the body of the function.
    parent: Option<(usize, usize)>,
    /// What it binds before its lines: the inputs of the function, the clauses of a loop, the names of a pattern.
    head: Vec<(Name, Id)>,
    clauses: bool,
    /// What it yields, for an arm.
    yields: &'a [Operand],
}

struct Walk<'a, 'r> {
    resolved: &'r Resolved,
    bodies: Vec<BodyAt<'a>>,
    /// The bodies of each structure that an entry names, by its statement.
    held: HashMap<Id, Range<usize>>,
    /// Where each node that an entry names is: its body, its line.
    nodes: HashMap<(Name, bool), Vec<(usize, usize)>>,
    /// The value that a body binds to a name that an entry gives, by what defines it.
    bound: HashMap<(usize, Name), Id>,
    /// How many bodies of each structure, given by its place, bind each of these names.
    hiding: HashMap<((usize, usize), Name), usize>,
    /// The names that a body binds, of those that the entries give.
    known: HashSet<Name>,
    /// The body that defines each of these values, and the line there; none for what the head of the body binds.
    home: HashMap<Id, (usize, Option<usize>)>,
    /// The values that enter each structure: its statement and the value.
    entered: HashSet<(Id, Id)>,
    work: u64,
}

/// What each entry of a notch names, by the id of the item, in the order of the section; `None` when the work it asks is past the budget.
pub(super) fn notches(layout: &Layout, function: &Function, resolved: &Resolved) -> Option<Vec<(Id, Notch)>> {
    let entries: Vec<(Id, NodeRef, Name)> = layout
        .items
        .iter()
        .filter_map(|item| match item.kind {
            LayoutKind::Notch { node, value, .. } => Some((item.id, node, value)),
            _ => None,
        })
        .collect();
    if entries.is_empty() {
        return Some(Vec::new());
    }
    let structures: HashSet<(Name, bool)> = entries.iter().map(|(_, node, _)| (node.name, node.is_label)).collect();
    let values: HashSet<Name> = entries.iter().map(|(_, _, value)| *value).collect();
    let mut walk = Walk {
        resolved,
        bodies: Vec::new(),
        held: HashMap::new(),
        nodes: HashMap::new(),
        bound: HashMap::new(),
        hiding: HashMap::new(),
        known: HashSet::new(),
        home: HashMap::new(),
        entered: HashSet::new(),
        work: 0,
    };
    walk.find(function, &structures, &values);
    let size = entries.len().saturating_add(walk.bodies.iter().map(|at| at.body.statements.len()).sum());
    walk.work = u64::try_from(size).unwrap_or(u64::MAX).saturating_mul(WORK_PER_ITEM).max(MIN_WORK);
    walk.read_all()?;
    let mut found = Vec::with_capacity(entries.len());
    for (item, node, value) in entries {
        found.push((item, walk.named(node, value)?));
    }
    walk.refuse_cycles(&mut found)?;
    // An entry counts as a reader for the frames around its structure, so what each one says is known once all are placed.
    for (_, notch) in &found {
        if let Notch::Found(notch) = *notch
            && let Some(inner) = walk.held.get(&notch.structure).and_then(|held| walk.bodies.get(held.start))
            && let Some((outer, _)) = inner.parent
        {
            walk.enter(outer, notch.value)?;
        }
    }
    for (_, notch) in &mut found {
        if let Notch::Found(notch) = notch {
            notch.read = walk.entered.contains(&(notch.structure, notch.value));
        }
    }
    Some(found)
}

impl<'a> Walk<'a, '_> {
    /// Every body, with what it binds to `values` and the nodes that `structures` names, by an explicit stack.
    fn find(&mut self, function: &'a Function, structures: &HashSet<(Name, bool)>, values: &HashSet<Name>) {
        // An element parameter is no value (10.1).
        let head = function.signature.params.iter().filter(|param| !param.element).map(|param| (param.name, param.id)).collect();
        self.bodies.push(BodyAt { body: &function.body, parent: None, head, clauses: false, yields: &[] });
        let resolved = self.resolved;
        let mut next = 0;
        while let Some(at) = self.bodies.get(next) {
            let (body, index, parent) = (at.body, next, at.parent);
            next += 1;
            // The name of an input that is also an output reads the input (R-2): the head comes first.
            let head = at.head.iter().map(|(name, id)| (*name, *id, None));
            let lines = body.statements.iter().enumerate();
            let lines = lines.flat_map(|(line, statement)| defined(statement, resolved).map(move |(name, id)| (name, id, Some(line))));
            for (name, id, line) in head.chain(lines).filter(|(name, ..)| values.contains(name)) {
                let Entry::Vacant(free) = self.bound.entry((index, name)) else { continue };
                free.insert(id);
                self.known.insert(name);
                self.home.insert(id, (index, line));
                if let Some(parent) = parent {
                    *self.hiding.entry((parent, name)).or_default() += 1;
                }
            }
            for (line, statement) in body.statements.iter().enumerate() {
                let named = designation(resolved, statement).filter(|name| structures.contains(name));
                if let Some(name) = named {
                    self.nodes.entry(name).or_default().push((index, line));
                }
                let first = self.bodies.len();
                let parent = Some((index, line));
                let StatementKind::Binding { value, .. } = &statement.kind else { continue };
                match value {
                    Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                        for arm in value.arms() {
                            self.bodies.push(BodyAt { body: &arm.body, parent, head: arm_names(arm), clauses: false, yields: &arm.yields.values });
                        }
                    }
                    Rhs::For(structure) => {
                        self.bodies.push(BodyAt {
                            body: &structure.body,
                            parent,
                            head: clause_names(&structure.clauses),
                            clauses: true,
                            yields: &[],
                        });
                    }
                    Rhs::Loop(structure) => {
                        self.bodies.push(BodyAt {
                            body: &structure.body,
                            parent,
                            head: clause_names(&structure.clauses),
                            clauses: true,
                            yields: &[],
                        });
                    }
                    Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => continue,
                }
                if named.is_some() {
                    self.held.insert(statement.id, first..self.bodies.len());
                }
            }
        }
    }

    fn spend(&mut self, cost: usize) -> Option<()> {
        self.work = self.work.checked_sub(u64::try_from(cost).ok()?)?;
        Some(())
    }

    fn statement(&self, body: usize, line: usize) -> Option<&'a Statement> {
        self.bodies.get(body)?.body.statements.get(line)
    }

    /// What every line reads, and what every arm yields, enters the structures between it and where it is defined.
    fn read_all(&mut self) -> Option<()> {
        let mut reads = Vec::new();
        for index in 0..self.bodies.len() {
            let Some(at) = self.bodies.get(index) else { break };
            reads.clear();
            for statement in &at.body.statements {
                reads_of(statement, self.resolved, &mut reads);
            }
            for value in at.yields {
                value_read(value, self.resolved, &mut reads);
            }
            for &read in &reads {
                self.enter(index, read)?;
            }
        }
        Some(())
    }

    /// `value`, read in `body`, enters each structure from there out to the body that defines it.
    fn enter(&mut self, mut body: usize, value: Id) -> Option<()> {
        let Some(&(home, _)) = self.home.get(&value) else { return Some(()) };
        while body != home {
            self.spend(1)?;
            let Some((outer, line)) = self.bodies.get(body).and_then(|at| at.parent) else { break };
            let Some(statement) = self.statement(outer, line) else { break };
            if !self.entered.insert((statement.id, value)) {
                break;
            }
            body = outer;
        }
        Some(())
    }

    /// What the entry `input node.value` names; `None` past the budget.
    fn named(&mut self, node: NodeRef, value: Name) -> Option<Notch> {
        let (body, line) = match self.nodes.get(&(node.name, node.is_label)).map(Vec::as_slice) {
            None | Some([]) => return Some(Notch::NoNode),
            Some([only]) => *only,
            Some(_) => return Some(Notch::Several),
        };
        let Some(statement) = self.statement(body, line) else { return Some(Notch::NoNode) };
        let Some(held) = self.held.get(&statement.id).cloned() else { return Some(Notch::NoStructure) };
        // A name that every body binds is that of a value of its own there (R-3): nothing can read the one outside.
        let hidden = self.hiding.get(&((body, line), value)).is_some_and(|binding| *binding == held.len());
        let mut seen = None;
        let mut around = Some(body);
        while let Some(index) = around {
            self.spend(1)?;
            seen = self.bound.get(&(index, value)).copied();
            if seen.is_some() {
                break;
            }
            around = self.bodies.get(index).and_then(|at| at.parent).map(|(outer, _)| outer);
        }
        let inner = self.bodies.get(held.start);
        let by_a_clause = inner.is_some_and(|at| at.clauses && at.head.iter().any(|(name, _)| *name == value));
        if hidden && (by_a_clause || seen.is_some()) {
            return Some(Notch::Hidden { by_a_clause });
        }
        let Some(found) = seen else {
            return Some(if self.known.contains(&value) { Notch::NotSeen } else { Notch::NoValue });
        };
        Some(Notch::Found(PlacedNotch { structure: statement.id, value: found, read: false }))
    }

    /// Refuses the entries whose value the structure makes, or that depends on what it gives, by the wires of the lines and of the entries
    /// before it: `input a.b` and `input b.a` are right alone, and close a cycle together.
    fn refuse_cycles(&mut self, found: &mut [(Id, Notch)]) -> Option<()> {
        // By the body that defines the value: the entry, the line of the value, and the line that is the structure or holds it.
        let mut homes: HashMap<usize, Vec<Entered>> = HashMap::new();
        for (entry, (_, notch)) in found.iter().enumerate() {
            let Notch::Found(notch) = notch else { continue };
            // What the head of a body binds depends on no line of it.
            let Some(&(home, Some(maker))) = self.home.get(&notch.value) else { continue };
            let Some((mut body, mut line)) = self.held.get(&notch.structure).and_then(|held| self.bodies.get(held.start)?.parent) else { continue };
            while body != home {
                self.spend(1)?;
                let Some(outer) = self.bodies.get(body).and_then(|at| at.parent) else { break };
                (body, line) = outer;
            }
            homes.entry(home).or_default().push(Entered { entry, maker, line });
        }
        for (home, wires) in homes {
            let mut after = self.awaited(home)?;
            // Without a cycle, all are right at once. With one, the lines that have a place in the order are in none.
            let ordered = ordered(&after, &wires);
            self.spend(after.iter().map(|list| 1 + list.len()).sum::<usize>() + wires.len())?;
            let mut met = vec![usize::MAX; after.len()];
            let mut pending = Vec::new();
            for Entered { entry, maker, line } in wires {
                let is_ordered = |line: usize| ordered.get(line).copied().unwrap_or(true);
                if !is_ordered(maker) && !is_ordered(line) {
                    let mut cost = 1;
                    pending.clear();
                    pending.push(line);
                    while let Some(at) = pending.pop() {
                        let Some(seen) = met.get_mut(at).filter(|seen| **seen != entry) else { continue };
                        *seen = entry;
                        let next = after.get(at).map_or(&[][..], Vec::as_slice);
                        cost += 1 + next.len();
                        pending.extend_from_slice(next);
                    }
                    self.spend(cost)?;
                    if met.get(maker) == Some(&entry) {
                        if let Some((_, notch)) = found.get_mut(entry) {
                            *notch = Notch::Cycle;
                        }
                        continue;
                    }
                }
                if let Some(list) = after.get_mut(maker) {
                    list.push(line);
                }
            }
        }
        Some(())
    }

    /// The lines that wait for each line of the body `home`, a structure for what its bodies read too.
    fn awaited(&mut self, home: usize) -> Option<Vec<Vec<usize>>> {
        let Some(at) = self.bodies.get(home) else { return Some(Vec::new()) };
        let mut makers: HashMap<Id, usize> = HashMap::new();
        for (line, statement) in at.body.statements.iter().enumerate() {
            makers.extend(defined(statement, self.resolved).map(|(_, id)| (id, line)));
            makers.extend(statement.label.map(|label| (label.id, line)));
        }
        let mut awaited: Vec<Vec<usize>> = vec![Vec::new(); at.body.statements.len()];
        // The bodies come after the one that holds them, so the line of `home` that holds each is known when it is met.
        let mut line_of: HashMap<usize, usize> = HashMap::new();
        let mut reads = Vec::new();
        for index in home..self.bodies.len() {
            self.spend(1)?;
            let Some(at) = self.bodies.get(index) else { break };
            let within = match at.parent {
                _ if index == home => None,
                Some((outer, line)) if outer == home => Some(line),
                Some((outer, _)) => match line_of.get(&outer) {
                    Some(line) => Some(*line),
                    None => continue,
                },
                None => continue,
            };
            if let Some(line) = within {
                line_of.insert(index, line);
            }
            let mut cost = 0;
            let mut wait = |line: usize, reads: &mut Vec<Id>| {
                cost += 1 + reads.len();
                for maker in reads.drain(..).filter_map(|read| makers.get(&read)) {
                    if let Some(after) = awaited.get_mut(*maker) {
                        after.push(line);
                    }
                }
            };
            for (line, statement) in at.body.statements.iter().enumerate() {
                reads_of(statement, self.resolved, &mut reads);
                wait(within.unwrap_or(line), &mut reads);
            }
            if let Some(line) = within {
                for value in at.yields {
                    value_read(value, self.resolved, &mut reads);
                }
                wait(line, &mut reads);
            }
            self.spend(cost)?;
        }
        for after in &mut awaited {
            after.sort_unstable();
            after.dedup();
        }
        Some(awaited)
    }
}

/// The wire of an entry in the body that defines its value.
struct Entered {
    /// The entry, by its place.
    entry: usize,
    /// The line of the value.
    maker: usize,
    /// The line that is the structure, or holds it.
    line: usize,
}

/// Whether each line has a place in an order where it comes after what it waits for, given the lines that wait for each and these wires: a line
/// in a cycle, or after one, has none.
fn ordered(after: &[Vec<usize>], wires: &[Entered]) -> Vec<bool> {
    let mut entering: HashMap<usize, Vec<usize>> = HashMap::new();
    for wire in wires {
        entering.entry(wire.maker).or_default().push(wire.line);
    }
    let mut before = vec![0usize; after.len()];
    for line in after.iter().chain(entering.values()).flatten() {
        if let Some(count) = before.get_mut(*line) {
            *count += 1;
        }
    }
    let mut ready: Vec<usize> = before.iter().enumerate().filter(|(_, count)| **count == 0).map(|(line, _)| line).collect();
    let mut placed = vec![false; after.len()];
    while let Some(line) = ready.pop() {
        if let Some(placed) = placed.get_mut(line) {
            *placed = true;
        }
        for next in after.get(line).into_iter().chain(entering.get(&line)).flatten() {
            if let Some(count) = before.get_mut(*next) {
                *count -= 1;
                if *count == 0 {
                    ready.push(*next);
                }
            }
        }
    }
    placed
}

/// What a line reads by itself, its `after:` included, whose value has a wire too: labels by the id of the label.
fn reads_of(statement: &Statement, resolved: &Resolved, reads: &mut Vec<Id>) {
    own_reads(statement, resolved, reads);
    let (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) = &statement.kind else { return };
    for arg in &call.args {
        let Arg::After { refs, .. } = arg else { continue };
        for order in refs {
            match order {
                OrderRef::Value(value) => value_read(value, resolved, reads),
                OrderRef::Label(label) => {
                    if let Meaning::Label(target) = resolved.of(label.id) {
                        reads.push(target);
                    }
                }
            }
        }
    }
}
