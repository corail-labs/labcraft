//! `node.delete` (commands.md 6.7), and what it shares with `wire.disconnect`: taking a value out of the places that read
//! it. No other node is deleted (decision of the owner, 2026-11-15): an input that a deleted node fed is left out, or gets
//! a hole where the text cannot leave it out (9.1); an `after:` loses it, and goes when it is empty.

use std::cell::LazyCell;
use std::collections::{BTreeMap, HashSet};

use labcraft_graph::{Arg, Function, LayoutKind, OrderRef, Pattern, Rhs, Statement, StatementKind};
use labcraft_types::Name;

use crate::fragment;
use crate::model::Edit;
use crate::places::{Slot, args, args_mut, hole_where_read, leave_out_args, operand_mut, out_of_after, reads, slots_apart};
use crate::refs::{NodeName, node};
use crate::scope::{self, Bound, Loc, Value};
use crate::{Callable, EditError, Input, Judge, Kind, Lookup};

/// A place that reads a value: a slot, the `after:` of a call, or the arm of an `events` at this place among its arms,
/// whose source names it (spec 6.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reader {
    Slot(Loc, Slot),
    After(Loc),
    Source(Loc, usize),
}

impl Reader {
    /// The statement that reads.
    pub(crate) fn loc(&self) -> &Loc {
        match self {
            Reader::Slot(loc, _) | Reader::After(loc) | Reader::Source(loc, _) => loc,
        }
    }
}

/// The places that read a value, outside the statements of `skip`. A name that the text gives to a unit, an error category or
/// an element of the panel is none of them, whatever values have it (R-1, R-5, R-23).
pub(crate) fn readers(edit: &Edit, judge: &dyn Judge, function: &Function, value: &Value, skip: &[Loc]) -> Vec<Reader> {
    let name = value.name;
    // An element parameter of the function is no value: it is read where an element is named (spec 10.1). Looked for once, and
    // only where an element is named: a paste asks for each input of a fragment.
    let element = LazyCell::new(|| value.bound == Bound::Input && function.signature.params.iter().any(|param| param.element && param.name == name));
    let apart = |input: &Input| input.takes_no_value() && !(input.element && *element);
    let names_an_element = LazyCell::new(|| !*element && crate::panel::exists(edit, edit.text(name)).is_ok());
    let sight = scope::Sight::of(function, value);
    let mut found = Vec::new();
    for loc in scope::all(function) {
        if skip.iter().any(|skipped| inside(&loc, skipped)) {
            continue;
        }
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let read = slots_apart(edit, judge, statement, &loc, apart, |read, seen_in| read == name && sight.sees(seen_in));
        found.extend(read.into_iter().map(|(slot, _)| Reader::Slot(loc.clone(), slot)));
        if after_reads(statement, name, false) && sight.sees(&loc.body) {
            found.push(Reader::After(loc.clone()));
        }
        // The source of an arm is read in the frame of its `events`, which no operand holds.
        for (arm, _) in sources(statement).into_iter().filter(|(_, source)| *source == name && sight.sees(&loc.body)) {
            if !*names_an_element {
                found.push(Reader::Source(loc.clone(), arm));
            }
        }
    }
    found
}

/// The arms of an `events` whose source names a value, by their place among the arms, with that name: one segment, as
/// `rename_sources` renames it. A source is read in the frame of the structure (spec 6.5).
pub(crate) fn sources(statement: &Statement) -> Vec<(usize, Name)> {
    let StatementKind::Binding { value: Rhs::Events(events), .. } = &statement.kind else { return Vec::new() };
    events
        .arms
        .iter()
        .enumerate()
        .filter_map(|(arm, found)| match &found.pattern {
            Pattern::Source { source, .. } if source.rest.is_empty() => Some((arm, source.first)),
            _ => None,
        })
        .collect()
}

