//! The names that a user writes in a field in place (commands.md 6.7, visual notation 2.6): `value.rename`, the name of a
//! value or a label everywhere in the function; `node.set_label`, the one command that names a node by its line;
//! `node.set_template`, the template of a `string.format`, whose fields are its other inputs; and `node.set_unit`, the
//! unit of a `core.with_unit` or a `core.unitless` (visual notation 2.7).

use std::collections::BTreeSet;

use labcraft_graph::{Arg, Label, LayoutItem, LayoutKind, NodeRef, Operand, OrderRef, Rhs, StatementKind};
use labcraft_types::Name;

use crate::add::read_constant;
use crate::bindings::OutputWires;
use crate::layout::Labelled;
use crate::model::Edit;
use crate::names::{given, rename_in_layout, rename_with_readers, taken};
use crate::refs::{NodeName, find_nodes, nearest, node};
use crate::scope::{self, Bound, Loc};
use crate::wire::{edit_node_text, forget_wire, format_call, place_arg, statement_node, step_five, template_of};
use crate::{Callable, EditError, Edited, Judge, cut};

/// `value.rename`.
pub(crate) fn value(edit: &mut Edit, judge: &dyn Judge, value: &str, name: &str, edited: &mut Edited) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    if let Some(label) = value.strip_prefix('#') {
        let new = name.strip_prefix('#').unwrap_or(name);
        let Some(old) = edit.names.find(label).filter(|old| scope::labels(&function).iter().any(|(found, _)| found == old)) else {
            let known: Vec<String> = scope::labels(&function).into_iter().map(|(found, _)| format!("#{}", edit.text(found))).collect();
            return Err(EditError::new("edit.unknown", format!("no label `{}` in this function", cut(value)))
                .of("value")
                .expecting(nearest(value, &known)));
        };
        if new != label {
            given(new, &labels(edit), "name")?;
            let new_name = edit.intern(new);
            rename_label(edit, old, new_name)?;
        }
        edited.names.insert("node", format!("#{new}"));
        return Ok(());
    }
    if function.signature.params.iter().any(|param| edit.text(param.name) == value)
        || function.signature.outputs.iter().any(|output| edit.text(output.name) == value)
    {
        return Err(EditError::invalid("value", format!("`{}` is an input or an output of the function: `signature.rename` renames it", cut(value))));
    }
    let values: Vec<scope::Value> = scope::values(&function).into_iter().filter(|found| edit.text(found.name) == value).collect();
    if values.is_empty() {
        let known: Vec<String> = scope::values(&function).iter().map(|found| edit.text(found.name).to_owned()).collect();
        return Err(EditError::new("edit.unknown", format!("no value `{}` in this function", cut(value)))
            .of("value")
            .expecting(nearest(value, &known)));
    }
    if values.iter().any(|found| !matches!(found.bound, Bound::Line(..))) {
        return Err(step_five("value", "a value that a structure gives (a clause of a loop)"));
    }
    if name != value {
        given(name, &taken(edit), "name")?;
        let new_name = edit.intern(name);
        // A name bound in several arms: each, so that the function names one value no more.
        for found in &values {
            rename_with_readers(edit, judge, found, new_name)?;
        }
        if let Some(found) = values.first() {
            rename_in_layout(edit, found.name, new_name, false);
        }
    }
    edited.names.insert("value", name.to_owned());
    Ok(())
}

/// The labels of the function: a label is unique among them (spec R-17); a value may bear the same name.
fn labels(edit: &Edit) -> BTreeSet<String> {
    edit.function().map(|function| scope::labels(function).into_iter().map(|(label, _)| edit.text(label).to_owned()).collect()).unwrap_or_default()
}

/// Renames a label: the statement, the `after:` that wait for it, and the entries of `layout` that name it.
fn rename_label(edit: &mut Edit, from: Name, to: Name) -> Result<(), EditError> {
    let function = edit.body_function_mut()?;
    for loc in scope::all(function) {
        let Some(statement) = scope::statement_mut(function, &loc) else { continue };
        if let Some(label) = &mut statement.label
            && label.name == from
        {
            label.name = to;
        }
        let Some(args) = crate::places::args_mut(statement) else { continue };
        for arg in args.iter_mut() {
            if let Arg::After { refs, .. } = arg {
                for reference in refs.iter_mut() {
                    if let OrderRef::Label(label) = reference
                        && label.name == from
                    {
                        label.name = to;
                    }
                }
            }
        }
    }
    rename_in_layout(edit, from, to, true);
    Ok(())
}

