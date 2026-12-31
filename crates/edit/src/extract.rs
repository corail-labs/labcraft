//! `function.extract` (commands.md 9.8): nodes of one frame moved into a new function of the same folder, and a call to
//! it in their place, one step over both files. What the nodes read from outside becomes its inputs, what they give
//! outside its outputs, named as the values, so that nothing outside changes; an error that enters and one that leaves
//! become its `err` (9.6). The call stands where the nodes were, and the nodes keep their places relative to one another.

use std::collections::{BTreeSet, HashSet};

use labcraft_format::{is_name, read};
use labcraft_graph::{Decl, Id, LayoutKind, Rhs, Statement, StatementKind, Terminal};
use labcraft_types::{Limits, Name};

use crate::bindings::{Bindings, elements};
use crate::delete::sources;
use crate::fragment::{self, Becomes, Clipped, Kept, Order};
use crate::layout::{Labelled, Look, designate_new, shown};
use crate::model::Edit;
use crate::names::{fresh, rename_target, rename_where_read, taken_for_a_value};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::surround::{push_entry, type_of};
use crate::wire::depends_on_itself;
use crate::{EditError, Edited, Files, Judge, Kind, Lookup, Point, Renamed, TypeKind, cut};

/// The name of the input and of the output of the error chain (spec 7).
const ERR: &str = "err";

/// A value that crosses the edge of the selection: its index among [`Clipped::bindings`], its name, as the caller has it, and its type as
/// `check` writes it.
struct Crossing {
    id: usize,
    name: Name,
    ty: String,
    error: bool,
}

