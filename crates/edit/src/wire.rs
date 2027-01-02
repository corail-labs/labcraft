//! `wire.connect` and `wire.disconnect` (commands.md 6.7). A wire is a name read at a place (spec 11): connecting writes
//! the value at the input, disconnecting takes it out as `node.delete` does. A value wired to an output of the function
//! takes the name of the output, and gives it back when unwired (visual notation 2.4).

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_graph::{
    Arg, Attached, Comment, Function, Gather, Label, LayoutKind, Operand, OrderRef, Path, Pattern, Rhs, Statement, StatementKind, Target, Terminal,
};
use labcraft_types::{Bound as TypeBound, Code, Diagnostic, Name};

use crate::delete::{Reader, callee, sources, take_out};
use crate::model::Edit;
use crate::names::{fresh, of_output, rename, taken, taken_for_a_value};
use crate::places::{Slot, args, operand, operand_mut, reads, slots, slots_apart, value_slots};
use crate::refs::{InputName, NodeName, Part, node, split_wire};
use crate::scope::{self, BodyPath, Bound, Frame, Loc, Value};
use crate::{Callable, EditError, Edited, FieldList, FieldShape, Input, Judge, Kind, Passage, Renamed, Through};

/// The errors of `check` that a wire of the wrong type makes, where it goes and downstream (cli.md 5).
const TYPE_CODES: &[Code] = &[
    Code::Lc3001,
    Code::Lc3002,
    Code::Lc3003,
    Code::Lc3004,
    Code::Lc3005,
    Code::Lc3006,
    Code::Lc3007,
    Code::Lc3008,
    Code::Lc3013,
    Code::Lc3014,
    Code::Lc3015,
    Code::Lc3020,
];

/// Where a wire ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum End {
    /// A place that the node has already, a hole or a value.
    Slot(Loc, Slot),
    /// A parameter that the call does not give yet, by its index in the signature; for a variadic one, its value at `at`.
    NewArg { loc: Loc, param: usize, variadic: Option<usize> },
    /// The `after:` of a call (R-15).
    After(Loc),
    /// A hole on a line of its own, `b = ?`, which the wire fills ([`crate::fill`]).
    Hole(Loc),
    /// A field of the template of a `string.format` that the call does not give yet, by its name (spec 5.4).
    Field { loc: Loc, field: String },
    /// An output of the function, a terminal of its frame.
    Output(Name),
    /// The `next` of the carry `carry` of the loop at `loc`, which no line of its body sets yet: a line `next x = …` comes
    /// (spec 6.2).
    Next { loc: Loc, carry: Name },
    /// The `next` of the carry `carry`, which a node of the loop body at `loc` binds as one of its outputs.
    NextBound { loc: Loc, carry: Name },
    /// The `yield` of the arm `arm` of the `match` or the `handle` at `loc`, which gives nothing yet: the wire adds an
    /// output, which that arm yields and the other arms a hole for (commands.md 6.7, "Into a structure that gives nothing").
    NewYield { loc: Loc, arm: usize },
}

impl End {
    fn loc(&self) -> Option<&Loc> {
        match self {
            End::Slot(loc, _)
            | End::NewArg { loc, .. }
            | End::After(loc)
            | End::Hole(loc)
            | End::Field { loc, .. }
            | End::Next { loc, .. }
            | End::NewYield { loc, .. } => Some(loc),
            End::NextBound { .. } | End::Output(_) => None,
        }
    }
}

/// The line `next carry = value`, at the end of the body of the loop at `loc`.
pub(crate) fn add_next(edit: &mut Edit, loc: &Loc, carry: Name, value: Operand, comments: Vec<Comment>) -> Result<(), EditError> {
    let (id, target) = (edit.id(), edit.id());
    let statement = Statement {
        id,
        comments: Attached { before: comments.into(), line: None },
        label: None,
        kind: StatementKind::Binding { targets: Box::new([Target::Next(target, carry)]), value: Rhs::Operand(value) },
    };
    crate::add::push(edit, &loc.sub(0), statement)
}

/// Where a wire starts.
#[derive(Clone, Debug)]
pub(crate) enum Start {
    Value(Value),
    /// A label, for an order wire.
    Label(Name),
}

/// How `wire.connect` writes a wire: over what the input holds, of the wrong type, out of the loops it leaves.
pub(crate) struct How<'a> {
    pub replace: bool,
    pub accept_mismatch: bool,
    pub through: Option<&'a Through>,
}

/// The fields of a value tried at most, for the message of a wire of its struct where a field would fit (commands.md 9.11,
/// *(proposed)*): each trial is a check of the whole text.
const FIELDS_TRIED: usize = 8;

/// `wire.connect` as the command gives it (commands.md 6.7, 9.11): [`connect`], and when it refuses a struct where a field
/// would fit, its message names those fields. A command that wires on its way (`node.add` into a wire) calls [`connect`].
pub(crate) fn connect_command(
    edit: &mut Edit,
    judge: &dyn Judge,
    from: &str,
    to: &str,
    arm: Option<&str>,
    how: &How,
    edited: &mut Edited,
) -> Result<(), EditError> {
    match connect(edit, judge, from, to, arm, how, edited) {
        Err(error) if error.code == "wire.type_mismatch" => Err(naming_fields(error, judge, edit, (from, to, arm), how)),
        done => done,
    }
}

/// A value wired with its struct where a field would fit is refused all the same, and the message names the fields that
/// fit (commands.md 9.11). `edit` holds the wire refused. Whether a field fits takes the rules of the type of the input,
/// which only the check of the text knows (a type variable that another input settles, a conversion of unit): each field
/// is tried as `from` on a copy of the text before the command, [`FIELDS_TRIED`] at most, the likest first ([`likeness`]).
/// A field of another type is tried only while none has fit; one that fits past the bound goes unnamed.
fn naming_fields(mut error: EditError, judge: &dyn Judge, edit: &Edit, (from, to, arm): (&str, &str, Option<&str>), how: &How) -> EditError {
    if !labcraft_format::is_name(from) {
        return error;
    }
    let expected = new_error(edit, judge, TYPE_CODES).ok().flatten().and_then(|diagnostic| diagnostic.expected);
    let Ok(before) = Edit::read(&edit.path, &edit.original, edit.limits()) else { return error };
    let value = before.names.find(from).and_then(|name| scope::values(before.function()?).into_iter().find(|value| value.name == name));
    let Some(list) = value.and_then(|value| fields_of_value(&before, judge, &value)) else { return error };
    let mut fields: Vec<(u8, &FieldShape)> = list.fields.iter().map(|field| (likeness(field, expected.as_deref()), field)).collect();
    fields.sort_by_key(|&(like, _)| like);
    let mut fit = Vec::new();
    for (like, field) in fields.into_iter().take(FIELDS_TRIED) {
        if like == UNLIKE && !fit.is_empty() {
            break;
        }
        let path = field.path.join(".");
        let mut trial = before.clone();
        if connect(&mut trial, judge, &format!("{from}.{path}"), to, arm, how, &mut Edited::default()).is_ok() {
            fit.push(format!("`.{path}`"));
        }
    }
    if !fit.is_empty() {
        error.message = format!("{}; the fields of `{from}` that fit: {}", error.message, fit.join(", "));
    }
    error
}

/// How near a field is to what an input expects, as the refusal says it: 0 for the type expected, 1 for a field that the
/// bound of a type variable holds (`an integer without a unit`, spec 3.5), or a number where a type of number is expected
/// (a widening, a conversion of unit), [`UNLIKE`] for another. The bounds that hold the field come from the check.
fn likeness(field: &FieldShape, expected: Option<&str>) -> u8 {
    let Some(expected) = expected else { return UNLIKE };
    let number = labcraft_types::NumberKind::from_name(expected.split('[').next().unwrap_or(expected)).is_some();
    let bound = TypeBound::from_described(expected).or(number.then_some(TypeBound::Number));
    match bound {
        _ if field.ty == expected => 0,
        Some(bound) if field.bounds.contains(&bound) => 1,
        _ => UNLIKE,
    }
}

/// The [`likeness`] of a field of another type than the one expected.
const UNLIKE: u8 = 2;

/// A path that reads fields of a value (commands.md 9.11): where the wire starts, a value or `node.output`, the fields
/// after it (`source`, `limit`), and the fields that the type of that value lists, when the check knows it.
struct FieldRead {
    head: String,
    rest: Vec<String>,
    known: Option<FieldList>,
}

/// The fields of `value` as the check sees them in the text before the command.
fn fields_of_value(edit: &Edit, judge: &dyn Judge, value: &Value) -> Option<FieldList> {
    let line = match &value.bound {
        Bound::Input => 0,
        Bound::Line(loc, _) | Bound::Head(loc, _) => edit.lines.get(loc).copied().unwrap_or(0),
    };
    judge.fields_of(&edit.path, &edit.original, line, edit.text(value.name))
}

/// A path that reads a field (commands.md 9.11): of a value (`bench.source.limit`), or of an output of a node, named as
/// 9.2 names it (`#close.out.high`, `@41.out.high`, `s.result.high`). None for a bare name and for `node.output`. A path
/// whose first name names a value reads its fields, unless the rest is an output of the node of that name and no field:
/// a path that is both is the field, as the text of the language reads it, when that output has a name of its own, which
/// names it; otherwise it is `edit.ambiguous`. The fields of the value that the check lists may not be all of them (a
/// list cut three levels down): one that it does not list is still a field, which `check` judges once written.
fn field_path(edit: &Edit, judge: &dyn Judge, from: &str) -> Result<Option<FieldRead>, EditError> {
    let segments: Vec<&str> = from.split('.').collect();
    let Some((head, rest)) = segments.split_first() else { return Ok(None) };
    if rest.is_empty() || !rest.iter().all(|segment| labcraft_format::is_name(segment)) {
        return Ok(None);
    }
    let function = edit.body_function()?;
    let read = |head: String, rest: &[&str], known: Option<FieldList>| FieldRead {
        head,
        rest: rest.iter().map(|field| (*field).to_owned()).collect(),
        known,
    };
    // `node.output` then its fields, the node by its label or its line.
    if head.starts_with(['#', '@']) {
        let [output, fields @ ..] = rest else { return Ok(None) };
        if fields.is_empty() {
            return Ok(None);
        }
        let known =
            output_of_node(edit, judge, function, &NodeName::parse(head), output).and_then(|found| output_fields(edit, judge, function, found));
        return Ok(Some(read(format!("{head}.{output}"), fields, known)));
    }
    if !labcraft_format::is_name(head) {
        return Ok(None);
    }
    let Some(name) = edit.names.find(head) else { return Ok(None) };
    let Some(value) = scope::values(function).into_iter().find(|value| value.name == name) else { return Ok(None) };
    let known = fields_of_value(edit, judge, &value);
    // A struct whose type is not known has the fields that its line writes.
    let written = match &value.bound {
        Bound::Line(loc, _) if known.is_none() => scope::statement(function, loc).and_then(|statement| match &statement.kind {
            StatementKind::Binding { value: Rhs::Struct(construction), .. } => Some(&construction.fields),
            _ => None,
        }),
        _ => None,
    };
    let has = |path: &[&str]| {
        known.iter().flat_map(|list| &list.fields).any(|field| field.path.iter().map(String::as_str).eq(path.iter().copied()))
            || matches!(path, [only] if written.is_some_and(|fields| fields.iter().any(|field| edit.text(field.name) == *only)))
    };
    let node_text = NodeName::parse(head);
    let names_a_node = !crate::refs::find_nodes(edit, function, &node_text).is_empty();
    let of_node = |output: &str| if names_a_node { output_of_node(edit, judge, function, &node_text, output) } else { None };
    // A name of nodes in two bodies names no output: `edit.ambiguous`, which a label settles (9.2), when the path is no
    // field of the value.
    let several = || match node(edit, function, &node_text, "from") {
        Err(error) if names_a_node && error.code == "edit.ambiguous" => Err(error),
        _ => Ok(Some(read((*head).to_owned(), rest, known.clone()))),
    };
    match rest {
        [output] => match of_node(output) {
            Some(found) if has(rest) && found.name.is_none() => {
                let joined = rest.join(".");
                Err(EditError::new(
                    "edit.ambiguous",
                    format!(
                        "`{from}` reads the field `{joined}` of `{head}`, or names the output `{joined}` of its node, which has no name: name that output"
                    ),
                )
                .of("from"))
            }
            Some(_) if !has(rest) => Ok(None),
            None if !has(rest) => several(),
            _ => Ok(Some(read((*head).to_owned(), rest, known))),
        },
        // An output of the node of that name, then its fields, when the path is no field of the value.
        [output, fields @ ..] if !has(rest) => match of_node(output) {
            Some(found) => Ok(Some(read(format!("{head}.{output}"), fields, output_fields(edit, judge, function, found)))),
            None => several(),
        },
        _ => Ok(Some(read((*head).to_owned(), rest, known))),
    }
}

/// An output of a node (9.2): the node, the place of the output among its targets, and its name, none for `_`.
struct NodeOutput {
    loc: Loc,
    index: usize,
    name: Option<Name>,
}

/// The output `output` of the node `node_text`; none when it has no such output, or no node has that name.
fn output_of_node(edit: &Edit, judge: &dyn Judge, function: &Function, node_text: &NodeName, output: &str) -> Option<NodeOutput> {
    let loc = node(edit, function, node_text, "from").ok()?;
    let statement = scope::statement(function, &loc)?;
    let StatementKind::Binding { targets, .. } = &statement.kind else { return None };
    let index = place_of_output(edit, callee(edit, judge, statement).as_ref(), statement, output)?;
    let name = match targets.get(index) {
        Some(Target::Name(_, name)) => Some(*name),
        _ => None,
    };
    Some(NodeOutput { loc, index, name })
}

/// The place, among the targets of `statement`, of its output `output` (9.2): of a call, by its name in the signature of `callable`;
/// of another node, by the name that the line gives it. The one output of a constant, of an array and of a construction, a struct
/// or a variant, is also `value`, as the drawing names it.
fn place_of_output(edit: &Edit, callable: Option<&crate::Callable>, statement: &Statement, output: &str) -> Option<usize> {
    let (named, is_a_value) = match &statement.kind {
        StatementKind::Call(_) | StatementKind::Binding { value: Rhs::Call(_), .. } => {
            let callable = callable?;
            (callable.outputs.iter().position(|name| name == output), callable.kind == Kind::Variant)
        }
        StatementKind::Binding { targets, value } => (
            targets.iter().position(|target| matches!(target, Target::Name(_, name) if edit.text(*name) == output)),
            matches!(value, Rhs::Operand(_) | Rhs::Struct(_)),
        ),
        _ => return None,
    };
    named.or_else(|| (is_a_value && output == "value").then_some(0))
}

/// The fields of the value that an output of a node gives, when it has a name; none for `_`, whose type the check gives
/// no value to find it by.
fn output_fields(edit: &Edit, judge: &dyn Judge, function: &Function, found: NodeOutput) -> Option<FieldList> {
    let name = found.name?;
    let value = scope::values(function)
        .into_iter()
        .find(|value| value.name == name && matches!(&value.bound, Bound::Line(at, i) if *at == found.loc && *i == found.index))?;
    fields_of_value(edit, judge, &value)
}

/// Whether a field may go to `end` (commands.md 9.11): an input of a node or of a structure, such as the `in` of a `for`;
/// not a terminal of a frame (`collect`, `last`, `until`, `yield`, `next`), an `after:`, an output of the function, nor a
/// new output of a structure. The drawing holds the same rule (`labcraft_diagram::takes_field`).
pub(crate) fn takes_a_field(function: &Function, end: &End) -> bool {
    let sets_a_carry = |loc: &Loc| match scope::statement(function, loc).map(|statement| &statement.kind) {
        Some(StatementKind::Binding { targets, .. }) => targets.iter().any(|target| matches!(target, Target::Next(..))),
        _ => false,
    };
    let gives_an_output =
        |loc: &Loc| scope::statement(function, loc).is_some_and(|line| scope::gives_an_output(loc, line, &scope::output_names(function)));
    match end {
        End::Slot(_, Slot::Collect | Slot::Until | Slot::Yield { .. }) => false,
        End::Slot(loc, Slot::Value) => !sets_a_carry(loc) && !gives_an_output(loc),
        End::Slot(..) | End::NewArg { .. } | End::Field { .. } | End::Hole(_) => true,
        End::After(_) | End::Output(_) | End::Next { .. } | End::NextBound { .. } | End::NewYield { .. } => false,
    }
}

/// The operand that reads `value`, then its fields.
fn read_of(edit: &mut Edit, value: Name, fields: &[Name]) -> Operand {
    Operand::Path(Path { id: edit.id(), first: value, rest: fields.into() })
}

