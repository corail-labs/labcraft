//! The notches that `layout` places, `input total.k at 48` (spec 11): each entry follows its structure and its value through a command, by
//! the ids of the two, so that no command has to know of it. An entry whose structure or value is gone, or whose value can no longer enter,
//! goes with it.

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Attached, Function, Id, Layout, LayoutItem, LayoutKind, NodeRef, Operand, Pattern, Rhs, Statement, StatementKind};
use labcraft_types::Name;

use crate::add::{coordinate, in_range};
use crate::bindings::{Bindings, statement_reads_of};
use crate::fragment::{self, designated, entry_index, index, named_by};
use crate::layout::{Designation, Labelled, designate, designate_new, drop_empty, labels_given, shown};
use crate::model::Edit;
use crate::places::{self, Slot};
use crate::reframe::locs_by_id;
use crate::refs::{self, NodeName};
use crate::scope::{self, Bound, Loc, Step, Value, subs};
use crate::wire::{Start, closes_a_cycle, resolve_start};
use crate::{EditError, Edited, Judge, Point};

/// What an entry names: the statement of its structure and what binds its value, with the name that it has there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NotchOf {
    structure: Id,
    value: Id,
    name: Name,
}

/// What each entry of a notch names in `function`, that of `edit`, by the id of the item; an entry that names none is left out.
pub(crate) fn named(edit: &Edit, function: &Function) -> HashMap<Id, NotchOf> {
    let items = edit.file.layout.iter().flat_map(|layout| &layout.items);
    let mut entries = items
        .filter_map(|item| match &item.kind {
            LayoutKind::Notch { node, value, .. } => Some((item.id, node, *value)),
            _ => None,
        })
        .peekable();
    if entries.peek().is_none() {
        return HashMap::new();
    }
    let nodes = entry_index(function, &index(function));
    let (ids, values): (Vec<Id>, Vec<Value>) = scope::values_by_id(function).into_iter().unzip();
    let bindings = Bindings::of(values);
    entries
        .filter_map(|(item, node, name)| {
            let loc = named_by(&nodes, node)?;
            let statement = scope::statement(function, loc).filter(|statement| !subs(statement).is_empty())?;
            let value = *ids.get(bindings.read(name, &loc.body)?)?;
            Some((item, NotchOf { structure: statement.id, value, name }))
        })
        .collect()
}

/// After a command: each entry that the text had takes the names that its structure and its value have now, or goes with them. A structure
/// that has no name left gets a label, as one that is moved does. The entries of the outputs of structures follow with them.
pub(crate) fn follow(edit: &mut Edit) -> Result<(), EditError> {
    crate::outputs::follow(edit)?;
    if edit.notches.is_empty() {
        return Ok(());
    }
    let Some(mut layout) = edit.file.layout.take() else { return Ok(()) };
    let function = edit.body_function()?.clone();
    let nodes = entry_index(&function, &index(&function));
    let lines = locs_by_id(&function);
    let (ids, values): (Vec<Id>, Vec<Value>) = scope::values_by_id(&function).into_iter().unzip();
    let bindings = Bindings::of(values);
    let values: HashMap<Id, usize> = ids.iter().enumerate().map(|(at, id)| (*id, at)).collect();
    let first_new = edit.first_new;
    // The name by which the value enters the structure at `loc`: its own, or the one that it had when a value that the command brought, its
    // output or an input of the new function, took its place outside. A name that every body of the structure binds for itself hides the
    // value (R-3).
    let enter = |loc: &Loc, notch: &NotchOf| {
        let own = values.get(&notch.value).copied().filter(|&at| {
            let name = bindings.values.get(at).map(|value| value.name);
            name.is_some_and(|name| bindings.read(name, &loc.body) == Some(at))
        });
        let new = |&at: &usize| ids.get(at).is_some_and(|id| *id >= first_new) && !given_by(&bindings, at, loc);
        let at = own.or_else(|| bindings.read(notch.name, &loc.body).filter(new))?;
        let name = bindings.values.get(at)?.name;
        let bodies = subs(scope::statement(&function, loc)?).len();
        (bodies == 0 || enters(&function, &bindings, loc, name, at)).then_some(name)
    };
    // Two entries can name one notch (`LC5007`).
    let mut known: HashMap<NotchOf, Option<Name>> = HashMap::new();
    let mut enters = |loc: &Loc, notch: &NotchOf| *known.entry(*notch).or_insert_with(|| enter(loc, notch));
    let mut labelled = Labelled::default();
    let mut gone = HashSet::new();
    for item in &mut layout.items {
        let LayoutKind::Notch { node, value, .. } = &mut item.kind else { continue };
        let Some(notch) = edit.notches.get(&item.id) else { continue };
        let now = lines.get(&notch.structure).and_then(|loc| Some((loc, enters(loc, notch)?)));
        let Some((loc, name)) = now else {
            gone.insert(item.id);
            continue;
        };
        let found = match designated(&nodes, &function, loc) {
            Some(found) => found,
            None => designate_new(edit, loc, &mut labelled)?,
        };
        *value = name;
        *node = NodeRef { id: node.id, is_label: found.is_label, name: found.name };
    }
    layout.items.retain(|item| !gone.contains(&item.id));
    edit.file.layout = Some(layout);
    if !gone.is_empty() {
        drop_empty(edit);
    }
    Ok(())
}