/// `node.set_label`.
pub(crate) fn set_label(edit: &mut Edit, judge: &dyn Judge, line: u32, label: &str, edited: &mut Edited) -> Result<(), EditError> {
    let new = label.strip_prefix('#').unwrap_or(label);
    let function = edit.body_function()?.clone();
    let found = find_nodes(edit, &function, &NodeName { text: format!("@{line}"), is_label: false, line: Some(line) });
    let [loc] = found.as_slice() else {
        return Err(EditError::new("edit.unknown", format!("no node starts on line {line} of `{}`", edit.path)).of("line"));
    };
    let statement = scope::statement(&function, loc).ok_or_else(|| EditError::internal("a node that went"))?;
    match statement.label {
        Some(old) if edit.text(old.name) == new => {}
        Some(old) => {
            given(new, &labels(edit), "label")?;
            let new_name = edit.intern(new);
            rename_label(edit, old.name, new_name)?;
        }
        None => {
            given(new, &labels(edit), "label")?;
            let name = edit.intern(new);
            let id = edit.id();
            // The entries of `layout` that named the node by the name of its line name it by its label now (spec 11): a
            // node with a label is named by it.
            let line_name = scope::line_name(statement);
            let routes = line_name.and_then(|line_name| Labelled::default().routes_to(edit, judge, loc, line_name));
            let statement = scope::statement_mut(edit.body_function_mut()?, loc).ok_or_else(|| EditError::internal("a node that went"))?;
            statement.label = Some(Label { id, name });
            if let Some(line_name) = line_name {
                by_label(edit, judge, loc, (line_name, name), routes, true);
            }
        }
    }
    edited.names.insert("node", format!("#{new}"));
    Ok(())
}

/// The entries of the node at `loc` that name it by the name of its line, `line_name`, name it by `label`: the ends of the `wire` entries
/// `routes`, by their places in the section, and with `places` the `node` and `frame … size` entries. [`Labelled::routes_to`] gives `routes`
/// when `layout` can mean several nodes by that name. Without `routes`, each `wire` entry to the name goes along, but one that ends at an
/// output of the function (spec 11): of a value that goes to both, the output keeps the entry whose name its own line reads. The node
/// takes an entry whose name it reads, if the label then names one wire and no other entry names that wire ([`OutputWires::takes`]).
pub(crate) fn by_label(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, (line_name, label): (Name, Name), routes: Option<Vec<usize>>, places: bool) {
    let routes = routes.unwrap_or_else(|| {
        let Some(function) = edit.function() else { return Vec::new() };
        let items = || edit.file.layout.iter().flat_map(|layout| &layout.items);
        let outputs = OutputWires::of(edit, judge, function, items());
        let ends_here = |item: &LayoutItem| {
            matches!(&item.kind, LayoutKind::Wire { from, to, .. }
                if !to.node.is_label && to.node.name == line_name && !outputs.takes(from, to, Some(loc)))
        };
        items().enumerate().filter(|(_, item)| ends_here(item)).map(|(index, _)| index).collect()
    });
    let Some(layout) = &mut edit.file.layout else { return };
    let named_by_label = |node: &mut NodeRef| {
        node.is_label = true;
        node.name = label;
    };
    for index in routes {
        if let Some(LayoutItem { kind: LayoutKind::Wire { to, .. }, .. }) = layout.items.get_mut(index) {
            named_by_label(&mut to.node);
        }
    }
    if places {
        for item in &mut layout.items {
            if let LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } = &mut item.kind
                && !node.is_label
                && node.name == line_name
            {
                named_by_label(node);
            }
        }
    }
}