/// `function.extract`: the caller `path` with a call in place of `nodes`, and the new function `name`, in `new_file`.
pub fn extract(
    files: &Files,
    path: &str,
    nodes: &[String],
    name: &str,
    new_file: &str,
    judge: &dyn Judge,
    limits: &Limits,
) -> Result<Edited, EditError> {
    let Some(text) = files.get(path) else {
        return Err(EditError::new("path.not_found", format!("`{path}` is not a file of the project")).of("file"));
    };
    if !is_name(name) {
        return Err(EditError::new(
            "name.invalid",
            format!("`{}` is not a name for a function: a letter, then letters, digits and `_`, and no reserved word (R-22)", cut(name)),
        )
        .of("name"));
    }
    let mut edit = Edit::read(path, text, limits)?;
    // A text not in canonical form names no node by its line, and the check could not give the types of what crosses:
    // the command reads its canonical form, which it writes anyway (commands.md 9.1).
    if edit.lines.is_empty() && !edit.body_function()?.body.statements.is_empty() {
        let canonical = edit.render()?;
        edit = Edit::read(path, &canonical, limits)?;
    }
    refuse_taken(&edit, judge, path, name)?;
    if nodes.is_empty() {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    }
    let Clipped { mut clip, outer, held, bindings, inside, entering, waited, mut items, leaves, origin, drawn, .. } =
        fragment::clip(&edit, judge, nodes, Becomes::Function)?;
    let function = edit.body_function()?.clone();
    let frame: BodyPath = outer.first().map(|loc| loc.body.clone()).unwrap_or_default();
    refuse_panel(&edit, judge, &function, &held)?;

    // What enters: each value read from outside, with its type.
    let mut inputs: Vec<Crossing> = Vec::new();
    for id in entering {
        if let Some(value) = bindings.values.get(id) {
            inputs.push(crossing(&edit, judge, id, value)?);
        }
    }

    // What leaves: each value that a node selected binds and that is read outside, or that is an output of the function.
    let is_inside = |id: usize| inside.get(id).is_some_and(|inside| *inside);
    let is_made = |id: usize| is_inside(id) && bindings.values.get(id).is_some_and(|value| value.seen_in.len() == frame.len());
    let others: Vec<Loc> = scope::all(&function).into_iter().filter(|loc| !fragment::holds(&outer, loc)).collect();
    let (read_outside, _) = fragment::values_read(&edit, judge, &function, &others, Order::Statements, |name, seen_in| {
        bindings.read(name, seen_in).filter(|id| is_made(*id))
    });
    // A notch outside reads its value too, whether or not something in its structure does (commands.md 9.11).
    let notches = crate::notches::readers(&edit, &function).into_iter().filter(|notch| !fragment::holds(&outer, &notch.loc));
    let entering = notches.filter_map(|notch| bindings.read(notch.name, &notch.loc.body)).filter(|id| is_made(*id));
    let read_outside: HashSet<usize> = read_outside.into_iter().map(|(id, _)| id).chain(entering).collect();
    let mut outputs: Vec<Crossing> = Vec::new();
    for (id, value) in bindings.values.iter().enumerate().filter(|(id, _)| is_made(*id)) {
        let of_function = frame.is_empty() && function.signature.outputs.iter().any(|output| output.name == value.name);
        if of_function || read_outside.contains(&id) {
            outputs.push(crossing(&edit, judge, id, value)?);
        }
    }

    // The error chain: exactly one error in and one out, when no other value of the new function bears `err`, nor a type.
    // It goes last on each side (spec 7).
    let named_err = |id: usize| is_inside(id) && bindings.values.get(id).is_some_and(|value| edit.text(value.name) == ERR);
    let chain = match chain(&edit, judge, &inputs, &outputs, (0..bindings.values.len()).filter(|id| named_err(*id))) {
        Some((entering, leaving)) => {
            let input = inputs.remove(entering);
            inputs.push(input);
            let output = outputs.remove(leaving);
            outputs.push(output);
            true
        }
        None => false,
    };
    let mut edited = Edited::default();
    // The signature first, with the names of the caller: a rename then sees that the name of an input and of an output reads the input (R-2).
    sign(&mut clip, name, &signature(&edit, name, &inputs, &outputs, false))?;
    if chain && let (Some(entering), Some(leaving)) = (inputs.last(), outputs.last()) {
        let reads_it = |name: Name, seen_in: &[Step]| bindings.read(name, seen_in).filter(|id| *id == leaving.id);
        let is_read =
            !fragment::values_read(&edit, judge, &function, &held, Order::Statements, reads_it).0.is_empty() || starts_open(&items, leaving.id);
        let made = bindings.values.get(leaving.id).and_then(|value| made_by(&function, &outer, value));
        let made = made.ok_or_else(|| EditError::internal("the error that leaves went"))?;
        for (from, to) in rename_errors(&mut clip, judge, (entering, leaving), is_read, &made, &mut items)? {
            let (from, to) = (clip.text(from).to_owned(), clip.text(to).to_owned());
            edited.renamed.push(Renamed { file: new_file.to_owned(), from, to });
        }
        sign(&mut clip, name, &signature(&edit, name, &inputs, &outputs, true))?;
    }

    // The `use` lines that the new function needs, and its places.
    clip.file.uses = fragment::needed(&clip, &edit.file.uses)?;
    // A type of the signature can name a library that the caller does not import (`visa.Session` given by `dmm.open`).
    for found in inputs.iter().chain(&outputs) {
        if let Some((library, _)) = found.ty.split_once('.')
            && labcraft_format::is_name(library)
        {
            crate::add::add_use(&mut clip, library);
        }
    }
    // The labels outside that the nodes waited for go to the call.
    fragment::take_out_all(&mut clip, judge, &[], &waited)?;
    fragment::settle_routes(&clip, judge, &mut items, Becomes::Function)?;
    drop_entries_of_outputs(&clip, &mut items)?;
    let bare = clip.render()?;
    let wanted = corner_of(&clip, judge, new_file, &bare);
    match wanted {
        Some(corner) => fragment::shift_items(&mut clip, &mut items, corner)?,
        // Not drawn: what was counted from the corner of the selection is placed automatically.
        None => items.retain(|kept| !kept.in_frame),
    }
    fragment::set_layout(&mut clip, items)?;
    // An array can read there as a wire what was a constant here.
    crate::layout::drop_sizes(&mut clip)?;
    let new_text = clip.render()?;
    if new_text.len() as u64 > limits.max_file_size {
        return Err(EditError::new("file.too_large", format!("`{new_file}` would be over the limit of {} bytes", limits.max_file_size)).of("nodes"));
    }

    // The caller: the call in place of the nodes, their entries of `layout` gone, the call where they were.
    let label = call_label(&edit, &function, &outer, &outputs, name)?;
    let call = call_statement(&mut edit, name, &inputs, &outputs, chain, label.as_deref(), &waited)?;
    // The routes inside go with the nodes to the new function, those that crossed the edge are drawn again (commands.md 9.8).
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !leaves.contains(&item.id));
    }
    let at = outer.first().map(|loc| loc.index).unwrap_or(0);
    {
        let body = scope::body_mut(edit.body_function_mut()?, &frame).ok_or_else(|| EditError::internal("a frame that went"))?;
        for loc in outer.iter().rev() {
            if loc.index < body.statements.len() {
                body.statements.remove(loc.index);
            }
        }
        let at = at.min(body.statements.len());
        body.statements.insert(at, call);
    }
    let call_loc = Loc { body: frame.clone(), index: at };
    if depends_on_itself(edit.body_function()?, &call_loc) {
        return Err(EditError::new(
            "wire.cycle",
            "a node between the nodes selected reads what they make and is read by them: the call would read its own output",
        )
        .of("nodes"));
    }
    let mut labelled = Labelled::default();
    let named = designate_new(&mut edit, &call_loc, &mut labelled)?;
    if drawn {
        push_entry(&mut edit, named, origin, Look::default())?;
    }
    edited.names.insert("function", name.to_owned());
    edited.names.insert("file", new_file.to_owned());
    edited.names.insert("node", shown(&edit, named));
    let caller = crate::keep::finish(edit, text, judge, limits, &edited.renamed)?;
    edited.texts.insert(path.to_owned(), caller);
    edited.texts.insert(new_file.to_owned(), new_text);
    // A body around the call can be in a cycle too: a unit that the nodes leave behind names a line there now.
    crate::cycle::refuse(files, edited, judge, limits)
}

