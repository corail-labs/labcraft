//! The open wires of `layout` (spec 11, commands.md 9.11): `wire.leave`, the name `value -> ?` of one, and the value that
//! each belongs to, so that it follows its node from frame to frame.

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_graph::{Attached, Function, Id, Layout, LayoutItem, LayoutKind, Operand};
use labcraft_types::Name;

use crate::add::in_range;
use crate::layout::{point_of, written};
use crate::model::Edit;
use crate::names::{Renames, fresh, rename_in_bodies, taken_for_a_value};
use crate::refs::{self, NodeName};
use crate::route::check_via;
use crate::scope::{self, BodyPath, Bound, Value};
use crate::wire::{Start, resolve_start};
use crate::{EditError, Edited, Judge, Point, Renamed, Within};

/// The value that each name of the function names for an open wire: the one of the only body that binds it (spec 11). A
/// name that several bodies bind has no frame (`LC5006`), and is left out. Reading the name of an input that is also an
/// output reads the input (R-2).
pub(crate) fn owners(edit: &Edit, function: &Function) -> HashMap<Name, Value> {
    let wanted: HashSet<Name> = names(edit).collect();
    let mut found: HashMap<Name, Vec<Value>> = HashMap::new();
    if wanted.is_empty() {
        return HashMap::new();
    }
    for value in scope::values(function).into_iter().filter(|value| wanted.contains(&value.name)) {
        found.entry(value.name).or_default().push(value);
    }
    // `scope::values` gives the inputs first.
    found
        .into_iter()
        .filter_map(|(name, values)| {
            let first = values.first()?;
            values.iter().all(|value| value.seen_in == first.seen_in).then(|| (name, first.clone()))
        })
        .collect()
}

/// The names of the open wires of the file.
pub(crate) fn names(edit: &Edit) -> impl Iterator<Item = Name> + '_ {
    edit.file.layout.iter().flat_map(|layout| &layout.items).filter_map(|item| match &item.kind {
        LayoutKind::OpenWire { from, .. } => Some(*from),
        _ => None,
    })
}

/// Whether an open wire starts at `name`.
pub(crate) fn leaves(edit: &Edit, name: Name) -> bool {
    names(edit).any(|from| from == name)
}

/// The bodies that bind `name`.
fn bodies(function: &Function, name: Name) -> BTreeSet<BodyPath> {
    scope::values(function).into_iter().filter(|value| value.name == name).map(|value| value.seen_in).collect()
}

/// The name of an open wire as a command gives it: the value of `value -> ?`, none for another wire.
fn value_of_name(wire: &str) -> Option<&str> {
    let (value, end) = wire.split_once("->")?;
    (end.trim() == "?").then(|| value.trim())
}

/// Whether `wire` names an open wire, `value -> ?`.
pub(crate) fn is_open(wire: &str) -> bool {
    value_of_name(wire).is_some()
}

/// `at` goes with `value -> ?` alone.
pub(crate) fn refuse_at(at: Option<Point>) -> Result<(), EditError> {
    match at {
        Some(_) => Err(EditError::invalid("at", "`at` is the end of an open wire, `value -> ?`: another wire has none")),
        None => Ok(()),
    }
}

/// `arm` names the arm of a `yield`, which an open wire never reaches.
pub(crate) fn refuse_arm(arm: Option<&str>) -> Result<(), EditError> {
    match arm {
        Some(_) => Err(EditError::invalid("arm", "`arm` names the arm of a `yield`: an open wire, `value -> ?`, reaches none")),
        None => Ok(()),
    }
}