/// Refuses to take `name` out of the arms whose source it is (decision of the owner, 2026-12-09, #665): a source has no
/// hole (spec 14.5), and the arm, with its nodes, is not deleted with it.
pub(crate) fn refuse_sources(edit: &Edit, name: Name, readers: &[Reader], parameter: &'static str) -> Result<(), EditError> {
    let Some((loc, arm)) = readers.iter().find_map(|reader| match reader {
        Reader::Source(loc, arm) => Some((loc, *arm)),
        Reader::Slot(..) | Reader::After(_) => None,
    }) else {
        return Ok(());
    };
    let function = edit.body_function()?;
    let arm_text = match scope::statement(function, loc).map(|statement| &statement.kind) {
        Some(StatementKind::Binding { value, .. }) => {
            crate::frame::arm_names(edit, value.arms()).get(arm).map(|text| crate::cut(text)).unwrap_or_default()
        }
        _ => String::new(),
    };
    let structure = crate::layout::designation(edit, function, loc)
        .map_or_else(|| "an `events`".to_owned(), |found| format!("`{}`", crate::cut(&crate::layout::shown(edit, found))));
    Err(EditError::invalid(
        parameter,
        format!(
            "`{}` is the source of the arm `{arm_text}` of {structure}: change that source (`structure.set_patterns`) or remove the arm (`structure.remove_part`) first",
            crate::cut(edit.text(name))
        ),
    ))
}

/// The calls whose `after:` names a label.
pub(crate) fn label_readers(function: &Function, label: Name) -> Vec<Reader> {
    scope::all(function)
        .into_iter()
        .filter(|loc| scope::statement(function, loc).is_some_and(|statement| after_reads(statement, label, true)))
        .map(Reader::After)
        .collect()
}

pub(crate) fn after_reads(statement: &Statement, name: Name, label: bool) -> bool {
    args(statement).is_some_and(|args| {
        args.iter().any(|arg| match arg {
            Arg::After { refs, .. } => refs.iter().any(|reference| match reference {
                OrderRef::Value(operand) => !label && reads(operand, name),
                OrderRef::Label(reference) => label && reference.name == name,
            }),
            Arg::Value { .. } => false,
        })
    })
}

/// Whether the statement at `loc` is `outer` or inside it.
pub(crate) fn inside(loc: &Loc, outer: &Loc) -> bool {
    if loc == outer {
        return true;
    }
    loc.body.len() > outer.body.len()
        && loc.body.starts_with(&outer.body)
        && loc.body.get(outer.body.len()).is_some_and(|step| step.stmt == outer.index)
}

/// What a call names, for the rules of what can be left out.
pub(crate) fn callee(edit: &Edit, judge: &dyn Judge, statement: &Statement) -> Option<Callable> {
    let call = match &statement.kind {
        labcraft_graph::StatementKind::Call(call) | labcraft_graph::StatementKind::Binding { value: labcraft_graph::Rhs::Call(call), .. } => call,
        _ => return None,
    };
    match judge.callable(&edit.path, &crate::wire::edit_node_text(edit, call)) {
        Lookup::Found(callable) => Some(callable),
        Lookup::Unknown(_) => None,
    }
}

