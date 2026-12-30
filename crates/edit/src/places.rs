//! The places where a statement reads values (its inputs, spec 11 and commands.md 9.2), and what the editor does to a
//! place when the value it reads goes: the place is left out where the text can leave it out and no position moves,
//! and gets a hole `?` everywhere else (commands.md 9.1).

use std::collections::HashSet;

use labcraft_graph::{Arg, ClauseKind, Function, Id, Operand, OrderRef, Rhs, Statement, StatementKind, UnitTerm};
use labcraft_types::Name;

use crate::constant::args_that_fill;
use crate::model::Edit;
use crate::scope::{self, BodyPath, Loc, Step};
use crate::{Callable, Input, Judge, Kind};

/// An operand of a statement, by where it stands in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    /// An argument of a call, a construction of a variant included, by its index among the arguments.
    Arg(usize),
    /// A field of a struct construction.
    Field(usize),
    /// The operand of `x = operand`: a new name, a named constant, an array.
    Value,
    /// An element of the array of `k = [y, x]`, which a wire names `k.1` (spec 11).
    Element(usize),
    /// The selector of a `match` or a `handle`.
    Selector,
    /// The source of an `in` clause, and the end of its range, by the index of the clause.
    Source(usize),
    End(usize),
    /// The initial value of a carry, by the index of the clause.
    Init(usize),
    /// The duration of the `timeout` arm of an `events`, by the index of the arm (spec 6.5).
    Duration(usize),
    /// A value of the `yield` of an arm.
    Yield {
        arm: usize,
        index: usize,
    },
    /// The operand of `collect` and of `until`.
    Collect,
    Until,
}

/// The slots of a statement, each with the body it is read in.
pub(crate) fn slots(statement: &Statement, loc: &Loc) -> Vec<(Slot, BodyPath)> {
    let here = || loc.body.clone();
    let mut found = Vec::new();
    match &statement.kind {
        StatementKind::Call(call) => found.extend((0..call.args.len()).map(|index| (Slot::Arg(index), here()))),
        StatementKind::Gather(_, _) => found.push((Slot::Collect, here())),
        StatementKind::Until(_) => found.push((Slot::Until, here())),
        StatementKind::Binding { value, .. } => match value {
            Rhs::Call(call) => found.extend((0..call.args.len()).map(|index| (Slot::Arg(index), here()))),
            Rhs::Struct(construction) => found.extend((0..construction.fields.len()).map(|index| (Slot::Field(index), here()))),
            // An array that holds wires is a node, its elements its inputs (`k.1`, spec 11).
            Rhs::Operand(Operand::Array(_, values)) => found.extend((0..values.len()).map(|index| (Slot::Element(index), here()))),
            Rhs::Operand(_) => found.push((Slot::Value, here())),
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                if !matches!(value, Rhs::Events(_)) {
                    found.push((Slot::Selector, here()));
                }
                for (arm, each) in value.arms().iter().enumerate() {
                    if matches!(each.pattern, labcraft_graph::Pattern::Timeout { .. }) {
                        found.push((Slot::Duration(arm), here()));
                    }
                    found.extend((0..each.yields.values.len()).map(|index| (Slot::Yield { arm, index }, loc.sub(arm))));
                }
            }
            Rhs::For(each) => {
                for (index, clause) in each.clauses.iter().enumerate() {
                    match &clause.kind {
                        ClauseKind::In(clause) => {
                            found.push((Slot::Source(index), here()));
                            if clause.end.is_some() {
                                found.push((Slot::End(index), here()));
                            }
                        }
                        ClauseKind::Carry(_) => found.push((Slot::Init(index), here())),
                    }
                }
            }
            Rhs::Loop(repeat) => found.extend((0..repeat.clauses.len()).map(|index| (Slot::Init(index), here()))),
        },
    }
    found
}

/// The slots of a statement that read a value whose name `wanted` takes, in the body it is read in: what a command asks before
/// it takes a value out, renames it, moves it or copies it. A unit, an error category and an element of the panel read none,
/// whatever values have their name (R-1, R-5). The judge is asked only of a call with an argument that `wanted` takes. An
/// element parameter of the function is no value, so none is read here; `readers` alone is asked for one.
pub(crate) fn value_slots(
    edit: &Edit,
    judge: &dyn Judge,
    statement: &Statement,
    loc: &Loc,
    wanted: impl Fn(Name, &[Step]) -> bool,
) -> Vec<(Slot, BodyPath)> {
    slots_apart(edit, judge, statement, loc, Input::takes_no_value, wanted)
}