/// An operation gives the name `to` to the value that takes the place of the one that was `from`.
pub(crate) fn renamed(edit: &mut Edit, from: Name, to: Name) {
    for notch in edit.notches.values_mut().filter(|notch| notch.name == from) {
        notch.name = to;
    }
}

/// The structures where an entry brings in the value `value` of `function`, by its id.
pub(crate) fn of_value(edit: &Edit, function: &Function, value: Id) -> Vec<Loc> {
    let entered: HashSet<Id> = edit.notches.values().filter(|notch| notch.value == value).map(|notch| notch.structure).collect();
    if entered.is_empty() {
        return Vec::new();
    }
    locs_by_id(function).into_iter().filter(|(id, _)| entered.contains(id)).map(|(_, loc)| loc).collect()
}

/// The notches of the value `from` are those of `to` from now on, at their heights; where `to` has an entry of its own, that one stays and the
/// other goes.
pub(crate) fn give(edit: &mut Edit, from: Id, (to, name): (Id, Name)) {
    let own: HashSet<Id> = edit.notches.values().filter(|notch| notch.value == to && notch.name == name).map(|notch| notch.structure).collect();
    let mut gone = HashSet::new();
    for (item, notch) in &mut edit.notches {
        if notch.value != from {
            continue;
        }
        if own.contains(&notch.structure) {
            gone.insert(*item);
        }
        (notch.value, notch.name) = (to, name);
    }
    edit.notches.retain(|item, _| !gone.contains(item));
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !gone.contains(&item.id));
    }
}

/// The value of the entry `item` has the name `to` where its structure is now: a command took the value out of structures.
pub(crate) fn now_reads(edit: &mut Edit, item: Id, to: Name) {
    if let Some(notch) = edit.notches.get_mut(&item) {
        notch.name = to;
    }
}

/// A notch as a reader of its value (commands.md 9.11): a command that takes the value elsewhere brings it back to this notch, as to a node.
pub(crate) struct Reader {
    /// Its entry in `layout`.
    pub item: Id,
    pub structure: Id,
    /// Where the structure is, whose body reads `name`.
    pub loc: Loc,
    pub name: Name,
}