/// `wire.connect` (commands.md 6.7, 9.11), as a command that wires on its way calls it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn connect(
    edit: &mut Edit,
    judge: &dyn Judge,
    from: &str,
    to: &str,
    arm: Option<&str>,
    how: &How,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let (replace, accept_mismatch) = (how.replace, how.accept_mismatch);
    // A path that reads a field: the wire starts at its value (commands.md 9.11).
    let (from, rest, known) = match field_path(edit, judge, from)? {
        Some(read) => (read.head, read.rest, read.known),
        None => (from.to_owned(), Vec::new(), None),
    };
    let from = from.as_str();
    let function = edit.body_function()?.clone();
    let to_name = InputName::parse(to, "to")?;
    let end = match resolve_end(edit, judge, &function, &to_name, Some(from), arm) {
        Err(error) if error.code == "edit.unknown" && arm.is_none() => {
            crate::fill::hole_named(edit, &function, &to_name).map(End::Hole).ok_or(error)?
        }
        end => end?,
    };
    if !rest.is_empty() && !takes_a_field(&function, &end) {
        return Err(EditError::invalid(
            "from",
            format!("a field goes to an input of a node or of a structure: `{to}` takes a value itself (commands.md 6.7)"),
        ));
    }
    // The output that gives this `next` already: the wire is there, and nothing changes.
    if let (End::NextBound { loc, carry }, true, Some((node_text, output))) = (&end, replace, from.split_once('.'))
        && let Some(found) = output_of_node(edit, judge, &function, &NodeName::parse(node_text), output)
        && found.loc == *loc
        && let Some(StatementKind::Binding { targets, .. }) = scope::statement(&function, loc).map(|statement| &statement.kind)
        && matches!(targets.get(found.index), Some(Target::Next(_, given)) if given == carry)
    {
        return Ok(());
    }
    // The template of a `string.format` is text written in the call: it has no terminal, so no wire reaches it (spec 5.4).
    if crate::constant::is_template(edit, &function, &end) {
        return Err(EditError::invalid(
            "to",
            format!("the template of `string.format` is text written in the call: no wire reaches `{to}`; `node.set_template` writes it (spec 5.4)"),
        ));
    }
    crate::constant::refuse_element(edit, judge, &function, &end, "to")?;
    crate::constant::refuse_literal(edit, judge, &function, &end)?;
    let reader = reader_body(&function, &end);
    // An order wire does not leave a structure (R-17).
    if matches!(end, End::After(_)) && how.through.is_some() {
        return Err(EditError::new("wire.out_of_scope", "an order wire does not leave a structure (R-17): `through` takes no `after`").of("through"));
    }
    let (start, from) = start_seen_from(edit, judge, from, &reader, how.through, edited)?;
    let function = edit.body_function()?.clone();
    if let (Start::Label(_), false) = (&start, matches!(end, End::After(_))) {
        return Err(EditError::invalid("from", format!("`{from}` is a label: a wire from a label is an order wire, to `node.after`")));
    }
    // A field that the struct does not have, as its type lists them; deeper, or of another type, `check` says it after.
    if let Some(known) = known.as_ref().filter(|known| known.complete && !rest.is_empty())
        && !known.fields.iter().any(|field| field.path == rest)
    {
        let expected = known.fields.iter().map(|field| field.path.join(".")).collect();
        return Err(EditError::new("edit.unknown", format!("`{from}` has no field `{}`", rest.join("."))).of("from").expecting(expected));
    }
    let fields: Vec<Name> = rest.iter().map(|field| edit.intern(field)).collect();
    let from = if rest.is_empty() { from } else { format!("{from}.{}", rest.join(".")) };
    let from = from.as_str();
    // A `next` is read by its loop: a value that the loop makes, or that depends on it, would close a cycle; one of its body
    // comes back through the carry (spec 6.2).
    let reader_loc = match &end {
        End::NextBound { loc, .. } => loop_of(loc).ok(),
        _ => end.loc().cloned(),
    };
    if let Some(loc) = reader_loc.as_ref()
        && closes(&function, &start, loc)
    {
        return Err(EditError::new(
            "wire.cycle",
            format!("a wire from `{from}` to `{to}` would close a cycle: a value comes back only through a carry (spec 6.2)"),
        )
        .of("to"));
    }
    // The type of what the wire carries, for the unit of a `core.unitless` that reads it (#833).
    let carried = |edit: &Edit, value: &Value| {
        if rest.is_empty() {
            Some(type_now(edit, judge, value).shown)
        } else {
            known.as_ref().and_then(|known| known.fields.iter().find(|field| field.path == rest)).map(|field| field.ty.clone())
        }
    };
    match &end {
        End::Hole(loc) => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a hole")) };
            crate::fill::fill(edit, judge, (loc, to), (value, &fields), &carried, edited)?;
        }
        End::Output(output) => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to an output")) };
            to_output(edit, judge, value, *output, replace, edited)?;
        }
        End::After(loc) => {
            let reference = match &start {
                Start::Value(value) => OrderRef::Value(Operand::Path(Path { id: edit.id(), first: value.name, rest: Box::new([]) })),
                Start::Label(label) => OrderRef::Label(Label { id: edit.id(), name: *label }),
            };
            let id = edit.id();
            // One that waits for it already has the wire, and nothing changes.
            crate::places::wait_for(call_args(edit, loc)?, id, vec![reference]);
        }
        End::Slot(loc, slot) => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a place")) };
            let statement = scope::statement(&function, loc).ok_or_else(|| EditError::internal("a node that went"))?;
            let held = operand(statement, *slot).cloned();
            if let Some(held) = &held
                && !matches!(held, Operand::Hole(_))
            {
                if !replace {
                    return Err(occupied(edit, to, held));
                }
                edit.replaced_input_of = crate::keep::replaced_node(statement, loc, *slot);
                // A path from the same value is the same wire but for its field: it keeps its entry (commands.md 9.11).
                if let Operand::Path(path) = held
                    && !(path.first == value.name && (!path.rest.is_empty() || !fields.is_empty()))
                {
                    forget_wire(edit, judge, path.first, statement_node(statement), input_name(edit, judge, statement, *slot).as_deref());
                }
            }
            let read = read_of(edit, value.name, &fields);
            let function_mut = edit.body_function_mut()?;
            let place = scope::statement_mut(function_mut, loc).and_then(|statement| operand_mut(statement, *slot));
            let Some(place) = place else { return Err(EditError::internal("a place that went")) };
            *place = read;
        }
        End::NewArg { loc, param, variadic } => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a parameter")) };
            let statement = scope::statement(&function, loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
            let callable =
                callee(edit, judge, &statement).ok_or_else(|| EditError::internal("a parameter of a call that the check does not know"))?;
            let read = read_of(edit, value.name, &fields);
            add_arg(edit, loc, &callable, *param, variadic.is_some(), read)?;
        }
        End::Field { loc, field } => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a field")) };
            let read = read_of(edit, value.name, &fields);
            add_field(edit, loc, field, read)?;
        }
        End::Next { loc, carry } => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a carry")) };
            let read = read_of(edit, value.name, &fields);
            add_next(edit, loc, *carry, read, Vec::new())?;
        }
        End::NewYield { loc, arm } => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a `yield`")) };
            let output = give(edit, judge, loc, *arm, value.name)?;
            edited.names.insert("output", edit.text(output).to_owned());
        }
        End::NextBound { loc, carry } => {
            let Start::Value(value) = &start else { return Err(EditError::internal("a label to a carry")) };
            if !replace {
                return Err(EditError::new(
                    "wire.occupied",
                    format!("`{to}` is set by the node on line {}: pass `replace` to replace it", edit.lines.get(loc).copied().unwrap_or(0)),
                )
                .of("to"));
            }
            let outer = loop_of(loc)?;
            edit.replaced_input_of = Some(outer.clone());
            forget_next_label(edit, &function, loc, &outer, *carry);
            unbind_next(edit, loc, *carry)?;
            let read = read_of(edit, value.name, &fields);
            add_next(edit, &outer, *carry, read, Vec::new())?;
        }
    }
    // A `core.unitless` without a unit takes that of the wire on `x`, the one input of it that a wire reaches (#833).
    if let (End::Slot(loc, _) | End::NewArg { loc, .. }, Start::Value(value)) = (&end, &start) {
        crate::rename::unit_from_wire(edit, judge, loc, |edit| carried(edit, value))?;
    }
    // A field that its value does not have, past what its type lists (`LC2006`).
    if !fields.is_empty()
        && let Some(unknown) = new_error(edit, judge, &[Code::Lc2006])?
    {
        return Err(EditError::new("edit.unknown", unknown.message).of("from"));
    }
    judge_types(edit, judge, &format!("a wire from `{from}` to `{to}`"), accept_mismatch)
}

/// What a wire from `from` starts at, seen from the body `reader`, and the name that the reader then reads. `node.output`
/// (`#lbl.out`, `@41.out` too) names one value, where its node is: the structures around it take that value out, not
/// another of its name (9.2), and an output with no name gets one there. A value that the reader does not see is taken
/// out of the structures around it (`lift`) when it can be.
fn start_seen_from(
    edit: &mut Edit,
    judge: &dyn Judge,
    from: &str,
    reader: &[scope::Step],
    through: Option<&Through>,
    edited: &mut Edited,
) -> Result<(Start, String), EditError> {
    let function = edit.body_function()?.clone();
    let mut chosen = None;
    let mut from = from.to_owned();
    if let Some((node_text, _)) = from.split_once('.')
        && !node_text.is_empty()
    {
        let loc = node(edit, &function, &NodeName::parse(node_text), "from")?;
        if let Start::Value(value) = resolve_start(edit, judge, &function, &from, &loc.body, edited)? {
            from = edit.text(value.name).to_owned();
            chosen = Some(value);
        }
    }
    let lifted = lift(edit, judge, &from, chosen.clone(), reader, through, edited)?;
    let was_lifted = lifted.is_some();
    let from = lifted.unwrap_or(from);
    let function = edit.body_function()?.clone();
    // The value that `node.output` named, when nothing lifted it: that one, not another of its name that the reader sees.
    let start = match chosen {
        Some(value) if !was_lifted && !scope::sees(&function, &value, reader) => return Err(unseen(&function, &from, &value, reader)),
        Some(value) if !was_lifted => Start::Value(value),
        _ => resolve_start(edit, judge, &function, &from, reader, edited)?,
    };
    Ok((start, from))
}

/// [`output_named`] for a part of a loop: `text` as it is when it names no output of a node, a constant or a path.
pub(crate) fn output_or_text(edit: &mut Edit, judge: &dyn Judge, text: &str, edited: &mut Edited) -> Result<String, EditError> {
    let text = text.trim();
    let function = edit.body_function()?;
    let of_a_node = |(node_text, output)| output_of_node(edit, judge, function, &NodeName::parse(node_text), output).is_some();
    let named = if text.split_once('.').is_some_and(of_a_node) { output_named(edit, judge, text, edited)? } else { None };
    Ok(named.unwrap_or_else(|| text.to_owned()))
}

/// The name of the value that `text` names as `node.output` (9.2), an output without a name getting one, for a command that
/// then finds the value by its name; none when `text` starts with the name of no node.
pub(crate) fn output_named(edit: &mut Edit, judge: &dyn Judge, text: &str, edited: &mut Edited) -> Result<Option<String>, EditError> {
    let Some((node_text, _)) = text.split_once('.').filter(|(node_text, _)| !node_text.is_empty()) else { return Ok(None) };
    let function = edit.body_function()?.clone();
    let Ok(loc) = node(edit, &function, &NodeName::parse(node_text), "from") else { return Ok(None) };
    Ok(match resolve_start(edit, judge, &function, text, &loc.body, edited)? {
        Start::Value(value) => Some(edit.text(value.name).to_owned()),
        Start::Label(_) => None,
    })
}

/// Whether a wire from `start` into the statement at `reader` closes a cycle (spec 5.2): the statement that makes what it
/// carries, the line of a value or the node of a label, holds the reader or depends on it.
fn closes(function: &Function, start: &Start, reader: &Loc) -> bool {
    let made_by = match start {
        Start::Value(value) => match &value.bound {
            Bound::Line(loc, _) => Some(loc.clone()),
            Bound::Input | Bound::Head(..) => None,
        },
        Start::Label(label) => scope::labels(function).into_iter().find(|(found, _)| found == label).map(|(_, loc)| loc),
    };
    made_by.is_some_and(|made_by| closes_a_cycle(function, &made_by, reader))
}

/// `structure.add_yield` (commands.md 6.7): the `match` or `handle` at `loc` gives `value` from its arm `arm`, as a new
/// output after the others, the other arms a hole for it (9.1). A value is found as `wire.connect` finds the start of a
/// wire into that `yield`: out of the structures of the arm that hold it ("Out of an arm"), a cycle refused. The output
/// is `name`, or named after the value (N-14), `value` for a constant: `names.output`, and what this gives. A `value` of `?` is a hole there too.
pub(crate) fn add_yield(
    edit: &mut Edit,
    judge: &dyn Judge,
    loc: &Loc,
    arm: usize,
    value: &str,
    name: Option<&str>,
    edited: &mut Edited,
) -> Result<Name, EditError> {
    let text = value.trim();
    let as_value = |error: EditError| if error.parameter == Some("from") { error.of("value") } else { error };
    let (operand, base) = if names_a_value(edit, text)? {
        let reader = loc.sub(arm);
        let (start, from) = start_seen_from(edit, judge, text, &reader, None, edited).map_err(as_value)?;
        let Start::Value(found) = &start else {
            return Err(EditError::invalid("value", format!("`{}` is a label: a `yield` gives a value", crate::cut(text))));
        };
        let first = found.name;
        if closes(edit.body_function()?, &start, loc) {
            return Err(EditError::new(
                "wire.cycle",
                format!("`{}` is made by the structure or depends on it: it would read its own output (spec 5.2)", crate::cut(&from)),
            )
            .of("value"));
        }
        (Operand::Path(Path { id: edit.id(), first, rest: Box::new([]) }), from)
    } else if text == labcraft_graph::HOLE {
        (Operand::Hole(edit.id()), "value".to_owned())
    } else {
        let constant = crate::add::read_short_constant(edit, judge, text)?;
        // A constant that names a library brings its `use`, and renames a value of that name (commands.md 9.2).
        // This comes first: until then, the path reads that value.
        crate::imports::import_operand(edit, judge, &constant, name.map(str::trim), edited)?;
        // A path that reads a value of the function (`w.v`, `x.volts`) is no constant: as `constant.set`, refused.
        if crate::constant::reads_a_value(edit.body_function()?, &constant) {
            return Err(EditError::invalid(
                "value",
                format!("`{}` reads a value: give a value by its name, `node.output`, or a constant", crate::cut(text)),
            ));
        }
        (constant, "value".to_owned())
    };
    let output = match name {
        Some(text) => crate::names::given(text.trim(), &taken(edit), "name")?,
        None => fresh(&base, &taken_for_a_value(edit, judge)),
    };
    let output_name = edit.intern(&output);
    give_as(edit, loc, arm, output_name, operand)?;
    edited.names.insert("output", output);
    Ok(output_name)
}

/// Whether the text of a `value` names a value rather than a constant: a name, `#label.output` or `@N.output`, or
/// `node.output` of a node of the function. `Verdict.Pass` and `2.5 V` are constants.
fn names_a_value(edit: &Edit, text: &str) -> Result<bool, EditError> {
    if labcraft_format::is_name(text) || text.starts_with('#') || text.starts_with('@') {
        return Ok(true);
    }
    let Some((head, rest)) = text.split_once('.') else { return Ok(false) };
    if !labcraft_format::is_name(head) || !labcraft_format::is_name(rest) {
        return Ok(false);
    }
    let function = edit.body_function()?;
    Ok(!crate::refs::find_nodes(edit, function, &NodeName::parse(head)).is_empty())
}