/// Takes `name` (a value, or a label) out of each reader: a hole in its place, then the place left out where it can be.
/// The source of an arm stays as the text writes it: a command that deletes the value refuses first ([`refuse_sources`]),
/// and a fragment keeps the name for where it is pasted.
pub(crate) fn take_out(edit: &mut Edit, judge: &dyn Judge, name: Name, label: bool, readers: &[Reader]) -> Result<(), EditError> {
    let mut leave_out: Vec<(Loc, usize)> = Vec::new();
    let mut fields: Vec<(Loc, usize)> = Vec::new();
    let mut waiting: Vec<&Loc> = Vec::new();
    for reader in readers {
        match reader {
            Reader::Slot(loc, slot) => {
                let function = edit.body_function_mut()?;
                let Some(statement) = scope::statement_mut(function, loc) else { continue };
                let Some(operand) = operand_mut(statement, *slot) else { continue };
                if hole_where_read(operand, &|read| read == name) && matches!(operand, labcraft_graph::Operand::Hole(_)) {
                    match slot {
                        Slot::Arg(index) => leave_out.push((loc.clone(), *index)),
                        Slot::Field(index) => fields.push((loc.clone(), *index)),
                        _ => {}
                    }
                }
            }
            Reader::After(loc) => waiting.push(loc),
            Reader::Source(..) => {}
        }
    }
    // Before any `after:` goes: that would move the arguments behind it, and `leave_out` names them by their index.
    leave_out_holes(edit, judge, leave_out)?;
    leave_out_fields(edit, judge, fields)?;
    for loc in waiting {
        let function = edit.body_function_mut()?;
        if let Some(args) = scope::statement_mut(function, loc).and_then(args_mut) {
            out_of_after(args, |reference| match reference {
                OrderRef::Value(operand) => !label && reads(operand, name),
                OrderRef::Label(reference) => label && reference.name == name,
            });
        }
    }
    Ok(())
}

/// Leaves out each argument at these places, a hole now, where the text can leave it out (9.1). Those of one call go
/// together: the judge is asked for its callee once, and its arguments are walked a fixed number of times, however many of
/// them are holes.
pub(crate) fn leave_out_holes(edit: &mut Edit, judge: &dyn Judge, leave_out: Vec<(Loc, usize)>) -> Result<(), EditError> {
    let mut calls: BTreeMap<Loc, HashSet<usize>> = BTreeMap::new();
    for (loc, index) in leave_out {
        calls.entry(loc).or_default().insert(index);
    }
    for (loc, holes) in calls {
        let Some(statement) = scope::statement(edit.body_function()?, &loc) else { continue };
        let callable = callee(edit, judge, statement);
        let function = edit.body_function_mut()?;
        if let Some(args) = scope::statement_mut(function, &loc).and_then(args_mut) {
            leave_out_args(args, &holes, callable.as_ref());
        }
    }
    Ok(())
}

/// Leaves out each field at these places, a hole now, that the type of its construction does not have (9.1): one that it has is required.
/// The text writes one field at least, so the last one left keeps its hole.
pub(crate) fn leave_out_fields(edit: &mut Edit, judge: &dyn Judge, leave_out: Vec<(Loc, usize)>) -> Result<(), EditError> {
    let mut constructions: BTreeMap<Loc, HashSet<usize>> = BTreeMap::new();
    for (loc, index) in leave_out {
        constructions.entry(loc).or_default().insert(index);
    }
    for (loc, mut holes) in constructions {
        let Some(StatementKind::Binding { value: Rhs::Struct(construction), .. }) =
            scope::statement(edit.body_function()?, &loc).map(|statement| &statement.kind)
        else {
            continue;
        };
        let ty = construction.path.segments().map(|segment| edit.text(segment)).collect::<Vec<_>>().join(".");
        let Some(Callable { kind: Kind::Struct, inputs, .. }) = judge.resolved(&edit.path, &ty) else { continue };
        let known: HashSet<&str> = inputs.iter().map(|input| input.name.as_str()).collect();
        holes.retain(|&index| construction.fields.get(index).is_some_and(|field| !known.contains(edit.text(field.name))));
        if holes.len() == construction.fields.len() {
            holes.remove(&0);
        }
        if let Some(StatementKind::Binding { value: Rhs::Struct(construction), .. }) =
            scope::statement_mut(edit.body_function_mut()?, &loc).map(|statement| &mut statement.kind)
        {
            let mut index = 0..;
            construction.fields.retain(|_| !index.next().is_some_and(|index| holes.contains(&index)));
        }
    }
    Ok(())
}