/// [`value_slots`], where the arguments that read no value are those of the parameters that `apart` takes.
pub(crate) fn slots_apart(
    edit: &Edit,
    judge: &dyn Judge,
    statement: &Statement,
    loc: &Loc,
    apart: impl Fn(&Input) -> bool,
    wanted: impl Fn(Name, &[Step]) -> bool,
) -> Vec<(Slot, BodyPath)> {
    let mut found = slots(statement, loc);
    found.retain(|(slot, seen_in)| operand(statement, *slot).is_some_and(|operand| reads_one(operand, &|name| wanted(name, seen_in))));
    if found.iter().any(|(slot, _)| matches!(slot, Slot::Arg(_))) {
        let set_apart = args_that_fill(edit, judge, statement, apart);
        found.retain(|(slot, _)| !matches!(slot, Slot::Arg(index) if set_apart.contains(index)));
    }
    found
}

/// Each statement of the function with its [`value_slots`], outer ones first.
pub(crate) fn value_places(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    wanted: impl Fn(Name, &[Step]) -> bool,
) -> Vec<(Loc, Vec<(Slot, BodyPath)>)> {
    let read = |loc: &Loc| scope::statement(function, loc).map(|statement| value_slots(edit, judge, statement, loc, &wanted));
    scope::all(function).into_iter().filter_map(|loc| read(&loc).map(|found| (loc, found))).collect()
}

/// The operand at a slot, for an argument the value of an `Arg::Value` (an `after:` has none).
pub(crate) fn operand(statement: &Statement, slot: Slot) -> Option<&Operand> {
    match (&statement.kind, slot) {
        (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }, Slot::Arg(index)) => match call.args.get(index)? {
            Arg::Value { value, .. } => Some(value),
            Arg::After { .. } => None,
        },
        (StatementKind::Binding { value: Rhs::Struct(construction), .. }, Slot::Field(index)) => {
            construction.fields.get(index).map(|field| &field.value)
        }
        (StatementKind::Binding { value: Rhs::Operand(operand), .. }, Slot::Value) => Some(operand),
        (StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. }, Slot::Element(index)) => values.get(index),
        (StatementKind::Binding { value: Rhs::Match(branching) | Rhs::Handle(branching), .. }, Slot::Selector) => Some(&branching.selector),
        (StatementKind::Binding { value, .. }, Slot::Yield { arm, index }) => value.arms().get(arm)?.yields.values.get(index),
        (StatementKind::Binding { value, .. }, Slot::Duration(arm)) => match &value.arms().get(arm)?.pattern {
            labcraft_graph::Pattern::Timeout { duration, .. } => Some(duration),
            _ => None,
        },
        (StatementKind::Binding { value: Rhs::For(each), .. }, Slot::Source(index) | Slot::End(index) | Slot::Init(index)) => {
            match &each.clauses.get(index)?.kind {
                ClauseKind::In(clause) => match slot {
                    Slot::Source(_) => Some(&clause.source),
                    Slot::End(_) => clause.end.as_ref(),
                    _ => None,
                },
                ClauseKind::Carry(carry) => matches!(slot, Slot::Init(_)).then_some(&carry.value),
            }
        }
        (StatementKind::Binding { value: Rhs::Loop(repeat), .. }, Slot::Init(index)) => match &repeat.clauses.get(index)?.kind {
            ClauseKind::Carry(carry) => Some(&carry.value),
            ClauseKind::In(_) => None,
        },
        (StatementKind::Gather(_, operand), Slot::Collect) | (StatementKind::Until(operand), Slot::Until) => Some(operand),
        _ => None,
    }
}