/// The notches of `layout` in `function`: a wire goes to each from its value, whether or not something inside reads it. Not those that
/// draw nothing: a value that every body of the structure hides (R-3), or that the structure itself gives.
pub(crate) fn readers(edit: &Edit, function: &Function) -> Vec<Reader> {
    let named = named(edit, function);
    if named.is_empty() {
        return Vec::new();
    }
    let lines = locs_by_id(function);
    let bindings = Bindings::of(scope::values(function));
    // Many entries can name one notch (`LC5007`), of a structure of many arms.
    let mut known: HashMap<(Id, Name), bool> = HashMap::new();
    named
        .into_iter()
        .filter_map(|(item, notch)| {
            let loc = lines.get(&notch.structure)?;
            let at = bindings.read(notch.name, &loc.body)?;
            if given_by(&bindings, at, loc) {
                return None;
            }
            let enters = *known.entry((notch.structure, notch.name)).or_insert_with(|| enters(function, &bindings, loc, notch.name, at));
            enters.then(|| Reader { item, structure: notch.structure, loc: loc.clone(), name: notch.name })
        })
        .collect()
}

/// Whether the structure at `loc`, or one around it, gives the value `at` of `bindings`: it does not enter it.
fn given_by(bindings: &Bindings, at: usize, loc: &Loc) -> bool {
    match bindings.values.get(at).map(|value| &value.bound) {
        Some(Bound::Line(made_by, _)) => fragment::holds(std::slice::from_ref(made_by), loc),
        _ => false,
    }
}

/// Whether one body at least of the structure at `loc` reads by `name` the value `at` of `bindings`, which the others hide (R-3).
fn enters(function: &Function, bindings: &Bindings, loc: &Loc, name: Name, at: usize) -> bool {
    let bodies = scope::statement(function, loc).map_or(0, |statement| subs(statement).len());
    (0..bodies).any(|sub| bindings.read(name, &loc.sub(sub)) == Some(at))
}

/// `wire.enter` (commands.md 6.7): the notch by which `from` enters `structure`, `y` from the origin of its frame, whether or not something
/// inside reads it. The entry takes the place of the one that the notch has, whose comments it keeps. The grid of 8 and the room between two
/// notches are rules of the gesture (notation 2.4), not of the command.
pub(crate) fn enter(edit: &mut Edit, judge: &dyn Judge, (from, structure): (&str, &str), y: i64, edited: &mut Edited) -> Result<(), EditError> {
    in_range(Point { x: 0, y }, "y")?;
    let function = edit.body_function()?.clone();
    let node = NodeName::parse(structure.trim());
    let loc = refs::node(edit, &function, &node, "structure")?;
    let bodies = scope::statement(&function, &loc).map_or(0, |statement| subs(statement).len());
    if bodies == 0 {
        return Err(crate::frame::not_a_structure("structure", &node.shown()));
    }
    let from = from.trim();
    let into = crate::cut(structure.trim()).to_string();
    let value = match resolve_start(edit, judge, &function, from, &loc.body, edited) {
        Ok(Start::Value(value)) => value,
        Ok(Start::Label(_)) => {
            let message = format!("`{}` is a label: the wire to a notch starts at a value (spec 11)", crate::cut(from));
            return Err(EditError::invalid("from", message));
        }
        Err(error) if error.code == "wire.out_of_scope" => {
            let message = format!(
                "`{}` cannot be seen from the frame around `{into}`: only a value of that frame, or of one around it, enters (spec 11)",
                crate::cut(from)
            );
            return Err(EditError::new("wire.out_of_scope", message).of("from"));
        }
        Err(error) => return Err(crate::open::no_whole_value(edit, &function, from, "the wire to a notch", error)),
    };
    // An output without a name has one now.
    let function = edit.body_function()?.clone();
    crate::open::refuse_the_output_of_an_input(edit, &function, &value)?;
    if let Bound::Line(made_by, _) = &value.bound
        && closes_a_cycle(&function, made_by, &loc)
    {
        let message = format!(
            "`{}` depends on what `{into}` gives, so it cannot enter it: a value comes back only through a carry (spec 6.2)",
            edit.text(value.name)
        );
        return Err(EditError::new("wire.cycle", message).of("from"));
    }
    if (0..bodies).all(|sub| !scope::sees(&function, &value, &loc.sub(sub))) {
        let message = format!("`{into}` binds `{}` inside, which hides the value outside (R-3)", edit.text(value.name));
        return Err(EditError::new("wire.out_of_scope", message).of("from"));
    }
    let designation = write(edit, judge, &loc, value.name, y, edited)?;
    edited.names.insert("wire", format!("{} -> {}.{}", edit.text(value.name), shown(edit, designation), edit.text(value.name)));
    Ok(())
}