/// A value inside structures that the reader does not see: each structure around it, up to the body that holds the reader
/// or a structure around it, gives it as a new output (commands.md 6.7, `wire.connect`), so that the reader sees it. A
/// `match` or a `handle` yields it from the arm that holds it, and a hole from the other arms; a loop takes it out as
/// `through` says, a `last`, a `collect` or a carry that holds its last value. The name that the reader then reads, or
/// none when there is nothing to lift (a loop left without `through` is refused later).
#[allow(clippy::too_many_arguments)]
fn lift(
    edit: &mut Edit,
    judge: &dyn Judge,
    from: &str,
    chosen: Option<Value>,
    reader: &[scope::Step],
    through: Option<&Through>,
    edited: &mut Edited,
) -> Result<Option<String>, EditError> {
    let no_loop = || {
        if through.is_some() {
            Err(EditError::invalid(
                "through",
                format!("a wire from `{}` leaves no loop: `through` is for a value that a loop holds", crate::cut(from)),
            ))
        } else {
            Ok(None)
        }
    };
    let function = edit.body_function()?;
    let values: Vec<Value> = match chosen {
        Some(value) => vec![value],
        None if from.starts_with('#') || from.contains('.') => return no_loop(),
        None => {
            let Some(name) = edit.names.find(from) else { return no_loop() };
            scope::values(function).into_iter().filter(|value| value.name == name).collect()
        }
    };
    // A value that the reader sees is wired as it is; with `through`, the one inside a loop is meant, even when an outer
    // value of its name is seen too (R-3).
    let seen = |value: &Value| scope::sees(function, value, reader);
    if values.iter().any(seen) && (through.is_none() || values.len() == 1) {
        return no_loop();
    }
    // Up to the body that both see: the reader's own, or the one around a sibling structure that holds the reader.
    let common = |seen_in: &[scope::Step]| scope::common_depth(seen_in, reader);
    let deeper: Vec<Value> = values.into_iter().filter(|value| !seen(value) && value.seen_in.len() > common(&value.seen_in)).collect();
    // A name of several bodies names none of them (9.2).
    if deeper.len() > 1 {
        return Err(EditError::new(
            "edit.ambiguous",
            format!("`{from}` names {} values in several bodies: name the output by its node (`node.output`) or give it another name", deeper.len()),
        )
        .of("from"));
    }
    let Some(value) = deeper.into_iter().next() else {
        return no_loop();
    };
    let around = common(&value.seen_in);
    let mut frames = Vec::new();
    for depth in around + 1..=value.seen_in.len() {
        match scope::frame(function, value.seen_in.get(..depth).unwrap_or(&[])) {
            Some(frame) => frames.push(frame),
            None => return Ok(None),
        }
    }
    let loops = frames.iter().filter(|frame| **frame == Frame::Loop).count();
    if loops == 0 && through.is_some() {
        return no_loop();
    }
    let passages: Vec<Passage> = match through {
        None if loops > 0 => return Ok(None),
        None => Vec::new(),
        Some(Through::All(passage)) => vec![*passage; loops],
        Some(Through::Each(list)) if list.len() == loops => list.clone(),
        Some(Through::Each(list)) => {
            return Err(EditError::invalid(
                "through",
                format!("a wire from `{from}` leaves {loops} loop(s), and `through` lists {}: one passage per loop, from the inside out", list.len()),
            ));
        }
    };
    // Its type, for a carry, as the check saw it; a `collect` puts it in an array.
    // Only a carry writes a type.
    let mut ty = if passages.contains(&Passage::Carry) { type_of_carry(type_now(edit, judge, &value), from)? } else { None };
    let mut passages = passages.into_iter();
    let mut current = value.name;
    let mut path = value.seen_in.clone();
    while path.len() > around {
        let depth = path.len() - around - 1;
        let Some(step) = path.pop() else { break };
        let loc = Loc { body: path.clone(), index: step.stmt };
        current = match frames.get(depth) {
            Some(Frame::Arm) => give(edit, judge, &loc, step.sub, current)?,
            Some(Frame::Loop) => {
                let passage = passages.next().ok_or_else(|| EditError::internal("a loop without its passage"))?;
                let taken_out = pass(edit, judge, &loc, current, passage, ty.as_deref())?;
                if passage == Passage::Collect {
                    ty = ty.map(|inner| format!("[{inner}]"));
                }
                taken_out
            }
            None => return Err(EditError::internal("a frame that went")),
        };
    }
    let given = edit.text(current).to_owned();
    edited.names.insert("output", given.clone());
    Ok(Some(given))
}

/// The type that a carry made with `through` for the value `name` writes: none when the check does not know it. One that names a
/// private type of another library is refused (spec 4.4).
pub(crate) fn type_of_carry(found: crate::ValueType, name: &str) -> Result<Option<String>, EditError> {
    found.refuse_private("through", name)?;
    Ok((found.kind != crate::TypeKind::Unknown && !found.shown.is_empty()).then_some(found.shown))
}

/// The type of a value as the check sees it: in the text before the command, or, for a value that the command named
/// (an output that was `_`), in the text as it is now, where the value is found by its name.
pub(crate) fn type_now(edit: &Edit, judge: &dyn Judge, value: &Value) -> crate::ValueType {
    let found = crate::surround::type_of(edit, judge, value);
    if found.kind != crate::TypeKind::Unknown {
        return found;
    }
    let Ok(text) = edit.render() else { return found };
    let Ok(again) = Edit::read(&edit.path, &text, edit.limits()) else { return found };
    let name = edit.text(value.name);
    let (Some(function), Some(wanted)) = (again.function(), again.names.find(name)) else { return found };
    let line = scope::values(function).into_iter().find_map(|value| match &value.bound {
        Bound::Line(loc, _) | Bound::Head(loc, _) if value.name == wanted => again.lines.get(loc).copied(),
        _ => None,
    });
    match line {
        Some(line) => judge.value_type(&edit.path, &text, line, name),
        None => found,
    }
}

/// The loop at `loc` takes `value` out: a carry of its type that holds its last value (`carry v2: T = ?`, `next v2 = v`,
/// or `carry e2 = none` for an `error`), the carry and its output named after it (N-14), or a `collect` or a `last`, its
/// output named after it. The name of the output.
pub(crate) fn pass(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, value: Name, passage: Passage, ty: Option<&str>) -> Result<Name, EditError> {
    let output = fresh(edit.text(value), &taken_for_a_value(edit, judge));
    let output = edit.intern(&output);
    let statement = scope::statement(edit.body_function()?, loc).ok_or_else(|| EditError::internal("a loop that went"))?;
    let parallel = matches!(&statement.kind, StatementKind::Binding { value: Rhs::For(each), .. } if each.parallel);
    match passage {
        Passage::Carry => {
            if parallel {
                return Err(EditError::invalid(
                    "through",
                    "a `for parallel` takes no carry (spec 6.2): it takes a value out as a `last` or a `collect`",
                ));
            }
            // An `error` starts from `none`, its type then on its value; any other type from a hole (decision of the
            // owner, 2026-11-18).
            let (ty, initial) = if ty == Some("error") {
                (None, Operand::None(edit.id()))
            } else {
                let ty = ty.and_then(|text| crate::parts::read_type(edit, text));
                if let Some(ty) = &ty {
                    crate::imports::use_libraries_of(edit, judge, ty);
                }
                (ty, Operand::Hole(edit.id()))
            };
            crate::parts::push_carry(edit, loc, output, output, ty, initial)?;
            let id = edit.id();
            add_next(edit, loc, output, Operand::Path(Path { id, first: value, rest: Box::new([]) }), Vec::new())?;
        }
        Passage::Collect | Passage::Last => {
            let gather = if passage == Passage::Last { Gather::Last } else { Gather::Collect };
            let id = edit.id();
            crate::parts::push_gather(edit, loc, gather, output, Operand::Path(Path { id, first: value, rest: Box::new([]) }))?;
        }
    }
    Ok(output)
}

/// The `match` or `handle` at `loc` gives `value` from its arm `arm`, as a new output named after it (N-14): the other
/// arms yield a hole for it (9.1). The name of the output.
pub(crate) fn give(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, arm: usize, value: Name) -> Result<Name, EditError> {
    let output = fresh(edit.text(value), &taken_for_a_value(edit, judge));
    let output = edit.intern(&output);
    let id = edit.id();
    give_as(edit, loc, arm, output, Operand::Path(Path { id, first: value, rest: Box::new([]) }))?;
    Ok(output)
}

/// The `match`, `handle` or `events` at `loc` gives `given` from its arm `arm`, as its new output `output`, after the others: the
/// other arms yield a hole for it (9.1). On a structure that gives nothing, it is its first output; the entries of `layout`
/// follow the name of its line (spec 11).
pub(crate) fn give_as(edit: &mut Edit, loc: &Loc, arm: usize, output: Name, given: Operand) -> Result<(), EditError> {
    let before = crate::parts::line_name_at(edit, loc);
    let target_id = edit.id();
    let mut holes = Vec::new();
    let function = edit.body_function()?;
    let arms = match scope::statement(function, loc).map(|statement| &statement.kind) {
        Some(StatementKind::Binding { value: armed @ (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_)), .. }) => armed.arms().len(),
        _ => return Err(EditError::internal("a value lifted out of what is not an arm")),
    };
    for _ in 0..arms {
        holes.push(edit.id());
    }
    if arm >= arms {
        return Err(EditError::internal("an arm that went"));
    }
    let function = edit.body_function_mut()?;
    let Some(StatementKind::Binding { targets, value: armed @ (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_)) }) =
        scope::statement_mut(function, loc).map(|statement| &mut statement.kind)
    else {
        return Err(EditError::internal("a structure that went"));
    };
    // A structure that gives nothing has `_` alone as its target, and no `yield` (spec 6.1).
    let gives_nothing = armed.gives_nothing();
    let mut list = if gives_nothing { Vec::new() } else { std::mem::take(targets).into_vec() };
    list.push(Target::Name(target_id, output));
    *targets = list.into_boxed_slice();
    let mut given = Some(given);
    for (rank, (each, hole)) in armed.arms_mut().iter_mut().zip(holes).enumerate() {
        let yielded = if rank == arm { given.take().unwrap_or(Operand::Hole(hole)) } else { Operand::Hole(hole) };
        each.yields.values.push(yielded);
    }
    crate::parts::follow_name(edit, loc, before)
}

/// The loop whose body holds the statement at `loc`.
pub(crate) fn loop_of(loc: &Loc) -> Result<Loc, EditError> {
    let (last, outer) = loc.body.split_last().ok_or_else(|| EditError::internal("a `next` outside a loop"))?;
    Ok(Loc { body: outer.to_vec(), index: last.stmt })
}

/// The node at `loc` no longer binds `next carry`: that output becomes `_`.
pub(crate) fn unbind_next(edit: &mut Edit, loc: &Loc, carry: Name) -> Result<(), EditError> {
    let id = edit.id();
    let function = edit.body_function_mut()?;
    let Some(StatementKind::Binding { targets, .. }) = scope::statement_mut(function, loc).map(|statement| &mut statement.kind) else {
        return Err(EditError::internal("a node that went"));
    };
    for target in targets.iter_mut() {
        if matches!(target, Target::Next(_, found) if *found == carry) {
            *target = Target::Skip(id);
        }
    }
    Ok(())
}

pub(crate) fn disconnect(edit: &mut Edit, judge: &dyn Judge, wire: &str, arm: Option<&str>, edited: &mut Edited) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    // The entry of a wire to a `next`, named after the loop and its carry (spec 11).
    let forget_next = |edit: &mut Edit, loc: &Loc, carry: Name| {
        let from = split_wire(wire).ok().and_then(|(from, _)| edit.names.find(&from));
        let holder = loop_of(loc).ok().and_then(|outer| scope::statement(&function, &outer)).and_then(statement_node);
        if let Some(from) = from {
            let carry = edit.text(carry).to_owned();
            forget_wire(edit, judge, from, holder, Some(&carry));
        }
    };
    match find_to_change(edit, judge, &function, wire, arm)? {
        // `next x = v`: the line goes, and the carry has no `next` until it is wired (commands.md 6.7).
        Found::NextLine(loc) => {
            let carry = scope::statement(&function, &loc).and_then(|statement| match &statement.kind {
                StatementKind::Binding { targets, .. } => targets.iter().find_map(|target| match target {
                    Target::Next(_, carry) => Some(*carry),
                    _ => None,
                }),
                _ => None,
            });
            let body = scope::body_mut(edit.body_function_mut()?, &loc.body).ok_or_else(|| EditError::internal("a loop that went"))?;
            if loc.index < body.statements.len() {
                body.statements.remove(loc.index);
            }
            if let Some(carry) = carry {
                forget_next(edit, &loc, carry);
            }
            Ok(())
        }
        Found::NextBound { loc, carry } => {
            unbind_next(edit, &loc, carry)?;
            forget_next(edit, &loc, carry);
            Ok(())
        }
        Found::Notch(notch) => {
            crate::notches::leave(edit, judge, &function, &notch);
            Ok(())
        }
        Found::Alias(index) => {
            edit.body_function_mut()?.body.statements.remove(index);
            Ok(())
        }
        Found::Bound { output, mut value } => {
            // Remove the route entry for the unwired output wire before renaming so it cannot collide with a kept one.
            if let Some(layout) = &mut edit.file.layout {
                let before = layout.items.len();
                layout.items.retain(|item| {
                    !matches!(
                        &item.kind,
                        LayoutKind::Wire { from, to, .. }
                            if !from.node.is_label
                                && from.node.name == value.name
                                && !to.node.is_label
                                && to.node.name == value.name
                                && to.terminal.is_none()
                    )
                });
                if layout.items.len() != before {
                    crate::layout::drop_empty(edit);
                }
            }
            let (to_text, to_name) = if let Some((alias_index, next_output)) = other_output_alias(edit, judge, &function, &value) {
                edit.body_function_mut()?.body.statements.remove(alias_index);
                if let Bound::Line(loc, _) = &mut value.bound
                    && loc.body.is_empty()
                    && loc.index > alias_index
                {
                    loc.index -= 1;
                }
                (edit.text(next_output).to_owned(), next_output)
            } else {
                let back = node_name_of(edit, judge, &function, &value, &taken_for_a_value(edit, judge));
                let back_name = edit.intern(&back);
                (back, back_name)
            };
            rename(edit, judge, &value, to_name)?;
            edited.renamed.push(Renamed { file: edit.path.clone(), from: output, to: to_text });
            Ok(())
        }
        // The source of an arm is written in the arm, not wired (9.2).
        Found::Reader { reader: Reader::Source(..), .. } => Err(source_wire("wire")),
        Found::Reader { name, label, reader, input, node } => {
            if let Reader::Slot(loc, slot) = &reader {
                crate::constant::refuse_element(edit, judge, &function, &End::Slot(loc.clone(), *slot), "wire")?;
            }
            take_out(edit, judge, name, label, std::slice::from_ref(&reader))?;
            let input = (!input.is_empty()).then_some(input.as_str());
            forget_wire(edit, judge, name, node, input);
            Ok(())
        }
    }
}

/// A wire that exists in the function, as `wire.disconnect` finds it.
#[derive(PartialEq)]
pub(crate) enum Found {
    /// `o = v`, the line at this index of the body.
    Alias(usize),
    /// A value bound by the name of the output `output`.
    Bound { output: String, value: Value },
    /// The place of a node that reads the value (or the label) `name`, by its input `input` (empty when it has no name).
    Reader { name: Name, label: bool, reader: Reader, input: String, node: Option<(Name, bool)> },
    /// The line `next x = v` of a loop, at `loc`.
    NextLine(Loc),
    /// The node at `loc` of a loop body, which binds `next carry` as one of its outputs.
    NextBound { loc: Loc, carry: Name },
    /// The wire to a notch that nothing in its structure reads, which an entry of `layout` alone makes (spec 11).
    Notch(crate::notches::Unread),
}

/// Finds the wire that a name names as the drawing names it, changing nothing: [`find_in_arm`] without an arm.
pub(crate) fn find(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str) -> Result<Found, EditError> {
    find_in_arm(edit, judge, function, wire, None)
}

/// Whether the file has the name of what `wire` reaches at all: without it, [`find`] finds nothing, and looks through every node for the
/// nearest names of its error.
pub(crate) fn end_is_named(edit: &Edit, wire: &str) -> bool {
    let Ok((_, to)) = split_wire(wire) else { return false };
    match InputName::parse(&to, "wire") {
        Ok(InputName::Node(name, _)) => name.line.is_some() || edit.names.find(&name.text).is_some(),
        Ok(InputName::Output(_)) => true,
        Err(_) => false,
    }
}

/// The arm that `arm` names among the arms of the structure that `wire` reaches, as the text writes its patterns: none
/// when that end is no structure with arms, or when none of its arms is named so.
pub(crate) fn arm_written(edit: &Edit, function: &Function, wire: &str, arm: &str) -> Option<String> {
    let (_, to) = split_wire(wire).ok()?;
    let InputName::Node(name, _) = InputName::parse(&to, "wire").ok()? else { return None };
    // The structure by any of its outputs (`err` of `y, err = match …`), as `yield_end` finds it; else by its line.
    let giving: Vec<Loc> = if name.is_label || name.line.is_some() {
        Vec::new()
    } else {
        structures_giving(edit, function, &name.text)
            .into_iter()
            .map(|(loc, _)| loc)
            .filter(|loc| {
                scope::statement(function, loc).is_some_and(|statement| {
                    matches!(statement.kind, StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_), .. })
                })
            })
            .collect()
    };
    let loc = match giving.as_slice() {
        [one] => one.clone(),
        _ => node(edit, function, &name, "wire").ok()?,
    };
    let statement = scope::statement(function, &loc)?;
    let StatementKind::Binding { value, .. } = &statement.kind else { return None };
    let arms = value.arms();
    let index = crate::frame::arm_index(edit, arms, arm)?;
    crate::frame::arm_names(edit, arms).get(index).cloned()
}