/// The entries of `layout`, by their place in it, of the open wire that `wire` names, with the place of its end when the value
/// has several: one, or those that say the same end twice (`LC5007`).
fn find(edit: &Edit, wire: &str, at: Option<Point>) -> Result<Vec<usize>, EditError> {
    let value = value_of_name(wire).unwrap_or(wire);
    let name = edit.names.find(value);
    let all: Vec<(usize, Option<Point>)> = edit
        .file
        .layout
        .iter()
        .flat_map(|layout| layout.items.iter().enumerate())
        .filter_map(|(index, item)| match &item.kind {
            LayoutKind::OpenWire { from, at, .. } if Some(*from) == name => Some((index, point_of(edit, at))),
            _ => None,
        })
        .collect();
    let shown = crate::cut(value);
    let ends = || all.iter().filter_map(|(_, end)| *end).map(|end| format!("[{}, {}]", end.x, end.y)).collect::<Vec<_>>();
    let chosen: Vec<(usize, Option<Point>)> = all.iter().copied().filter(|(_, end)| at.is_none() || *end == at).collect();
    match (chosen.as_slice(), at) {
        ([], None) => Err(EditError::new("edit.unknown", format!("no wire of `{shown}` is left open in this function")).of("wire")),
        ([], Some(at)) => {
            Err(EditError::new("edit.unknown", format!("no wire of `{shown}` is left open at [{}, {}]", at.x, at.y)).of("at").expecting(ends()))
        }
        ([(_, first), rest @ ..], _) if rest.iter().all(|(_, end)| end.is_some() && end == first) => {
            Ok(chosen.iter().map(|(index, _)| *index).collect())
        }
        _ => Err(EditError::new("edit.ambiguous", format!("several wires of `{shown}` are left open: `at` gives the end of one"))
            .of("at")
            .expecting(ends())),
    }
}

/// Removes the entries of `layout` at these places.
fn remove(edit: &mut Edit, gone: &[usize]) {
    if let Some(layout) = &mut edit.file.layout {
        let mut index = 0;
        layout.items.retain(|_| {
            index += 1;
            !gone.contains(&(index - 1))
        });
    }
}

/// The value whose open wires `layout.arrange` straightens, as `value -> ?` names it, whatever their ends.
pub(crate) fn named(edit: &Edit, wire: &str) -> Result<Name, EditError> {
    let value = value_of_name(wire).unwrap_or(wire);
    edit.names
        .find(value)
        .filter(|name| leaves(edit, *name))
        .ok_or_else(|| EditError::new("edit.unknown", format!("no wire of `{}` is left open in this function", crate::cut(value))).of("wire"))
}

/// `wire.disconnect` of an open wire: its entry goes.
pub(crate) fn disconnect(edit: &mut Edit, wire: &str, at: Option<Point>) -> Result<(), EditError> {
    let found = find(edit, wire, at)?;
    remove(edit, &found);
    crate::layout::drop_empty(edit);
    Ok(())
}

/// `wire.route` of an open wire: its points, its end where it was.
pub(crate) fn route(edit: &mut Edit, wire: &str, at: Option<Point>, points: &[Point], edited: &mut Edited) -> Result<(), EditError> {
    check_via(points)?;
    let found = find(edit, wire, at)?;
    let points: Vec<labcraft_graph::Point> = points.iter().map(|point| written(edit, *point)).collect();
    let Some((first, others)) = found.split_first() else { return Err(EditError::internal("an open wire that went")) };
    let item = edit.file.layout.as_mut().and_then(|layout| layout.items.get_mut(*first));
    if let Some(LayoutItem { kind: LayoutKind::OpenWire { via, .. }, .. }) = item {
        *via = points;
    }
    remove(edit, others);
    edited.names.insert("wire", format!("{} -> ?", value_of_name(wire).unwrap_or_default()));
    Ok(())
}