/// `node.set_template`.
pub(crate) fn set_template(edit: &mut Edit, judge: &dyn Judge, node_name: &str, template: &str) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let loc = node(edit, &function, &NodeName::parse(node_name), "node")?;
    let statement = scope::statement(&function, &loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
    let Some(call) = format_call(edit, &statement) else {
        return Err(EditError::invalid("node", format!("`{}` is not a `string.format`", cut(node_name))));
    };
    let written = read_constant(edit, template).map_err(|error| EditError { parameter: Some("template"), ..error })?;
    let Operand::Text(_, literal) = &written else {
        return Err(EditError::invalid(
            "template",
            format!("`{}` is not a string literal: a template is written on the node (spec 5.4)", cut(template)),
        ));
    };
    let fields: BTreeSet<String> = judge.template(literal).map_err(|message| EditError::invalid("template", message))?.into_iter().collect();
    // A call that does not give its template yet gets it first, by position (R-11).
    let at = template_of(edit, call).map(|(at, _)| at);
    // The named arguments of the fields that are gone, with the values they read.
    let gone: Vec<(usize, String, Vec<Name>)> = call
        .args
        .iter()
        .enumerate()
        .filter_map(|(index, arg)| match arg {
            Arg::Value { name: Some(name), value, .. } if Some(index) != at && !fields.contains(edit.text(*name)) => {
                Some((index, edit.text(*name).to_owned(), crate::constant::values_read(&function, value)))
            }
            _ => None,
        })
        .collect();
    let template_id = edit.id();
    let function_mut = edit.body_function_mut()?;
    let statement_mut = scope::statement_mut(function_mut, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let args = crate::places::args_mut(statement_mut).ok_or_else(|| EditError::internal("a call that went"))?;
    let mut list = std::mem::take(args).into_vec();
    // The template first, at its place before any argument goes; the arguments of the fields gone, last first.
    let given = match at.and_then(|at| list.get_mut(at)) {
        Some(Arg::Value { value, .. }) => {
            *value = written.clone();
            true
        }
        _ => false,
    };
    for (index, _, _) in gone.iter().rev() {
        if *index < list.len() {
            list.remove(*index);
        }
    }
    if !given {
        list.insert(0, Arg::Value { id: template_id, name: None, value: written });
    }
    *args = list.into_boxed_slice();
    for (_, field, read) in &gone {
        for name in read {
            forget_wire(edit, judge, *name, statement_node(&statement), Some(field));
        }
    }
    Ok(())
}

/// The primitives whose unit is text written in the call, with no terminal (spec A.1): what `node.set_unit` writes.
const UNIT_CALLS: [&str; 2] = ["core.with_unit", "core.unitless"];

/// `node.set_unit`: the unit of a `core.with_unit` or a `core.unitless` (spec 3.3), `unit` as the text writes it without its
/// brackets, in place of the one the call gives, by its name or by position; otherwise by position after its value, a
/// hole where nothing gives that value (9.1), as `core.with_unit(raw, [V])` writes it. `None` takes it away (`LC2101`).
/// A unit of another dimension is written: `check` says so (`LC3005`).
pub(crate) fn set_unit(edit: &mut Edit, judge: &dyn Judge, node_name: &str, unit: Option<&str>) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let loc = node(edit, &function, &NodeName::parse(node_name), "node")?;
    let statement = scope::statement(&function, &loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
    let called = match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => edit_node_text(edit, call),
        _ => String::new(),
    };
    if !UNIT_CALLS.contains(&called.as_str()) {
        return Err(EditError::invalid("node", format!("`{}` is not a `core.with_unit` or a `core.unitless`", cut(node_name))));
    }
    let written = unit.map(|text| read_unit(edit, text)).transpose()?;
    let given = unit_given(edit, judge, &statement)?;
    write_unit(edit, judge, &loc, given, written)
}

/// `wire.connect` on `x` of a `core.unitless` that gives no unit, or a hole for it (#833): the unit of the type of the value
/// wired, which `ty` asks of the check only then, as the check writes it, when it is a number with one and that text reads
/// as a unit, written as `node.set_unit` writes it. A unit already written stays.
pub(crate) fn unit_from_wire(
    edit: &mut Edit,
    judge: &dyn Judge,
    loc: &scope::Loc,
    ty: impl FnOnce(&Edit) -> Option<String>,
) -> Result<(), EditError> {
    let Some(statement) = scope::statement(edit.body_function()?, loc) else { return Ok(()) };
    let unitless = match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => edit_node_text(edit, call) == "core.unitless",
        _ => false,
    };
    if !unitless {
        return Ok(());
    }
    // A step that comes with the wire: what it cannot do, it leaves undone, and the wire is written all the same; `check`
    // then says that the unit is missing (`LC2101`).
    let Ok(given) = unit_given(edit, judge, statement) else { return Ok(()) };
    if !matches!(given.held, None | Some((_, Operand::Hole(_)))) {
        return Ok(());
    }
    let Some(unit) = ty(edit).and_then(|ty| crate::form::unit_of_number(&ty, edit.limits())) else { return Ok(()) };
    let Ok(written) = read_unit(edit, &unit) else { return Ok(()) };
    write_unit(edit, judge, loc, given, Some(written))
}

/// Where the call of a `core.with_unit` or a `core.unitless` gives its unit, as [`unit_given`] finds it.
struct UnitGiven {
    callable: Callable,
    /// The rank of the parameter `unit`.
    param: usize,
    /// The argument that gives it, by its index among the arguments, and what it holds.
    held: Option<(usize, Operand)>,
}