/// [`find`], with the arm of a `yield` (`arm`). The wire of a bound of a range has the name that the drawing and `layout` give it, by the range
/// alone, `b -> y.i` (spec 11).
pub(crate) fn find_in_arm(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str, arm: Option<&str>) -> Result<Found, EditError> {
    find_wire(edit, judge, function, wire, arm, false)
}

/// [`find_in_arm`], for a command that changes the wire: the place of a bound of a range names its wire too, `b -> y.i.1`, as `wire.connect` names
/// that bound (9.2).
pub(crate) fn find_to_change(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str, arm: Option<&str>) -> Result<Found, EditError> {
    find_wire(edit, judge, function, wire, arm, true)
}

/// What [`find_in_arm`] finds, or [`find_to_change`] when `by_place`: a wire that something reads, else that of a notch that nothing reads.
fn find_wire(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str, arm: Option<&str>, by_place: bool) -> Result<Found, EditError> {
    find_read(edit, judge, function, wire, arm, by_place).or_else(|error| {
        let unread = || crate::notches::unread(edit, judge, function, wire).filter(|_| error.code == "edit.unknown" && arm.is_none());
        unread().map(Found::Notch).ok_or(error)
    })
}

/// The wire of [`find_wire`] that a place of the function reads.
fn find_read(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str, arm: Option<&str>, by_place: bool) -> Result<Found, EditError> {
    let (from, to) = split_wire(wire)?;
    let end_name = InputName::parse(&to, "wire")?;
    // An arm names an arm of the structure that the wire reaches, else no wire is named so.
    if let Some(arm) = arm
        && arm_written(edit, function, wire, arm).is_none()
    {
        return Err(EditError::new("edit.unknown", format!("no wire `{wire}` in the arm `{}`", crate::cut(arm))).of("wire"));
    }
    // An output: the wire of `o = v`, or of a value that bears the name of the output.
    let output = match &end_name {
        InputName::Output(text) => Some(text.clone()),
        InputName::Node(name, Part::Alone) if !name.is_label && is_output(edit, function, &name.text) => {
            let alias = alias_of(edit, function, &name.text).is_some_and(|(_, value)| edit.text(value) == from);
            (alias || from == name.text || refs_find_none(edit, function, name)).then(|| name.text.clone())
        }
        InputName::Node(..) => None,
    };
    if let Some(output) = output {
        return from_output(edit, function, &from, &output);
    }
    // A name of a `collect` or a `last`: the one line that the wire enters, among all those that bear it.
    let entered = match &end_name {
        InputName::Node(name, Part::Alone) if arm.is_none() => entered(edit, judge, function, &from, name)?,
        _ => None,
    };
    let gathered = entered.as_ref().filter(|loc| is_gather(function, loc));
    if (entered.is_none() || gathered.is_some())
        && let Some(found) = structure_wire(edit, judge, function, (&from, &to), arm, gathered)?
    {
        return Ok(found);
    }
    let InputName::Node(node_name, part) = end_name else { return Err(EditError::internal("an output")) };
    let loc = match entered {
        Some(loc) => loc,
        None => node(edit, function, &node_name, "wire")?,
    };
    let statement = scope::statement(function, &loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
    let (name, label) = match from.strip_prefix('#') {
        Some(label) => (edit.names.find(label), true),
        None => (edit.names.find(&from), false),
    };
    let no_wire = || EditError::new("edit.unknown", format!("no wire `{wire}` in this function")).of("wire");
    let Some(name) = name else { return Err(no_wire()) };
    let mut found: Vec<(Reader, String)> = Vec::new();
    if label {
        if after_holds(&statement, name, true) {
            found.push((Reader::After(loc.clone()), "after".to_owned()));
        }
    } else {
        // No wire gives a unit or a category (R-5, R-1). An element is found, for the message that says what writes it.
        for (slot, _) in slots_apart(edit, judge, &statement, &loc, |input| input.literal.is_some(), |read, _| read == name) {
            found.push((Reader::Slot(loc.clone(), slot), input_name(edit, judge, &statement, slot).unwrap_or_default()));
        }
        if after_holds(&statement, name, false) {
            found.push((Reader::After(loc.clone()), "after".to_owned()));
        }
    }
    let bound_of = |reader: &Reader| match reader {
        Reader::Slot(_, slot) if by_place => bound_place(&statement, *slot),
        _ => None,
    };
    // Whether `part` is the place of the only bound of the range that the value gives. A refusal of that place gives the name of the wire.
    let of_a_bound = match &part {
        Part::Variadic(param, index) => {
            let mut given = found.iter().filter(|(_, named)| named == param);
            matches!((given.next(), given.next()), (Some((Reader::Slot(_, slot), _)), None) if bound_place(&statement, *slot) == Some(*index))
        }
        _ => false,
    };
    let is_selector = |reader: &Reader| matches!(reader, Reader::Slot(_, Slot::Selector));
    let chosen: Vec<(Reader, String)> = match &part {
        // A `yield` whose name is the selector's too is named with its arm (9.2): the name alone is the selector.
        Part::Alone if found.iter().any(|(reader, _)| is_selector(reader)) => found.into_iter().filter(|(reader, _)| is_selector(reader)).collect(),
        Part::Alone => found,
        Part::Name(input) => found.into_iter().filter(|(_, named)| named == input).collect(),
        // The selector of a `match` or a `handle` is its input without a name, at place 0 (9.2).
        Part::Index(index) => found
            .into_iter()
            .filter(|(reader, named)| *named == index.to_string() || (*index == 0 && matches!(reader, Reader::Slot(_, Slot::Selector))))
            .collect(),
        Part::Variadic(param, index) => found
            .into_iter()
            .filter(|(reader, named)| *named == format!("{param}.{index}") || (named == param && bound_of(reader) == Some(*index)))
            .collect(),
        Part::Next(_) => return Err(step_five("wire", "the `next` of a loop")),
        // The notifier of an arm, `h.source.quit` (9.2): the wire carries the notifier itself, which the frame of the
        // `events` sees; an element of the panel enters by no wire.
        Part::Source(source) => {
            let seen = scope::values(function).iter().any(|value| value.name == name && scope::sees(function, value, &loc.body));
            let arm = sources(&statement).into_iter().find_map(|(arm, source)| (source == name).then_some(arm));
            return match arm {
                Some(arm) if !label && seen && edit.text(name) == source.as_str() => Ok(Found::Reader {
                    name,
                    label,
                    reader: Reader::Source(loc.clone(), arm),
                    input: format!("source.{source}"),
                    node: statement_node(&statement),
                }),
                // An element of the panel, which no wire brings.
                Some(_) if !seen => Err(source_wire("wire")),
                _ => Err(no_wire()),
            };
        }
    };
    match chosen.as_slice() {
        [] if of_a_bound => {
            let named = to.rsplit_once('.').map_or(to.as_str(), |(range, _)| range);
            let why = format!("no wire is named `{wire}`: the wire of a bound of a range is named by the range, `{from} -> {named}`");
            Err(EditError::new("edit.unknown", why).of("wire"))
        }
        [] => Err(no_wire()),
        [(reader, input)] => Ok(Found::Reader { name, label, reader: reader.clone(), input: input.clone(), node: statement_node(&statement) }),
        // The `yield` of several arms: named by `arm` (9.2).
        several if several.iter().all(|(reader, _)| matches!(reader, Reader::Slot(_, Slot::Yield { .. }))) => {
            let arms = match &statement.kind {
                StatementKind::Binding { value, .. } => crate::frame::arm_names(edit, value.arms()),
                _ => Vec::new(),
            };
            let named: Vec<String> = several
                .iter()
                .filter_map(|(reader, _)| match reader {
                    Reader::Slot(_, Slot::Yield { arm, .. }) => arms.get(*arm).cloned(),
                    _ => None,
                })
                .collect();
            Err(EditError::new(
                "edit.ambiguous",
                format!("`{from}` reaches the `yield` of several arms of `{}`: name the arm with `arm`", node_name.shown()),
            )
            .of("arm")
            .expecting(named))
        }
        several => {
            let named = |(reader, input): &(Reader, String)| {
                let place = bound_of(reader).map(|place| format!(".{place}")).unwrap_or_default();
                format!("{from} -> {}.{input}{place}", node_name.shown())
            };
            Err(EditError::new("edit.ambiguous", format!("`{from}` reaches `{}` by several inputs: name the input", node_name.shown()))
                .of("wire")
                .expecting(several.iter().map(named).collect()))
        }
    }
}

/// The line that the wire of `from` enters, when `name` is that of a `collect` or a `last` (commands.md 9.2): this one, or another node of the
/// name, whichever reads the value. `edit.ambiguous` when several do, `edit.unknown` when none does. None when no `collect` or `last` has the name.
fn entered(edit: &Edit, judge: &dyn Judge, function: &Function, from: &str, name: &NodeName) -> Result<Option<Loc>, EditError> {
    let gathers = gathers(edit, function, name);
    if gathers.is_empty() {
        return Ok(None);
    }
    let loops = gathers.iter().map(loop_of).collect::<Result<Vec<Loc>, EditError>>()?;
    let value = edit.names.find(from);
    let mut found = gathers;
    // The nodes of the name, by any input, and the structures that give an output of the name, by the `yield` that gives it.
    let nodes = crate::refs::find_nodes(edit, function, name);
    let giving = structures_giving(edit, function, &name.text);
    let others: BTreeSet<&Loc> = nodes.iter().chain(giving.iter().map(|(loc, _)| loc)).filter(|loc| !loops.contains(loc)).collect();
    found.extend(others.into_iter().cloned());
    found.retain(|loc| {
        let (Some(value), Some(statement)) = (value, scope::statement(function, loc)) else { return false };
        if let Some(operand) = operand(statement, Slot::Collect) {
            return reads(operand, value);
        }
        // `b = x` draws no node, so no wire enters it.
        if matches!(statement.kind, StatementKind::Binding { value: Rhs::Operand(Operand::Path(_)), .. }) {
            return false;
        }
        let (bears, given) = (nodes.contains(loc), giving.iter().find(|(other, _)| other == loc).map(|(_, index)| *index));
        slots_apart(edit, judge, statement, loc, |input| input.literal.is_some(), |read, _| read == value).iter().any(|(slot, _)| match slot {
            Slot::Yield { index, .. } => given == Some(*index),
            _ => bears,
        })
    });
    match found.len() {
        0 => Err(EditError::new("edit.unknown", format!("no wire `{from} -> {}` in this function", name.shown())).of("wire")),
        1 => Ok(found.pop()),
        count => {
            let mut lines: Vec<Option<u32>> = found.iter().map(|loc| edit.lines.get(loc).copied()).collect();
            lines.sort_unstable();
            let named = |line: Option<u32>| format!("{from} -> {}", line.map_or_else(|| name.shown(), |line| format!("@{line}")));
            let message = format!("`{from}` reaches {count} lines of the name `{}`: name the one meant by its line", name.shown());
            Err(EditError::new("edit.ambiguous", message).of("wire").expecting(lines.into_iter().map(named).collect()))
        }
    }
}

/// `wire`, which is `found`, as an entry of `layout` names it (spec 11): the wire into a `collect` or a `last` by its loop, here by the line of
/// that loop, which no other node has; another wire as it is.
pub(crate) fn by_its_loop<'w>(edit: &Edit, wire: &'w str, found: &Found) -> Cow<'w, str> {
    let line = match found {
        Found::Reader { reader: Reader::Slot(loc, Slot::Collect), .. } => loop_of(loc).ok().and_then(|outer| edit.lines.get(&outer).copied()),
        _ => None,
    };
    match (line, wire.split_once("->")) {
        (Some(line), Some((from, _))) => Cow::Owned(format!("{} -> @{line}", from.trim())),
        _ => Cow::Borrowed(wire),
    }
}