/// `terminal.move` of `input total.k` (commands.md 6.7): the height of the notch by which `value` enters `structure`, one that is there: something
/// inside reads the value, or an entry of `layout` keeps its wire.
pub(crate) fn place(edit: &mut Edit, judge: &dyn Judge, (structure, value): (&str, &str), y: i64, edited: &mut Edited) -> Result<(), EditError> {
    in_range(Point { x: 0, y }, "y")?;
    let (loc, notch) = there(edit, judge, structure, value).map_err(|error| error.of("terminal"))?;
    let designation = write(edit, judge, &loc, notch.name, y, edited)?;
    edited.names.insert("terminal", format!("input {}.{}", shown(edit, designation), edit.text(notch.name)));
    Ok(())
}

/// The notch that `input structure.value` names, and where its structure is.
fn there(edit: &Edit, judge: &dyn Judge, structure: &str, value: &str) -> Result<(Loc, NotchOf), EditError> {
    let function = edit.body_function()?;
    let node = NodeName::parse(structure);
    let loc = refs::node(edit, function, &node, "terminal")?;
    let Some(statement) = scope::statement(function, &loc).filter(|statement| !subs(statement).is_empty()) else {
        return Err(crate::frame::not_a_structure("terminal", &node.shown()));
    };
    let (ids, values): (Vec<Id>, Vec<Value>) = scope::values_by_id(function).into_iter().unzip();
    let bindings = Bindings::of(values);
    let notch = edit.names.find(value).and_then(|name| {
        let at = bindings.read(name, &loc.body).filter(|&at| enters(function, &bindings, &loc, name, at))?;
        Some(NotchOf { structure: statement.id, value: *ids.get(at)?, name })
    });
    let is_there = |notch: &NotchOf| {
        let read = || read_there(edit, judge, function, [notch]).contains(&(loc.clone(), notch.value));
        edit.notches.values().any(|found| found == notch) || (!enters_by_the_header(statement, &loc, notch.name) && read())
    };
    match notch.filter(is_there) {
        Some(notch) => Ok((loc, notch)),
        None => {
            let message = format!("no outer value `{}` enters `{}`: `wire.enter` brings one in", crate::cut(value), node.shown());
            Err(EditError::new("edit.unknown", message))
        }
    }
}

/// Whether an input on the header of `statement`, at `loc`, reads the value `name` whole: the selector of a `match` or a `handle`, a notifier or a
/// duration of an `events`. It serves as the notch of the value, which has one of its own by an entry alone (spec 11).
fn enters_by_the_header(statement: &Statement, loc: &Loc, name: Name) -> bool {
    let whole = |path: &labcraft_graph::Path| path.first == name && path.rest.is_empty();
    let slots = places::slots(statement, loc).into_iter().filter(|(slot, _)| matches!(slot, Slot::Selector | Slot::Duration(_)));
    let mut read = slots.filter_map(|(slot, _)| places::operand(statement, slot));
    let arms = match &statement.kind {
        StatementKind::Binding { value, .. } => value.arms(),
        _ => &[],
    };
    read.any(|operand| matches!(operand, Operand::Path(path) if whole(path)))
        || arms.iter().any(|arm| matches!(&arm.pattern, Pattern::Source { source, .. } if whole(source)))
}

/// The notches that `terminals` names for `layout.arrange`, `input total.k`.
pub(crate) fn asked(edit: &Edit, judge: &dyn Judge, terminals: &[(&str, &str)]) -> Result<HashSet<NotchOf>, EditError> {
    let found = terminals.iter().map(|&(structure, value)| there(edit, judge, structure, value).map(|(_, notch)| notch));
    found.collect::<Result<_, _>>().map_err(|error| error.of("terminals"))
}