/// Takes out of `items` the `node` entry of each line that gives an output of the new function a constant or an array: such a line, a node
/// where it comes from, is a terminal there (spec 5.1, R-4). An entry inside a structure bears no line ([`Kept::node`]), and stays (R-3).
fn drop_entries_of_outputs(clip: &Edit, items: &mut Vec<Kept>) -> Result<(), EditError> {
    let function = clip.body_function()?;
    let outputs: HashSet<Name> = function.signature.outputs.iter().map(|output| output.name).collect();
    let is_terminal = |line: &&Statement| {
        matches!(&line.kind, StatementKind::Binding { value: Rhs::Operand(_), .. })
            && scope::line_name(line).is_some_and(|name| outputs.contains(&name))
    };
    let terminals: HashSet<Id> = function.body.statements.iter().filter(is_terminal).map(|line| line.id).collect();
    items.retain(|kept| !matches!(kept.item.kind, LayoutKind::Node { .. }) || kept.node.is_none_or(|line| !terminals.contains(&line)));
    Ok(())
}

/// Whether one of these entries is an open wire from the value `id`.
fn starts_open(items: &[Kept], id: usize) -> bool {
    items.iter().any(|kept| kept.start == Some(id) && matches!(kept.item.kind, LayoutKind::OpenWire { .. }))
}

/// Where the new function gives an output, as a value of it, and the line that gives it.
struct Made {
    value: Value,
    line: Id,
}

/// The place of `value`, which a line of the frame of `outer` binds, in the function made of these nodes.
fn made_by(function: &labcraft_graph::Function, outer: &[Loc], value: &Value) -> Option<Made> {
    let Bound::Line(loc, target) = &value.bound else { return None };
    let here = Loc { body: Vec::new(), index: outer.binary_search(loc).ok()? };
    let value = Value { name: value.name, bound: Bound::Line(here, *target), seen_in: Vec::new() };
    Some(Made { value, line: scope::statement(function, loc)?.id })
}