pub(crate) fn operand_mut(statement: &mut Statement, slot: Slot) -> Option<&mut Operand> {
    match (&mut statement.kind, slot) {
        (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }, Slot::Arg(index)) => match call.args.get_mut(index)? {
            Arg::Value { value, .. } => Some(value),
            Arg::After { .. } => None,
        },
        (StatementKind::Binding { value: Rhs::Struct(construction), .. }, Slot::Field(index)) => {
            construction.fields.get_mut(index).map(|field| &mut field.value)
        }
        (StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. }, Slot::Element(index)) => values.get_mut(index),
        (StatementKind::Binding { value: Rhs::Operand(operand), .. }, Slot::Value) => Some(operand),
        (StatementKind::Binding { value: Rhs::Match(branching) | Rhs::Handle(branching), .. }, Slot::Selector) => Some(&mut branching.selector),
        (StatementKind::Binding { value, .. }, Slot::Yield { arm, index }) => value.arms_mut().get_mut(arm)?.yields.values.get_mut(index),
        (StatementKind::Binding { value, .. }, Slot::Duration(arm)) => match &mut value.arms_mut().get_mut(arm)?.pattern {
            labcraft_graph::Pattern::Timeout { duration, .. } => Some(duration),
            _ => None,
        },
        (StatementKind::Binding { value: Rhs::For(each), .. }, Slot::Source(index) | Slot::End(index) | Slot::Init(index)) => {
            match &mut each.clauses.get_mut(index)?.kind {
                ClauseKind::In(clause) => match slot {
                    Slot::Source(_) => Some(&mut clause.source),
                    Slot::End(_) => clause.end.as_mut(),
                    _ => None,
                },
                ClauseKind::Carry(carry) => {
                    if matches!(slot, Slot::Init(_)) {
                        Some(&mut carry.value)
                    } else {
                        None
                    }
                }
            }
        }
        (StatementKind::Binding { value: Rhs::Loop(repeat), .. }, Slot::Init(index)) => match &mut repeat.clauses.get_mut(index)?.kind {
            ClauseKind::Carry(carry) => Some(&mut carry.value),
            ClauseKind::In(_) => None,
        },
        (StatementKind::Gather(_, operand), Slot::Collect) | (StatementKind::Until(operand), Slot::Until) => Some(operand),
        _ => None,
    }
}

/// The arguments of the call of a statement.
pub(crate) fn args(statement: &Statement) -> Option<&[Arg]> {
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => Some(&call.args),
        _ => None,
    }
}

pub(crate) fn args_mut(statement: &mut Statement) -> Option<&mut Box<[Arg]>> {
    match &mut statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => Some(&mut call.args),
        _ => None,
    }
}

/// The name that a `[x]` reads, whether it is a unit or an array (spec 5.2).
pub(crate) fn bracket_name(unit: &labcraft_graph::UnitExpr) -> Option<Name> {
    match (&unit.first, unit.rest.is_empty()) {
        (UnitTerm::Named { name, exponent: None }, true) => Some(*name),
        _ => None,
    }
}

/// Whether an operand reads a name: itself, the first segment of its path, or an element.
pub(crate) fn reads(operand: &Operand, name: Name) -> bool {
    reads_one(operand, &|read| read == name)
}