/// Where the call of `statement`, a `core.with_unit` or a `core.unitless`, gives its unit: by its name, or as its
/// positional argument of that rank (R-11).
fn unit_given(edit: &Edit, judge: &dyn Judge, statement: &labcraft_graph::Statement) -> Result<UnitGiven, EditError> {
    let callable = crate::delete::callee(edit, judge, statement).ok_or_else(|| EditError::internal("a primitive that the check does not know"))?;
    let param = callable.inputs.iter().position(|input| input.name == "unit").ok_or_else(|| EditError::internal("a unit that goes nowhere"))?;
    let unit_name = edit.names.find("unit");
    let args = crate::places::args(statement).unwrap_or_default();
    let given = args
        .iter()
        .position(|arg| matches!(arg, Arg::Value { name: Some(name), .. } if Some(*name) == unit_name))
        .or_else(|| args.iter().enumerate().filter(|(_, arg)| matches!(arg, Arg::Value { name: None, .. })).nth(param).map(|(index, _)| index));
    let held = given.and_then(|index| match args.get(index) {
        Some(Arg::Value { value, .. }) => Some((index, value.clone())),
        _ => None,
    });
    Ok(UnitGiven { callable, param, held })
}

/// `written`, a unit as [`read_unit`] reads it, or none, in place of the one that the call at `loc` gives, as `given`
/// finds it; otherwise by position after its value, a hole where nothing gives that value (9.1).
fn write_unit(edit: &mut Edit, judge: &dyn Judge, loc: &scope::Loc, given: UnitGiven, written: Option<Operand>) -> Result<(), EditError> {
    let UnitGiven { callable, param, held } = given;
    let given = held.map(|(index, _)| index);
    match (given, written) {
        (Some(index), Some(operand)) => {
            let args = crate::wire::call_args(edit, loc)?;
            if let Some(Arg::Value { value, .. }) = args.get_mut(index) {
                *value = operand;
            }
        }
        (Some(index), None) => {
            let args = crate::wire::call_args(edit, loc)?;
            let mut kept = std::mem::take(args).into_vec();
            kept.remove(index);
            // A hole before it held its place, which nothing holds now: it is left out where it can be (9.1).
            let holes: Vec<(crate::scope::Loc, usize)> = kept
                .iter()
                .enumerate()
                .take(index)
                .filter(|(_, arg)| matches!(arg, Arg::Value { name: None, value: Operand::Hole(_), .. }))
                .map(|(at, _)| (loc.clone(), at))
                .collect();
            *args = kept.into_boxed_slice();
            crate::delete::leave_out_holes(edit, judge, holes)?;
        }
        (None, Some(operand)) => place_arg(edit, loc, &callable, param, false, true, operand)?,
        (None, None) => {}
    }
    Ok(())
}

/// A unit as `node.set_unit` takes it, without its brackets, read as the text of a call reads it (spec 14.3, R-5): what
/// the text writes, or `params.invalid` with what the parser or `check` says of it.
fn read_unit(edit: &mut Edit, text: &str) -> Result<Operand, EditError> {
    let shown = cut(text);
    let source = format!("labcraft 1\n\nfn f() -> () {{\n    x = f([{text}])\n}}\n");
    let limits = edit.limits().clone();
    let reading = labcraft_format::read(source.as_bytes(), &mut edit.names, &limits);
    let not_one = || EditError::invalid("unit", format!("`{shown}` is not one unit (spec 3.3): `V`, `kg/(m*s)`"));
    let Some(file) = reading.file else {
        let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
        return Err(EditError::invalid("unit", format!("`{shown}` is not a unit that reads: {why}")));
    };
    let labcraft_graph::Decl::Function(function) = file.decl else { return Err(not_one()) };
    let [statement] = function.body.statements.as_slice() else { return Err(not_one()) };
    if !function.body.end.is_empty() || statement.comments != labcraft_graph::Attached::default() || statement.label.is_some() {
        return Err(not_one());
    }
    let StatementKind::Binding { value: Rhs::Call(call), .. } = &statement.kind else { return Err(not_one()) };
    let [Arg::Value { name: None, value: written @ Operand::Bracket(_, expr), .. }] = &*call.args else { return Err(not_one()) };
    labcraft_check::unit_of(expr, &edit.names).map_err(|error| EditError::invalid("unit", labcraft_check::unit_mistake(&error)))?;
    Ok(written.clone())
}