/// A wire to a part of a structure: a `yield` (with `arm`), a `collect` (`gathered`, as [`entered`] finds it), the `until` of a loop or the
/// `next` of a carry, as `wire.connect` names them (commands.md 9.2); none for a wire to anything else.
fn structure_wire(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    (from, to): (&str, &str),
    arm: Option<&str>,
    gathered: Option<&Loc>,
) -> Result<Option<Found>, EditError> {
    let name = InputName::parse(to, "wire")?;
    let InputName::Node(node_name, part) = &name else { return Ok(None) };
    // A `yield` named without its arm: the one arm whose `yield` reads the value, when the selector does not (9.2).
    let inferred: Option<String> = match (arm, part) {
        (None, Part::Alone) if gathered.is_none() && !node_name.is_label && node_name.line.is_none() => {
            let value = edit.names.find(from);
            structures_giving(edit, function, &node_name.text).into_iter().find_map(|(loc, index)| {
                let statement = scope::statement(function, &loc)?;
                let StatementKind::Binding { value: armed @ (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_)), .. } = &statement.kind else {
                    return None;
                };
                let value = value?;
                if let Rhs::Match(branching) | Rhs::Handle(branching) = armed
                    && reads(&branching.selector, value)
                {
                    return None;
                }
                let reading: Vec<usize> = armed
                    .arms()
                    .iter()
                    .enumerate()
                    .filter(|(_, each)| each.yields.values.get(index).is_some_and(|operand| reads(operand, value)))
                    .map(|(rank, _)| rank)
                    .collect();
                match reading.as_slice() {
                    [one] => crate::frame::arm_names(edit, armed.arms()).get(*one).cloned(),
                    _ => None,
                }
            })
        }
        _ => None,
    };
    let arm = arm.or(inferred.as_deref());
    // A `loop`, or a `for` that has an `until` (0.7.0): its `until` is named the same way (9.2).
    let is_loop = || {
        crate::refs::find_nodes(edit, function, node_name).iter().any(|loc| {
            scope::statement(function, loc).is_some_and(|statement| match &statement.kind {
                StatementKind::Binding { value: Rhs::Loop(_), .. } => true,
                StatementKind::Binding { value: Rhs::For(each), .. } => has_until(&each.body),
                _ => false,
            })
        })
    };
    let until = *part == Part::Alone || *part == Part::Name("until".to_owned());
    let structural = arm.is_some() || matches!(part, Part::Next(_)) || gathered.is_some() || (until && is_loop());
    if !structural {
        return Ok(None);
    }
    let end = match gathered {
        // The wire is there already: another node of the name does not hide it.
        Some(loc) => End::Slot(loc.clone(), Slot::Collect),
        None => resolve_end(edit, judge, function, &name, None, arm).map_err(|error| match error.parameter {
            Some("to") => error.of("wire"),
            _ => error,
        })?,
    };
    let no_wire = || EditError::new("edit.unknown", format!("no wire `{from} -> {to}` in this function")).of("wire");
    let Some(value) = edit.names.find(from) else { return Err(no_wire()) };
    match end {
        End::Slot(loc, slot) => {
            let statement = scope::statement(function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
            if !operand(statement, slot).is_some_and(|operand| reads(operand, value)) {
                return Err(no_wire());
            }
            if slot == Slot::Value {
                return Ok(Some(Found::NextLine(loc)));
            }
            // The layout names the wire after the structure: the node that holds the `collect` or the `until`.
            let holder = match slot {
                Slot::Collect | Slot::Until => loop_of(&loc).ok().and_then(|outer| scope::statement(function, &outer)).and_then(statement_node),
                _ => statement_node(statement),
            };
            Ok(Some(Found::Reader { name: value, label: false, reader: Reader::Slot(loc, slot), input: String::new(), node: holder }))
        }
        End::NextBound { loc, carry } => {
            // The node binds `next x` itself: the drawing names that wire after the carry (`t -> n.next.t`), or after the
            // node.
            let statement = scope::statement(function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
            let named = statement_node(statement).map(|(name, _)| name);
            if value != carry && named != Some(value) {
                return Err(no_wire());
            }
            Ok(Some(Found::NextBound { loc, carry }))
        }
        _ => Err(no_wire()),
    }
}

/// Whether nothing is a node of that name, so that a bare name can only be an output.
fn refs_find_none(edit: &Edit, function: &Function, name: &NodeName) -> bool {
    crate::refs::find_nodes(edit, function, name).is_empty()
}

fn after_holds(statement: &Statement, name: Name, label: bool) -> bool {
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

/// The wire of the notifier of an arm of an `events`, `h.source.quit` (9.2): the arm names its source, and
/// `structure.set_patterns` changes it.
fn source_wire(parameter: &'static str) -> EditError {
    EditError::invalid(
        parameter,
        "the notifier of an arm of an `events` is the source that the arm names: `structure.set_patterns` changes it, `structure.remove_part` removes the arm",
    )
}

pub(crate) fn step_five(parameter: &'static str, what: &str) -> EditError {
    EditError::invalid(parameter, format!("{what} is edited from M1 step 5 (structures)"))
}

pub(crate) fn occupied(edit: &Edit, to: &str, held: &Operand) -> EditError {
    let what = labcraft_format::write_operand(held, &edit.names, 60);
    EditError::new("wire.occupied", format!("`{to}` already holds `{what}`: pass `replace` to replace it")).of("to")
}

/// The name of the node of a statement, as `layout` names it.
pub(crate) fn statement_node(statement: &Statement) -> Option<(Name, bool)> {
    statement.label.map(|label| (label.name, true)).or_else(|| scope::line_name(statement).map(|name| (name, false)))
}

/// The name of an input of a node, as the end of a wire names it after the node (spec 11): `b`, `0`, `parts.2`.
pub(crate) fn input_name(edit: &Edit, judge: &dyn Judge, statement: &Statement, slot: Slot) -> Option<String> {
    match slot {
        Slot::Arg(index) => {
            let args = args(statement)?;
            match args.get(index)? {
                Arg::Value { name: Some(name), .. } => Some(edit.text(*name).to_owned()),
                Arg::Value { name: None, .. } => {
                    let position = args.iter().take(index).filter(|arg| matches!(arg, Arg::Value { name: None, .. })).count();
                    let Some(callable) = callee(edit, judge, statement) else {
                        // Nothing says what an unknown callee takes: the place among those without a name.
                        return Some(position.to_string());
                    };
                    input_at(callable.kind, &callable.inputs, callable.inputs.iter().position(|input| input.variadic), position)
                }
                Arg::After { .. } => Some("after".to_owned()),
            }
        }
        Slot::Field(index) => match &statement.kind {
            StatementKind::Binding { value: Rhs::Struct(construction), .. } => {
                construction.fields.get(index).map(|field| edit.text(field.name).to_owned())
            }
            _ => None,
        },
        Slot::Element(index) => Some(index.to_string()),
        Slot::Source(index) | Slot::Init(index) | Slot::End(index) => match &statement.kind {
            StatementKind::Binding { value: Rhs::For(each), .. } => each.clauses.get(index).map(|clause| clause_name(edit, clause)),
            StatementKind::Binding { value: Rhs::Loop(repeat), .. } => repeat.clauses.get(index).map(|clause| clause_name(edit, clause)),
            _ => None,
        },
        // The duration of the `timeout` arm of an `events` `h` is `h.timeout` (commands.md 9.2).
        Slot::Duration(_) => Some("timeout".to_owned()),
        Slot::Value | Slot::Selector | Slot::Yield { .. } | Slot::Collect | Slot::Until => None,
    }
}

/// What an argument of a call fills, where `P` tells a parameter.
#[derive(Clone, Copy)]
pub(crate) enum Filled<P> {
    /// A value of a variant or of a struct, by its place.
    Place(usize),
    Parameter(P),
    /// A value of a variadic parameter, by its place in it.
    Value(P, usize),
}

impl<P> Filled<P> {
    /// What the argument fills, its parameter `P` replaced by the `Q` that `of` gives for that parameter; none when `of` gives none.
    pub fn with<Q>(self, of: impl FnOnce(P) -> Option<Q>) -> Option<Filled<Q>> {
        match self {
            Filled::Place(place) => Some(Filled::Place(place)),
            Filled::Parameter(param) => of(param).map(Filled::Parameter),
            Filled::Value(param, place) => of(param).map(|param| Filled::Value(param, place)),
        }
    }
}

/// What the positional argument of rank `position` fills, with the rank of the parameter among the inputs of the callee, which can be past the
/// last one. `variadic_at` is the rank of the variadic parameter.
pub(crate) fn filled_by(kind: Kind, variadic_at: Option<usize>, position: usize) -> Filled<usize> {
    match (kind, variadic_at) {
        (Kind::Variant | Kind::Struct, _) => Filled::Place(position),
        (Kind::Function, Some(at)) if position >= at => Filled::Value(at, position - at),
        (Kind::Function, _) => Filled::Parameter(position),
    }
}

/// The input that the positional argument of rank `position` fills, as [`input_name`] names it. `variadic_at` is the rank of the variadic
/// parameter among `inputs`.
fn input_at(kind: Kind, inputs: &[Input], variadic_at: Option<usize>, position: usize) -> Option<String> {
    Some(match filled_by(kind, variadic_at, position).with(|at| inputs.get(at))? {
        Filled::Place(place) => place.to_string(),
        Filled::Parameter(input) => input.name.clone(),
        Filled::Value(input, place) => format!("{}.{place}", input.name),
    })
}

fn clause_name(edit: &Edit, clause: &labcraft_graph::Clause) -> String {
    match &clause.kind {
        labcraft_graph::ClauseKind::In(clause) => edit.text(clause.name).to_owned(),
        labcraft_graph::ClauseKind::Carry(carry) => edit.text(carry.name).to_owned(),
    }
}

/// The place by which a command names the bound of a range that `slot` of `statement` holds (9.2), 0 for the start and 1 for the end; none for a
/// slot that holds no bound.
pub(crate) fn bound_place(statement: &Statement, slot: Slot) -> Option<usize> {
    let (index, place) = match slot {
        Slot::Source(index) => (index, 0),
        Slot::End(index) => (index, 1),
        _ => return None,
    };
    let StatementKind::Binding { value: Rhs::For(each), .. } = &statement.kind else { return None };
    let clause = each.clauses.get(index)?;
    matches!(&clause.kind, labcraft_graph::ClauseKind::In(walked) if walked.end.is_some()).then_some(place)
}

fn is_output(edit: &Edit, function: &Function, name: &str) -> bool {
    function.signature.outputs.iter().any(|output| edit.text(output.name) == name)
}

/// The line `o = v` of an output, and the value it names.
fn alias_of(edit: &Edit, function: &Function, output: &str) -> Option<(usize, Name)> {
    function.body.statements.iter().enumerate().find_map(|(index, statement)| match &statement.kind {
        StatementKind::Binding { targets, value: Rhs::Operand(Operand::Path(path)) }
            if path.rest.is_empty() && matches!(targets.as_ref(), [Target::Name(_, name)] if edit.text(*name) == output) =>
        {
            Some((index, path.first))
        }
        _ => None,
    })
}

/// Another output of `function` that `value` still gives via an alias `other = value`, eligible to replace `value`'s
/// name when `value` is unwired from its current output (diagram-editing.md 2.4): the first such output in signature
/// order, excluding any output that is also an input when `value` has other readers (or an open wire) or any output
/// name already bound elsewhere in `function`.
fn other_output_alias(edit: &Edit, judge: &dyn Judge, function: &Function, value: &Value) -> Option<(usize, Name)> {
    if scope::binds_the_output_of_an_input(function, value) {
        return None;
    }
    let Bound::Line(loc, _) = &value.bound else { return None };
    if !loc.body.is_empty() {
        return None;
    }
    let all_values = scope::values(function);
    let value_readers = crate::delete::readers(edit, judge, function, value, &[]);
    let has_open = crate::open::leaves(edit, value.name);
    for output in &function.signature.outputs {
        if output.name == value.name {
            continue;
        }
        let Some((alias_index, held)) = alias_of(edit, function, edit.text(output.name)) else { continue };
        if held != value.name {
            continue;
        }
        let alias_loc = Loc { body: Vec::new(), index: alias_index };
        let is_input = function.signature.params.iter().any(|param| param.name == output.name);
        let has_other_readers = has_open || value_readers.iter().any(|reader| reader.loc() != &alias_loc);
        if is_input && has_other_readers {
            continue;
        }
        let hidden = all_values.iter().any(|other| {
            other.name == output.name && !matches!(&other.bound, Bound::Input) && !matches!(&other.bound, Bound::Line(at, _) if at == &alias_loc)
        });
        if hidden {
            continue;
        }
        return Some((alias_index, output.name));
    }
    None
}

/// The line that binds an output by its name, other than `o = v`: `voltage = core.with_unit(…)`.
fn bound_by_name(edit: &Edit, function: &Function, output: &str) -> Option<Value> {
    scope::values(function).into_iter().find(|value| {
        value.seen_in.is_empty()
            && edit.text(value.name) == output
            && match &value.bound {
                Bound::Line(loc, _) => scope::statement(function, loc).is_some_and(|statement| {
                    !matches!(&statement.kind, StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. } if path.rest.is_empty())
                }),
                Bound::Input | Bound::Head(..) => false,
            }
    })
}

/// The name that a node would have had, had it not been bound to an output (N-14), numbered against the names `taken`.
pub(crate) fn node_name_of(edit: &Edit, judge: &dyn Judge, function: &Function, value: &Value, taken: &BTreeSet<String>) -> String {
    let Bound::Line(loc, index) = &value.bound else { return fresh("value", taken) };
    let base = scope::statement(function, loc).and_then(|statement| base_of_output(edit, callee(edit, judge, statement).as_ref(), statement, *index));
    fresh(base.as_deref().unwrap_or("value"), taken)
}

/// The base of the name of the output `index` of the node of `statement`, a call of `callable` or another node (N-14).
fn base_of_output(edit: &Edit, callable: Option<&crate::Callable>, statement: &Statement, index: usize) -> Option<String> {
    let StatementKind::Binding { value, .. } = &statement.kind else { return None };
    match value {
        Rhs::Call(call) => of_output(callable?, &edit_node_text(edit, call), index),
        Rhs::Struct(construction) => Some(crate::names::of_type(edit.text(construction.path.segments().last().unwrap_or(construction.path.first)))),
        Rhs::Operand(_) => Some("constant".to_owned()),
        _ => None,
    }
}

/// Wires a value to an output of the function (visual notation 2.4).
fn to_output(edit: &mut Edit, judge: &dyn Judge, value: &Value, output: Name, replace: bool, edited: &mut Edited) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let output_text = edit.text(output).to_owned();
    let same_input = value.name == output && matches!(value.bound, Bound::Input);
    // The node that binds the output gives it already: the wire is there, which only `replace` passes, as for an input
    // (commands.md 6.7, `wire.occupied`). A same-named input still needs a binding such as `err = err` (R-2).
    if value.name == output && !same_input {
        if !replace {
            return Err(EditError::new(
                "wire.occupied",
                format!("the output `{output_text}` is already given by its node: pass `replace` to replace it"),
            )
            .of("to"));
        }
        return Ok(());
    }
    let mut bound = value.bound.clone();
    // What the output holds already.
    if let Some((index, held)) = alias_of(edit, &function, &output_text) {
        if !replace {
            let what = edit.text(held).to_owned();
            return Err(
                EditError::new("wire.occupied", format!("the output `{output_text}` already gets `{what}`: pass `replace` to replace it")).of("to")
            );
        }
        if same_input && held == output {
            return Ok(());
        }
        refuse_a_reader(edit, judge, &function, value, output)?;
        edit.body_function_mut()?.body.statements.remove(index);
        // The lines behind it move up, that of the value too.
        if let Bound::Line(loc, _) = &mut bound
            && loc.body.is_empty()
            && loc.index > index
        {
            loc.index -= 1;
        }
    } else if let Some(bound) = bound_by_name(edit, &function, &output_text) {
        if !replace {
            return Err(EditError::new(
                "wire.occupied",
                format!("the output `{output_text}` is already given by its node: pass `replace` to replace it"),
            )
            .of("to"));
        }
        // The old node takes back the name that inserting it would have given (2.4).
        let back = node_name_of(edit, judge, &function, &bound, &taken_for_a_value(edit, judge));
        let back_name = edit.intern(&back);
        rename(edit, judge, &bound, back_name)?;
        edited.renamed.push(Renamed { file: edit.path.clone(), from: output_text.clone(), to: back });
    } else {
        refuse_a_reader(edit, judge, &function, value, output)?;
    }
    let function = edit.body_function()?.clone();
    let value = scope::values(&function).into_iter().find(|other| other.name == value.name && other.bound == bound).unwrap_or_else(|| value.clone());
    let is_input = |name: Name| function.signature.params.iter().any(|param| param.name == name);
    let other_output = function.signature.outputs.iter().any(|other| other.name == value.name);
    // An open wire from the value would start at the input (spec 11).
    let has_readers = !crate::delete::readers(edit, judge, &function, &value, &[]).is_empty() || crate::open::leaves(edit, value.name);
    let line_of_body = matches!(&value.bound, Bound::Line(loc, _) if loc.body.is_empty());
    // A body inside that binds the name of the output for itself would read its own value instead (R-3).
    let hidden = scope::values(&function).iter().any(|other| other.name == output);
    let fold = line_of_body && !other_output && !hidden && !(is_input(output) && has_readers);
    if fold {
        rename(edit, judge, &value, output)?;
        edited.renamed.push(Renamed { file: edit.path.clone(), from: edit.text(value.name).to_owned(), to: output_text });
    } else {
        let id = edit.id();
        let path_id = edit.id();
        let line = Statement {
            id,
            comments: labcraft_graph::Attached::default(),
            label: None,
            kind: StatementKind::Binding {
                targets: Box::new([Target::Name(edit.id(), output)]),
                value: Rhs::Operand(Operand::Path(Path { id: path_id, first: value.name, rest: Box::new([]) })),
            },
        };
        edit.body_function_mut()?.body.statements.push(line);
    }
    Ok(())
}

/// `wire.cycle` when the line of `value` reads `output` back, which `value` is to give (R-2, spec 5.2). The name of an input reads the input.
fn refuse_a_reader(edit: &Edit, judge: &dyn Judge, function: &Function, value: &Value, output: Name) -> Result<(), EditError> {
    let Bound::Line(loc, _) = &value.bound else { return Ok(()) };
    let given = Value { name: output, ..value.clone() };
    if function.signature.params.iter().any(|param| param.name == output)
        || !crate::delete::readers(edit, judge, function, &given, &[]).iter().any(|reader| crate::delete::inside(reader.loc(), loc))
    {
        return Ok(());
    }
    let (from, output) = (edit.text(value.name), edit.text(output));
    Err(EditError::new(
        "wire.cycle",
        format!("a wire from `{from}` to the output `{output}` would close a cycle: `{from}` reads `{output}` (spec 5.2)"),
    )
    .of("to"))
}

/// The wire of a value to an output of the function: `o = v`, which unwiring takes out, or a node bound by the name of
/// the output, which unwiring gives back the name that inserting it would have given (2.4).
fn from_output(edit: &Edit, function: &Function, from: &str, output: &str) -> Result<Found, EditError> {
    let no_wire = || EditError::new("edit.unknown", format!("no wire `{from} -> {output}` in this function")).of("wire");
    if !is_output(edit, function, output) {
        return Err(EditError::new("edit.unknown", format!("`{output}` is no output of this function")).of("wire"));
    }
    if let Some((index, held)) = alias_of(edit, function, output) {
        if edit.text(held) != from {
            return Err(no_wire());
        }
        return Ok(Found::Alias(index));
    }
    if from != output {
        return Err(no_wire());
    }
    let Some(value) = bound_by_name(edit, function, output) else { return Err(no_wire()) };
    Ok(Found::Bound { output: output.to_owned(), value })
}

/// Removes an explicit `wire #<label> -> <loop>.<carry>` entry when the labelled node at `loc` stops binding `next carry`.
pub(crate) fn forget_next_label(edit: &mut Edit, function: &Function, loc: &Loc, outer: &Loc, carry: Name) {
    let Some(label) = scope::statement(function, loc).and_then(|statement| statement.label) else { return };
    let Some((node, is_label)) = scope::statement(function, outer).and_then(statement_node) else { return };
    let carry_text = edit.text(carry).to_owned();
    let terminal = Some(crate::refs::entry_of(edit, &carry_text));
    let Some(layout) = &mut edit.file.layout else { return };
    let before = layout.items.len();
    layout.items.retain(|item| {
        !matches!(
            &item.kind,
            LayoutKind::Wire { from, to, .. }
                if from.node.is_label
                    && from.node.name == label.name
                    && to.node.name == node
                    && to.node.is_label == is_label
                    && to.terminal == terminal
        )
    });
    if layout.items.len() != before {
        crate::layout::drop_empty(edit);
    }
}