/// In the new function, whose signature has the names of the caller, the error that enters takes the name `err`, with what reads it, and the
/// error that leaves becomes the output `err`: renamed, when nothing reads it, nor an open wire starts at it (`is_read`), else given by a line
/// `err = from`, since a reader of `err` reads the input (R-2). That error then gives up the name `err` for one of its own. The entries follow.
/// Gives what was renamed.
fn rename_errors(
    clip: &mut Edit,
    judge: &dyn Judge,
    (entering, leaving): (&Crossing, &Crossing),
    is_read: bool,
    made: &Made,
    items: &mut [Kept],
) -> Result<Vec<(Name, Name)>, EditError> {
    let err = clip.intern(ERR);
    let own = if !is_read {
        err
    } else if leaving.name != err {
        leaving.name
    } else {
        let own = fresh(ERR, &taken_for_a_value(clip, judge));
        clip.intern(&own)
    };
    let mut renamed = Vec::new();
    if own != leaving.name {
        if is_read {
            rename_reads_of_the_body(clip, judge, (leaving.name, own))?;
        }
        rename_target(clip, &made.value, own)?;
        renamed.push((leaving.name, own));
    }
    if entering.name != err {
        rename_reads_of_the_body(clip, judge, (entering.name, err))?;
        // An input and an output of one name (R-2) take the new one together.
        if !renamed.contains(&(entering.name, err)) {
            renamed.push((entering.name, err));
        }
    }
    if is_read {
        let line = format!("{ERR} = {}\n", clip.text(own));
        let statement = read_statement(clip, &line)?;
        clip.body_function_mut()?.body.statements.push(statement);
    }
    let name_of = |value: Option<usize>| match value? {
        id if id == leaving.id => Some(own),
        id if id == entering.id => Some(err),
        _ => None,
    };
    for kept in items {
        let start = name_of(kept.start);
        // The line that gives the error can have its name, and the output that it gave has it: that output is `err` now.
        let end = |name: &mut Name| {
            if kept.node == Some(made.line) && *name == leaving.name {
                *name = if kept.to_output { err } else { own };
            }
        };
        match &mut kept.item.kind {
            LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } if !node.is_label => end(&mut node.name),
            LayoutKind::Wire { from, to, .. } => {
                if let Some(name) = start {
                    kept.renamed = from.node.name != name;
                    from.node.name = name;
                    if kept.crosses {
                        to.terminal = Some(Terminal::Name(name));
                    }
                }
                if !to.node.is_label {
                    end(&mut to.node.name);
                }
            }
            LayoutKind::OpenWire { from, .. } => *from = start.unwrap_or(*from),
            LayoutKind::Notch { value, .. } if *value == entering.name => *value = err,
            _ => {}
        }
    }
    crate::notches::renamed(clip, entering.name, err);
    Ok(renamed)
}

/// What reads `from`, an input or a line of the body of the function, reads `to`. A value of a structure that hides it keeps its readers (R-3).
fn rename_reads_of_the_body(clip: &mut Edit, judge: &dyn Judge, (from, to): (Name, Name)) -> Result<(), EditError> {
    let bindings = Bindings::of(scope::values(clip.body_function()?));
    let of_the_body = |id: usize| bindings.values.get(id).is_some_and(|value| value.seen_in.is_empty());
    rename_where_read(clip, judge, (from, to), true, |seen_in| bindings.read(from, seen_in).is_some_and(of_the_body))
}

/// A name that a function or a type of the library bears, a library that a file of the library imports (R-1), or a
/// value or a generic variable of the caller, which would read the call as that (as for `function.rename`), is
/// `name.taken`.
fn refuse_taken(edit: &Edit, judge: &dyn Judge, path: &str, name: &str) -> Result<(), EditError> {
    let taken_by_callable = matches!(judge.callable(path, name), Lookup::Found(found) if matches!(found.kind, Kind::Function | Kind::Struct));
    let library = edit.file.uses.iter().any(|used| edit.text(used.path.rest.last().copied().unwrap_or(used.path.first)) == name);
    if library || judge.imports_library(path, name) {
        return Err(crate::imported_name(name, "name"));
    }
    let function = edit.body_function()?;
    let value = scope::values(function).iter().any(|value| edit.text(value.name) == name)
        || function.signature.generics.iter().any(|generic| edit.text(generic.name) == name);
    if taken_by_callable || judge.type_file(path, name).is_some() || value {
        let what = if value { "a value of the function" } else { "a function or a type of the library" };
        return Err(EditError::new("name.taken", format!("`{name}` is the name of {what}: choose another name")).of("name"));
    }
    Ok(())
}

/// A node that reads or writes a panel element, or waits on one, stays with its call (spec 8.2, Q-24).
fn refuse_panel(edit: &Edit, judge: &dyn Judge, function: &labcraft_graph::Function, held: &[Loc]) -> Result<(), EditError> {
    let panel = elements(edit, function);
    for loc in held {
        let Some(statement) = scope::statement(function, loc) else { continue };
        // The source of an arm is an element before it is a value of that name (R-23).
        if sources(statement).iter().any(|(_, source)| panel.contains(source)) {
            return Err(EditError::invalid(
                "nodes",
                "an `events` that waits on a panel element stays with the function of its panel: the elements belong to their call (spec 6.5, 8.2)",
            ));
        }
        let call = match &statement.kind {
            StatementKind::Call(call) => call,
            StatementKind::Binding { value: Rhs::Call(call), .. } => call,
            _ => continue,
        };
        if edit.text(call.callee.first) == "ui" && !call.callee.rest.is_empty() {
            return Err(EditError::invalid(
                "nodes",
                "a node that reads or writes a panel element stays with the function of its panel: the elements belong to their call (spec 8.2)",
            ));
        }
        // A call that passes an element passes one of this panel, which the new function would not have (spec 10.1).
        if let crate::Lookup::Found(callable) = judge.callable(&edit.path, &crate::wire::edit_node_text(edit, call))
            && callable.inputs.iter().any(|input| input.element)
        {
            return Err(EditError::invalid(
                "nodes",
                "a call that passes an element of the panel stays with the function of its panel: the elements belong to their call (spec 8.2, 10.1)",
            ));
        }
    }
    Ok(())
}

