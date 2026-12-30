//! `signature.update_readers` (commands.md 6.7): once `signature.set_type` made an input an element parameter, or a value again,
//! what reads it in the body follows, in one step. An element is read by a node `ui.get`, a value by a wire (spec 10.1).

use std::collections::HashSet;

use labcraft_graph::{Arg, Call, LayoutKind, Operand, Path, Rhs, Statement, StatementKind, Target};
use labcraft_types::Name;

use crate::delete::{Reader, after_reads, forget_in_layout, label_readers, take_out};
use crate::model::Edit;
use crate::names::{fresh, rename_after, rename_reads, rename_where_read, taken_for_a_value};
use crate::places::{args_mut, value_places};
use crate::scope::{self, Bound, Loc, Value};
use crate::signature::{Terminal, find};
use crate::{EditError, Edited, Judge, cut};

/// Nothing changes when the body reads the input as its type says already.
pub(crate) fn update(edit: &mut Edit, judge: &dyn Judge, terminal: &Terminal, edited: &mut Edited) -> Result<(), EditError> {
    let at = find(edit, terminal)?;
    if let Terminal::Output(name) = terminal {
        return Err(EditError::invalid("terminal", format!("`{}` is an output: the body reads only an input", cut(name))));
    }
    let param = edit.body_function()?.signature.params.get(at).ok_or_else(|| EditError::internal("an input that went"))?;
    let (name, element) = (param.name, param.element);
    if element { through_a_node(edit, judge, name, edited) } else { through_wires(edit, judge, name) }
}

/// One node `reading_now = ui.get(reading)` in the body of the function, which every place that reads the element parameter `name` as
/// a value reads instead.
fn through_a_node(edit: &mut Edit, judge: &dyn Judge, name: Name, edited: &mut Edited) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let input = Value { name, bound: Bound::Input, seen_in: Vec::new() };
    let sight = scope::Sight::of(&function, &input);
    let waits: Vec<Loc> = scope::all(&function)
        .into_iter()
        .filter(|loc| scope::statement(&function, loc).is_some_and(|statement| after_reads(statement, name, false)) && sight.sees(&loc.body))
        .collect();
    let read = value_places(edit, judge, &function, |read, seen_in| read == name && sight.sees(seen_in)).iter().any(|(_, slots)| !slots.is_empty());
    if !read && waits.is_empty() {
        return Ok(());
    }
    let given = fresh(&format!("{}_now", edit.text(name)), &taken_for_a_value(edit, judge));
    crate::add::node(edit, judge, "ui.get", None, Some(&given), &[], edited)?;
    let now = edit.intern(&given);
    let id = edit.id();
    let argument = Arg::Value { id, name: None, value: path_to(edit, name) };
    if let Some(StatementKind::Binding { value: Rhs::Call(call), .. }) =
        edit.body_function_mut()?.body.statements.last_mut().map(|line| &mut line.kind)
    {
        call.args = Box::new([argument]);
    }
    rename_where_read(edit, judge, (name, now), false, |seen_in| sight.sees(seen_in))?;
    for loc in waits {
        if let Some(args) = scope::statement_mut(edit.body_function_mut()?, &loc).and_then(args_mut) {
            rename_after(args, name, now);
        }
    }
    // The wires of the input are gone; those of the node take an automatic route (commands.md 9.1).
    if !scope::value_names(&function).contains(&name)
        && let Some(layout) = &mut edit.file.layout
    {
        layout.items.retain(|item| !matches!(&item.kind, LayoutKind::Wire { from, .. } if !from.node.is_label && from.node.name == name));
        follow_open_wires(edit, &HashSet::from([name]), now);
    }
    Ok(())
}

/// Every node `ui.get(reading)` goes, and what read its value reads the input `name`. A line that must stay, since it gives an output
/// or a `next`, or since another value hides the input from a reader (R-3), gives the input a second name.
fn through_wires(edit: &mut Edit, judge: &dyn Judge, name: Name) -> Result<(), EditError> {
    // The panel shows the input: the node reads that element, as it says (spec 10).
    if crate::panel::exists(edit, edit.text(name)).is_ok() {
        return Ok(());
    }
    let function = edit.body_function()?.clone();
    let input = Value { name, bound: Bound::Input, seen_in: Vec::new() };
    let sight = scope::Sight::of(&function, &input);
    let nodes: Vec<Loc> = scope::all(&function)
        .into_iter()
        .filter(|loc| scope::statement(&function, loc).is_some_and(|line| gets(edit, line, name)) && sight.sees(&loc.body))
        .collect();
    if nodes.is_empty() {
        return Ok(());
    }
    let values = scope::values(&function);
    let hidden = values.iter().any(|value| value.name == name && value.bound != Bound::Input);
    let outputs = scope::output_names(&function);
    let labels: HashSet<Name> = nodes.iter().filter_map(|loc| scope::statement(&function, loc)?.label.map(|label| label.name)).collect();
    for label in &labels {
        let waiting: Vec<Reader> = label_readers(edit.body_function()?, *label);
        take_out(edit, judge, *label, true, &waiting)?;
    }
    let mut gone: HashSet<Name> = HashSet::new();
    // Last first: a line that goes moves those after it in its body, and none of those is still to be changed.
    for loc in nodes.iter().rev() {
        let value = values.iter().find(|value| matches!(&value.bound, Bound::Line(line, _) if line == loc));
        let stays = match (value, scope::statement(&function, loc).map(|line| &line.kind)) {
            (Some(value), _) => hidden || (loc.body.is_empty() && outputs.contains(&value.name)),
            (None, Some(StatementKind::Binding { targets, .. })) => targets.iter().any(|target| matches!(target, Target::Next(..))),
            (None, _) => false,
        };
        if stays {
            let second = path_to(edit, name);
            if let Some(line) = scope::statement_mut(edit.body_function_mut()?, loc) {
                line.label = None;
                if let StatementKind::Binding { value, .. } = &mut line.kind {
                    *value = Rhs::Operand(second);
                }
            }
            continue;
        }
        if let Some(value) = value {
            rename_reads(edit, judge, value, name)?;
            gone.insert(value.name);
        }
        if let Some(body) = scope::body_mut(edit.body_function_mut()?, &loc.body)
            && loc.index < body.statements.len()
        {
            body.statements.remove(loc.index);
        }
    }
    let left = scope::value_names(edit.body_function()?);
    gone.retain(|value| !left.contains(value));
    follow_open_wires(edit, &gone, name);
    gone.extend(labels);
    forget_in_layout(edit, &gone)
}

/// The open wires (spec 11) that start at one of `from` start at `to`.
fn follow_open_wires(edit: &mut Edit, from: &HashSet<Name>, to: Name) {
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        if let LayoutKind::OpenWire { from: start, .. } = &mut item.kind
            && from.contains(start)
        {
            *start = to;
        }
    }
}

fn path_to(edit: &mut Edit, name: Name) -> Operand {
    Operand::Path(Path { id: edit.id(), first: name, rest: Box::new([]) })
}

/// Whether a line is the node `ui.get(name)`.
fn gets(edit: &Edit, line: &Statement, name: Name) -> bool {
    let (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) = &line.kind else { return false };
    is_ui_get(edit, call)
        && call.args.iter().any(|arg| matches!(arg, Arg::Value { value: Operand::Path(path), .. } if path.rest.is_empty() && path.first == name))
}

fn is_ui_get(edit: &Edit, call: &Call) -> bool {
    edit.text(call.callee.first) == "ui" && matches!(call.callee.rest.as_ref(), [last] if edit.text(*last) == "get")
}