/// Removes the entries of `layout` for the wire of `value` to a node: the one that names the input, and the one that
/// names none, or the selector by its place, when the value no longer reaches the node, the `until`, the `collect`, the `last` and
/// the `next` of a loop included, whose wires end at the loop (spec 11).
pub(crate) fn forget_wire(edit: &mut Edit, judge: &dyn Judge, value: Name, node: Option<(Name, bool)>, input: Option<&str>) {
    let Some((node, is_label)) = node else { return };
    // Read once, as the file reads the end of an entry.
    let input = input.map(|text| crate::refs::entry_of(edit, text));
    let is_node = |statement: &Statement| statement_node(statement) == Some((node, is_label));
    let mut selects = false;
    let still_reaches = edit.function().is_some_and(|function| {
        scope::all(function).into_iter().any(|loc| {
            scope::statement(function, &loc).is_some_and(|statement| {
                let ends_at_the_loop = match &statement.kind {
                    StatementKind::Gather(..) | StatementKind::Until(_) => true,
                    StatementKind::Binding { targets, .. } => targets.iter().any(|target| matches!(target, Target::Next(..))),
                    StatementKind::Call(_) => false,
                };
                let here = is_node(statement);
                selects |= here && operand(statement, Slot::Selector).is_some();
                (here || (ends_at_the_loop && loop_of(&loc).ok().and_then(|outer| scope::statement(function, &outer)).is_some_and(is_node)))
                    && (!value_slots(edit, judge, statement, &loc, |name, _| name == value).is_empty() || after_holds(statement, value, false))
            })
        })
    });
    let Some(layout) = &mut edit.file.layout else { return };
    layout.items.retain(|item| match &item.kind {
        LayoutKind::Wire { from, to, .. } => {
            let this = from.node.name == value && to.node.name == node && to.node.is_label == is_label;
            let named_input = to.terminal.is_some() && to.terminal == input;
            let unnamed = to.terminal.is_none() || (selects && to.terminal == Some(Terminal::Place(0)));
            !(this && (named_input || (unnamed && !still_reaches)))
        }
        LayoutKind::Node { .. }
        | LayoutKind::OpenWire { .. }
        | LayoutKind::Frame { .. }
        | LayoutKind::Terminal { .. }
        | LayoutKind::Notch { .. }
        | LayoutKind::Output { .. }
        | LayoutKind::Element { .. }
        | LayoutKind::Container { .. } => true,
    });
}

/// The arguments of the call at `loc`.
pub(crate) fn call_args<'e>(edit: &'e mut Edit, loc: &Loc) -> Result<&'e mut Box<[Arg]>, EditError> {
    let function = edit.body_function_mut()?;
    scope::statement_mut(function, loc).and_then(crate::places::args_mut).ok_or_else(|| EditError::internal("a call that went"))
}

/// Adds the argument of a parameter that the call does not give. Positional arguments come first (R-11): the value goes
/// in its position when every parameter before it is given by position, by name otherwise. A value of a variadic parameter
/// is positional: the parameters before it are given by position first, a hole where nothing feeds them (9.1).
pub(crate) fn add_arg(edit: &mut Edit, loc: &Loc, callable: &Callable, param: usize, variadic: bool, operand: Operand) -> Result<(), EditError> {
    place_arg(edit, loc, callable, param, variadic, false, operand)
}

/// [`add_arg`], and with `by_position`, the value goes in its position whatever gives the parameters before it, as a value of
/// a variadic parameter goes: the unit of `core.with_unit(raw, [V])`, which the text writes there (`node.set_unit`).
pub(crate) fn place_arg(
    edit: &mut Edit,
    loc: &Loc,
    callable: &Callable,
    param: usize,
    variadic: bool,
    by_position: bool,
    operand: Operand,
) -> Result<(), EditError> {
    let names: Vec<Name> = callable.inputs.iter().map(|input| edit.intern(&input.name)).collect();
    let mut ids = Vec::with_capacity(param + 2);
    for _ in 0..=param + 1 {
        ids.push(edit.id());
    }
    let args = call_args(edit, loc)?;
    let mut list = std::mem::take(args).into_vec();
    let positional = list.iter().take_while(|arg| matches!(arg, Arg::Value { name: None, .. })).count();
    let value_id = ids.pop().unwrap_or_else(|| labcraft_graph_id_fallback(&list));
    let named_only = callable.inputs.get(param).is_some_and(|input| input.named_only);
    if variadic || ((by_position || positional == param) && !named_only) {
        let target = if variadic { callable.inputs.iter().position(|input| input.variadic).unwrap_or(param) } else { param };
        // The parameters before it, by position: a named argument moves to its place, a hole fills the others.
        let mut head: Vec<Arg> = list.drain(..positional).collect();
        for (index, name) in names.iter().enumerate().take(target).skip(positional) {
            let named = list.iter().position(|arg| matches!(arg, Arg::Value { name: Some(given), .. } if given == name));
            let moved = match named {
                Some(at) => match list.remove(at) {
                    Arg::Value { id, value, .. } => Arg::Value { id, name: None, value },
                    other => other,
                },
                None => {
                    let id = ids.get(index).copied().unwrap_or(value_id);
                    Arg::Value { id, name: None, value: Operand::Hole(id) }
                }
            };
            head.push(moved);
        }
        head.push(Arg::Value { id: value_id, name: None, value: operand });
        head.extend(list);
        list = head;
    } else {
        let name = names.get(param).copied().ok_or_else(|| EditError::internal("a parameter past the signature"))?;
        list.push(Arg::Value { id: value_id, name: Some(name), value: operand });
    }
    *args = list.into_boxed_slice();
    Ok(())
}

fn labcraft_graph_id_fallback(list: &[Arg]) -> labcraft_graph::Id {
    list.first().map(crate::places::arg_id).unwrap_or_else(|| {
        labcraft_graph::SourceMap::default().add(labcraft_types::Span {
            start: labcraft_types::Position { line: 1, column: 1 },
            end: labcraft_types::Position { line: 1, column: 1 },
        })
    })
}

/// The body that a reader at this end sees from.
fn reader_body(function: &Function, end: &End) -> BodyPath {
    match end {
        End::Slot(loc, slot) => scope::statement(function, loc)
            .and_then(|statement| slots(statement, loc).into_iter().find(|(found, _)| found == slot).map(|(_, seen_in)| seen_in))
            .unwrap_or_else(|| loc.body.clone()),
        End::NewArg { loc, .. } | End::After(loc) | End::Hole(loc) | End::Field { loc, .. } | End::NextBound { loc, .. } => loc.body.clone(),
        End::Next { loc, .. } => loc.sub(0),
        End::NewYield { loc, arm } => loc.sub(*arm),
        End::Output(_) => Vec::new(),
    }
}

/// What the end of a wire names; `arm`, the arm of a `yield`.
pub(crate) fn resolve_end(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    name: &InputName,
    from: Option<&str>,
    arm: Option<&str>,
) -> Result<End, EditError> {
    if let (Some(arm), InputName::Node(node_name, part)) = (arm, name) {
        return yield_end(edit, function, node_name, part, arm, from.is_some());
    }
    if arm.is_some() {
        return Err(EditError::invalid("arm", "`arm` names the arm of a `yield`: `to` names then the output of its structure"));
    }
    let (node_name, part) = match name {
        InputName::Output(text) => {
            let output = function.signature.outputs.iter().find(|output| edit.text(output.name) == text.as_str());
            return match output {
                Some(output) => Ok(End::Output(output.name)),
                None => Err(EditError::new("edit.unknown", format!("`{text}` is no output of this function")).of("to")),
            };
        }
        InputName::Node(node_name, part) => (node_name, part),
    };
    // A bare name that is an output: the output, unless a node of that name is where the value goes (spec 11).
    if !node_name.is_label && *part == Part::Alone && is_output(edit, function, &node_name.text) {
        let nodes = crate::refs::find_nodes(edit, function, node_name);
        if nodes.is_empty() || from == Some(node_name.text.as_str()) {
            let output = function.signature.outputs.iter().find(|output| edit.text(output.name) == node_name.text);
            if let Some(output) = output {
                return Ok(End::Output(output.name));
            }
        }
    }
    // A `collect` or a `last`, by the output of the loop that it gives, or by its line (9.2).
    if *part == Part::Alone {
        let found = gathers(edit, function, node_name);
        if !found.is_empty() {
            return alone(edit, judge, function, (node_name, from.is_some()), found);
        }
    }
    node_end(edit, judge, function, node_name, part, node(edit, function, node_name, "to")?)
}

/// The one `collect` or `last` of `found`, which `name` names, unless the name is also that of a node which takes a wire by its name alone
/// (9.2, "Names that fail"), a hole that it fills included (`wire`): each of them has a line that names it.
fn alone(edit: &Edit, judge: &dyn Judge, function: &Function, (name, wire): (&NodeName, bool), mut found: Vec<Loc>) -> Result<End, EditError> {
    let loops = found.iter().map(loop_of).collect::<Result<Vec<Loc>, EditError>>()?;
    let takes_it =
        |loc: &Loc| node_end(edit, judge, function, name, &Part::Alone, loc.clone()).is_ok() || (wire && crate::fill::is_a_named_hole(function, loc));
    let nodes = crate::refs::find_nodes(edit, function, name).into_iter().filter(|loc| !loops.contains(loc) && takes_it(loc));
    found.extend(nodes);
    if let [one] = found.as_slice() {
        return Ok(End::Slot(one.clone(), Slot::Collect));
    }
    let mut lines: Vec<Option<u32>> = found.iter().map(|loc| edit.lines.get(loc).copied()).collect();
    lines.sort_unstable();
    let expected = lines.into_iter().map(|line| line.map_or_else(|| name.shown(), |line| format!("@{line}"))).collect();
    let message = format!("`{}` names {} inputs, one of them by the output of its loop: name the one meant by its line", name.shown(), found.len());
    Err(EditError::new("edit.ambiguous", message).of("to").expecting(expected))
}

/// The input `part` of the node at `loc`, which `node_name` names.
fn node_end(edit: &Edit, judge: &dyn Judge, function: &Function, node_name: &NodeName, part: &Part, loc: Loc) -> Result<End, EditError> {
    let statement = scope::statement(function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let unknown = |what: &str, known: Vec<String>| {
        EditError::new("edit.unknown", format!("`{}` has no input {what}", node_name.shown())).of("to").expecting(known)
    };
    if let Part::Next(carry) = part {
        return next_end(edit, function, &loc, carry).ok_or_else(|| unknown(&format!("`next.{carry}`: it has no carry `{carry}`"), Vec::new()));
    }
    if let Part::Name(input) = part
        && input == "after"
    {
        return match args(statement) {
            Some(_) => Ok(End::After(loc)),
            None => Err(unknown("`after`: only a call has one", Vec::new())),
        };
    }
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => {
            if let Part::Name(input) = part
                && edit_node_text(edit, call) == FORMAT
                && input != "template"
                && let Some(field) = format_field(edit, judge, &loc, call, input)
            {
                return Ok(field);
            }
            let callable = callee(edit, judge, statement);
            call_end(edit, &loc, call, callable.as_ref(), part, &unknown)
        }
        StatementKind::Binding { value: Rhs::Struct(construction), .. } => {
            let fields: Vec<String> = construction.fields.iter().map(|field| edit.text(field.name).to_owned()).collect();
            let index = match part {
                Part::Name(input) => fields.iter().position(|field| field == input),
                Part::Alone if fields.len() == 1 => Some(0),
                _ => None,
            };
            index.map(|index| End::Slot(loc.clone(), Slot::Field(index))).ok_or_else(|| unknown("of that name", fields))
        }
        StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. } => match part {
            Part::Index(index) if *index < values.len() => Ok(End::Slot(loc.clone(), Slot::Element(*index))),
            Part::Alone if values.len() == 1 => Ok(End::Slot(loc.clone(), Slot::Element(0))),
            _ => Err(unknown("of that place", (0..values.len()).map(|index| format!("{}.{index}", node_name.shown())).collect())),
        },
        StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_), .. } => match part {
            Part::Alone | Part::Index(0) => Ok(End::Slot(loc.clone(), Slot::Selector)),
            _ => Err(unknown("of that name: a `yield` is named by the output of its structure, with `arm`", Vec::new())),
        },
        // The duration of its `timeout` arm, `h.timeout` (9.2); a source is a name of its arm, which `structure.set_patterns`
        // changes, and a `yield` is named by the output of the structure, with `arm`.
        StatementKind::Binding { value: Rhs::Events(events), .. } => {
            let timeout = events.arms.iter().position(|each| matches!(each.pattern, labcraft_graph::Pattern::Timeout { .. }));
            match part {
                Part::Source(_) => Err(source_wire("to")),
                Part::Name(input) if input == "timeout" => timeout
                    .map(|arm| End::Slot(loc.clone(), Slot::Duration(arm)))
                    .ok_or_else(|| unknown("`timeout`: it has no `timeout` arm", Vec::new())),
                _ => Err(unknown(
                    "of that name: the duration of its `timeout` arm is `timeout`, a notifier `source.` and its name, and a `yield` is named by the output of the structure, with `arm`",
                    timeout.map(|_| format!("{}.timeout", node_name.shown())).into_iter().collect(),
                )),
            }
        }
        StatementKind::Binding { value: Rhs::For(each), .. } => {
            // Its `until`, from 0.7.0, as that of a `loop`: by the `for` alone when it has one, or by `k.until`.
            let until = each.body.statements.iter().position(|line| matches!(line.kind, StatementKind::Until(_)));
            match (part, until) {
                (Part::Alone, Some(index)) => return Ok(End::Slot(Loc { body: loc.sub(0), index }, Slot::Until)),
                (Part::Name(input), _) if input == "until" => {
                    return until
                        .map(|index| End::Slot(Loc { body: loc.sub(0), index }, Slot::Until))
                        .ok_or_else(|| unknown("`until`: its body has none", Vec::new()));
                }
                _ => {}
            }
            let (input, place) = match part {
                Part::Name(input) => (input, None),
                Part::Variadic(input, place) => (input, Some(*place)),
                _ => return Err(unknown("of that name", Vec::new())),
            };
            let (index, clause) = each
                .clauses
                .iter()
                .enumerate()
                .find(|(_, clause)| clause_name(edit, clause) == *input)
                .ok_or_else(|| unknown("of that name", Vec::new()))?;
            let slot = match (&clause.kind, place) {
                (labcraft_graph::ClauseKind::Carry(_), None) => Slot::Init(index),
                (labcraft_graph::ClauseKind::In(_), None) => Slot::Source(index),
                // The bounds of a range, by their places (9.2).
                (labcraft_graph::ClauseKind::In(clause), Some(place)) if clause.end.is_some() => [Slot::Source(index), Slot::End(index)]
                    .into_iter()
                    .find(|slot| bound_place(statement, *slot) == Some(place))
                    .ok_or_else(|| {
                        let bounds = (0..2).map(|place| format!("{}.{input}.{place}", node_name.shown())).collect();
                        unknown("of that place: a range has a start, at 0, and an end, at 1", bounds)
                    })?,
                (_, Some(_)) => return Err(unknown("of that place: in a `for`, only the bounds of a range have one", Vec::new())),
            };
            Ok(End::Slot(loc.clone(), slot))
        }
        StatementKind::Binding { value: Rhs::Loop(repeat), .. } => {
            // `n.until` names it too: `until` is a keyword, so no carry bears that name.
            if *part == Part::Alone || *part == Part::Name("until".to_owned()) {
                // The loop alone names its only input without a name: its `until`.
                let until = repeat.body.statements.iter().position(|line| matches!(line.kind, StatementKind::Until(_)));
                return until
                    .map(|index| End::Slot(Loc { body: loc.sub(0), index }, Slot::Until))
                    .ok_or_else(|| unknown("`until`: its body has none", Vec::new()));
            }
            let Part::Name(input) = part else { return Err(unknown("of that name", Vec::new())) };
            repeat
                .clauses
                .iter()
                .enumerate()
                .find_map(|(index, clause)| match &clause.kind {
                    labcraft_graph::ClauseKind::Carry(carry) if edit.text(carry.name) == input => Some(End::Slot(loc.clone(), Slot::Init(index))),
                    _ => None,
                })
                .ok_or_else(|| unknown("of that name", Vec::new()))
        }
        StatementKind::Binding { value: Rhs::Operand(_), .. } => Err(unknown("a wire can reach: it names a value or a constant", Vec::new())),
        StatementKind::Gather(_, _) | StatementKind::Until(_) => Err(unknown(
            "of that name: a `collect` or a `last` is named by the output of its loop or by its line, an `until` by the loop",
            Vec::new(),
        )),
    }
}

/// Whether a loop body has an `until`: a `loop` always, a `for` from 0.7.0 (spec 6.2).
fn has_until(body: &labcraft_graph::Body) -> bool {
    body.statements.iter().any(|line| matches!(line.kind, StatementKind::Until(_)))
}

