//! The constants of the inputs (commands.md 6.7): `input.set_constant` writes one where a wire would go, and is judged as
//! a wire is; `input.clear_constant` takes it out as `wire.disconnect` takes a wire out (9.1); `input.remove_value`
//! removes a value of a variadic parameter or an element of an array, and the values after it move up one place;
//! `input.set_element` names the element passed to an element parameter (spec 10.1), which no wire and no constant gives.

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Arg, LayoutKind, Operand, Rhs, StatementKind, Terminal};
use labcraft_types::Code;

use crate::delete::{Reader, callee, leave_out_holes, sources};
use crate::model::Edit;
use crate::places::{Slot, args_mut, operand, operand_mut};
use crate::refs::{InputName, Part};
use crate::scope::{self, Loc};
use crate::wire::{
    End, add_arg, add_field, call_args, edit_node_text, forget_wire, format_call, input_name, judge_types, occupied, resolve_end, statement_node,
};
use crate::{EditError, Edited, Input, Judge, Literal, cut};

/// The values of the function that an operand reads: a wire, `p.volts` included (spec 11). A constant reads none; a
/// variant such as `Verdict.Pass` names a type, not a value.
pub(crate) fn values_read(function: &labcraft_graph::Function, held: &Operand) -> Vec<labcraft_types::Name> {
    let params = function.signature.params.iter().filter(|param| !param.element).map(|param| param.name);
    let mut found: Vec<labcraft_types::Name> = Vec::new();
    // A name bound in several arms is one value read.
    for name in params.chain(scope::values(function).into_iter().map(|value| value.name)) {
        if crate::places::reads(held, name) && !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// Forgets the `wire` entries of the values that the place read, as `wire.disconnect` does.
fn forget_read(edit: &mut Edit, judge: &dyn Judge, statement: &labcraft_graph::Statement, slot: Slot, read: &[labcraft_types::Name]) {
    let input = input_name(edit, judge, statement, slot);
    for name in read {
        forget_wire(edit, *name, statement_node(statement), input.as_deref());
    }
}

/// `input.set_constant`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set(
    edit: &mut Edit,
    judge: &dyn Judge,
    to: &str,
    arm: Option<&str>,
    value: &str,
    replace: bool,
    accept_mismatch: bool,
    edited: &mut Edited,
) -> Result<(), EditError> {
    if value.trim() == labcraft_graph::HOLE {
        return Err(EditError::invalid("value", "a constant is never `?`: `input.clear_constant` is what leaves a hole"));
    }
    // A function reference too, `twice` for a function of the library of the file (commands.md 9.11).
    let constant = crate::add::read_named_constant(edit, judge, value)?;
    let function = edit.body_function()?.clone();
    let end = resolve_end(edit, judge, &function, &InputName::parse(to, "to")?, None, arm)?;
    refuse_template(edit, &function, &end)?;
    refuse_element(edit, judge, &function, &end, "to")?;
    match &end {
        End::Output(_) => {
            return Err(EditError::invalid(
                "to",
                format!("`{}` is an output of the function, which a wire feeds: add a named constant (`constant.add`) and wire it", cut(to)),
            ));
        }
        End::After(_) => return Err(EditError::invalid("to", "`after` waits for a node: it takes an order wire, not a constant")),
        // Only a wire names the `yield` of a structure that gives nothing.
        End::NewYield { .. } => return Err(EditError::internal("a `yield` that gives nothing, for a constant")),
        End::Slot(loc, slot) => {
            let statement = scope::statement(&function, loc).ok_or_else(|| EditError::internal("a node that went"))?;
            if let Some(held) = operand(statement, *slot)
                && !matches!(held, Operand::Hole(_))
            {
                if !replace {
                    return Err(occupied(edit, to, held));
                }
                edit.replaced_input_of = crate::keep::replaced_node(statement, loc, *slot);
                let read = values_read(&function, held);
                forget_read(edit, judge, statement, *slot, &read);
            }
            // A library that the constant names comes in with it (commands.md 9.2), once what the input held is forgotten.
            crate::imports::import_operand(edit, judge, &constant, None, edited)?;
            let function_mut = edit.body_function_mut()?;
            let place = scope::statement_mut(function_mut, loc).and_then(|statement| operand_mut(statement, *slot));
            let Some(place) = place else { return Err(EditError::internal("a place that went")) };
            *place = constant;
        }
        End::NewArg { loc, param, variadic } => {
            let statement = scope::statement(&function, loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
            let callable =
                callee(edit, judge, &statement).ok_or_else(|| EditError::internal("a parameter of a call that the check does not know"))?;
            crate::imports::import_operand(edit, judge, &constant, None, edited)?;
            add_arg(edit, loc, &callable, *param, variadic.is_some(), constant)?;
        }
        End::Field { loc, field } => {
            crate::imports::import_operand(edit, judge, &constant, None, edited)?;
            add_field(edit, loc, field, constant)?;
        }
        End::Next { loc, carry } => {
            crate::imports::import_operand(edit, judge, &constant, None, edited)?;
            crate::wire::add_next(edit, loc, *carry, constant)?;
        }
        End::NextBound { loc, carry } => {
            if !replace {
                return Err(EditError::new("wire.occupied", format!("`{}` is set by a node: pass `replace` to replace it", cut(to))).of("to"));
            }
            crate::wire::unbind_next(edit, loc, *carry)?;
            crate::imports::import_operand(edit, judge, &constant, None, edited)?;
            crate::wire::add_next(edit, &crate::wire::loop_of(loc)?, *carry, constant)?;
        }
    }
    judge_types(edit, judge, &format!("the constant `{}` on `{}`", cut(value.trim()), cut(to)), accept_mismatch)
}

/// `input.set_element`: the name of an element as the argument of an element parameter, of a function or of `ui.get` and
/// `ui.set` (spec 10.1), in place of what it held, a wire's `wire` entry going with it; `None` makes it a hole `?`, which an
/// element parameter, never optional, keeps (`LC2101`). A name that `check` would then find wrong (`LC2010`, `LC5023`,
/// `LC5024`) is `params.invalid`, with its code.
pub(crate) fn set_element(edit: &mut Edit, judge: &dyn Judge, to: &str, element: Option<&str>) -> Result<(), EditError> {
    let element = element.map(str::trim);
    let function = edit.body_function()?.clone();
    let end = resolve_end(edit, judge, &function, &InputName::parse(to, "to")?, None, None)?;
    if element_parameter(edit, judge, &function, &end).is_none() {
        return Err(EditError::invalid(
            "to",
            format!("`{}` is no element parameter: a wire or a constant gives it (`wire.connect`, `input.set_constant`)", cut(to)),
        ));
    }
    if let Some(name) = element.filter(|name| !labcraft_format::is_name(name)) {
        return Err(EditError::invalid("element", format!("`{}` is not the name of an element: one name, as the panel writes it", cut(name))));
    }
    let no_element = || EditError::invalid("to", format!("`{}` names no element", cut(to)));
    let id = edit.id();
    let written = match element {
        Some(name) => Operand::Path(labcraft_graph::Path { id, first: edit.intern(name), rest: Box::default() }),
        None => Operand::Hole(id),
    };
    match &end {
        End::Slot(loc, slot) => {
            let statement = scope::statement(&function, loc).ok_or_else(|| EditError::internal("a node that went"))?;
            let held = operand(statement, *slot);
            if element.is_none() && matches!(held, Some(Operand::Hole(_)) | None) {
                return Err(no_element());
            }
            let read = held.map(|held| values_read(&function, held)).unwrap_or_default();
            let input = input_name(edit, judge, statement, *slot);
            let node = statement_node(statement);
            let function_mut = edit.body_function_mut()?;
            let place = scope::statement_mut(function_mut, loc).and_then(|statement| operand_mut(statement, *slot));
            let Some(place) = place else { return Err(EditError::internal("a place that went")) };
            *place = written;
            // Once the place no longer reads them: an entry that names no input goes when no other place of the node reads
            // the value (`wire.route`).
            for name in read {
                forget_wire(edit, name, node, input.as_deref());
            }
        }
        End::NewArg { loc, param, .. } => {
            if element.is_none() {
                return Err(no_element());
            }
            let statement = scope::statement(&function, loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
            let callable =
                callee(edit, judge, &statement).ok_or_else(|| EditError::internal("a parameter of a call that the check does not know"))?;
            add_arg(edit, loc, &callable, *param, false, written)?;
        }
        _ => return Err(EditError::internal("an element parameter that is no argument")),
    }
    crate::panel::refuse_new(edit, judge, &[Code::Lc2010, Code::Lc5023, Code::Lc5024], "element")
}

/// The argument of an element parameter is the name of an element (spec 10.1): no wire and no constant gives it;
/// `input.set_element` writes it.
pub(crate) fn refuse_element(
    edit: &Edit,
    judge: &dyn Judge,
    function: &labcraft_graph::Function,
    end: &End,
    parameter: &'static str,
) -> Result<(), EditError> {
    if let Some(name) = element_parameter(edit, judge, function, end) {
        return Err(EditError::invalid(
            parameter,
            format!(
                "`{}` is an element parameter: it takes the name of an element of the panel, which `input.set_element` writes, not a wire or a constant (spec 10.1)",
                cut(&name)
            ),
        ));
    }
    Ok(())
}

/// A unit and an error category are text written in the call (R-5, R-1): no wire gives them, `node.set_unit` and
/// `input.set_constant` write them.
pub(crate) fn refuse_literal(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, end: &End) -> Result<(), EditError> {
    let Some(input) = parameter_at(edit, judge, function, end) else { return Ok(()) };
    let takes = match input.literal {
        Some(Literal::Unit) => "a unit in brackets, such as `[V]`, which `node.set_unit` writes, not a wire (R-5)",
        Some(Literal::Category) => "an error category, such as `io.timeout`, which `input.set_constant` writes, not a wire (R-1)",
        None => return Ok(()),
    };
    Err(EditError::invalid("to", format!("`{}` takes {takes}", cut(&input.name))))
}

/// Whether what `reader` reads is the name of an element of the panel, even if a value has that name (R-1, R-23): the
/// argument of an element parameter, the source of an arm of an `events`.
pub(crate) fn names_an_element(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, reader: &Reader) -> bool {
    match reader {
        Reader::Slot(loc, slot) => element_parameter(edit, judge, function, &End::Slot(loc.clone(), *slot)).is_some(),
        Reader::Source(loc, arm) => scope::statement(function, loc)
            .and_then(|statement| sources(statement).into_iter().find(|(index, _)| index == arm))
            .is_some_and(|(_, source)| crate::panel::exists(edit, edit.text(source)).is_ok()),
        Reader::After(_) => false,
    }
}

/// The arguments that name no value, even if a value has that name (R-1, R-5): those of the parameters of kind unit or
/// category, in every call where one of `readers` is. The judge is asked once for each callee, and a call is walked once for
/// each value that it reads, since `readers` holds the places of one statement that read a value side by side.
pub(crate) fn literal_places(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, readers: &[Reader]) -> HashSet<(Loc, Slot)> {
    let statements = readers.chunk_by(|a, b| a.loc() == b.loc()).filter_map(|group| group.first().map(Reader::loc));
    parameter_places(edit, judge, function, statements, |input| input.literal.is_some())
}

/// The slots supplied to matching parameters. Both route cleanup and removal of a value must distinguish
/// names read as data from names written for a unit, category or panel element.
pub(crate) fn parameter_places<'a>(
    edit: &Edit,
    judge: &dyn Judge,
    function: &labcraft_graph::Function,
    statements: impl Iterator<Item = &'a Loc>,
    matches: fn(&Input) -> bool,
) -> HashSet<(Loc, Slot)> {
    // The parameters of each callee; `None` when the judge does not know it, or when none of its inputs match.
    let mut known: HashMap<String, Option<Vec<Input>>> = HashMap::new();
    let mut found = HashSet::new();
    for loc in statements {
        let Some(statement) = scope::statement(function, loc) else { continue };
        let (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) = &statement.kind else { continue };
        let inputs = known.entry(edit_node_text(edit, call)).or_insert_with(|| {
            let inputs = callee(edit, judge, statement)?.inputs;
            inputs.iter().any(matches).then_some(inputs)
        });
        let Some(inputs) = inputs else { continue };
        // Positional arguments fill the parameters in order; the variadic one takes the rest.
        let mut in_order = inputs.iter().take_while(|input| !input.variadic);
        for (index, arg) in call.args.iter().enumerate() {
            let Arg::Value { name, .. } = arg else { continue };
            let input = match name {
                Some(name) => inputs.iter().find(|input| input.name == edit.text(*name)),
                None => in_order.next(),
            };
            if input.is_some_and(matches) {
                found.insert((loc.clone(), Slot::Arg(index)));
            }
        }
    }
    found
}

/// The element parameter whose argument the end is, by its name.
fn element_parameter(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, end: &End) -> Option<String> {
    parameter_at(edit, judge, function, end).filter(|input| input.element).map(|input| input.name)
}

/// The parameter of a call whose argument the end is, given already or not.
fn parameter_at(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, end: &End) -> Option<Input> {
    let (loc, at) = match end {
        End::Slot(loc, slot @ Slot::Arg(_)) => (loc, Err(*slot)),
        End::NewArg { loc, param, .. } => (loc, Ok(*param)),
        _ => return None,
    };
    let statement = scope::statement(function, loc)?;
    let mut inputs = callee(edit, judge, statement)?.inputs.into_iter();
    match at {
        Ok(position) => inputs.nth(position),
        Err(slot) => {
            let name = input_name(edit, judge, statement, slot)?;
            inputs.find(|input| input.name == name)
        }
    }
}

/// The template of a `string.format` is written by `node.set_template` alone.
fn refuse_template(edit: &Edit, function: &labcraft_graph::Function, end: &End) -> Result<(), EditError> {
    if is_template(edit, function, end) {
        return Err(EditError::invalid("to", "the template of `string.format` is written by `node.set_template` (spec 5.4)"));
    }
    Ok(())
}

/// Whether the end is the template of a `string.format`, which only `node.set_template` writes: the argument that gives
/// it, or the first parameter of a call that does not give it yet.
pub(crate) fn is_template(edit: &Edit, function: &labcraft_graph::Function, end: &End) -> bool {
    let (loc, at) = match end {
        End::Slot(loc, Slot::Arg(index)) => (loc, Some(*index)),
        End::NewArg { loc, param: 0, variadic: None } => (loc, None),
        _ => return false,
    };
    let Some(call) = scope::statement(function, loc).and_then(|statement| format_call(edit, statement)) else { return false };
    match (at, crate::wire::template_of(edit, call)) {
        (Some(index), Some((given, _))) => given == index,
        (None, None) => true,
        _ => false,
    }
}

/// `input.clear_constant`.
pub(crate) fn clear(edit: &mut Edit, judge: &dyn Judge, to: &str, arm: Option<&str>) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let end = resolve_end(edit, judge, &function, &InputName::parse(to, "to")?, None, arm)?;
    let no_constant = || EditError::invalid("to", format!("`{}` holds no constant", cut(to)));
    refuse_template(edit, &function, &end)?;
    refuse_element(edit, judge, &function, &end, "to")?;
    let End::Slot(loc, slot) = end else { return Err(no_constant()) };
    let statement = scope::statement(&function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    match operand(statement, slot) {
        // A wire, `p.volts` included, is unwired by `wire.disconnect`.
        Some(held) if !values_read(&function, held).is_empty() => return Err(no_constant()),
        Some(Operand::Hole(_)) | None => return Err(no_constant()),
        Some(_) => {}
    }
    let id = edit.id();
    let function_mut = edit.body_function_mut()?;
    let place = scope::statement_mut(function_mut, &loc).and_then(|statement| operand_mut(statement, slot));
    let Some(place) = place else { return Err(EditError::internal("a place that went")) };
    *place = Operand::Hole(id);
    match slot {
        Slot::Arg(index) => leave_out_holes(edit, judge, vec![(loc, index)]),
        _ => Ok(()),
    }
}

/// `input.remove_value`.
pub(crate) fn remove_value(edit: &mut Edit, judge: &dyn Judge, to: &str) -> Result<(), EditError> {
    let name = InputName::parse(to, "to")?;
    let removed_at = match &name {
        InputName::Node(_, Part::Variadic(_, at) | Part::Index(at)) => *at,
        _ => {
            return Err(EditError::invalid(
                "to",
                format!("`{}` is no value of a variadic parameter nor an element of an array: name it by its place (`msg.parts.2`, `k.1`)", cut(to)),
            ));
        }
    };
    let function = edit.body_function()?.clone();
    let end = resolve_end(edit, judge, &function, &name, None, None)?;
    let End::Slot(loc, slot) = end else {
        return Err(EditError::new("edit.unknown", format!("`{}` holds no value to remove", cut(to))).of("to"));
    };
    let statement = scope::statement(&function, &loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
    // What the place names now (`parts.2`), and the parameter whose values move up (`parts`): empty for an array.
    let named = input_name(edit, judge, &statement, slot).unwrap_or_default();
    let prefix = match named.rsplit_once('.') {
        Some((param, _)) => format!("{param}."),
        None => String::new(),
    };
    match slot {
        Slot::Arg(_) if prefix.is_empty() => {
            return Err(EditError::invalid("to", format!("`{}` is no value of a variadic parameter: only those are removed", cut(to))));
        }
        Slot::Arg(_) | Slot::Element(_) => {}
        _ => return Err(EditError::invalid("to", format!("`{}` is no value of a variadic parameter nor an element of an array", cut(to)))),
    }
    let held = operand(&statement, slot).cloned();
    let function_mut = edit.body_function_mut()?;
    let Some(statement_mut) = scope::statement_mut(function_mut, &loc) else { return Err(EditError::internal("a node that went")) };
    match slot {
        Slot::Arg(index) => {
            let args = args_mut(statement_mut).ok_or_else(|| EditError::internal("a call that went"))?;
            let mut list = std::mem::take(args).into_vec();
            if index < list.len() {
                list.remove(index);
            }
            *args = list.into_boxed_slice();
        }
        Slot::Element(index) => {
            if let StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. } = &mut statement_mut.kind
                && index < values.len()
            {
                values.remove(index);
            }
        }
        _ => {}
    }
    if let Some(held) = &held {
        for name in values_read(&function, held) {
            forget_wire(edit, name, statement_node(&statement), Some(&named));
        }
    }
    move_up(edit, &statement, &prefix, removed_at);
    Ok(())
}

/// `input.add_value`: `count` holes after the last value of a variadic parameter (`e3.errs`) or the last element of an
/// array (`k`). The pair of `input.remove_value`.
pub(crate) fn add_value(edit: &mut Edit, judge: &dyn Judge, to: &str, count: usize) -> Result<(), EditError> {
    let not_variadic = || EditError::invalid("to", format!("`{}` is no variadic parameter nor an array: name one, `e3.errs` or `k`", cut(to)));
    let InputName::Node(node, part) = InputName::parse(to, "to")? else { return Err(not_variadic()) };
    match part {
        Part::Name(param) => {
            // Where `wire.connect` adds a value, found once: each hole goes after the last.
            let function = edit.body_function()?.clone();
            let first = InputName::Node(node, Part::Variadic(param.clone(), 0));
            let loc = match resolve_end(edit, judge, &function, &first, None, None)? {
                End::Slot(loc, Slot::Arg(_)) | End::NewArg { loc, .. } => loc,
                _ => return Err(not_variadic()),
            };
            let statement = scope::statement(&function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
            let callable = callee(edit, judge, statement).ok_or_else(|| EditError::internal("a parameter of a call that the check does not know"))?;
            let index = callable.inputs.iter().position(|input| input.name == param && input.variadic).ok_or_else(not_variadic)?;
            // The first as `wire.connect` adds one, the holes the parameters before it need with it; the others right after
            // it, in one pass.
            let hole = Operand::Hole(edit.id());
            add_arg(edit, &loc, &callable, index, true, hole)?;
            let more: Vec<Arg> = (1..count)
                .map(|_| {
                    let id = edit.id();
                    Arg::Value { id, name: None, value: Operand::Hole(id) }
                })
                .collect();
            let args = call_args(edit, &loc)?;
            let after = args.iter().take_while(|arg| matches!(arg, Arg::Value { name: None, .. })).count();
            let mut list = std::mem::take(args).into_vec();
            list.splice(after..after, more);
            *args = list.into_boxed_slice();
            Ok(())
        }
        Part::Alone => {
            let function = edit.body_function()?.clone();
            let first = InputName::Node(node.clone(), Part::Index(0));
            let loc = match resolve_end(edit, judge, &function, &first, None, None) {
                Ok(End::Slot(loc, Slot::Element(_))) => loc,
                // An unknown node is `edit.unknown`; a node that is no array, `params.invalid`.
                Err(error) if crate::refs::find_nodes(edit, &function, &node).is_empty() => return Err(error),
                _ => return Err(not_variadic()),
            };
            let holes: Vec<Operand> = (0..count).map(|_| Operand::Hole(edit.id())).collect();
            let function_mut = edit.body_function_mut()?;
            match scope::statement_mut(function_mut, &loc).map(|statement| &mut statement.kind) {
                Some(StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. }) => {
                    values.extend(holes);
                    Ok(())
                }
                _ => Err(EditError::internal("an array that went")),
            }
        }
        _ => Err(not_variadic()),
    }
}

/// The `wire` entries that name a value after the one removed name it one place up: `parts.3` becomes `parts.2`.
fn move_up(edit: &mut Edit, statement: &labcraft_graph::Statement, prefix: &str, removed_at: usize) {
    let Some((node, is_label)) = statement_node(statement) else { return };
    // The parameter whose values move up (`parts`), none for an array; a place is a number (spec 5.2), so `parts.03` is `parts.3`.
    let param = prefix.strip_suffix('.').map(|param| edit.names.find(param));
    // The place of an entry among those that move: none for an entry of another node or another input.
    let place_of = |to: &labcraft_graph::TerminalRef| -> Option<u32> {
        if to.node.name != node || to.node.is_label != is_label {
            return None;
        }
        match (to.terminal?, param) {
            (Terminal::Place(place), None) => Some(place),
            (Terminal::Value { param: name, place }, Some(Some(param))) if name == param => Some(place),
            _ => None,
        }
    };
    let Some(layout) = &mut edit.file.layout else { return };
    // An entry left at the place removed would name the value after it: it goes with that place.
    layout.items.retain(|item| !matches!(&item.kind, LayoutKind::Wire { to, .. } if place_of(to).is_some_and(|place| place as usize == removed_at)));
    for item in &mut layout.items {
        let LayoutKind::Wire { to, .. } = &mut item.kind else { continue };
        let Some(place) = place_of(to).filter(|place| *place as usize > removed_at) else { continue };
        to.terminal = to.terminal.map(|terminal| match terminal {
            Terminal::Value { param, .. } => Terminal::Value { param, place: place - 1 },
            _ => Terminal::Place(place - 1),
        });
    }
}
