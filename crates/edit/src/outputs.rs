//! The outputs of a structure that `layout` places on its right edge, `output scaled.latest at 152` (spec 11): each entry follows its structure
//! and its output through a command, by the ids of the two, as that of a notch does ([`crate::notches`]), and goes with either.

use std::collections::{HashMap, HashSet};

use labcraft_format::read;
use labcraft_graph::{Attached, Clause, ClauseKind, Function, Id, Layout, LayoutItem, LayoutKind, NodeRef, Rhs, Statement, StatementKind};
use labcraft_types::{Interner, Name};

use crate::add::{coordinate, in_range};
use crate::fragment::{designated, entry_index, index, named_by};
use crate::layout::{Designation, Labelled, designate, designate_new, drop_empty, labels_given, shown};
use crate::model::Edit;
use crate::refs::{self, NodeName};
use crate::scope::{self, Bound, Loc, subs};
use crate::{EditError, Edited, Judge, Point};

/// What an entry names: the statement of its structure and the target of its line that binds the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OutputOf {
    structure: Id,
    value: Id,
}

/// An output of a structure where it is now, by the id of the target that binds it.
struct Given {
    structure: Id,
    name: Name,
}

/// The carries of the structure `statement`, whose last values are its first outputs; none when it is no structure.
fn carries(statement: &Statement) -> Option<Vec<Name>> {
    let StatementKind::Binding { value, .. } = &statement.kind else { return None };
    let clauses: &[Clause] = match value {
        Rhs::For(structure) => &structure.clauses,
        Rhs::Loop(structure) => &structure.clauses,
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => &[],
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => return None,
    };
    let carry = |clause: &Clause| match &clause.kind {
        ClauseKind::Carry(carry) => Some(carry.name),
        ClauseKind::In(_) => None,
    };
    Some(clauses.iter().filter_map(carry).collect())
}

/// The outputs of the structures of `function` that have a height of their own, which that of a carry has not.
fn given(function: &Function) -> HashMap<Id, Given> {
    let mut structures: HashMap<Loc, Option<(Id, usize)>> = HashMap::new();
    let values = scope::values_by_id(function).into_iter();
    values
        .filter_map(|(id, value)| {
            let Bound::Line(loc, place) = value.bound else { return None };
            let found = structures.entry(loc).or_insert_with_key(|loc| {
                let statement = scope::statement(function, loc)?;
                Some((statement.id, carries(statement)?.len()))
            });
            let (structure, carries) = (*found)?;
            (place >= carries).then_some((id, Given { structure, name: value.name }))
        })
        .collect()
}

/// What each entry of an output names in `function`, that of `edit`, by the id of the item; an entry that names none is left out.
pub(crate) fn named(edit: &Edit, function: &Function) -> HashMap<Id, OutputOf> {
    let items = edit.file.layout.iter().flat_map(|layout| &layout.items);
    let mut entries = items
        .filter_map(|item| match &item.kind {
            LayoutKind::Output { node, output, .. } => Some((item.id, node, *output)),
            _ => None,
        })
        .peekable();
    if entries.peek().is_none() {
        return HashMap::new();
    }
    let nodes = entry_index(function, &index(function));
    let by_name: HashMap<(Id, Name), Id> = given(function).into_iter().map(|(value, found)| ((found.structure, found.name), value)).collect();
    entries
        .filter_map(|(item, node, name)| {
            let structure = scope::statement(function, named_by(&nodes, node)?)?.id;
            let value = *by_name.get(&(structure, name))?;
            Some((item, OutputOf { structure, value }))
        })
        .collect()
}

/// After a command: each entry that the text had takes the names that its structure and its output have now, or goes with them. A structure
/// that has no name left gets a label, as one that is moved does.
pub(crate) fn follow(edit: &mut Edit) -> Result<(), EditError> {
    if edit.outputs.is_empty() {
        return Ok(());
    }
    let Some(mut layout) = edit.file.layout.take() else { return Ok(()) };
    let function = edit.body_function()?.clone();
    let nodes = entry_index(&function, &index(&function));
    let lines = crate::reframe::locs_by_id(&function);
    let given = given(&function);
    let mut labelled = Labelled::default();
    let mut gone = HashSet::new();
    for item in &mut layout.items {
        let LayoutKind::Output { node, output, .. } = &mut item.kind else { continue };
        let Some(was) = edit.outputs.get(&item.id) else { continue };
        let now = given.get(&was.value).filter(|found| found.structure == was.structure);
        let Some((loc, found)) = lines.get(&was.structure).zip(now) else {
            gone.insert(item.id);
            continue;
        };
        let designation = match designated(&nodes, &function, loc) {
            Some(designation) => designation,
            None => designate_new(edit, loc, &mut labelled)?,
        };
        *output = found.name;
        *node = NodeRef { id: node.id, is_label: designation.is_label, name: designation.name };
    }
    layout.items.retain(|item| !gone.contains(&item.id));
    edit.file.layout = Some(layout);
    if !gone.is_empty() {
        drop_empty(edit);
    }
    Ok(())
}

