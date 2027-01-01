//! A wire to a hole on a line of its own, `b = ?` (commands.md 6.7, `wire.connect`): what read the hole reads the value of the wire, and the line
//! goes. The routes of its wires and the heights of its notches stay, under the name of that value.

use std::cell::OnceCell;
use std::collections::HashSet;

use labcraft_graph::{Function, Id, LayoutKind, Operand, Path, Rhs, StatementKind, Target, Terminal};
use labcraft_types::Name;

use crate::delete::{Reader, forget_in_layout, label_readers, readers, take_out};
use crate::fragment::{entries_of, one_per_wire};
use crate::model::Edit;
use crate::names::{Ends, rename_ends};
use crate::parts::{bodies_of, read_instead};
use crate::refs::{InputName, Part, node};
use crate::scope::{self, BodyPath, Bound, Loc, Sight, Value, subs};
use crate::wire::{End, closes_a_cycle_with_one, statement_node, takes_a_field};
use crate::{EditError, Edited, Judge};

/// The line `b = ?` that `to` names, by its name, its label or `@N`; none for a line that gives an output of the function, which is an end by
/// itself.
pub(crate) fn hole_named(edit: &Edit, function: &Function, to: &InputName) -> Option<Loc> {
    let InputName::Node(name, Part::Alone) = to else { return None };
    node(edit, function, name, "to").ok().filter(|loc| is_a_named_hole(function, loc))
}

/// Whether the line at `loc` is a hole with a name, which a wire fills.
pub(crate) fn is_a_named_hole(function: &Function, loc: &Loc) -> bool {
    scope::statement(function, loc).is_some_and(|line| {
        let hole = matches!(&line.kind, StatementKind::Binding { targets, value: Rhs::Operand(Operand::Hole(_)) }
            if matches!(targets.as_ref(), [Target::Name(..)]));
        hole && !scope::gives_an_output(loc, line, &scope::output_names(function))
    })
}

/// Gives the hole at `loc` the value `value`, or its field `fields`, whose type `ty` asks of the check. An open wire of the hole becomes one of the
/// value, which takes a name that no other body binds (spec 11), as `wire.leave` gives it one. `to` is the hole as the command names it.
pub(crate) fn fill(
    edit: &mut Edit,
    judge: &dyn Judge,
    (loc, to): (&Loc, &str),
    (value, fields): (&Value, &[Name]),
    ty: &dyn Fn(&Edit, &Value) -> Option<String>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let left_open = {
        let function = edit.body_function()?;
        let mut owners = crate::open::owners(edit, function).into_values();
        owners.any(|value| matches!(&value.bound, Bound::Line(at, 0) if at == loc))
    };
    let name = if left_open { crate::open::name_alone(edit, judge, value, edited)? } else { value.name };
    let value = &Value { name, ..value.clone() };
    let function = edit.body_function()?.clone();
    let values = scope::values_by_id(&function);
    let id_of = |wanted: &Value| values.iter().find(|(_, found)| found == wanted).map(|(id, _)| *id);
    let of_the_line = |(_, found): &&(Id, Value)| matches!(&found.bound, Bound::Line(at, 0) if at == loc);
    let Some((hole_id, hole)) = values.iter().find(of_the_line) else { return Err(EditError::internal("a hole that went")) };
    let Some(value_id) = id_of(value) else { return Err(EditError::internal("a value that went")) };
    let found = readers(edit, judge, &function, hole, &[]);
    let entered: Vec<Loc> = crate::notches::of_value(edit, &function, *hole_id);
    if found.is_empty() && entered.is_empty() && !left_open {
        let message = format!("nothing reads `{}`: a wire gives its value to what reads it (spec 5.1)", crate::cut(to));
        return Err(EditError::invalid("to", message));
    }
    let reads_a_field = |reader: &Reader| match reader {
        Reader::Slot(at, slot) => takes_a_field(&function, &End::Slot(at.clone(), *slot)),
        _ => false,
    };
    // An open wire or a notch that nothing reads is that of a whole value.
    if !fields.is_empty() && (found.is_empty() || !found.iter().all(reads_a_field)) {
        let message = format!("a field goes to an input of a node or of a structure: what reads `{}` takes a value itself", crate::cut(to));
        return Err(EditError::invalid("from", message));
    }
    // A notch that nothing reads is no reader, and its structure can give the value.
    if let Bound::Line(made_by, _) = &value.bound
        && closes_a_cycle_with_one(&function, made_by, &entered)
    {
        let (from, to) = (crate::cut(edit.text(value.name)), crate::cut(to));
        let message = format!("`{from}` depends on a structure that `{to}` enters: a value comes back only through a carry (spec 6.2)");
        return Err(EditError::new("wire.cycle", message).of("to"));
    }
    let sight = Sight::of(&function, value);
    let bodies = |at: &Loc| scope::statement(&function, at).map_or(0, |statement| subs(statement).len());
    let seen = bodies_of(&function, &found);
    let hidden = seen.iter().any(|body| !sight.sees(body)) || entered.iter().any(|at| (0..bodies(at)).all(|sub| !sight.sees(&at.sub(sub))));
    if hidden {
        let (from, to) = (crate::cut(edit.text(value.name)), crate::cut(to));
        let message = format!("`{from}` cannot be seen from what reads `{to}`: a value of the same name hides it there (R-3)");
        return Err(EditError::new("wire.out_of_scope", message).of("from"));
    }
    let moved = follow_routes(edit, judge, (loc, hole), (&seen, &entered), value.name)?;
    if left_open {
        one_open_per_end(edit, value.name);
    }
    crate::notches::give(edit, *hole_id, (value_id, value.name));
    let read = Path { id: edit.id(), first: value.name, rest: fields.into() };
    read_instead(edit, &found, hole.name, &read).map_err(|error| error.of("from"))?;
    // Asked of the check once, for all the readers.
    let known = OnceCell::new();
    for reader in &found {
        if let Reader::Slot(at, _) = reader {
            crate::rename::unit_from_wire(edit, judge, at, |edit| known.get_or_init(|| ty(edit, value)).clone())?;
        }
    }
    take_line_out(edit, judge, loc, &found, &entered)?;
    forget_in_layout(edit, &HashSet::from([hole.name]))?;
    // The value can have a wire to one of the same nodes: its own entry stays.
    crate::notches::follow(edit)?;
    one_per_wire(edit, judge, &moved, &HashSet::new())
}