/// What crosses, with its type as `check` writes it. A value whose type is not known yet is `params.invalid`.
fn crossing(edit: &Edit, judge: &dyn Judge, id: usize, value: &Value) -> Result<Crossing, EditError> {
    let found = type_of(edit, judge, value);
    if found.kind == TypeKind::Unknown || found.shown.is_empty() {
        return Err(EditError::invalid(
            "nodes",
            format!("`{}` has no known type yet: wire it or give it a type first, then make the function", edit.text(value.name)),
        ));
    }
    found.refuse_private("nodes", edit.text(value.name))?;
    // A generic variable of the caller means nothing in the new function (commands.md 9.8).
    let generics: HashSet<&str> = edit.body_function()?.signature.generics.iter().map(|generic| edit.text(generic.name)).collect();
    if found.shown.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|word| generics.contains(word)) {
        return Err(EditError::invalid(
            "nodes",
            format!(
                "`{}` is a `{}`, which names a generic variable of the function: the new function would not know it",
                edit.text(value.name),
                found.shown
            ),
        ));
    }
    Ok(Crossing { id, name: value.name, ty: found.shown, error: found.kind == TypeKind::Error })
}

/// The places of the error chain among the inputs and the outputs, when exactly one error enters and one leaves, and no
/// other value of the new function bears `err`, nor a type of the library, whose name R-1 refuses to a value. `named_err`: the values of
/// that name that the nodes bind, the one that leaves included.
fn chain(
    edit: &Edit,
    judge: &dyn Judge,
    inputs: &[Crossing],
    outputs: &[Crossing],
    mut named_err: impl Iterator<Item = usize>,
) -> Option<(usize, usize)> {
    let only_error = |list: &[Crossing]| {
        let mut errors = list.iter().enumerate().filter(|(_, found)| found.error).map(|(index, _)| index);
        errors.next().filter(|_| errors.next().is_none())
    };
    let (entering, leaving) = (only_error(inputs)?, only_error(outputs)?);
    let other_input = inputs.iter().enumerate().any(|(index, found)| index != entering && edit.text(found.name) == ERR);
    let leaving_id = outputs.get(leaving)?.id;
    let other_err = other_input || named_err.any(|id| id != leaving_id) || edit.refused_types(judge).contains(ERR);
    (!other_err).then_some((entering, leaving))
}

/// Each crossing as `name: type`; with the error chain, the last one is `err`, written `last`.
fn typed(edit: &Edit, list: &[Crossing], chain: bool, last: &str) -> Vec<String> {
    let mut written: Vec<String> = list.iter().map(|found| format!("{}: {}", edit.text(found.name), found.ty)).collect();
    if chain && let Some(end) = written.last_mut() {
        *end = last.to_owned();
    }
    written
}

/// `fn name(a: T, …, err: error = none) -> (o: U, …, err: error) {}`, the error chain last on each side.
fn signature(edit: &Edit, name: &str, inputs: &[Crossing], outputs: &[Crossing], chain: bool) -> String {
    let params = typed(edit, inputs, chain, &format!("{ERR}: error = none"));
    let results = typed(edit, outputs, chain, &format!("{ERR}: error"));
    format!("labcraft 1\n\nfn {name}({}) -> ({}) {{\n}}\n", params.join(", "), results.join(", "))
}

/// Gives the function of `clip` the name `name` and the signature of `text`, which [`signature`] writes.
fn sign(clip: &mut Edit, name: &str, text: &str) -> Result<(), EditError> {
    let signature = read_signature(clip, text)?;
    let name = clip.intern(name);
    let function = clip.body_function_mut()?;
    function.name = name;
    function.signature = signature;
    Ok(())
}

