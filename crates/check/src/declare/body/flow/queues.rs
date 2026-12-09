//! `LC4108` (spec 8.3; `docs/architecture.md` 14.3): a queue made by `queue.new` in a function, read there by a
//! `queue.dequeue` with no `timeout:`, that no `queue.close` of that function receives and no call of a function written in
//! LabCraft receives, which could close it: that loop can wait for ever.
//!
//! What continues the value of a queue is followed as a resource is (8.1), and generously: a new name, a carry, an `in`
//! clause, a field, what a primitive gives of what it takes, and every queue a structure gives out with every queue read
//! inside it. Two values joined by mistake only make the warning rarer; a warning is never said of a queue that something
//! closes.

use std::collections::HashMap;

use labcraft_graph::{Arg, Body, Call, ClauseKind, Id, Operand, OrderRef, Rhs, Statement, StatementKind, Target};
use labcraft_types::{Code, Diagnostic, Fix, Ty, TyId};

use super::Flow;
use crate::load::at;
use crate::primitives::PrimitiveLibrary;
use crate::resolved::{Meaning, Terminal};

/// The values of a function joined into the queues they continue.
#[derive(Default)]
struct Joined {
    parent: HashMap<Id, Id>,
}

impl Joined {
    fn root(&mut self, id: Id) -> Id {
        let mut at = id;
        // Each step halves the path, so that the walk stays short.
        while let Some(&up) = self.parent.get(&at) {
            if up == at {
                break;
            }
            let above = self.parent.get(&up).copied().unwrap_or(up);
            self.parent.insert(at, above);
            at = above;
        }
        at
    }

    fn join(&mut self, a: Id, b: Id) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.parent.insert(a, b);
        }
    }
}

/// What the walk of a body finds.
#[derive(Default)]
struct Found<'a> {
    joined: Joined,
    /// The value each `queue.new` gives its queue to.
    made: Vec<Id>,
    /// The values a `queue.close` or a call of a function written in LabCraft receives.
    reached: Vec<Id>,
    /// Each `queue.dequeue` with no `timeout:`, in the order of the text: its line, its call and the value it reads.
    reads: Vec<(&'a Statement, &'a Call, Id)>,
    /// The line being walked.
    line: Option<&'a Statement>,
}

impl<'a> Flow<'_, '_, '_, 'a, '_> {
    /// Says `LC4108` once per queue, on the first `queue.dequeue` with no `timeout:` that reads it.
    pub(super) fn judge_queues(&mut self, body: &'a Body) {
        let mut found = Found::default();
        self.walk(body, &mut found);
        if found.made.is_empty() || found.reads.is_empty() {
            return;
        }
        let made: Vec<Id> = found.made.iter().map(|value| found.joined.root(*value)).collect();
        let reached: Vec<Id> = found.reached.iter().map(|value| found.joined.root(*value)).collect();
        let mut said = Vec::new();
        for (statement, call, value) in std::mem::take(&mut found.reads) {
            let queue = found.joined.root(value);
            if !made.contains(&queue) || reached.contains(&queue) || said.contains(&queue) {
                continue;
            }
            said.push(queue);
            self.say_queue(statement, call);
        }
    }

    fn say_queue(&mut self, statement: &'a Statement, call: &'a Call) {
        let message = "this queue is read without a `timeout:`, and nothing closes it: no `queue.close` of this function receives it, \
                       and no call of a function written in LabCraft, so this read can wait for ever (8.3)"
            .to_owned();
        let mut diagnostic: Diagnostic = at(Code::Lc4108, message, &self.scope.file.shown, &self.scope.model.source_map, call.id);
        diagnostic.function = self.scope.function.map(|name| labcraft_types::cut_text(name).into_owned());
        diagnostic.node = Some(super::node_of(statement, self.names()));
        diagnostic.fixes = vec![
            Fix {
                title: "Close the queue after its producer: `queue.close(q, err: …)`, which runs after an error too".to_owned(),
                edits: Vec::new(),
            },
            Fix { title: "Give this read a `timeout:`".to_owned(), edits: Vec::new() },
        ];
        self.pass.push(self.scope.library, diagnostic);
    }

    fn walk(&self, body: &'a Body, found: &mut Found<'a>) {
        for statement in &body.statements {
            self.statement(statement, found);
        }
    }

    fn statement(&self, statement: &'a Statement, found: &mut Found<'a>) {
        found.line = Some(statement);
        match &statement.kind {
            StatementKind::Binding { targets, value } => {
                let outputs: Vec<Id> = targets
                    .iter()
                    .filter_map(|target| match target {
                        Target::Name(id, _) => Some(self.value_of_target(*id)),
                        Target::Next(id, _) => match self.resolved.of(*id) {
                            Meaning::Value(carry) => Some(carry),
                            _ => None,
                        },
                        Target::Skip(_) => None,
                    })
                    .collect();
                let first = outputs.first().copied().filter(|_| matches!(targets.first(), Some(Target::Name(..))));
                self.rhs(value, &outputs, first, found);
            }
            StatementKind::Call(call) => self.call(call, &[], None, found),
            StatementKind::Gather(_, _) | StatementKind::Until(_) => {}
        }
    }