/// The entries of `layout` of the wires of the hole `hole` at `loc` start at `to`, and those that name the input of a structure by it, where it
/// enters, name it by `to`. The `node` entry of its line goes. Gives the entries of the wires that follow.
fn follow_routes(
    edit: &mut Edit,
    judge: &dyn Judge,
    (loc, hole): (&Loc, &Value),
    (seen, by_notch): (&HashSet<BodyPath>, &[Loc]),
    to: Name,
) -> Result<HashSet<Id>, EditError> {
    let function = edit.body_function()?.clone();
    let from = hole.name;
    // Beside another value of the name, which keeps its entries.
    let alone = scope::values(&function).iter().filter(|other| other.name == from).count() == 1;
    let entries = if alone { None } else { Some(entries_of(edit, judge, hole)?) };
    let starts = |id: Id| entries.as_ref().is_none_or(|entries| entries.get(&id).is_some_and(|ends| ends.starts));
    // The structures that it enters by an entry alone, and those that hold a reader, but where a carry or a clause has the name: that input is its own.
    let notched = by_notch.iter().filter_map(|at| scope::statement(&function, at)).filter_map(statement_node);
    let mut entered: HashSet<(Name, bool)> = notched.collect();
    for seen in seen {
        for depth in loc.body.len()..seen.len() {
            let Some((body, step)) = seen.get(..depth).zip(seen.get(depth)) else { continue };
            let Some(structure) = scope::statement(&function, &Loc { body: body.to_vec(), index: step.stmt }) else { continue };
            if !scope::head_names(structure, step.sub).contains(&from) {
                entered.extend(statement_node(structure));
            }
        }
    }
    let node = crate::layout::entry_of(edit, &function, loc);
    let Some(layout) = &mut edit.file.layout else { return Ok(HashSet::new()) };
    if let Some(at) = node {
        layout.items.remove(at);
    }
    let mut moved = HashSet::new();
    for item in &mut layout.items {
        let LayoutKind::Wire { from: start, to: end, .. } = &mut item.kind else { continue };
        if start.node.is_label || start.node.name != from || !starts(item.id) {
            continue;
        }
        moved.insert(item.id);
        if end.terminal == Some(Terminal::Name(from)) && entered.contains(&(end.node.name, end.node.is_label)) {
            end.terminal = Some(Terminal::Name(to));
        }
    }
    rename_ends(edit, (from, to), false, |id| Ends { starts: starts(id), ends: false });
    Ok(moved)
}

/// Leaves one open wire of `name` for each end: the value can have had one where that of the hole ends (`LC5007`).
fn one_open_per_end(edit: &mut Edit, name: Name) {
    let mut ends = HashSet::new();
    let mut gone = HashSet::new();
    for item in edit.file.layout.iter().flat_map(|layout| &layout.items) {
        if let LayoutKind::OpenWire { from, at, .. } = &item.kind
            && *from == name
            && let Some(end) = crate::layout::point_of(edit, at)
            && !ends.insert((end.x, end.y))
        {
            gone.insert(item.id);
        }
    }
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !gone.contains(&item.id));
    }
}

/// Takes out the line of the hole at `loc`, with its label; its comments go before the first line beside it that read it (spec 5.2),
/// else before the line that followed it.
fn take_line_out(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, found: &[Reader], entered: &[Loc]) -> Result<(), EditError> {
    let Some(line) = scope::statement(edit.body_function()?, loc).cloned() else { return Err(EditError::internal("a hole that went")) };
    if let Some(label) = line.label {
        let waiting = label_readers(edit.body_function()?, label.name);
        take_out(edit, judge, label.name, true, &waiting)?;
    }
    let beside = |at: &Loc| match at.body.get(loc.body.len()) {
        Some(step) => Loc { body: loc.body.clone(), index: step.stmt },
        // A `yield` of the arm that holds the hole is read by its structure.
        None => at.clone(),
    };
    let first = found.iter().map(Reader::loc).chain(entered).map(beside).min_by_key(|at| (at.body != loc.body, at.index));
    let function = edit.body_function_mut()?;
    let comments = line.comments.before.iter().chain(line.comments.line.as_deref());
    let next = Loc { body: loc.body.clone(), index: loc.index + 1 };
    if let Some(reader) = scope::statement_mut(function, &first.unwrap_or(next)) {
        reader.comments.before = comments.chain(reader.comments.before.iter()).cloned().collect();
    } else if let Some(body) = scope::body_mut(function, &loc.body) {
        body.end = comments.chain(body.end.iter()).cloned().collect();
    }
    if let Some(body) = scope::body_mut(function, &loc.body)
        && loc.index < body.statements.len()
    {
        body.statements.remove(loc.index);
    }
    match line.label {
        Some(label) => forget_in_layout(edit, &HashSet::from([label.name])),
        None => Ok(()),
    }
}