pub(crate) fn nodes(edit: &mut Edit, judge: &dyn Judge, nodes: &[String]) -> Result<(), EditError> {
    if nodes.is_empty() {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    }
    let function = edit.body_function()?.clone();
    let mut doomed: Vec<Loc> = Vec::new();
    for text in nodes {
        let loc = node(edit, &function, &NodeName::parse(text), "nodes")?;
        doomed.push(loc);
    }
    doomed.sort();
    doomed.dedup();
    // A node inside a structure that goes goes with it.
    let outer: Vec<Loc> = doomed.iter().filter(|loc| !doomed.iter().any(|other| other != *loc && inside(loc, other))).cloned().collect();

    // The entries to a name that a node left has too (spec 11).
    let shared = fragment::to_namesakes(edit, judge, &|loc| outer.iter().any(|gone| inside(loc, gone)))?;

    // What goes: the values and labels of the statements, and of everything they hold.
    let gone_values: Vec<Value> = scope::values(&function)
        .into_iter()
        .filter(|value| match &value.bound {
            Bound::Line(loc, _) | Bound::Head(loc, _) => outer.iter().any(|gone| inside(loc, gone)),
            Bound::Input => false,
        })
        .collect();
    let gone_labels: Vec<Name> =
        scope::labels(&function).into_iter().filter(|(_, loc)| outer.iter().any(|gone| inside(loc, gone))).map(|(label, _)| label).collect();

    // Each value on the function as the ones before left it: taking one out can remove an argument, which moves the
    // places of the others in that call. No statement goes before all are taken out, so the places of statements hold.
    for value in &gone_values {
        let now = edit.body_function()?.clone();
        let found = readers(edit, judge, &now, value, &outer);
        refuse_sources(edit, value.name, &found, "nodes")?;
        take_out(edit, judge, value.name, false, &found)?;
    }
    for label in &gone_labels {
        let now = edit.body_function()?.clone();
        let found: Vec<Reader> =
            label_readers(&now, *label).into_iter().filter(|reader| !outer.iter().any(|gone| inside(reader.loc(), gone))).collect();
        take_out(edit, judge, *label, true, &found)?;
    }

    // Last first: removing a statement moves the ones after it in its body, and none of those is removed yet.
    let function_mut = edit.body_function_mut()?;
    for loc in outer.iter().rev() {
        if let Some(body) = scope::body_mut(function_mut, &loc.body)
            && loc.index < body.statements.len()
        {
            body.statements.remove(loc.index);
        }
    }

    let mut gone: HashSet<Name> = gone_values.iter().map(|value| value.name).collect();
    gone.extend(gone_labels.iter().copied());
    forget_in_layout(edit, &gone)?;
    fragment::forget_unwired(edit, judge, &shared)
}

/// Removes the entries of `layout` that name what is gone, when nothing of the function bears the name any more.
pub(crate) fn forget_in_layout(edit: &mut Edit, gone: &HashSet<Name>) -> Result<(), EditError> {
    let function = edit.body_function()?;
    let values: HashSet<Name> = scope::values(function).iter().map(|value| value.name).collect();
    let labels: HashSet<Name> = scope::labels(function).into_iter().map(|(label, _)| label).collect();
    // A wire can end at an output of the function (`wire e3 -> err`); a `node` entry cannot name one (spec 11).
    let outputs: HashSet<Name> = function.signature.outputs.iter().map(|output| output.name).collect();
    let missing = |name: &Name| gone.contains(name) && !values.contains(name) && !labels.contains(name);
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| match &item.kind {
            LayoutKind::Frame { node: None, .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Notch { .. }
            | LayoutKind::Output { .. }
            | LayoutKind::Element { .. }
            | LayoutKind::Container { .. } => true,
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => !missing(&node.name),
            LayoutKind::Wire { from, to, .. } => !missing(&from.node.name) && !(missing(&to.node.name) && !outputs.contains(&to.node.name)),
            // It starts at a value, never at a label of its name.
            LayoutKind::OpenWire { from, .. } => !gone.contains(from) || values.contains(from),
        });
    }
    Ok(())
}