/// Pushes each name that an operand reads, as [`reads`] finds them.
pub(crate) fn read_names(operand: &Operand, found: &mut Vec<Name>) {
    match operand {
        Operand::Path(path) => found.push(path.first),
        Operand::Bracket(_, unit) => found.extend(bracket_name(unit)),
        Operand::Array(_, values) => values.iter().for_each(|value| read_names(value, found)),
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// Whether an operand reads a name that `wanted` takes.
pub(crate) fn reads_one(operand: &Operand, wanted: &dyn Fn(Name) -> bool) -> bool {
    match operand {
        Operand::Path(path) => wanted(path.first),
        Operand::Bracket(_, unit) => bracket_name(unit).is_some_and(wanted),
        Operand::Array(_, values) => values.iter().any(|value| reads_one(value, wanted)),
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => false,
    }
}

/// Puts a hole wherever the operand reads a name that `wanted` takes. Whether it changed.
pub(crate) fn hole_where_read(operand: &mut Operand, wanted: &dyn Fn(Name) -> bool) -> bool {
    match operand {
        Operand::Array(_, values) => {
            let mut changed = false;
            for value in values {
                changed |= hole_where_read(value, wanted);
            }
            changed
        }
        _ if reads_one(operand, wanted) => {
            *operand = Operand::Hole(operand.id());
            true
        }
        _ => false,
    }
}

/// Renames what the operand reads of `from`. Whether it changed.
pub(crate) fn rename_read(operand: &mut Operand, from: Name, to: Name) -> bool {
    match operand {
        Operand::Path(path) if path.first == from => {
            path.first = to;
            true
        }
        Operand::Bracket(_, unit) if bracket_name(unit) == Some(from) => {
            unit.first = UnitTerm::Named { name: to, exponent: None };
            true
        }
        Operand::Array(_, values) => {
            let mut changed = false;
            for value in values {
                changed |= rename_read(value, from, to);
            }
            changed
        }
        _ => false,
    }
}

/// Leaves out each argument whose index is in `holes`, a hole now, that can go with no other argument moving: a named
/// argument, or the last positional ones of parameters that are not variadic. A value of a variant, and the place of an
/// unknown callee, keep their hole. The last argument is judged first, and each on what the later ones left.
pub(crate) fn leave_out_args(args: &mut Box<[Arg]>, holes: &HashSet<usize>, callee: Option<&Callable>) {
    // Positional arguments fill the parameters in order; the variadic one takes the rest.
    let before_variadic = match callee {
        Some(callable) if callable.kind == Kind::Function => callable.inputs.iter().position(|input| input.variadic).unwrap_or(usize::MAX),
        _ => 0,
    };
    let mut position = args.iter().filter(|arg| matches!(arg, Arg::Value { name: None, .. })).count();
    let mut later_stays = false;
    let mut kept: Vec<Arg> = Vec::with_capacity(args.len());
    for (index, arg) in std::mem::take(args).into_vec().into_iter().enumerate().rev() {
        let goes = match &arg {
            Arg::Value { name: Some(_), .. } => holes.contains(&index),
            Arg::Value { name: None, .. } => {
                position -= 1;
                let goes = holes.contains(&index) && !later_stays && position < before_variadic;
                later_stays |= !goes;
                goes
            }
            Arg::After { .. } => false,
        };
        if !goes {
            kept.push(arg);
        }
    }
    kept.reverse();
    *args = kept.into_boxed_slice();
}

/// Takes each value and each label that `goes` takes out of the `after:` of the arguments (R-15). An empty `after:` goes. Whether it
/// changed.
pub(crate) fn out_of_after(args: &mut Box<[Arg]>, goes: impl Fn(&OrderRef) -> bool) -> bool {
    let mut changed = false;
    let mut kept: Vec<Arg> = Vec::with_capacity(args.len());
    for arg in std::mem::take(args).into_vec() {
        match arg {
            Arg::After { id, mut refs } => {
                let before = refs.len();
                refs.retain(|reference| !goes(reference));
                changed |= refs.len() != before;
                if !refs.is_empty() {
                    kept.push(Arg::After { id, refs });
                }
            }
            other => kept.push(other),
        }
    }
    *args = kept.into_boxed_slice();
    changed
}

/// Adds what `refs` name to the `after:` of the arguments, once each; `id` is that of a new `after:`.
pub(crate) fn wait_for(args: &mut Box<[Arg]>, id: Id, refs: Vec<OrderRef>) {
    let mut list = std::mem::take(args).into_vec();
    if !list.iter().any(|arg| matches!(arg, Arg::After { .. })) {
        list.push(Arg::After { id, refs: Vec::new() });
    }
    let after = list.iter_mut().find_map(|arg| match arg {
        Arg::After { refs, .. } => Some(refs),
        Arg::Value { .. } => None,
    });
    if let Some(held) = after {
        for given in refs {
            let same = |held: &OrderRef| match (held, &given) {
                (OrderRef::Label(held), OrderRef::Label(given)) => held.name == given.name,
                (OrderRef::Value(Operand::Path(held)), OrderRef::Value(Operand::Path(given))) => held.first == given.first && held.rest == given.rest,
                _ => false,
            };
            if !held.iter().any(same) {
                held.push(given);
            }
        }
    }
    *args = list.into_boxed_slice();
}

/// The id of an argument.
pub(crate) fn arg_id(arg: &Arg) -> Id {
    match arg {
        Arg::Value { id, .. } | Arg::After { id, .. } => *id,
    }
}