/// The output that `output structure.name` names, and where its structure is.
fn there(edit: &Edit, structure: &str, name: &str) -> Result<(Loc, OutputOf), EditError> {
    let function = edit.body_function()?;
    let node = NodeName::parse(structure);
    let loc = refs::node(edit, function, &node, "terminal")?;
    let Some(statement) = scope::statement(function, &loc).filter(|statement| !subs(statement).is_empty()) else {
        return Err(crate::frame::not_a_structure("terminal", &node.shown()));
    };
    let name = name.trim();
    let given = given(function);
    let of_it = || given.iter().filter(|(_, found)| found.structure == statement.id);
    if let Some((value, _)) = of_it().find(|(_, found)| edit.text(found.name) == name) {
        return Ok((loc, OutputOf { structure: statement.id, value: *value }));
    }
    // Another name that the line gives is that of the last value of a carry.
    if carries(statement).into_iter().flatten().chain(scope::targets(statement)).any(|found| edit.text(found) == name) {
        let message = format!(
            "`{}` is a carry of `{}`, whose height is not set: a `collect`, a `last` or a `yield` has one of its own (spec 11)",
            crate::cut(name),
            node.shown()
        );
        return Err(EditError::invalid("terminal", message));
    }
    let known: Vec<String> = of_it().map(|(_, found)| format!("output {}.{}", node.shown(), edit.text(found.name))).collect();
    let shown = format!("output {}.{}", node.shown(), crate::cut(name));
    Err(EditError::new("edit.unknown", format!("`{}` gives no output `{}`", node.shown(), crate::cut(name)))
        .expecting(crate::refs::nearest(&shown, &known)))
}

/// `terminal.move` of `output scaled.latest` (commands.md 6.7): the height of the output on the right edge of its structure, in place of the
/// entry that it has, whose comments it keeps. The error on the bottom line has none.
pub(crate) fn place(edit: &mut Edit, judge: &dyn Judge, (structure, name): (&str, &str), y: i64, edited: &mut Edited) -> Result<(), EditError> {
    in_range(Point { x: 0, y }, "y")?;
    let (loc, output) = there(edit, structure, name).map_err(|error| error.of("terminal"))?;
    let name = edit.names.find(name.trim()).ok_or_else(|| EditError::internal("an output that went"))?;
    let mut labelled = Labelled::default();
    let designation = designate(edit, judge, &loc, &mut labelled)?;
    labels_given(edit, &labelled.given, edited);
    let same: HashSet<Id> = named(edit, edit.body_function()?).into_iter().filter(|(_, found)| *found == output).map(|(item, _)| item).collect();
    let kind = LayoutKind::Output {
        id: edit.id(),
        node: NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name },
        output: name,
        y: coordinate(edit, y),
    };
    let (layout_id, item_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    // A second entry of the output (`LC5007`) goes.
    let mut first = true;
    layout.items.retain(|item| !same.contains(&item.id) || std::mem::take(&mut first));
    match layout.items.iter_mut().find(|item| same.contains(&item.id)) {
        Some(item) => item.kind = kind,
        None => layout.items.push(LayoutItem { id: item_id, comments: Attached::default(), kind }),
    }
    if stays_on_the_bottom_line(edit, judge, designation, name)? {
        let message = format!(
            "`{}` stays on the bottom line of `{}`: the error chain is one straight line through every structure (notation 2.1)",
            edit.text(name),
            shown(edit, designation)
        );
        return Err(EditError::invalid("terminal", message));
    }
    edited.names.insert("terminal", format!("output {}.{}", shown(edit, designation), edit.text(name)));
    Ok(())
}

/// Whether `check` says that the entry of the output `name`, which the text has now, names the error on the bottom line of its frame.
fn stays_on_the_bottom_line(edit: &Edit, judge: &dyn Judge, structure: Designation, name: Name) -> Result<bool, EditError> {
    let text = edit.render()?;
    let refused = judge.bottom_errors(&edit.path, &text);
    if refused.is_empty() {
        return Ok(false);
    }
    let mut names = Interner::new();
    let Some(file) = read(text.as_bytes(), &mut names, edit.limits()).file else { return Ok(false) };
    let is_it = |item: &&LayoutItem| match &item.kind {
        LayoutKind::Output { node, output, .. } => {
            node.is_label == structure.is_label && names.resolve(node.name) == edit.text(structure.name) && names.resolve(*output) == edit.text(name)
        }
        _ => false,
    };
    Ok(file.layout.iter().flat_map(|layout| &layout.items).find(is_it).is_some_and(|item| refused.contains(&item.id)))
}

/// The outputs that `terminals` names for `layout.arrange`, `output scaled.latest`.
pub(crate) fn asked(edit: &Edit, terminals: &[(&str, &str)]) -> Result<HashSet<OutputOf>, EditError> {
    let found = terminals.iter().map(|&(structure, name)| there(edit, structure, name).map(|(_, output)| output));
    found.collect::<Result<_, _>>().map_err(|error| error.of("terminals"))
}

/// The entries whose height Arrange takes away: those of the structures that `is_arranged` takes, one that places nothing (`LC5006`)
/// among them, and those of the outputs of `asked`.
pub(crate) fn arranged(edit: &Edit, function: &Function, is_arranged: &dyn Fn(&Loc) -> bool, asked: &HashSet<OutputOf>) -> HashSet<Id> {
    let items = edit.file.layout.iter().flat_map(|layout| &layout.items);
    let mut entries = items
        .filter_map(|item| match &item.kind {
            LayoutKind::Output { node, .. } => Some((item.id, node)),
            _ => None,
        })
        .peekable();
    if entries.peek().is_none() {
        return HashSet::new();
    }
    let nodes = entry_index(function, &index(function));
    let goes = |&(item, node): &(Id, &NodeRef)| {
        named_by(&nodes, node).is_some_and(is_arranged) || edit.outputs.get(&item).is_some_and(|output| asked.contains(output))
    };
    entries.filter(goes).map(|(item, _)| item).collect()
}