/// The structures of the function that bind `name` among their outputs, with its place there.
fn structures_giving(edit: &Edit, function: &Function, name: &str) -> Vec<(Loc, usize)> {
    let Some(wanted) = edit.names.find(name) else { return Vec::new() };
    let mut found = Vec::new();
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let StatementKind::Binding { targets, value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) | Rhs::For(_) | Rhs::Loop(_) } = &statement.kind
        else {
            continue;
        };
        if let Some(index) = targets.iter().position(|target| matches!(target, Target::Name(_, found) if *found == wanted)) {
            found.push((loc, index));
        }
    }
    found
}

/// The `yield` of `arm` that gives the output named of a `match` or a `handle`: `verdict` with `arm` `true` (9.2).
/// For a wire (`wiring`), the `yield` of a structure that gives nothing is the output that the wire adds.
fn yield_end(edit: &Edit, function: &Function, node_name: &NodeName, part: &Part, arm: &str, wiring: bool) -> Result<End, EditError> {
    if *part != Part::Alone {
        return Err(EditError::invalid("to", "a `yield` is named by the output of its structure (`verdict`), with `arm`"));
    }
    let giving = if node_name.is_label || node_name.line.is_some() {
        Vec::new()
    } else {
        structures_giving(edit, function, &node_name.text)
            .into_iter()
            .filter(|(loc, _)| {
                scope::statement(function, loc).is_some_and(|statement| {
                    matches!(statement.kind, StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_), .. })
                })
            })
            .collect()
    };
    let (loc, index) = match giving.as_slice() {
        [one] => one.clone(),
        [] => (node(edit, function, node_name, "to")?, 0),
        _ => {
            return Err(EditError::new("edit.ambiguous", format!("`{}` is an output of several structures", node_name.shown())).of("to"));
        }
    };
    let statement = scope::statement(function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let StatementKind::Binding { value: armed @ (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_)), .. } = &statement.kind else {
        return Err(EditError::invalid("arm", format!("`{}` is not a `match`, a `handle` nor an `events`: it has no arm", node_name.shown())));
    };
    let Some(rank) = crate::frame::arm_index(edit, armed.arms(), arm) else {
        return Err(EditError::new("edit.unknown", format!("`{}` has no arm `{}`", node_name.shown(), crate::cut(arm)))
            .of("arm")
            .expecting(crate::frame::arm_names(edit, armed.arms())));
    };
    let gives = armed.arms().get(rank).is_some_and(|found| found.yields.values.len() > index);
    if wiring && armed.gives_nothing() {
        return Ok(End::NewYield { loc, arm: rank });
    }
    if !gives {
        return Err(EditError::invalid(
            "to",
            format!(
                "`{}` gives nothing: a constant has no output to go to; a wire from inside one of its arms, to this `yield` or to outside, adds one",
                node_name.shown()
            ),
        ));
    }
    Ok(End::Slot(loc, Slot::Yield { arm: rank, index }))
}

/// The `collect` and `last` lines that `name` names (9.2): by the output of their loop, by the line where one starts, or by its place among
/// those of its loop, `n@0`, as `layout::label_lines` names it for the commands of a batch.
fn gathers(edit: &Edit, function: &Function, name: &NodeName) -> Vec<Loc> {
    if let Some(line) = name.line {
        return gather_on(edit, function, line).into_iter().collect();
    }
    if let Some((holder, place)) = name.text.split_once('@') {
        let holder = NodeName { text: holder.to_owned(), ..name.clone() };
        let loops = crate::refs::find_nodes(edit, function, &holder);
        let one = loops.iter().find(|loc| crate::refs::designates(edit, function, &holder, loc));
        let found = one.zip(place.parse::<usize>().ok()).and_then(|(loc, place)| gathers_of(function, loc).into_iter().nth(place));
        return found.into_iter().collect();
    }
    // A `collect` or a `last` whose output is also an output of the function is named by it no more (9.2): that name names the
    // output, or the `until` of its loop.
    if name.is_label || is_output(edit, function, &name.text) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (loc, index) in structures_giving(edit, function, &name.text) {
        // `n` alone names the `collect` or the `last` whose output is `n`, before the `until` of `n` (9.2, decision of the owner,
        // 2026-12-08): `n.until` names that one.
        let clauses = match scope::statement(function, &loc).map(|line| &line.kind) {
            Some(StatementKind::Binding { value: Rhs::For(each), .. }) => &each.clauses,
            Some(StatementKind::Binding { value: Rhs::Loop(repeat), .. }) => &repeat.clauses,
            _ => continue,
        };
        // The outputs of a loop: its carries, then its `collect`, in order (spec 6.2).
        let carries = clauses.iter().filter(|clause| matches!(clause.kind, labcraft_graph::ClauseKind::Carry(_))).count();
        found.extend(index.checked_sub(carries).and_then(|rank| gathers_of(function, &loc).into_iter().nth(rank)));
    }
    found
}

/// The `collect` or the `last` that starts on `line` of the file; none on the line of a node, which `@N` names.
pub(crate) fn gather_on(edit: &Edit, function: &Function, line: u32) -> Option<Loc> {
    let name = NodeName { text: format!("@{line}"), is_label: false, line: Some(line) };
    if !crate::refs::find_nodes(edit, function, &name).is_empty() {
        return None;
    }
    edit.lines.iter().filter(|(loc, at)| **at == line && is_gather(function, loc)).map(|(loc, _)| loc).min().cloned()
}

/// Whether the line at `loc` is a `collect` or a `last`.
pub(crate) fn is_gather(function: &Function, loc: &Loc) -> bool {
    scope::statement(function, loc).is_some_and(|line| matches!(line.kind, StatementKind::Gather(_, _)))
}

/// The `collect` and `last` lines of the loop at `loc`, in order; none for another node.
pub(crate) fn gathers_of(function: &Function, loc: &Loc) -> Vec<Loc> {
    let body = match scope::statement(function, loc).map(|line| &line.kind) {
        Some(StatementKind::Binding { value: Rhs::For(each), .. }) => &each.body,
        Some(StatementKind::Binding { value: Rhs::Loop(repeat), .. }) => &repeat.body,
        _ => return Vec::new(),
    };
    (0..body.statements.len()).map(|index| Loc { body: loc.sub(0), index }).filter(|line| is_gather(function, line)).collect()
}

/// The `next` of the carry `carry` of the loop at `loc`: the line `next carry = value` that sets it, or the place for one.
fn next_end(edit: &Edit, function: &Function, loc: &Loc, carry: &str) -> Option<End> {
    let statement = scope::statement(function, loc)?;
    let (clauses, body) = match &statement.kind {
        StatementKind::Binding { value: Rhs::For(each), .. } => (&each.clauses, &each.body),
        StatementKind::Binding { value: Rhs::Loop(repeat), .. } => (&repeat.clauses, &repeat.body),
        _ => return None,
    };
    let name = edit.names.find(carry)?;
    clauses.iter().find(|clause| matches!(&clause.kind, labcraft_graph::ClauseKind::Carry(found) if found.name == name))?;
    let sets = |line: &Statement| match &line.kind {
        StatementKind::Binding { targets, .. } => targets.iter().any(|target| matches!(target, Target::Next(_, found) if *found == name)),
        _ => false,
    };
    match body.statements.iter().position(sets) {
        Some(index) => {
            let at = Loc { body: loc.sub(0), index };
            let line = body.statements.get(index)?;
            match &line.kind {
                // `next x = v`: its operand is the place.
                StatementKind::Binding { targets, value: Rhs::Operand(_) } if targets.len() == 1 => Some(End::Slot(at, Slot::Value)),
                // A node binds it: the wire is there, and `replace` takes it.
                _ => Some(End::NextBound { loc: at, carry: name }),
            }
        }
        None => Some(End::Next { loc: loc.clone(), carry: name }),
    }
}

/// The end of a wire on a call: a parameter, a value of a variadic one, a value of a variant.
fn call_end(
    edit: &Edit,
    loc: &Loc,
    call: &labcraft_graph::Call,
    callable: Option<&Callable>,
    part: &Part,
    unknown: &dyn Fn(&str, Vec<String>) -> EditError,
) -> Result<End, EditError> {
    let positional: Vec<usize> =
        call.args.iter().enumerate().filter(|(_, arg)| matches!(arg, Arg::Value { name: None, .. })).map(|(index, _)| index).collect();
    // An argument that the text gives by a name, whether the callee has it or not.
    let named = |input: &str| {
        let at = call.args.iter().position(|arg| matches!(arg, Arg::Value { name: Some(name), .. } if edit.text(*name) == input));
        at.map(|index| End::Slot(loc.clone(), Slot::Arg(index)))
    };
    let Some(callable) = callable else {
        // An unknown callee: only what the text holds already.
        return match part {
            Part::Name(input) => named(input).ok_or_else(|| unknown("of that name", Vec::new())),
            Part::Index(index) => positional
                .get(*index)
                .map(|index| End::Slot(loc.clone(), Slot::Arg(*index)))
                .ok_or_else(|| unknown("of that place: nothing says what an unknown function takes", Vec::new())),
            _ => Err(unknown("that the check knows", Vec::new())),
        };
    };
    let inputs: Vec<String> = callable.inputs.iter().map(|input| input.name.clone()).collect();
    if callable.kind == Kind::Variant {
        if let Part::Name(input) = part
            && let Some(end) = named(input)
        {
            return Ok(end);
        }
        let index = match part {
            Part::Index(index) => Some(*index),
            Part::Alone if callable.inputs.len() == 1 => Some(0),
            _ => None,
        };
        return match index.and_then(|index| positional.get(index)) {
            Some(arg) => Ok(End::Slot(loc.clone(), Slot::Arg(*arg))),
            None => Err(unknown("of that place: a value of a variant is numbered from 0", Vec::new())),
        };
    }
    let param = match part {
        Part::Name(input) => inputs.iter().position(|name| name == input),
        Part::Alone if callable.inputs.len() == 1 => Some(0),
        Part::Alone => {
            return Err(EditError::new("edit.ambiguous", "the node has several inputs: name one".to_owned())
                .of("to")
                .expecting(inputs.iter().map(|input| format!("{}.{input}", edit_node_text(edit, call))).collect()));
        }
        Part::Variadic(name, _) => inputs.iter().position(|input| input == name),
        Part::Index(_) | Part::Next(_) | Part::Source(_) => None,
    };
    let Some(param) = param else {
        // One that the callee does not have, which can still be taken out.
        let given = if let Part::Name(input) = part { named(input) } else { None };
        return given.ok_or_else(|| unknown("of that name", inputs));
    };
    let input = callable.inputs.get(param).ok_or_else(|| EditError::internal("a parameter past the signature"))?;
    if input.variadic {
        let Part::Variadic(_, at) = part else {
            return Err(EditError::invalid("to", format!("`{}` is variadic: name a value of it by its place, `….{}.0`", input.name, input.name)));
        };
        let Some(position) = param.checked_add(*at) else {
            return Err(unknown("of that place: the place just after the last value adds one", Vec::new()));
        };
        return match positional.get(position) {
            Some(arg) => Ok(End::Slot(loc.clone(), Slot::Arg(*arg))),
            None if position == positional.len() || (positional.len() <= param && *at == 0) => {
                Ok(End::NewArg { loc: loc.clone(), param, variadic: Some(*at) })
            }
            None => Err(unknown("of that place: the place just after the last value adds one", Vec::new())),
        };
    }
    // Given by name, by position, or not given.
    let param_name = edit.names.find(&input.name);
    if let Some(index) = call.args.iter().position(|arg| matches!(arg, Arg::Value { name: Some(name), .. } if Some(*name) == param_name)) {
        return Ok(End::Slot(loc.clone(), Slot::Arg(index)));
    }
    if !input.named_only
        && let Some(arg) = positional.get(param)
    {
        return Ok(End::Slot(loc.clone(), Slot::Arg(*arg)));
    }
    Ok(End::NewArg { loc: loc.clone(), param, variadic: None })
}

/// The call whose template names its other inputs (spec 5.4).
pub(crate) const FORMAT: &str = "string.format";

/// The template of a `string.format`, as the text writes it: its first argument given by position, or the one named
/// `template`.
pub(crate) fn template_of<'c>(edit: &Edit, call: &'c labcraft_graph::Call) -> Option<(usize, &'c Operand)> {
    call.args.iter().enumerate().find_map(|(index, arg)| match arg {
        Arg::Value { name: None, value, .. } if index == 0 => Some((index, value)),
        Arg::Value { name: Some(name), value, .. } if edit.text(*name) == "template" => Some((index, value)),
        _ => None,
    })
}

/// A field of the template of a `string.format`: the argument that gives it, or the field the call does not give yet.
fn format_field(edit: &Edit, judge: &dyn Judge, loc: &Loc, call: &labcraft_graph::Call, input: &str) -> Option<End> {
    if let Some(index) = call.args.iter().position(|arg| matches!(arg, Arg::Value { name: Some(name), .. } if edit.text(*name) == input)) {
        return Some(End::Slot(loc.clone(), Slot::Arg(index)));
    }
    let Some((_, Operand::Text(_, literal))) = template_of(edit, call) else { return None };
    let fields = judge.template(literal).ok()?;
    fields.iter().any(|field| field == input).then(|| End::Field { loc: loc.clone(), field: input.to_owned() })
}

/// Gives a field of a `string.format` by name, after the other arguments (R-11).
pub(crate) fn add_field(edit: &mut Edit, loc: &Loc, field: &str, operand: Operand) -> Result<(), EditError> {
    let name = edit.intern(field);
    let id = edit.id();
    let args = call_args(edit, loc)?;
    let mut list = std::mem::take(args).into_vec();
    list.push(Arg::Value { id, name: Some(name), value: operand });
    *args = list.into_boxed_slice();
    Ok(())
}

/// The call of a statement when it calls `string.format`.
pub(crate) fn format_call<'s>(edit: &Edit, statement: &'s Statement) -> Option<&'s labcraft_graph::Call> {
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => (edit_node_text(edit, call) == FORMAT).then_some(call),
        _ => None,
    }
}

/// What a call names, as a command writes it: `visa.open`.
pub(crate) fn edit_node_text(edit: &Edit, call: &labcraft_graph::Call) -> String {
    let segments: Vec<&str> = call.callee.segments().map(|segment| edit.text(segment)).collect();
    segments.join(".")
}

/// No value of the function is named `from`, with the nearest names.
pub(crate) fn unknown_value(edit: &Edit, function: &Function, from: &str) -> EditError {
    let known: Vec<String> =
        scope::values(function).iter().map(|value| edit.text(value.name).to_owned()).collect::<BTreeSet<_>>().into_iter().collect();
    EditError::new("edit.unknown", format!("no value is named `{}` in this function", crate::cut(from)))
        .of("from")
        .expecting(crate::refs::nearest(from, &known))
}

/// What the start of a wire names, seen from the body of its reader.
pub(crate) fn resolve_start(
    edit: &mut Edit,
    judge: &dyn Judge,
    function: &Function,
    from: &str,
    reader: &[scope::Step],
    edited: &mut Edited,
) -> Result<Start, EditError> {
    // A label alone is an order wire; `#close.out` is an output of the node of that label.
    if let Some(label) = from.strip_prefix('#')
        && !label.contains('.')
    {
        let name = edit.names.find(label).filter(|name| scope::labels(function).iter().any(|(found, _)| found == name));
        return name.map(Start::Label).ok_or_else(|| EditError::new("edit.unknown", format!("no node is labelled `{from}`")).of("from"));
    }
    if let Some((node_text, output)) = from.split_once('.') {
        // `node.output`: an output of a node by its name in the signature; `_` gets a name (N-14).
        let loc = node(edit, function, &NodeName::parse(node_text), "from")?;
        let statement = scope::statement(function, &loc).cloned().ok_or_else(|| EditError::internal("a node that went"))?;
        let callable = callee(edit, judge, &statement);
        let is_a_call = matches!(&statement.kind, StatementKind::Call(_) | StatementKind::Binding { value: Rhs::Call(_), .. });
        if is_a_call && callable.is_none() {
            return Err(EditError::new("edit.unknown", format!("the outputs of `{node_text}` are not known")).of("from"));
        }
        let Some(index) = place_of_output(edit, callable.as_ref(), &statement, output) else {
            return Err(EditError::new("edit.unknown", format!("`{node_text}` has no output `{output}`"))
                .of("from")
                .expecting(callable.map_or_else(Vec::new, |callable| callable.outputs)));
        };
        let StatementKind::Binding { targets, .. } = &statement.kind else {
            return Err(EditError::new("edit.unknown", format!("`{node_text}` binds none of its outputs")).of("from"));
        };
        let target = targets.get(index).copied();
        let name = match target {
            Some(Target::Name(_, name)) => name,
            Some(Target::Next(_, carry)) if only_passes_a_value_on(function, &statement) => {
                let message = format!("`{node_text}` gives `next {}` a value that another node makes: name that value", edit.text(carry));
                return Err(EditError::new("edit.unknown", message).of("from"));
            }
            Some(Target::Skip(_) | Target::Next(..)) => {
                let base = base_of_output(edit, callable.as_ref(), &statement, index).unwrap_or_else(|| output.to_owned());
                let given = fresh(&base, &taken_for_a_value(edit, judge));
                let name = edit.intern(&given);
                name_output(edit, judge, &loc, index, name)?;
                edited.names.insert("output", given);
                name
            }
            None => return Err(EditError::new("edit.unknown", format!("`{node_text}` writes fewer targets than its outputs")).of("from")),
        };
        let function = edit.body_function()?;
        let value = scope::values(function)
            .into_iter()
            .find(|value| value.name == name && matches!(&value.bound, Bound::Line(at, i) if *at == loc && *i == index))
            .ok_or_else(|| EditError::internal("an output that went"))?;
        if !scope::sees(function, &value, reader) {
            return Err(unseen(function, from, &value, reader));
        }
        return Ok(Start::Value(value));
    }
    let Some(name) = edit.names.find(from) else {
        return Err(unknown_value(edit, function, from));
    };
    let mut candidates: Vec<Value> = scope::values(function).into_iter().filter(|value| value.name == name).collect();
    // Reading a name that is an input and an output reads the input (R-2): the line of the function that binds it binds
    // the output.
    candidates.retain(|value| !scope::binds_the_output_of_an_input(function, value));
    if candidates.is_empty() {
        return Err(unknown_value(edit, function, from));
    }
    let seen: Vec<&Value> = candidates.iter().filter(|value| scope::sees(function, value, reader)).collect();
    match seen.as_slice() {
        [one] => Ok(Start::Value((*one).clone())),
        [] => {
            // Deeper than the reader: out of an arm, or out of a loop.
            let deeper = candidates.iter().find(|value| value.seen_in.len() > reader.len() && value.seen_in.starts_with(reader));
            Err(match deeper.or(candidates.first()) {
                Some(value) => unseen(function, from, value, reader),
                None => EditError::internal("no value to judge"),
            })
        }
        _ => Err(EditError::new("edit.ambiguous", format!("`{from}` names several values that the input sees")).of("from")),
    }
}