/// `wire.leave`: `wire from -> ? via … at (x, y)`, in the frame of the value, in place of the open wire of that value with
/// the same end.
pub(crate) fn leave(
    edit: &mut Edit,
    judge: &dyn Judge,
    (from, within): (&str, &Within),
    at: Point,
    via: &[Point],
    edited: &mut Edited,
) -> Result<(), EditError> {
    in_range(at, "at")?;
    if !via.is_empty() {
        check_via(via)?;
    }
    let value = match within.inside {
        Some(_) => bound_in(edit, from.trim(), within)?,
        None => {
            crate::frame::target(edit, within, "inside", "arm")?;
            start(edit, judge, from.trim(), edited)?
        }
    };
    let name = name_alone(edit, judge, &value, edited)?;
    let points: Vec<labcraft_graph::Point> = via.iter().map(|point| written(edit, *point)).collect();
    let kind = LayoutKind::OpenWire { id: edit.id(), from: name, via: points, at: written(edit, at) };
    let same: Vec<usize> = edit
        .file
        .layout
        .iter()
        .flat_map(|layout| layout.items.iter().enumerate())
        .filter(|(_, item)| matches!(&item.kind, LayoutKind::OpenWire { from, at: end, .. } if *from == name && point_of(edit, end) == Some(at)))
        .map(|(index, _)| index)
        .collect();
    let (layout_id, item_id): (Id, Id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    match same.first().and_then(|index| layout.items.get_mut(*index)) {
        Some(item) => item.kind = kind,
        None => layout.items.push(LayoutItem { id: item_id, comments: Attached::default(), kind }),
    }
    remove(edit, same.get(1..).unwrap_or_default());
    let wire = format!("{} -> ?", edit.text(name));
    edited.names.insert("wire", wire);
    Ok(())
}

/// The value `from` that the body `within` binds: a carry, an `in`, a name of a pattern, or a line of it.
fn bound_in(edit: &Edit, from: &str, within: &Within) -> Result<Value, EditError> {
    let body = crate::frame::target(edit, within, "inside", "arm")?;
    let function = edit.body_function()?;
    let here: Vec<Value> = scope::values(function).into_iter().filter(|value| value.seen_in == body).collect();
    here.iter().find(|value| edit.text(value.name) == from).cloned().ok_or_else(|| {
        let known: Vec<String> = here.iter().map(|value| edit.text(value.name).to_owned()).collect();
        EditError::new("edit.unknown", format!("the body that `inside` names binds no value named `{}`", crate::cut(from)))
            .of("from")
            .expecting(refs::nearest(from, &known))
    })
}

/// The value that `from` names, as `wire.connect` reads it, an output without a name getting one. Nothing reads it, so a
/// name alone is that of the body of the function when that body binds it, or of the one other body that does.
fn start(edit: &mut Edit, judge: &dyn Judge, from: &str, edited: &mut Edited) -> Result<Value, EditError> {
    let shown = crate::cut(from);
    let function = edit.body_function()?.clone();
    if from.starts_with('#') && !from.contains('.') {
        return Err(EditError::invalid("from", format!("`{shown}` is a label: an open wire starts at a value (spec 11)")));
    }
    if let Some((node, _)) = from.split_once('.').filter(|(node, _)| !node.is_empty()) {
        let parsed = NodeName::parse(node);
        let found = refs::node(edit, &function, &parsed, "from").and_then(|loc| resolve_start(edit, judge, &function, from, &loc.body, edited));
        return match found {
            Ok(Start::Value(value)) => Ok(value),
            Ok(Start::Label(_)) => Err(EditError::internal("an output that is a label")),
            Err(error) => Err(no_whole_value(edit, &function, from, "an open wire", error)),
        };
    }
    let named: Vec<Value> = scope::values(&function).into_iter().filter(|value| edit.text(value.name) == from).collect();
    if named.is_empty() {
        let unknown = crate::wire::unknown_value(edit, &function, from);
        return Err(no_whole_value(edit, &function, from, "an open wire", unknown));
    }
    let outer = named.iter().find(|value| value.seen_in.is_empty());
    let first = named.first().filter(|first| named.iter().all(|value| value.seen_in == first.seen_in));
    if let Some(value) = outer.or(first) {
        return Ok(value.clone());
    }
    // The structures whose bodies bind it, each by its line.
    let structures: BTreeSet<String> = named
        .iter()
        .filter_map(|value| {
            let (last, body) = value.seen_in.split_last()?;
            edit.lines.get(&scope::Loc { body: body.to_vec(), index: last.stmt }).map(|line| format!("@{line}"))
        })
        .collect();
    Err(EditError::new("edit.ambiguous", format!("`{shown}` is bound in several bodies: `inside`, with `arm`, names the structure of one"))
        .of("from")
        .expecting(structures.into_iter().collect()))
}

/// Whether `text` is one constant of the language.
fn is_constant(edit: &mut Edit, text: &str) -> bool {
    crate::add::read_constant(edit, text).is_ok_and(|operand| !matches!(operand, Operand::Hole(_)))
}

/// What a command says of a `from` that names no value, `error`, when `from` is a path (`p.volts`, where `p` is a value and gives no such
/// output) or a constant: `wire`, which an entry of `layout` writes, starts at a whole value.
pub(crate) fn no_whole_value(edit: &mut Edit, function: &Function, from: &str, wire: &str, error: EditError) -> EditError {
    if error.code != "edit.unknown" {
        return error;
    }
    let shown = crate::cut(from).to_string();
    let is_a_path = from.split_once('.').is_some_and(|(node, output)| {
        let parsed = NodeName::parse(node);
        labcraft_format::is_name(output)
            && parsed.line.is_none()
            && !parsed.is_label
            && scope::values(function).iter().any(|value| edit.text(value.name) == parsed.text)
    });
    if is_a_path {
        EditError::invalid("from", format!("`{shown}` is a path: {wire} starts at a whole value (spec 11)"))
    } else if !labcraft_format::is_name(from) && is_constant(edit, from) {
        EditError::invalid("from", format!("`{shown}` is a constant: {wire} starts at a value (spec 11)"))
    } else {
        error
    }
}

/// `layout` cannot name the output of a node by its value when an input of the function has the name: reading it reads the input (R-2).
pub(crate) fn refuse_the_output_of_an_input(edit: &Edit, function: &Function, value: &Value) -> Result<(), EditError> {
    if !scope::binds_the_output_of_an_input(function, value) {
        return Ok(());
    }
    let name = edit.text(value.name);
    let message = format!("`{name}` names the input of that name, not the output that this node gives (R-2): rename one of them first");
    Err(EditError::invalid("from", message))
}

/// The name of `value` once no other body binds it, so that `layout` can name it (spec 11): a value that a structure holds
/// takes a name of its own (N-14); one of the body of the function, whose name can be that of a terminal, keeps it, and
/// the values of that name in the structures take one each.
pub(crate) fn name_alone(edit: &mut Edit, judge: &dyn Judge, value: &Value, edited: &mut Edited) -> Result<Name, EditError> {
    let function = edit.body_function()?.clone();
    let name = value.name;
    refuse_the_output_of_an_input(edit, &function, value)?;
    let bodies = bodies(&function, name);
    if bodies.len() < 2 {
        return Ok(name);
    }
    if !value.seen_in.is_empty() {
        let given = own_names(edit, judge, name, [value.seen_in.clone()], edited)?;
        return given.get(&value.seen_in).copied().ok_or_else(|| EditError::internal("a value that took no name"));
    }
    own_names(edit, judge, name, bodies.into_iter().filter(|body| !body.is_empty()), edited)?;
    Ok(name)
}

/// Gives the value `name` of each of these bodies a name that nothing of the function bears, its readers following.
fn own_names(
    edit: &mut Edit,
    judge: &dyn Judge,
    name: Name,
    bodies: impl IntoIterator<Item = BodyPath>,
    edited: &mut Edited,
) -> Result<HashMap<BodyPath, Name>, EditError> {
    let path = edit.path.clone();
    let mut all = taken_for_a_value(edit, judge);
    fresh_names(edit, judge, name, bodies, &mut all, edited, &path)
}

/// [`own_names`], each name free among `all`, which takes it.
fn fresh_names(
    edit: &mut Edit,
    judge: &dyn Judge,
    name: Name,
    bodies: impl IntoIterator<Item = BodyPath>,
    all: &mut BTreeSet<String>,
    edited: &mut Edited,
    file: &str,
) -> Result<HashMap<BodyPath, Name>, EditError> {
    let given = give_names(edit, name, bodies, all, edited, file);
    rename_in_bodies(edit, judge, &HashMap::from([(name, given.clone())]))?;
    Ok(given)
}

/// The names that `name` takes in each of `bodies`, each free among `all`, which takes it; the renames go to `edited`. Nothing
/// is renamed yet: [`fresh_names`] renames, and [`heads_alone`] renames many names in one walk.
fn give_names(
    edit: &mut Edit,
    name: Name,
    bodies: impl IntoIterator<Item = BodyPath>,
    all: &mut BTreeSet<String>,
    edited: &mut Edited,
    file: &str,
) -> HashMap<BodyPath, Name> {
    let from = edit.text(name).to_owned();
    let mut given = HashMap::new();
    for body in bodies {
        let to = fresh(&from, all);
        all.insert(to.clone());
        given.insert(body, edit.intern(&to));
        edited.renamed.push(Renamed { file: file.to_owned(), from: from.clone(), to });
    }
    given
}

/// In a fragment, the names that its structures bind at their heads (an `in`, a carry, a pattern) may be those of the function
/// that takes it (`taken`), but for those that an open wire names, of the fragment or of that function (`left_open`): two
/// bodies would bind it, and its wire would have no frame (spec 11). Nor may they be one of `refused`, which no value of that
/// function can bear (R-1). Each takes a name of its own.
pub(crate) fn heads_alone(
    edit: &mut Edit,
    judge: &dyn Judge,
    (taken, refused): (&BTreeSet<String>, &BTreeSet<String>),
    left_open: &HashSet<Name>,
    edited: &mut Edited,
    file: &str,
) -> Result<(), EditError> {
    let function = edit.body_function()?;
    let owned = owners(edit, function);
    if owned.is_empty() && left_open.is_empty() && refused.is_empty() {
        return Ok(());
    }
    // In the order of the function, for the names that they take.
    let mut heads: Vec<(Name, Vec<BodyPath>)> = Vec::new();
    for value in scope::values(function) {
        let opened = owned.contains_key(&value.name) || left_open.contains(&value.name);
        let name = edit.text(value.name);
        let gives_way = refused.contains(name) || (opened && taken.contains(name));
        if !gives_way || !matches!(value.bound, Bound::Head(..)) {
            continue;
        }
        match heads.iter_mut().find(|(name, _)| *name == value.name) {
            Some((_, bodies)) => bodies.push(value.seen_in),
            None => heads.push((value.name, vec![value.seen_in])),
        }
    }
    let mut all: BTreeSet<String> = taken.union(refused).cloned().collect();
    all.extend(crate::names::taken(edit));
    all.extend(crate::fragment::names_in_text(edit, function));
    // Every name takes its new names first, then all are renamed in one walk of the function, as one name at a time would
    // give them the same names in the same order.
    let mut renames: Renames = HashMap::new();
    let mut opened_to: HashMap<Name, Name> = HashMap::new();
    for (name, bodies) in heads {
        let given = give_names(edit, name, bodies, &mut all, edited, file);
        if let Some(to) = owned.get(&name).and_then(|value| given.get(&value.seen_in)).copied() {
            opened_to.insert(name, to);
        }
        renames.insert(name, given);
    }
    if !renames.is_empty() {
        rename_in_bodies(edit, judge, &renames)?;
    }
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        if let LayoutKind::OpenWire { from, .. } = &mut item.kind
            && let Some(to) = opened_to.get(from).copied()
        {
            *from = to;
        }
    }
    Ok(())
}

/// The points of the open wires that `moved` gives a distance for, by the name of their value, moved by it.
pub(crate) fn shift(edit: &mut Edit, moved: &HashMap<Name, Point>, parameter: &'static str) -> Result<(), EditError> {
    let Some(mut layout) = edit.file.layout.take() else { return Ok(()) };
    for item in &mut layout.items {
        if let LayoutKind::OpenWire { from, .. } = &item.kind
            && let Some(by) = moved.get(from).copied()
        {
            crate::fragment::shift_wire(edit, &mut item.kind, by, parameter)?;
        }
    }
    edit.file.layout = Some(layout);
    Ok(())
}