/// Writes `input total.k at y` for the value `name` that enters the structure at `loc`, in place of the entry that its notch has, whose
/// comments it keeps. A structure that `layout` cannot name gets a label. Gives how `layout` names it.
fn write(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, name: Name, y: i64, edited: &mut Edited) -> Result<Designation, EditError> {
    let statement = scope::statement(edit.body_function()?, loc).map(|statement| statement.id);
    let mut labelled = Labelled::default();
    let designation = designate(edit, judge, loc, &mut labelled)?;
    labels_given(edit, &labelled.given, edited);
    let same: HashSet<Id> = named(edit, edit.body_function()?)
        .into_iter()
        .filter(|(_, notch)| Some(notch.structure) == statement && notch.name == name)
        .map(|(item, _)| item)
        .collect();
    let height = coordinate(edit, y);
    let kind = LayoutKind::Notch {
        id: edit.id(),
        node: NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name },
        value: name,
        y: height,
    };
    let (layout_id, item_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    // A second entry of the notch (`LC5007`) goes.
    let mut first = true;
    layout.items.retain(|item| !same.contains(&item.id) || std::mem::take(&mut first));
    match layout.items.iter_mut().find(|item| same.contains(&item.id)) {
        Some(item) => item.kind = kind,
        None => layout.items.push(LayoutItem { id: item_id, comments: Attached::default(), kind }),
    }
    Ok(designation)
}

/// A notch that nothing in its structure reads, which its entry alone keeps.
#[derive(PartialEq)]
pub(crate) struct Unread {
    /// Its structure.
    loc: Loc,
    notch: NotchOf,
    /// The name of the value where its wire starts: `k` for the notch of `m = k`.
    pub start: Name,
    /// Its entries: one, or several (`LC5007`).
    items: HashSet<Id>,
}

/// The notch that nothing reads and that `wire` names by its wire: `k -> total.k`, or `k -> total`. For `m = k`, that of `m` is `m -> total.m`,
/// and `k -> total.m`, as the drawing names it.
pub(crate) fn unread(edit: &Edit, judge: &dyn Judge, function: &Function, wire: &str) -> Option<Unread> {
    if edit.notches.is_empty() {
        return None;
    }
    let (value, structure, input) = crate::route::parts(wire)?;
    let (start, name) = (edit.names.find(value)?, edit.names.find(input.unwrap_or(value))?);
    let loc = refs::node(edit, function, &NodeName::parse(structure), "wire").ok()?;
    let statement = scope::statement(function, &loc)?.id;
    let of_it = edit.notches.iter().filter(|(_, notch)| notch.structure == statement && notch.name == name);
    let notch = *of_it.clone().next()?.1;
    let items = of_it.map(|(item, _)| *item).collect();
    let names = names_of(function, name, &loc.body);
    if !names.contains(&start) || read_there(edit, judge, function, [&notch]).contains(&(loc.clone(), notch.value)) {
        return None;
    }
    Some(Unread { loc, notch, start: names.last().copied().unwrap_or(name), items })
}

/// `wire.disconnect` of the wire to a notch that nothing reads: its entry goes, and its route with it.
pub(crate) fn leave(edit: &mut Edit, judge: &dyn Judge, function: &Function, Unread { loc, notch, items, .. }: &Unread) {
    let NotchOf { value, name, .. } = *notch;
    edit.notches.retain(|item, _| !items.contains(item));
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !items.contains(&item.id));
    }
    // Its route, and those to the structures around that the value entered for it alone.
    let read = read_there(edit, judge, function, [notch]);
    let home = scope::values_by_id(function).into_iter().find(|(id, _)| *id == value).map_or(0, |(_, value)| value.seen_in.len());
    let shown = edit.text(name).to_owned();
    // A structure around that has an entry of its own for the value keeps its wire, and so do those around that one.
    let placed: HashSet<Loc> = readers(edit, function).into_iter().filter(|notch| notch.name == name).map(|notch| notch.loc).collect();
    let mut around = Some(loc.clone());
    while let Some(at) = around.filter(|at| at.body.len() >= home && !read.contains(&(at.clone(), value)) && !placed.contains(at)) {
        let node = scope::statement(function, &at).and_then(crate::wire::statement_node);
        crate::wire::forget_wire(edit, judge, name, node, Some(&shown));
        around = at.body.split_last().map(|(step, outer)| Loc { body: outer.to_vec(), index: step.stmt });
    }
    drop_empty(edit);
}