/// Whether the line `next x = v` reads a value, or a hole, and so makes none that a wire could start at.
fn only_passes_a_value_on(function: &Function, statement: &Statement) -> bool {
    match &statement.kind {
        StatementKind::Binding { value: Rhs::Operand(Operand::Hole(_)), .. } => true,
        StatementKind::Binding { value: Rhs::Operand(held @ Operand::Path(_)), .. } => crate::constant::reads_a_value(function, held),
        _ => false,
    }
}

/// The output `index` of the node at `loc`, which bound `_` or the `next x` of its loop, binds `name`: `next x = f(a)` becomes `name = f(a)`
/// and a line `next x = name` (commands.md 9.2). The entries of `layout` that name the node by its line follow, and so does the route of the
/// wire to the `next`, which started at the label of the node while its value had no name (spec 11).
fn name_output(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, index: usize, name: Name) -> Result<(), EditError> {
    let statement = scope::statement(edit.body_function()?, loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let (label, before) = (statement.label.map(|label| label.name), scope::line_name(statement));
    let named = crate::fragment::nodes_named(edit, judge, |line| Some(line) == before)?;
    let id = edit.id();
    let Some(StatementKind::Binding { targets, .. }) = scope::statement_mut(edit.body_function_mut()?, loc).map(|statement| &mut statement.kind)
    else {
        return Err(EditError::internal("a node that went"));
    };
    let sets_one = targets.iter().filter(|target| matches!(target, Target::Next(..))).count() == 1;
    let slot = targets.get_mut(index).ok_or_else(|| EditError::internal("an output that went"))?;
    let Target::Next(_, carry) = std::mem::replace(slot, Target::Name(id, name)) else {
        return crate::fragment::follow_names(edit, &named);
    };
    crate::fragment::follow_names(edit, &named)?;
    let holder = loop_of(loc)?;
    let end = scope::statement(edit.body_function()?, &holder).and_then(statement_node);
    if let (Some(label), Some(layout)) = (label, &mut edit.file.layout) {
        for item in &mut layout.items {
            if let LayoutKind::Wire { from, to, .. } = &mut item.kind
                && from.node.is_label
                && from.node.name == label
                && end == Some((to.node.name, to.node.is_label))
                && to.terminal.map_or(sets_one, |terminal| terminal == Terminal::Name(carry))
            {
                (from.node.name, from.node.is_label) = (name, false);
                to.terminal = Some(Terminal::Name(carry));
            }
        }
    }
    let value = Operand::Path(Path { id: edit.id(), first: name, rest: Box::new([]) });
    add_next(edit, &holder, carry, value, Vec::new())
}

/// Why the reader at `reader` does not see `value`: it is inside a loop, up to the body that both see (the reader's own,
/// or the one around a structure that holds the reader), which `through` takes it out of; or in another arm or
/// structure.
fn unseen(function: &Function, from: &str, value: &Value, reader: &[scope::Step]) -> EditError {
    let common = scope::common_depth(&value.seen_in, reader);
    let in_a_loop =
        (common + 1..=value.seen_in.len()).any(|depth| scope::frame(function, value.seen_in.get(..depth).unwrap_or(&[])) == Some(Frame::Loop));
    let message = if in_a_loop {
        format!(
            "`{from}` is inside a loop: pass `through`, `last` (its value at the last iteration), `collect` (an array of its values) or `carry`, to take it out"
        )
    } else {
        format!("`{from}` cannot be seen from there: it is a value of another arm or structure")
    };
    EditError::new("wire.out_of_scope", message).of("from")
}

/// Whether wiring what the statement `made_by` makes into the statement at `reader` closes a cycle (spec 5.2): that
/// statement holds the reader, or depends on it, in its body.
pub(crate) fn closes_a_cycle(function: &Function, made_by: &Loc, reader: &Loc) -> bool {
    closes_a_cycle_with_one(function, made_by, std::slice::from_ref(reader))
}

/// [`closes_a_cycle`] for one of `readers` at least, in one walk.
pub(crate) fn closes_a_cycle_with_one(function: &Function, made_by: &Loc, readers: &[Loc]) -> bool {
    let body_path = &made_by.body;
    let holder = |reader: &Loc| {
        if &reader.body == body_path {
            return Some(reader.index);
        }
        reader.body.get(body_path.len()).filter(|_| reader.body.starts_with(body_path)).map(|step| step.stmt)
    };
    let holders: HashSet<usize> = readers.iter().filter_map(holder).collect();
    !holders.is_empty() && reaches(function, body_path, vec![made_by.index], &holders)
}

/// Whether the statement at `at` reads, deep, what depends on itself in its body (spec 5.2): a structure made around
/// nodes that are not next to each other can read a value that reads one of its outputs.
pub(crate) fn depends_on_itself(function: &Function, at: &Loc) -> bool {
    let Some(body) = scope::body(function, &at.body) else { return false };
    let Some(statement) = body.statements.get(at.index) else { return false };
    let inputs: HashSet<Name> = if at.body.is_empty() { function.signature.params.iter().map(|param| param.name).collect() } else { HashSet::new() };
    let mut reads = Reads::default();
    outer_reads(statement, &mut reads);
    reads.values.retain(|name| !inputs.contains(name));
    // A structure that reads what it binds itself: the source of an arm of an `events`, in it or deeper, that names one of
    // its outputs, which no operand holds (spec 6.5). The name of an input reads the input (R-2).
    let mut sources = HashSet::new();
    deep_sources(statement, &mut sources);
    if scope::targets(statement).into_iter().any(|name| sources.contains(&name) && !inputs.contains(&name)) {
        return true;
    }
    let starts: Vec<usize> = body
        .statements
        .iter()
        .enumerate()
        .filter(|(index, other)| {
            *index != at.index
                && (scope::targets(other).into_iter().any(|name| reads.values.contains(&name))
                    || other.label.is_some_and(|label| reads.labels.contains(&label.name)))
        })
        .map(|(index, _)| index)
        .collect();
    reaches(function, &at.body, starts, &HashSet::from([at.index]))
}

/// Whether a walk from the lines `starts` of a body, through what each reads of the others, deep, reaches one of the
/// lines `holders`.
fn reaches(function: &Function, body_path: &[scope::Step], starts: Vec<usize>, holders: &HashSet<usize>) -> bool {
    let Some(body) = scope::body(function, body_path) else { return false };
    // What each line of the body reads of the others, deep. In the body of the function, reading a name that is an input
    // and an output reads the input: the line `err = …` binds the output (R-2), and no line reads it.
    let inputs: HashSet<Name> =
        if body_path.is_empty() { function.signature.params.iter().map(|param| param.name).collect() } else { HashSet::new() };
    let mut values_by: HashMap<Name, Vec<usize>> = HashMap::new();
    let mut labels_by: HashMap<Name, Vec<usize>> = HashMap::new();
    for (index, statement) in body.statements.iter().enumerate() {
        for name in scope::targets(statement).into_iter().filter(|name| !inputs.contains(name)) {
            values_by.entry(name).or_default().push(index);
        }
        if let Some(label) = statement.label {
            labels_by.entry(label.name).or_default().push(index);
        }
    }
    let mut seen = HashSet::new();
    let mut pending = starts;
    while let Some(index) = pending.pop() {
        if holders.contains(&index) {
            return true;
        }
        if !seen.insert(index) {
            continue;
        }
        let Some(statement) = body.statements.get(index) else { continue };
        let mut reads = Reads::default();
        outer_reads(statement, &mut reads);
        for name in reads.values {
            if let Some(at) = values_by.get(&name) {
                pending.extend(at.iter().copied().filter(|index| !seen.contains(index)));
            }
        }
        for name in reads.labels {
            if let Some(at) = labels_by.get(&name) {
                pending.extend(at.iter().copied().filter(|index| !seen.contains(index)));
            }
        }
    }
    false
}

/// Values and labels a statement reads from outside itself.
#[derive(Default)]
struct Reads {
    values: HashSet<Name>,
    labels: HashSet<Name>,
}

/// Every name that a statement reads, in its sub-bodies too, the labels of its `after:` and the notifiers of an `events`.
pub(crate) fn deep_reads(statement: &Statement) -> Vec<Name> {
    let mut found = Vec::new();
    let loc = Loc { body: Vec::new(), index: 0 };
    for (slot, _) in slots(statement, &loc) {
        if let Some(operand) = operand(statement, slot) {
            names_in(operand, &mut found);
        }
    }
    if let Some(args) = args(statement) {
        for arg in args {
            if let Arg::After { refs, .. } = arg {
                for reference in refs {
                    match reference {
                        OrderRef::Value(operand) => names_in(operand, &mut found),
                        OrderRef::Label(label) => found.push(label.name),
                    }
                }
            }
        }
    }
    // The notifier that an arm of an `events` names is read by the structure, though no operand holds it (spec 6.5).
    if let StatementKind::Binding { value: Rhs::Events(events), .. } = &statement.kind {
        found.extend(sources_of(events));
    }
    for (body, _) in scope::subs(statement) {
        for inner in &body.statements {
            found.extend(deep_reads(inner));
        }
    }
    found
}

/// Every value and label that a statement reads from outside itself, in its sub-bodies too: a value bound in a sub-body
/// or at its head (pattern, `in`, `carry`) hides an outer value of the same name (R-3), and a label hides only a label.
fn outer_reads(statement: &Statement, found: &mut Reads) {
    let subs = scope::subs(statement);
    let mut in_sub: Vec<Vec<Name>> = vec![Vec::new(); subs.len()];
    let mut outer_slots = Vec::new();
    let loc = Loc { body: Vec::new(), index: 0 };
    for (slot, path) in slots(statement, &loc) {
        let Some(operand) = operand(statement, slot) else { continue };
        match path.last().and_then(|step| in_sub.get_mut(step.sub)) {
            Some(bucket) => names_in(operand, bucket),
            None => names_in(operand, &mut outer_slots),
        }
    }
    found.values.extend(outer_slots);
    if let Some(args) = args(statement) {
        for arg in args {
            if let Arg::After { refs, .. } = arg {
                for reference in refs {
                    match reference {
                        OrderRef::Value(operand) => {
                            let mut names = Vec::new();
                            names_in(operand, &mut names);
                            found.values.extend(names);
                        }
                        OrderRef::Label(label) => {
                            found.labels.insert(label.name);
                        }
                    }
                }
            }
        }
    }
    if let StatementKind::Binding { value: Rhs::Events(events), .. } = &statement.kind {
        found.values.extend(sources_of(events));
    }
    for (sub, ((body, _), slot_reads)) in subs.into_iter().zip(in_sub).enumerate() {
        let mut inner = Reads::default();
        inner.values.extend(slot_reads);
        for line in &body.statements {
            outer_reads(line, &mut inner);
        }
        let bound_values: HashSet<Name> = body.statements.iter().flat_map(scope::targets).chain(scope::head_names(statement, sub)).collect();
        let bound_labels: HashSet<Name> = body.statements.iter().filter_map(|line| line.label.map(|label| label.name)).collect();
        found.values.extend(inner.values.into_iter().filter(|name| !bound_values.contains(name)));
        found.labels.extend(inner.labels.into_iter().filter(|name| !bound_labels.contains(name)));
    }
}

/// The names that the arms of an `events` give as their sources: a notifier, or an element of the panel.
fn sources_of(events: &labcraft_graph::Events) -> impl Iterator<Item = Name> + '_ {
    events.arms.iter().filter_map(|arm| match &arm.pattern {
        Pattern::Source { source, .. } => Some(source.first),
        _ => None,
    })
}

/// The sources of the `events` of a statement, in it or deeper, that name a value from outside it, added to `found`: a
/// value bound in a sub-body, or at its head, hides an outer one of the same name (R-3).
fn deep_sources(statement: &Statement, found: &mut HashSet<Name>) {
    if let StatementKind::Binding { value: Rhs::Events(events), .. } = &statement.kind {
        found.extend(sources_of(events));
    }
    for (sub, (body, _)) in scope::subs(statement).into_iter().enumerate() {
        let mut inner = HashSet::new();
        for line in &body.statements {
            deep_sources(line, &mut inner);
        }
        let bound: HashSet<Name> = body.statements.iter().flat_map(scope::targets).chain(scope::head_names(statement, sub)).collect();
        found.extend(inner.into_iter().filter(|name| !bound.contains(name)));
    }
}

pub(crate) fn names_in(operand: &Operand, found: &mut Vec<Name>) {
    match operand {
        Operand::Path(path) => found.push(path.first),
        Operand::Array(_, values) => values.iter().for_each(|value| names_in(value, found)),
        Operand::Bracket(_, unit) => {
            if let labcraft_graph::UnitTerm::Named { name, .. } = &unit.first {
                found.push(*name);
            }
        }
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// A wire of the wrong type is refused (`wire.type_mismatch`), unless it is accepted: it then gives `LC3001` (2.4).
/// `what` says what is written: "a wire from `a` to `b`", "the constant `1 V` on `b`".
pub(crate) fn judge_types(edit: &Edit, judge: &dyn Judge, what: &str, accept_mismatch: bool) -> Result<(), EditError> {
    if accept_mismatch {
        return Ok(());
    }
    let Some(diagnostic) = new_error(edit, judge, TYPE_CODES)? else { return Ok(()) };
    let types = match (&diagnostic.found, &diagnostic.expected) {
        (Some(found), Some(expected)) => format!(": `{found}` where `{expected}` is expected"),
        _ => format!(": {}", diagnostic.message),
    };
    Err(EditError::new("wire.type_mismatch", format!("{what} has the wrong type{types}; pass `accept_mismatch` to write it anyway")).of("to"))
}

/// The first error of one of these codes that the text of `edit` now has and the text before did not, each counted as
/// often as it comes (two of one message are two). The text before is checked only when the text now has one.
pub(crate) fn new_error(edit: &Edit, judge: &dyn Judge, codes: &[Code]) -> Result<Option<Diagnostic>, EditError> {
    let of = |diagnostics: Vec<Diagnostic>| -> Vec<Diagnostic> {
        diagnostics.into_iter().filter(|diagnostic| codes.contains(&diagnostic.code())).collect()
    };
    let now = of(judge.errors(&edit.path, &edit.render()?));
    if now.is_empty() {
        return Ok(None);
    }
    let mut before: Vec<(Code, String)> =
        of(judge.errors(&edit.path, &edit.original)).into_iter().map(|diagnostic| (diagnostic.code(), diagnostic.message)).collect();
    for diagnostic in now {
        match before.iter().position(|(code, message)| *code == diagnostic.code() && *message == diagnostic.message) {
            Some(index) => {
                before.remove(index);
            }
            None => return Ok(Some(diagnostic)),
        }
    }
    Ok(None)
}
