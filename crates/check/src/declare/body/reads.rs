//! What a line reads and what it gives, by the ids of what defines the values: for the carry trap (`flow::trap`) and the notches that `layout`
//! places (`sections::notches`).

use labcraft_graph::{Arg, Clause, ClauseKind, Id, Operand, Pattern, Rhs, Statement, StatementKind, Target as Line};
use labcraft_types::Name;

use crate::resolved::{Meaning, Resolved};

pub(super) fn value_read(operand: &Operand, resolved: &Resolved, out: &mut Vec<Id>) {
    match operand {
        Operand::Path(path) => {
            if let Meaning::Value(value) = resolved.of(path.id) {
                out.push(value);
            }
        }
        Operand::Array(_, values) => {
            for value in values {
                value_read(value, resolved, out);
            }
        }
        Operand::Bracket(id, _) => {
            if let Meaning::ArrayOfValue(value) = resolved.of(*id) {
                out.push(value);
            }
        }
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// What a line reads by itself: its operands, or the head of a structure (its selector, its clauses).
pub(super) fn own_reads(statement: &Statement, resolved: &Resolved, out: &mut Vec<Id>) {
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => {
            for arg in &call.args {
                if let Arg::Value { value, .. } = arg {
                    value_read(value, resolved, out);
                }
            }
        }
        StatementKind::Gather(_, value) | StatementKind::Until(value) | StatementKind::Binding { value: Rhs::Operand(value), .. } => {
            value_read(value, resolved, out);
        }
        StatementKind::Binding { value: Rhs::Struct(literal), .. } => {
            for field in &literal.fields {
                value_read(&field.value, resolved, out);
            }
        }
        StatementKind::Binding { value: Rhs::Match(branching) | Rhs::Handle(branching), .. } => {
            value_read(&branching.selector, resolved, out);
        }
        // Its notifiers and the duration of its `timeout`.
        StatementKind::Binding { value: Rhs::Events(events), .. } => {
            for arm in &events.arms {
                match &arm.pattern {
                    Pattern::Source { source, .. } => {
                        if let Meaning::Value(value) = resolved.of(source.id) {
                            out.push(value);
                        }
                    }
                    Pattern::Timeout { duration, .. } => value_read(duration, resolved, out),
                    _ => {}
                }
            }
        }
        StatementKind::Binding { value: Rhs::For(structure), .. } => clauses_read(&structure.clauses, resolved, out),
        StatementKind::Binding { value: Rhs::Loop(structure), .. } => clauses_read(&structure.clauses, resolved, out),
    }
}

fn clauses_read(clauses: &[Clause], resolved: &Resolved, out: &mut Vec<Id>) {
    for clause in clauses {
        match &clause.kind {
            ClauseKind::In(clause) => {
                value_read(&clause.source, resolved, out);
                if let Some(end) = &clause.end {
                    value_read(end, resolved, out);
                }
            }
            ClauseKind::Carry(carry) => value_read(&carry.value, resolved, out),
        }
    }
}

/// The values that a line gives, by the id of their definition.
pub(super) fn gives_of(statement: &Statement, resolved: &Resolved, out: &mut impl Extend<Id>) {
    out.extend(defined(statement, resolved).map(|(_, id)| id));
}

/// The names that a line binds, each with what defines its value: a line that binds an output defines that output, which is read by its
/// id (R-2).
pub(super) fn defined<'s>(statement: &'s Statement, resolved: &'s Resolved) -> impl Iterator<Item = (Name, Id)> + 's {
    let targets = match &statement.kind {
        StatementKind::Binding { targets, .. } => targets.as_ref(),
        _ => &[],
    };
    targets.iter().filter_map(|target| match target {
        Line::Name(id, name) => Some(match resolved.of(*id) {
            Meaning::Value(output) => (*name, output),
            _ => (*name, *id),
        }),
        Line::Next(..) | Line::Skip(_) => None,
    })
}