    /// `outputs` are the values the line gives, its carries for a `next`; `first` its first target, which a `queue.new` makes.
    fn rhs(&self, value: &'a Rhs, outputs: &[Id], first: Option<Id>, found: &mut Found<'a>) {
        let read = match value {
            Rhs::Call(call) => return self.call(call, outputs, first, found),
            Rhs::Operand(operand) => self.values_of(operand),
            Rhs::Struct(literal) => literal.fields.iter().flat_map(|field| self.values_of(&field.value)).collect(),
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                let mut read = match value {
                    Rhs::Match(branching) | Rhs::Handle(branching) => self.values_of(&branching.selector),
                    _ => Vec::new(),
                };
                for arm in value.arms() {
                    self.walk(&arm.body, found);
                    read.extend(arm.yields.values.iter().flat_map(|value| self.values_of(value)));
                }
                read
            }
            Rhs::For(structure) => self.looping(&structure.clauses, &structure.body, found),
            Rhs::Loop(structure) => self.looping(&structure.clauses, &structure.body, found),
        };
        self.join_all(outputs, read, found);
    }

    /// The clauses of a `for` or a `loop` and its body: what it gives out joins what it reads, its carries and its gathers.
    fn looping(&self, clauses: &'a [labcraft_graph::Clause], body: &'a Body, found: &mut Found<'a>) -> Vec<Id> {
        let mut read = Vec::new();
        for clause in clauses {
            let (id, source) = match &clause.kind {
                ClauseKind::In(clause) => (clause.id, &clause.source),
                ClauseKind::Carry(carry) => (carry.id, &carry.value),
            };
            for value in self.values_of(source) {
                found.joined.join(id, value);
            }
            read.push(id);
        }
        self.walk(body, found);
        for statement in &body.statements {
            if let StatementKind::Gather(_, operand) = &statement.kind {
                read.extend(self.values_of(operand));
            }
        }
        read
    }

    fn call(&self, call: &'a Call, outputs: &[Id], first: Option<Id>, found: &mut Found<'a>) {
        let Some(bound) = self.resolved.call(call.id) else { return };
        let names = self.names();
        let args: Vec<(&'a Operand, Terminal)> = call
            .args
            .iter()
            .zip(bound.terminals.iter())
            .filter_map(|(arg, terminal)| match arg {
                Arg::Value { value, .. } => Some((value, *terminal)),
                Arg::After { refs, .. } => refs
                    .iter()
                    .find_map(|reference| match reference {
                        OrderRef::Value(value) => Some(value),
                        _ => None,
                    })
                    .map(|value| (value, Terminal::Order)),
            })
            .collect();
        let read: Vec<Id> = args.iter().filter(|(_, terminal)| *terminal != Terminal::Order).flat_map(|(value, _)| self.values_of(value)).collect();
        match bound.callee {
            Meaning::Primitive { library: PrimitiveLibrary::Queue, name } => match names.resolve(name) {
                "new" => found.made.extend(first),
                "close" => found.reached.extend(read),
                // A queue sent as a value, as the queue of a reply is, goes to who can close it (spec 8.3).
                "enqueue" => found.reached.extend(sent(&args, |value| self.values_of(value))),
                "dequeue" => {
                    let timed = args.iter().any(|(_, terminal)| matches!(terminal, Terminal::Param(1)));
                    if !timed
                        && let Some(line) = found.line
                        && let Some((queue, _)) = args.iter().find(|(_, terminal)| *terminal == Terminal::Param(0))
                    {
                        found.reads.extend(self.values_of(queue).into_iter().map(|value| (line, call, value)));
                    }
                }
                _ => {}
            },
            Meaning::Primitive { library: PrimitiveLibrary::Notifier, name } => {
                if names.resolve(name) == "send" {
                    found.reached.extend(sent(&args, |value| self.values_of(value)));
                } else {
                    // `notifier.new`, `latest` and `wait` give what it holds, which may be a queue.
                    self.join_all(outputs, read, found);
                }
            }
            // `core.call` runs a function, which could close what it receives.
            Meaning::Primitive { library: PrimitiveLibrary::Core, name } if names.resolve(name) == "call" => found.reached.extend(read),
            // Any other primitive only moves what it holds, as `array.get` or `core.select` do.
            Meaning::Primitive { .. } => self.join_all(outputs, read, found),
            Meaning::Function { .. } => found.reached.extend(read),
            _ => {}
        }
    }

    /// Joins each output that can hold a queue with each value read that can.
    fn join_all(&self, outputs: &[Id], read: Vec<Id>, found: &mut Found<'a>) {
        for output in outputs {
            for value in &read {
                found.joined.join(*output, *value);
            }
        }
    }

    /// The values of queue types that an operand reads: those of a path, or of each value of an array.
    fn values_of(&self, operand: &Operand) -> Vec<Id> {
        match operand {
            Operand::Path(path) => match self.resolved.of(path.id) {
                Meaning::Value(value) if self.may_hold_queue(self.resolved.ty(path.id)) || !path.rest.is_empty() => vec![value],
                _ => Vec::new(),
            },
            Operand::Array(_, values) => values.iter().flat_map(|value| self.values_of(value)).collect(),
            Operand::Bracket(id, _) => match self.resolved.of(*id) {
                Meaning::ArrayOfValue(value) => vec![value],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// A queue, an array of them, or a value whose type is not known here (a struct, a variant), which may hold one.
    fn may_hold_queue(&self, ty: TyId) -> bool {
        let mut current = ty;
        for _ in 0..64 {
            match self.pass.table.get(current) {
                Ty::Queue(_) | Ty::Notifier(_) => return true,
                Ty::Array { element, .. } => current = *element,
                Ty::Struct(_) | Ty::Enum(_) | Ty::Named { .. } => return true,
                _ => return false,
            }
        }
        false
    }
}

/// The values of what a `queue.enqueue` or a `notifier.send` sends, its second parameter.
fn sent(args: &[(&Operand, Terminal)], values_of: impl Fn(&Operand) -> Vec<Id>) -> Vec<Id> {
    args.iter().filter(|(_, terminal)| *terminal == Terminal::Param(1)).flat_map(|(value, _)| values_of(value)).collect()
}