/// The names of the wire of the value `name`, seen from `body`: its own, then what each line such as `m = k` or `m = k.low` reads, to the first.
fn names_of(function: &Function, name: Name, body: &[Step]) -> Vec<Name> {
    let bindings = Bindings::of(scope::values(function));
    let (mut names, mut body) = (vec![name], body.to_vec());
    let mut name = name;
    // Lines that read one another in a ring, in a file with an error, end the walk.
    for _ in 0..bindings.values.len() {
        let Some(Bound::Line(loc, _)) = bindings.read(name, &body).and_then(|at| bindings.values.get(at)).map(|value| &value.bound) else { break };
        let Some(StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. }) = scope::statement(function, loc).map(|line| &line.kind)
        else {
            break;
        };
        (name, body) = (path.first, loc.body.clone());
        names.push(name);
    }
    names
}

/// The entries of the notches that `asked` takes, by where their structure is, and whose value something inside reads: those whose height Arrange takes away. That of a
/// notch that nothing reads is what keeps it, as the end of an open wire keeps that (commands.md 9.11).
pub(crate) fn arranged(edit: &Edit, judge: &dyn Judge, function: &Function, asked: &dyn Fn(&Loc, &NotchOf) -> bool) -> HashSet<Id> {
    if edit.notches.is_empty() {
        return HashSet::new();
    }
    let lines = locs_by_id(function);
    let read = read_there(edit, judge, function, edit.notches.values());
    let is_arranged =
        |notch: &NotchOf| lines.get(&notch.structure).is_some_and(|loc| asked(loc, notch) && read.contains(&(loc.clone(), notch.value)));
    edit.notches.iter().filter(|(_, notch)| is_arranged(notch)).map(|(item, _)| *item).collect()
}

/// Each structure in which something reads the value of one of `asked`, with that value: a line, or the notch of a structure inside.
fn read_there<'n>(edit: &Edit, judge: &dyn Judge, function: &Function, asked: impl IntoIterator<Item = &'n NotchOf>) -> HashSet<(Loc, Id)> {
    let lines = locs_by_id(function);
    let (ids, values): (Vec<Id>, Vec<Value>) = scope::values_by_id(function).into_iter().unzip();
    let bindings = Bindings::of(values);
    let (entered, names): (HashSet<Id>, HashSet<Name>) = asked.into_iter().map(|notch| (notch.value, notch.name)).unzip();
    // Each value that enters a structure, met once: what reads it, a line or the notch of a structure inside, is in that structure.
    let mut read: HashSet<(Loc, Id)> = HashSet::new();
    let mut enter = |name: Name, body: &[Step]| {
        let Some(at) = bindings.read(name, body) else { return };
        let (Some(&id), Some(value)) = (ids.get(at), bindings.values.get(at)) else { return };
        if !entered.contains(&id) {
            return;
        }
        for depth in (value.seen_in.len()..body.len()).rev() {
            let (Some(outer), Some(step)) = (body.get(..depth), body.get(depth)) else { break };
            if !read.insert((Loc { body: outer.to_vec(), index: step.stmt }, id)) {
                break;
            }
        }
    };
    for loc in lines.values() {
        let Some(statement) = scope::statement(function, loc) else { continue };
        for found in statement_reads_of(edit, judge, statement, loc, |name| names.contains(&name)) {
            enter(found.name, &found.seen_in);
        }
    }
    for notch in edit.notches.values() {
        if let Some(loc) = lines.get(&notch.structure) {
            enter(notch.name, &loc.body);
        }
    }
    read
}
