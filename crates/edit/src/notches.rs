//! The notches that `layout` places, `input total.k at 48` (spec 11): each entry follows its structure and its value through a command, by
//! the ids of the two, so that no command has to know of it. An entry whose structure or value is gone, or whose value can no longer enter,
//! goes with it.

use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Function, Id, LayoutKind, NodeRef};
use labcraft_types::Name;

use crate::bindings::{Bindings, statement_reads_of};
use crate::fragment::{designated, entry_index, index, named_by};
use crate::layout::{Labelled, designate_new, drop_empty};
use crate::model::Edit;
use crate::reframe::locs_by_id;
use crate::scope::{self, Loc, Step, Value, subs};
use crate::{EditError, Judge};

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
/// that has no name left gets a label, as one that is moved does.
pub(crate) fn follow(edit: &mut Edit) -> Result<(), EditError> {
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
        let at = own.or_else(|| bindings.read(notch.name, &loc.body).filter(|&at| ids.get(at).is_some_and(|id| *id >= first_new)))?;
        let name = bindings.values.get(at)?.name;
        let bodies = subs(scope::statement(&function, loc)?).len();
        (bodies == 0 || (0..bodies).any(|sub| bindings.read(name, &loc.sub(sub)) == Some(at))).then_some(name)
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

/// The structures that the entries of `layout` name for a notch, each with the name of the value: a wire goes there from the value whether or
/// not something inside reads it.
pub(crate) fn placed(edit: &Edit, function: &Function) -> HashSet<(Loc, Name)> {
    let lines = LazyCell::new(|| locs_by_id(function));
    named(edit, function).into_values().filter_map(|notch| Some((lines.get(&notch.structure)?.clone(), notch.name))).collect()
}

/// The entries of the notches of these structures whose value something inside reads: those whose height Arrange takes away. That of a
/// notch that nothing reads is what keeps it, as the end of an open wire keeps that (commands.md 9.11).
pub(crate) fn arranged(edit: &Edit, judge: &dyn Judge, function: &Function, structures: &dyn Fn(&Loc) -> bool) -> HashSet<Id> {
    if edit.notches.is_empty() {
        return HashSet::new();
    }
    let lines = locs_by_id(function);
    let (ids, values): (Vec<Id>, Vec<Value>) = scope::values_by_id(function).into_iter().unzip();
    let bindings = Bindings::of(values);
    let entered: HashSet<Id> = edit.notches.values().map(|notch| notch.value).collect();
    let names: HashSet<Name> = edit.notches.values().map(|notch| notch.name).collect();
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
    let is_arranged = |notch: &NotchOf| lines.get(&notch.structure).is_some_and(|loc| structures(loc) && read.contains(&(loc.clone(), notch.value)));
    edit.notches.iter().filter(|(_, notch)| is_arranged(notch)).map(|(item, _)| *item).collect()
}