/// The signature that `text`, a whole file, declares, read with the names of `edit`.
fn read_signature(edit: &mut Edit, text: &str) -> Result<labcraft_graph::Signature, EditError> {
    let limits = edit.limits().clone();
    let reading = read(text.as_bytes(), &mut edit.names, &limits);
    let file = reading.file.map(|mut file| {
        edit.adopt(&mut file);
        file
    });
    match file.map(|file| file.decl) {
        Some(Decl::Function(function)) => Ok(function.signature),
        _ => {
            let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
            Err(EditError::invalid("nodes", format!("the signature of the new function does not read: {why}")))
        }
    }
}

/// One line of a body, read from its text with the names of `edit`.
fn read_statement(edit: &mut Edit, line: &str) -> Result<Statement, EditError> {
    let not_read = || EditError::internal(format!("`{}` does not read: a bug of `edit`", cut(line.trim())));
    let mut statement = crate::parts::read_one(edit, line).ok().flatten().ok_or_else(not_read)?;
    statement.id = edit.id();
    Ok(statement)
}

/// The label of the call: that of a node selected that an order wire from outside waits for, or `#name` when the call
/// gives nothing (N-14). Two such labels are `params.invalid`.
fn call_label(
    edit: &Edit,
    function: &labcraft_graph::Function,
    outer: &[Loc],
    outputs: &[Crossing],
    name: &str,
) -> Result<Option<String>, EditError> {
    let held = |loc: &Loc| fragment::holds(outer, loc);
    let waited_outside: BTreeSet<String> = scope::labels(function)
        .into_iter()
        .filter(|(label, loc)| held(loc) && crate::delete::label_readers(function, *label).iter().any(|reader| !held(reader.loc())))
        .map(|(label, _)| edit.text(label).to_owned())
        .collect();
    let mut waited = waited_outside.into_iter();
    match (waited.next(), waited.next()) {
        (Some(_), Some(_)) => Err(EditError::invalid(
            "nodes",
            "nodes outside wait for two labels of the selection: the call can bear one; make the function of each apart",
        )),
        (Some(one), None) => Ok(Some(one)),
        (None, _) if outputs.is_empty() => {
            let taken: BTreeSet<String> = scope::labels(function).into_iter().map(|(label, _)| edit.text(label).to_owned()).collect();
            Ok(Some(fresh(name, &taken)))
        }
        (None, _) => Ok(None),
    }
}

/// `#label: o1, o2 = name(a, b, err: e, after: (#x, #y))`.
fn call_statement(
    edit: &mut Edit,
    name: &str,
    inputs: &[Crossing],
    outputs: &[Crossing],
    chain: bool,
    label: Option<&str>,
    waited: &[Name],
) -> Result<Statement, EditError> {
    let mut args: Vec<String> = inputs.iter().map(|found| edit.text(found.name).to_owned()).collect();
    if chain && let Some(end) = args.last_mut() {
        *end = format!("{ERR}: {end}");
    }
    // In the order of the signature: the error chain last.
    let targets: Vec<String> = outputs.iter().map(|found| edit.text(found.name).to_owned()).collect();
    let order: Vec<String> = waited.iter().map(|label| format!("#{}", edit.text(*label))).collect();
    match order.as_slice() {
        [] => {}
        [one] => args.push(format!("after: {one}")),
        many => args.push(format!("after: ({})", many.join(", "))),
    }
    let mut line = String::new();
    if let Some(label) = label {
        line.push_str(&format!("#{label}: "));
    }
    if !targets.is_empty() {
        line.push_str(&format!("{} = ", targets.join(", ")));
    }
    line.push_str(&format!("{name}({})\n", args.join(", ")));
    read_statement(edit, &line)
}

/// Where the drawing of the new function puts the top-left corner of its nodes, when it draws it. Each is found by its line, since
/// another line can have its name.
fn corner_of(clip: &Edit, judge: &dyn Judge, new_file: &str, text: &str) -> Option<Point> {
    let read = Edit::read(new_file, text, clip.limits()).ok()?;
    let top: HashSet<u32> = read.lines.iter().filter(|(loc, _)| loc.body.is_empty()).map(|(_, line)| *line).collect();
    let places = judge.places(new_file, text);
    let placed: Vec<Point> = places.iter().filter(|place| top.contains(&place.line)).map(|place| place.at).collect();
    let x = placed.iter().map(|point| point.x).min()?;
    let y = placed.iter().map(|point| point.y).min()?;
    Some(Point { x, y })
}
