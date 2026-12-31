//! `node.reframe` (commands.md 6.7, visual notation 2.4): nodes of one frame moved into another one, at a place of it,
//! in one step. What crosses an edge follows the rules of a wire: a value that the new frame sees is passed in; a value
//! that leaves an arm becomes an output of its structure, the other arms yielding a hole; a value that leaves a loop goes
//! out as `through` says. The nodes keep their names; a value that leaves a structure keeps its name outside and takes a
//! suffix inside (N-14), as `structure.surround` does. What each place reads, and what each entry of `layout` names, is found
//! before anything moves: the names follow that record, never the scope of the moment, where a value moved can hide another one.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use labcraft_graph::{
    Arg, Function, Id, LayoutItem, LayoutKind, NodeRef, Operand, OrderRef, Statement, StatementKind, Target, Terminal, TerminalRef,
};
use labcraft_types::Name;

use crate::bindings::{Bindings, Designated, EntryInput, Namesakes, OutputWires, elements};
use crate::delete::{inside, sources};
use crate::fragment::{Index, entry_index, index, loop_only, named_by, once};
use crate::frame::{Within, target};
use crate::keep::{MOST_NAMED, copies};
use crate::layout::{Labelled, designate, designation, drawn_at, fix, fixed_at, on_grid, shown};
use crate::model::Edit;
use crate::names::{fresh, rename_after, rename_sources, rename_target, taken, taken_for_a_value};
use crate::places::{Slot, args, args_mut, operand, operand_mut, read_names, rename_read, value_places};
use crate::refs::entry_of;
use crate::scope::{self, BodyPath, Bound, Frame, Loc, Step, Value};
use crate::surround::enters_by_its_name;
use crate::wire::{deep_reads, depends_on_itself, give, input_name, node_name_of, pass};
use crate::{EditError, Edited, Judge, Passage, Point, Renamed, Through, TypeKind};

/// A value, by what binds it, so that it is found again when statements move: an input by its name, a line by its id and
/// its place among the targets, the head of a body by its statement, the body and the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Input(Name),
    Line(Id, usize),
    Head(Id, usize, Name),
}

/// Where a statement reads: a slot, its `after:`, or the source of an arm of an `events` (spec 6.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Slot(Slot),
    After,
    Source,
    /// The notch of a structure, by its entry in `layout` (spec 11, commands.md 9.11).
    Notch(Id),
}

/// A place that reads the value `value` by the name `name` before anything moves.
struct Read {
    /// The statement that reads.
    id: Id,
    place: Place,
    /// The arm of the statement in which the place is, for a value that this arm yields. None in the body that holds the statement.
    arm: Option<usize>,
    name: Name,
    value: Key,
}

impl Read {
    /// The body where the place is, its statement found in `at`.
    fn body(&self, at: &HashMap<Id, Loc>) -> Option<BodyPath> {
        let loc = at.get(&self.id)?;
        Some(self.arm.map_or_else(|| loc.body.clone(), |arm| loc.sub(arm)))
    }
}

/// The names of a value lifted: the one that it has in each body, from its own to the outermost.
type Levels = Vec<(BodyPath, Name)>;

/// The nodes that the command moves.
struct Moved {
    ids: HashSet<Id>,
    /// The values that the nodes make.
    held: HashSet<Key>,
    /// The values of `held` that a name reads, by that name: an output of the name of an input is read by none (R-2).
    by_name: HashMap<Name, Key>,
    /// The outputs of the function that the nodes give (R-2).
    outputs: HashSet<Name>,
    /// The labels of the nodes and the names of their lines, each with whether it is a label.
    names: HashSet<(bool, Name)>,
}

impl Moved {
    /// Whether one of the nodes has the label `start`, or a value of that name.
    fn has_start(&self, start: NodeRef) -> bool {
        if start.is_label { self.names.contains(&(true, start.name)) } else { self.by_name.contains_key(&start.name) }
    }
}

pub(crate) fn reframe(
    edit: &mut Edit,
    judge: &dyn Judge,
    nodes: &[String],
    within: &Within,
    at: Option<Point>,
    through: &BTreeMap<String, Through>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    if nodes.is_empty() {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    }
    let locs = crate::layout::locs(edit, nodes, "nodes")?;
    let frame: BodyPath = locs.first().map(|loc| loc.body.clone()).unwrap_or_default();
    if locs.iter().any(|loc| loc.body != frame) {
        return Err(EditError::invalid("nodes", "the nodes moved together are in one frame: those of another frame move apart"));
    }
    let function = edit.body_function()?.clone();
    for loc in &locs {
        let statement = scope::statement(&function, loc).ok_or_else(|| EditError::internal("a node named went away"))?;
        if !scope::subs(statement).is_empty() {
            let shown_name = designation(edit, &function, loc).map(|found| shown(edit, found)).unwrap_or_else(|| "a node".to_owned());
            return Err(EditError::invalid(
                "nodes",
                format!("`{shown_name}` is a structure: moving a structure into another frame is not done yet; move the nodes it holds"),
            ));
        }
        if loop_only(statement) {
            return Err(EditError::invalid("nodes", "a `next`, a `collect`, a `last` or an `until` stays in its loop body (R-6)"));
        }
    }
    let to = target(edit, within, "inside", "arm")?;
    if to == frame {
        return Err(EditError::invalid("inside", "the nodes are in that frame already: `node.move` moves them in it"));
    }
    if let Some(at) = at {
        crate::add::in_range(at, "at")?;
    }
    let id_at = |loc: &Loc| scope::statement(&function, loc).map(|statement| statement.id);
    let order: Vec<Id> = locs.iter().filter_map(id_at).collect();
    let ids: HashSet<Id> = order.iter().copied().collect();
    // The structures around the two frames, which a move could make read their own outputs.
    let holders: Vec<&Statement> = ancestors(&function, &frame).into_iter().chain(ancestors(&function, &to)).collect();
    let mut around: Vec<Id> = holders.iter().map(|holder| holder.id).collect();
    // The body that takes the nodes, by the structure that holds it and its sub, found again after the move.
    let to_holder: Option<(Id, usize)> = to.split_last().and_then(|(last, outer)| {
        scope::body(&function, outer).and_then(|body| body.statements.get(last.stmt)).map(|statement| (statement.id, last.sub))
    });

    // Where the nodes were, before anything moves, for the place they keep among themselves.
    let open: HashSet<Name> = crate::open::owners(edit, &function)
        .into_iter()
        .filter(|(_, value)| matches!(&value.bound, Bound::Line(loc, _) if locs.contains(loc)))
        .map(|(name, _)| name)
        .collect();
    let mut olds: Vec<Option<Point>> = Vec::with_capacity(locs.len());
    if at.is_some() || !open.is_empty() {
        let mut places = None;
        for loc in &locs {
            let old = match fixed_at(edit, &function, loc) {
                Some(found) => Some(found),
                None => drawn_at(edit, judge, &mut places, loc, "nodes").ok(),
            };
            olds.push(old);
        }
    }

    // The values that the nodes make, and each place that reads one of them or a value that the nodes read.
    let before = Values::of(&function);
    let outputs_named: HashSet<Name> = function.signature.outputs.iter().map(|output| output.name).collect();
    let mut held: Vec<(Key, Name)> = Vec::new();
    let mut to_output: HashSet<Key> = HashSet::new();
    let mut outputs_of_inputs: Vec<&Value> = Vec::new();
    for (value, found) in before.all() {
        if !matches!(found, Key::Line(id, _) if ids.contains(&id)) {
            continue;
        }
        held.push((found, value.name));
        // A line of the body of the function with the name of an output binds that output (R-2).
        if frame.is_empty() && outputs_named.contains(&value.name) {
            to_output.insert(found);
            // Nothing reads the output of an input of its name: what reads that name reads the input (R-2).
            if scope::binds_the_output_of_an_input(&function, value) {
                outputs_of_inputs.push(value);
            }
        }
    }
    let lines = || locs.iter().filter_map(|loc| scope::statement(&function, loc));
    let near: HashSet<Name> = held.iter().map(|(_, name)| *name).chain(lines().flat_map(deep_reads)).collect();
    let (mut reads, waits) = reads_of(edit, judge, &function, &before, &near, &ids);
    let moved = Moved {
        ids,
        held: held.iter().map(|(found, _)| *found).collect(),
        by_name: held.iter().filter(|(found, name)| before.read(*name, &frame) == Some(*found)).map(|(found, name)| (*name, *found)).collect(),
        outputs: held.iter().filter(|(found, _)| to_output.contains(found)).map(|(_, name)| *name).collect(),
        names: lines().flat_map(names_of_line).collect(),
    };
    // What a structure around the frames is called, or can be: one that gives nothing takes the name of the first value that leaves it.
    let around_named: HashSet<(bool, Name)> = holders.into_iter().flat_map(names_of_line).chain(near.iter().map(|name| (false, *name))).collect();
    let entries = entries_named(edit, judge, &function, &before, &moved, &around_named);

    // The output of an input takes its name inside before the move: in the new frame, a line of its name would hide the input (R-3).
    if !outputs_of_inputs.is_empty() {
        let mut chosen = taken_for_a_value(edit, judge);
        for value in outputs_of_inputs {
            let inner = node_name_of(edit, judge, &function, value, &chosen);
            let inner_name = edit.intern(&inner);
            rename_target(edit, value, inner_name)?;
            edited.renamed.push(Renamed { file: edit.path.clone(), from: edit.text(value.name).to_owned(), to: inner.clone() });
            chosen.insert(inner);
        }
    }

    // The entries of `layout` wait outside the file until each name is known. The places of the nodes moved go; the routes between these
    // nodes are kept and shifted with them when `at` places them; every other route that starts or ends at one of them goes.
    let first_old = olds.first().copied().flatten();
    let landed = at.map(|at| Point { x: on_grid(at.x), y: on_grid(at.y) });
    let delta = first_old.zip(landed).map(|(old, new)| Point { x: new.x.saturating_sub(old.x), y: new.y.saturating_sub(old.y) });
    let mut layout = edit.file.layout.take();
    let mut kept: Vec<(LayoutItem, Entry)> = Vec::with_capacity(entries.len());
    for (mut item, entry) in layout.iter_mut().flat_map(|layout| std::mem::take(&mut layout.items)).zip(entries) {
        // The view in which a node moved is shown stays (spec 11); the size of a constant waits for the place that the node takes.
        if let LayoutKind::Node { at, size, view, .. } = &mut item.kind
            && entry.node.is_some_and(|node| moved.ids.contains(&node))
        {
            if size.is_none() && view.is_none() {
                continue;
            }
            *at = None;
        }
        match (entry.fate, delta) {
            (Fate::Stays, _) => {}
            (Fate::Shifts, Some(delta)) => crate::fragment::shift_wire(edit, &mut item.kind, delta, "at")?,
            (Fate::Shifts, None) | (Fate::Goes, _) => continue,
        }
        kept.push((item, entry));
    }

    // The move: out of their frame, into the other, before what a loop body keeps last.
    let mut statements = Vec::with_capacity(locs.len());
    {
        let body = scope::body_mut(edit.body_function_mut()?, &frame).ok_or_else(|| EditError::internal("a frame that went"))?;
        let mut indices: Vec<usize> = locs.iter().map(|loc| loc.index).collect();
        indices.sort_unstable();
        for index in indices.into_iter().rev() {
            if index < body.statements.len() {
                statements.push(body.statements.remove(index));
            }
        }
    }
    statements.sort_by_key(|statement| order.iter().position(|id| *id == statement.id));
    let to_now = match to_holder {
        None => Vec::new(),
        Some((holder, sub)) => {
            let function = edit.body_function()?;
            let loc = loc_of(function, holder).ok_or_else(|| EditError::internal("a frame that went"))?;
            loc.sub(sub)
        }
    };
    {
        let body = scope::body_mut(edit.body_function_mut()?, &to_now).ok_or_else(|| EditError::internal("a frame that went"))?;
        let at_end = body.statements.iter().rposition(|statement| !loop_only(statement)).map_or(0, |index| index + 1);
        body.statements.splice(at_end..at_end, statements);
    }

    // A name of the new frame that a node moved would hide, or that hides what it reads.
    let now = Values::of(edit.body_function()?);
    // These places hold to the end of the command: a value that leaves a structure only adds lines at the end of a body.
    let places = locs_by_id(edit.body_function()?);
    let of_the_frame: HashSet<Name> =
        now.all().filter(|(value, found)| value.seen_in == to_now && !moved.held.contains(found)).map(|(value, _)| value.name).collect();
    for (_, name) in &held {
        if to_now.is_empty() && outputs_named.contains(name) {
            return Err(EditError::new(
                "name.taken",
                format!("`{}` is an output of the function: in its body the node would give it (R-2); rename the value first", edit.text(*name)),
            )
            .of("nodes"));
        }
        if of_the_frame.contains(name) {
            return Err(EditError::new(
                "name.taken",
                format!("`{}` is a value of that frame already: rename one of them, then move the node", edit.text(*name)),
            )
            .of("nodes"));
        }
    }

    // In the structure that now holds the nodes, their value is inside: its notch goes.
    reads.retain(|read| {
        let holds_them = |loc: &Loc| to_now.get(loc.body.len()).is_some_and(|step| step.stmt == loc.index) && to_now.starts_with(&loc.body);
        !(matches!(read.place, Place::Notch(_)) && moved.held.contains(&read.value) && places.get(&read.id).is_some_and(holds_them))
    });

    // Lift what the nodes read and their new frame cannot see; then what they make and is read where it cannot be seen.
    let mut lifts: Vec<(Key, Name, usize)> = Vec::new();
    let mut lifted: HashSet<Key> = HashSet::new();
    let mut depths: HashMap<Key, usize> = to_output.iter().map(|found| (*found, 0)).collect();
    // An `after:` is an order wire, judged below: it lifts nothing.
    for read in reads.iter().filter(|read| read.place != Place::After) {
        if moved.held.contains(&read.value) {
            let Some(body) = read.body(&places) else { continue };
            let depth = depths.entry(read.value).or_insert(to_now.len());
            *depth = scope::common_depth(&to_now, &body).min(*depth);
            continue;
        }
        if !moved.ids.contains(&read.id) || now.read(read.name, &to_now) == Some(read.value) {
            continue;
        }
        let value = now.get(read.value).ok_or_else(|| EditError::internal("a value read went away"))?;
        let depth = scope::common_depth(&value.seen_in, &to_now);
        // Hidden on the way: another value of its name stands between (R-3).
        if depth >= value.seen_in.len() {
            return Err(EditError::new(
                "wire.out_of_scope",
                format!("in that frame, `{}` names another value (R-3): the node would read it in place of the one it reads", edit.text(read.name)),
            )
            .of("inside"));
        }
        if lifted.insert(read.value) {
            lifts.push((read.value, read.name, depth));
        }
    }
    lifts.extend(
        held.iter().filter_map(|(found, name)| depths.get(found).filter(|depth| **depth < to_now.len()).map(|depth| (*found, *name, *depth))),
    );
    let mut levels_of: HashMap<Key, Levels> = HashMap::new();
    let mut used_through: BTreeSet<String> = BTreeSet::new();
    let mut outputs: Vec<String> = Vec::new();
    for (found, name, depth) in lifts {
        let value = now.get(found).ok_or_else(|| EditError::internal("a value lifted went away"))?;
        let given = through_of(edit, through, name, &mut used_through);
        let levels = lift(edit, judge, value, before.get(found), depth, given, to_output.contains(&found), edited)?;
        outputs.extend(levels.iter().skip(1).map(|(_, out)| edit.text(*out).to_owned()));
        levels_of.insert(found, levels);
    }
    if let Some(unused) = through.keys().find(|name| !used_through.contains(*name)) {
        return Err(EditError::invalid("through", format!("`{}` leaves no loop: `through` names a value that a loop holds", crate::cut(unused))));
    }
    rename_places(edit, &reads, &places, &levels_of)?;

    let function = edit.body_function()?.clone();
    let order_crosses = judge_reads(edit, &function, &reads, &places, &levels_of, &moved.held)?;
    // A structure around the frames, which a value of the frames leaves too, that would now read what it gives.
    around.sort_unstable();
    around.dedup();
    // A node that waits for the label of a structure around it makes that structure wait for itself.
    let order_wires: Vec<(&Loc, &Loc)> =
        waits.iter().filter_map(|(waiter, waited)| places.get(waiter).zip(places.get(waited))).filter(|(waiter, waited)| waiter != waited).collect();
    if around.iter().filter_map(|holder| places.get(holder)).any(|loc| depends_on_itself(&function, loc))
        || order_wires.iter().any(|(waiter, waited)| inside(waiter, waited))
    {
        return Err(EditError::new("wire.cycle", "the move would make a structure read what it gives, or wait for itself").of("inside"));
    }
    // An order wire does not leave a structure (R-17).
    if order_crosses || order_wires.iter().any(|(waiter, waited)| !waiter.body.starts_with(&waited.body)) {
        return Err(EditError::new("wire.out_of_scope", "an order wire (`after:`) would cross the edge of a structure, which it does not (R-17)")
            .of("inside"));
    }

    // The entries of `layout`, by the names of now.
    let mut asked: Vec<Asked> = Vec::new();
    if let Some(mut layout) = layout {
        let line = |node: &Id| places.get(node).and_then(|loc| scope::statement(&function, loc));
        let structures: HashSet<(bool, Name)> = around.iter().filter_map(line).flat_map(names_of_line).collect();
        let mut names: HashMap<Id, Option<Name>> = HashMap::new();
        for (item, entry) in &mut kept {
            let name = entry.node.and_then(|node| *names.entry(node).or_insert_with(|| line(&node).and_then(scope::line_name)));
            entry.rename(&mut item.kind, name, &levels_of);
            if let LayoutKind::Wire { from, to, via } = &item.kind
                && entry.designates
                && structures.contains(&(to.node.is_label, to.node.name))
                && let Some(node) = entry.node.and_then(|node| places.get(&node))
            {
                let start = entry.start.and_then(|start| now.get(start)).map(|value| value.seen_in.as_slice());
                let (points, inputs) = (via.len(), entry.inputs_now(&levels_of));
                asked.push(Asked { id: item.id, ends: (*from, *to), points, start, node, unnamed: entry.unnamed, inputs });
            }
        }
        layout.items = kept.into_iter().map(|(item, _)| item).collect();
        edit.file.layout = Some(layout);
    }
    forget_lost(edit, judge, &asked)?;

    // The places: the first node on the grid of its new frame at `at`, the others as far as they were from it.
    let mut labelled = Labelled::default();
    let mut names = Vec::with_capacity(order.len());
    let mut new_locs = Vec::with_capacity(order.len());
    for id in &order {
        new_locs.push(places.get(id).cloned().ok_or_else(|| EditError::internal("a node moved went away"))?);
    }
    for (rank, loc) in new_locs.iter().enumerate() {
        let loc = loc.clone();
        let designated = designate(edit, judge, &loc, &mut labelled)?;
        if let (Some(landed), Some(old), Some(first)) = (landed, olds.get(rank).copied().flatten(), first_old) {
            let at = Point { x: landed.x.saturating_add(old.x.saturating_sub(first.x)), y: landed.y.saturating_add(old.y.saturating_sub(first.y)) };
            fix(edit, &loc, designated, at, "at")?;
        } else if let (Some(landed), 0) = (landed, rank) {
            fix(edit, &loc, designated, landed, "at")?;
        }
        names.push(shown(edit, designated));
    }
    for (loc, label) in &labelled.given {
        let before = new_locs.iter().position(|found| found == loc);
        if let Some(line) = before.and_then(|rank| locs.get(rank)).and_then(|old| edit.lines.get(old)) {
            edited.renamed.push(Renamed { file: edit.path.clone(), from: format!("@{line}"), to: label.clone() });
        }
    }
    // A size is written with a place alone (spec 11).
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        if let LayoutKind::Node { at: None, size, .. } = &mut item.kind {
            *size = None;
        }
    }
    crate::layout::drop_empty(edit);
    // The open wires of the nodes moved go with them (commands.md 9.11), each as far as its node: from where it was to where
    // it is drawn now.
    if !open.is_empty() {
        let text = edit.render()?;
        let places = judge.places(&edit.path, &text);
        let mut moves: HashMap<Name, Point> = HashMap::new();
        for (found, name) in held.iter().filter(|(_, name)| open.contains(name)) {
            let Key::Line(id, _) = found else { continue };
            let Some(rank) = order.iter().position(|moved| moved == id) else { continue };
            let Some(loc) = new_locs.get(rank) else { continue };
            let drawn = || names.get(rank).and_then(|name| places.iter().find(|place| &place.name == name)).map(|place| place.at);
            let now = fixed_at(edit, edit.body_function()?, loc).or_else(drawn);
            let Some((old, now)) = olds.get(rank).copied().flatten().zip(now) else { continue };
            // In its new frame, the value may have taken another name.
            let name = levels_of.get(found).and_then(|levels| levels.first()).map_or(*name, |(_, inner)| *inner);
            moves.insert(name, Point { x: now.x.saturating_sub(old.x), y: now.y.saturating_sub(old.y) });
        }
        crate::open::shift(edit, &moves, "at")?;
    }
    edited.lists.insert("nodes", names);
    edited.lists.insert("outputs", outputs);
    Ok(())
}

/// The passage that `through` gives the value `name`, which it then counts as used.
fn through_of<'t>(edit: &Edit, through: &'t BTreeMap<String, Through>, name: Name, used: &mut BTreeSet<String>) -> Option<&'t Through> {
    let text = edit.text(name);
    let found = through.get(text)?;
    used.insert(text.to_owned());
    Some(found)
}

/// A value of a body that the frame `depth` deep does not see: each structure around it gives it, up to that body, as
/// `wire.connect` lifts a wire (commands.md 6.7), the arms of a `match` yielding it and a hole, a loop as `through` says.
/// A value of a line takes a suffix inside, or the name its node would have had when it was bound to an output of the
/// function; the caller may have given it that name already. The last output takes the name that the value had before the move
/// (`before`), when the value was bound to an output of the function or nothing else bears that name. The places that read the
/// value are left to [`rename_places`]. The name it has in each body, from its own.
#[allow(clippy::too_many_arguments)]
fn lift(
    edit: &mut Edit,
    judge: &dyn Judge,
    value: &Value,
    before: Option<&Value>,
    depth: usize,
    through: Option<&Through>,
    bound_to_output: bool,
    edited: &mut Edited,
) -> Result<Levels, EditError> {
    let original = before.map_or(value.name, |before| before.name);
    let shown_name = edit.text(original).to_owned();
    let function = edit.body_function()?.clone();
    let mut frames = Vec::new();
    for level in depth + 1..=value.seen_in.len() {
        frames.push(scope::frame(&function, value.seen_in.get(..level).unwrap_or(&[])).ok_or_else(|| EditError::internal("a frame that went"))?);
    }
    let loops = frames.iter().filter(|frame| **frame == Frame::Loop).count();
    let passages: Vec<Passage> = match through {
        None if loops > 0 => {
            return Err(EditError::new(
                "wire.out_of_scope",
                format!("`{shown_name}` would leave a loop: `through` says how, `last`, `collect` or `carry`"),
            )
            .of("through"));
        }
        None => Vec::new(),
        Some(_) if loops == 0 => {
            return Err(EditError::invalid("through", format!("`{shown_name}` leaves no loop: `through` names a value that a loop holds")));
        }
        Some(Through::All(passage)) => vec![*passage; loops],
        Some(Through::Each(list)) if list.len() == loops => list.clone(),
        Some(Through::Each(list)) => {
            return Err(EditError::invalid(
                "through",
                format!("`{shown_name}` leaves {loops} loop(s), and `through` lists {}: one passage per loop, from the inside out", list.len()),
            ));
        }
    };
    // Its type, for a carry, as the check saw it before the move.
    let mut ty = if passages.contains(&Passage::Carry) {
        let found = before.map(|before| crate::surround::type_of(edit, judge, before)).unwrap_or_default();
        (found.kind != TypeKind::Unknown && !found.shown.is_empty()).then_some(found.shown)
    } else {
        None
    };
    // Inside, a value of a line takes another name.
    let mut current = value.name;
    if matches!(value.bound, Bound::Line(..)) && current == original {
        let names = taken_for_a_value(edit, judge);
        let inner = if bound_to_output { node_name_of(edit, judge, &function, value, &names) } else { fresh(&shown_name, &names) };
        let inner_name = edit.intern(&inner);
        rename_target(edit, value, inner_name)?;
        edited.renamed.push(Renamed { file: edit.path.clone(), from: shown_name.clone(), to: inner });
        current = inner_name;
    }
    let mut levels = vec![(value.seen_in.clone(), current)];
    let mut passages = passages.into_iter();
    let mut path = value.seen_in.clone();
    let mut last_structure = None;
    while path.len() > depth {
        let level = path.len() - depth - 1;
        let Some(step) = path.pop() else { break };
        let loc = Loc { body: path.clone(), index: step.stmt };
        current = match frames.get(level) {
            Some(Frame::Arm) => give(edit, judge, &loc, step.sub, current)?,
            Some(Frame::Loop) => {
                let passage = passages.next().ok_or_else(|| EditError::internal("a loop without its passage"))?;
                let out = pass(edit, judge, &loc, current, passage, ty.as_deref())?;
                if passage == Passage::Collect {
                    ty = ty.map(|inner| format!("[{inner}]"));
                }
                out
            }
            None => return Err(EditError::internal("a frame that went")),
        };
        levels.push((path.clone(), current));
        last_structure = Some(loc);
    }
    // The last output takes the name of the value, when nothing else of the function bears it now.
    if let Some(loc) = last_structure
        && current != original
        && (bound_to_output || !taken(edit).contains(&shown_name))
    {
        let function = edit.body_function_mut()?;
        if let Some(StatementKind::Binding { targets, .. }) = scope::statement_mut(function, &loc).map(|statement| &mut statement.kind) {
            for found in targets.iter_mut() {
                if let Target::Name(_, name) = found
                    && *name == current
                {
                    *name = original;
                }
            }
        }
        if let Some(last) = levels.last_mut() {
            last.1 = original;
        }
    }
    Ok(levels)
}

/// The values of the function in one state of it.
struct Values {
    bindings: Bindings,
    /// The key of each of the values of `bindings`, in their order.
    keys: Vec<Option<Key>>,
    by_key: HashMap<Key, usize>,
}

impl Values {
    fn of(function: &Function) -> Values {
        let bindings = Bindings::of(scope::values(function));
        let keys: Vec<Option<Key>> = bindings.values.iter().map(|value| key(function, value)).collect();
        let by_key = keys.iter().enumerate().filter_map(|(id, found)| Some(((*found)?, id))).collect();
        Values { bindings, keys, by_key }
    }

    fn all(&self) -> impl Iterator<Item = (&Value, Key)> {
        self.bindings.values.iter().zip(&self.keys).filter_map(|(value, found)| Some((value, (*found)?)))
    }

    fn get(&self, found: Key) -> Option<&Value> {
        self.bindings.values.get(*self.by_key.get(&found)?)
    }

    /// The value that `name` reads in the body `frame` ([`Bindings::read`]).
    fn read(&self, name: Name, frame: &[Step]) -> Option<Key> {
        *self.keys.get(self.bindings.read(name, frame)?)?
    }
}

/// Each place of the function that reads a value by one of the names `near`, and each node that waits for a label, with the node of
/// that label, when one of the two is among `moved`. A name that one place has many times is one read, since what renames it there renames
/// the whole place.
fn reads_of(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    values: &Values,
    near: &HashSet<Name>,
    moved: &HashSet<Id>,
) -> (Vec<Read>, Vec<(Id, Id)>) {
    let label_of = |(label, loc): (Name, Loc)| Some((label, scope::statement(function, &loc)?.id));
    let labels: HashMap<Name, Id> = scope::labels(function).into_iter().filter_map(label_of).collect();
    // An element of the panel is no value, whatever value has its name (R-23).
    let elements = elements(edit, function);
    let (mut reads, mut waits) = (Vec::new(), Vec::new());
    for (loc, read) in value_places(edit, judge, function, |name, _| near.contains(&name)) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let id = statement.id;
        let mut add = |place: Place, mut names: Vec<Name>, seen_in: &[Step]| {
            let arm = seen_in.get(loc.body.len()).map(|step| step.sub);
            once(&mut names);
            let wanted = names.into_iter().filter(|name| near.contains(name));
            reads.extend(wanted.filter_map(|name| Some(Read { id, place, arm, name, value: values.read(name, seen_in)? })));
        };
        for (slot, seen_in) in &read {
            add(Place::Slot(*slot), names_read(operand(statement, *slot)), seen_in);
        }
        let mut waited_for = Vec::new();
        for arg in args(statement).into_iter().flatten() {
            let Arg::After { refs, .. } = arg else { continue };
            for reference in refs {
                match reference {
                    OrderRef::Value(value) => waited_for.extend(names_read(Some(value))),
                    OrderRef::Label(label) => {
                        let waited = labels.get(&label.name).filter(|waited| moved.contains(&id) || moved.contains(*waited));
                        waits.extend(waited.map(|waited| (id, *waited)));
                    }
                }
            }
        }
        add(Place::After, waited_for, &loc.body);
        let notifiers = sources(statement).into_iter().map(|(_, name)| name).filter(|name| !elements.contains(name));
        add(Place::Source, notifiers.collect(), &loc.body);
    }
    // A notch that `layout` places reads its value, whether or not something in its structure does.
    for notch in crate::notches::readers(edit, function).into_iter().filter(|notch| near.contains(&notch.name)) {
        let value = values.read(notch.name, &notch.loc.body);
        reads.extend(value.map(|value| Read { id: notch.structure, place: Place::Notch(notch.item), arm: None, name: notch.name, value }));
    }
    (reads, waits)
}

fn names_read(read: Option<&Operand>) -> Vec<Name> {
    let mut names = Vec::new();
    if let Some(read) = read {
        read_names(read, &mut names);
    }
    names
}

/// The body nearest to a place in `body` where a value lifted has a name, with that name.
fn level_in<'l>(levels: &'l [(BodyPath, Name)], body: &[Step]) -> Option<&'l (BodyPath, Name)> {
    levels.iter().find(|(home, _)| body.starts_with(home))
}

/// Each place that read a value lifted reads the name that the value has nearest to that place.
fn rename_places(edit: &mut Edit, reads: &[Read], places: &HashMap<Id, Loc>, levels_of: &HashMap<Key, Levels>) -> Result<(), EditError> {
    for read in reads {
        let Some(levels) = levels_of.get(&read.value) else { continue };
        let (Some(loc), Some(body)) = (places.get(&read.id), read.body(places)) else { continue };
        let Some((_, to)) = level_in(levels, &body).filter(|(_, to)| *to != read.name) else { continue };
        if let Place::Notch(item) = read.place {
            crate::notches::now_reads(edit, item, *to);
            continue;
        }
        let Some(statement) = scope::statement_mut(edit.body_function_mut()?, loc) else { continue };
        match read.place {
            Place::Slot(slot) => {
                if let Some(found) = operand_mut(statement, slot) {
                    rename_read(found, read.name, *to);
                }
            }
            Place::After => {
                if let Some(args) = args_mut(statement) {
                    rename_after(args, read.name, *to);
                }
            }
            Place::Source => rename_sources(statement, read.name, *to),
            Place::Notch(_) => {}
        }
    }
    Ok(())
}

/// Refuses a move after which a place would read another value than before, or what its own node gives. Whether an `after:` would wait
/// across the edge of a structure (R-17), which `node.reframe` refuses after the cycles. `held`: the values of the nodes moved.
fn judge_reads(
    edit: &Edit,
    function: &Function,
    reads: &[Read],
    places: &HashMap<Id, Loc>,
    levels_of: &HashMap<Key, Levels>,
    held: &HashSet<Key>,
) -> Result<bool, EditError> {
    let now = Values::of(function);
    let mut order_crosses = false;
    for read in reads {
        let (Some(loc), Some(body)) = (places.get(&read.id), read.body(places)) else { continue };
        let level = levels_of.get(&read.value).and_then(|levels| level_in(levels, &body));
        let name = level.map_or(read.name, |(_, name)| *name);
        let found = now.read(name, &body);
        let value = found.and_then(|found| now.get(found));
        let same = match level {
            // A structure that a value leaves gives it as an output of its own; an order wire takes no such output (R-17).
            Some((home, _)) if read.place != Place::After => value.is_some_and(|value| value.seen_in == *home),
            // The carry by which a loop gives a value moves the place of its other outputs, whose names stay: the line tells.
            _ => match (found, read.value) {
                (Some(Key::Line(line, _)), Key::Line(before, _)) => line == before,
                _ => found == Some(read.value),
            },
        };
        if !same {
            let hidden = found.is_some_and(|found| held.contains(&found));
            if read.place == Place::After && !hidden {
                order_crosses = true;
                continue;
            }
            let message = if hidden {
                format!("in that frame, the node moved would hide `{}` from what reads it: rename one of them first", edit.text(read.name))
            } else {
                format!("`{}` would no longer be seen where it is read", edit.text(read.name))
            };
            return Err(EditError::new("wire.out_of_scope", message).of("inside"));
        }
        // A place that reads what its own node gives, or a structure around it.
        if let Some(Bound::Line(made_by, _)) = value.map(|value| &value.bound)
            && inside(loc, made_by)
        {
            return Err(EditError::new(
                "wire.cycle",
                format!("`{}` would be read by the node that makes it, or inside it: that node would read its own output", edit.text(name)),
            )
            .of("inside"));
        }
    }
    Ok(order_crosses)
}

/// What the move does to an entry of `layout`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fate {
    #[default]
    Stays,
    /// The route of a wire between two of the nodes moved, which goes as far as they do.
    Shifts,
    /// The route of a wire that crosses an edge after the move.
    Goes,
}

/// What an entry of `layout` names before the move.
#[derive(Default)]
struct Entry {
    fate: Fate,
    /// The node that the entry places or sizes, or where its wire ends.
    node: Option<Id>,
    /// The value where its wire starts.
    start: Option<Key>,
    /// The value whose name is that of the input, where a wire enters a structure (spec 11).
    input: Option<Key>,
    /// Whether the entry designates one wire to a node, with `inputs` known.
    designates: bool,
    /// Whether an entry without an input designates there the input without a name (spec 11).
    unnamed: bool,
    /// Those by which an entry can name its wire ([`Namesakes::inputs`]), each with the value that has its name, when the move can bring the entry
    /// another wire. None for an entry that names an input other than the edge of a structure. At an edge, without a name that no value
    /// has on the wire.
    inputs: Vec<(EntryInput, Option<Key>)>,
}

impl Entry {
    /// Gives `kind`, the entry, the names of after the move: `line` is that of the line of its node. A value lifted has its inner name for
    /// each reader whose entry stays, since that reader is in the frame of the value.
    fn rename(&self, kind: &mut LayoutKind, line: Option<Name>, levels_of: &HashMap<Key, Levels>) {
        let of_node = |node: &mut NodeRef| {
            if let Some(name) = line.filter(|_| !node.is_label) {
                node.name = name;
            }
        };
        match kind {
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => of_node(node),
            LayoutKind::OpenWire { from, .. } => *from = inner_name(self.start, levels_of).unwrap_or(*from),
            LayoutKind::Wire { from, to, .. } => {
                from.node.name = inner_name(self.start, levels_of).unwrap_or(from.node.name);
                of_node(&mut to.node);
                to.terminal = to.terminal.map(|input| inner_name(self.input, levels_of).map_or(input, Terminal::Name));
            }
            LayoutKind::Frame { node: None, .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Notch { .. }
            | LayoutKind::Output { .. }
            | LayoutKind::Element { .. }
            | LayoutKind::Container { .. } => {}
        }
    }

    /// `inputs` with the names of after the move. An argument keeps its slot.
    fn inputs_now(&self, levels_of: &HashMap<Key, Levels>) -> Vec<EntryInput> {
        self.inputs.iter().map(|(input, value)| inner_name(*value, levels_of).map_or(*input, EntryInput::Value)).collect()
    }
}

/// The name that a value lifted has in its own body.
fn inner_name(value: Option<Key>, levels_of: &HashMap<Key, Levels>) -> Option<Name> {
    levels_of.get(&value?)?.first().map(|(_, name)| *name)
}

/// What each entry of `layout` names, in their order, and what the move does to it. `around`: the names, each with whether it is a label, that a
/// structure around one of the frames can have once the nodes moved.
fn entries_named(edit: &Edit, judge: &dyn Judge, function: &Function, values: &Values, moved: &Moved, around: &HashSet<(bool, Name)>) -> Vec<Entry> {
    let items = edit.file.layout.as_ref().map(|layout| layout.items.as_slice()).unwrap_or_default();
    if items.is_empty() {
        return Vec::new();
    }
    let nodes_of = entry_index(function, &index(function));
    let owners = crate::open::owners(edit, function);
    let outputs = OutputWires::of(edit, judge, function, items);
    let mut routes = Routes {
        function,
        values,
        moved,
        around,
        nodes_of: &nodes_of,
        outputs: &outputs,
        namesakes: HashMap::new(),
        lines: HashMap::new(),
        on: HashMap::new(),
        made: HashSet::new(),
    };
    if items.iter().any(|item| matches!(item.kind, LayoutKind::Wire { .. })) {
        routes.find_wires();
    }
    let named = |item: &LayoutItem| match &item.kind {
        LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => {
            let line = named_by(&nodes_of, node).and_then(|loc| scope::statement(function, loc));
            Entry { node: line.map(|line| line.id), ..Entry::default() }
        }
        LayoutKind::OpenWire { from, .. } => Entry { start: owners.get(from).and_then(|value| key(function, value)), ..Entry::default() },
        LayoutKind::Wire { from, to, .. } => routes.entry(from, to),
        LayoutKind::Frame { node: None, .. }
        | LayoutKind::Terminal { .. }
        | LayoutKind::Notch { .. }
        | LayoutKind::Output { .. }
        | LayoutKind::Element { .. }
        | LayoutKind::Container { .. } => Entry::default(),
    };
    items.iter().map(named).collect()
}

/// The `wire` entries of the function before the move, asked for the value where each starts and the node where each ends.
struct Routes<'a, 'o, 'e> {
    function: &'a Function,
    values: &'a Values,
    moved: &'a Moved,
    /// Those of [`entries_named`].
    around: &'a HashSet<(bool, Name)>,
    /// The nodes that an entry can mean by each name.
    nodes_of: &'a Index,
    outputs: &'o OutputWires<'e>,
    /// What the nodes of each name read, found once for all the entries that end there.
    namesakes: HashMap<(bool, Name), Namesakes<'o, 'e, 'a>>,
    /// The line of each node where a wire ends.
    lines: HashMap<&'a Loc, Option<&'a Statement>>,
    /// The value that has each name on each wire: a line `x = y` puts two names on one wire (spec 5.1).
    on: HashMap<(Name, usize), Key>,
    /// The wires that the nodes moved make. A line that only gives a new name makes none.
    made: HashSet<usize>,
}

impl Routes<'_, '_, '_> {
    /// Fills `on` and `made`.
    fn find_wires(&mut self) {
        for value in &self.values.bindings.values {
            // Under the name of an input, this is the input: the output of that name is read by no name (R-2).
            let found = self.values.read(value.name, &value.seen_in).zip(self.outputs.wire_read(value.name, &value.seen_in));
            let Some((found, wire)) = found else { continue };
            self.on.insert((value.name, wire), found);
            if self.moved.held.contains(&found)
                && let Bound::Line(loc, _) = &value.bound
                && scope::statement(self.function, loc).is_some_and(|line| !scope::only_names(line, &HashSet::new()))
            {
                self.made.insert(wire);
            }
        }
    }

    /// What the entry `from -> to` names.
    fn entry(&mut self, from: &TerminalRef, to: &TerminalRef) -> Entry {
        let (function, values, moved, outputs) = (self.function, self.values, self.moved, self.outputs);
        let (start, end) = (from.node, (to.node.is_label, to.node.name));
        let nodes = self.nodes_of.get(&end).map(Vec::as_slice).unwrap_or_default();
        let namesakes = self.namesakes.entry(end).or_insert_with(|| outputs.namesakes(nodes));
        let told = namesakes.end(from, to);
        let found = namesakes.designated(from, to);
        let node = if let [one] = nodes { Some(one) } else { told };
        let line = node.and_then(|node| *self.lines.entry(node).or_insert_with(|| scope::statement(function, node)));
        let by_name = to.terminal.and_then(Terminal::name).filter(|name| line.is_some_and(|line| enters_by_its_name(line, *name)));
        // [`forget_lost`] tells by one input past [`MOST_NAMED`] that the wire has too many places.
        let inputs = match &found {
            Some(found) if self.around.contains(&end) && (to.terminal.is_none() || by_name.is_some()) => {
                namesakes.inputs(from, to, found, MOST_NAMED + 1)
            }
            _ => Some(Vec::new()),
        };
        let Some(found) = found else {
            // Past the budget of [`Namesakes`], the names decide.
            let of_the_name = || moved.by_name.get(&start.name).copied().or_else(|| values.read(start.name, &node?.body));
            let value = if start.is_label { None } else { of_the_name() };
            let fate = fate_of(moved.has_start(start), moved.names.contains(&end), true);
            return Entry { fate, node: line.map(|line| line.id), start: value, ..Entry::default() };
        };
        let to_output = outputs.takes_by_name(from, to).unwrap_or_else(|| node.is_none_or(|node| outputs.takes(from, to, Some(node))));
        let (node, line) = (node.filter(|_| !to_output), line.filter(|_| !to_output));
        let body = node.map_or(&[][..], |node| node.body.as_slice());
        // The value that has the name `name` on the wire of the entry, and that wire. The body of the node can see another value of that name:
        // the wire can end at a structure from inside, or have that name in another body.
        let on_the_wire = |name: Name| {
            let read = outputs.wire_read(name, body);
            match found.wire.filter(|wire| !to_output && read != Some(*wire)) {
                Some(wire) => (self.on.get(&(name, wire)).copied(), Some(wire)),
                None => (values.read(name, body), read),
            }
        };
        let (value, wire) = if start.is_label { (None, None) } else { on_the_wire(start.name) };
        // `held`: the value of that name is one of a node moved. `made`: a node moved makes the wire. The two differ for a second name: `b = a`
        // outside is on a wire that is made when `a` moves, and `b = a` moved alone is on a wire that comes from outside.
        let (held, made) = if start.is_label {
            let moves = moved.has_start(start);
            (moves, moves)
        } else {
            (value.is_some_and(|value| moved.held.contains(&value)), wire.is_some_and(|wire| self.made.contains(&wire)))
        };
        // The end at an output of the function moves with the line that gives the output, and is none of the nodes.
        let ends = if to_output { moved.outputs.contains(&to.node.name) } else { line.is_some_and(|line| moved.ids.contains(&line.id)) };
        let value_of = |input: EntryInput| match input {
            EntryInput::Value(name) => on_the_wire(name).0,
            EntryInput::Written(_) | EntryInput::Unwritten(_) => None,
        };
        // The name of an output that is an input too is read by no place (R-2): at an edge, it would name the input.
        let tells = |(input, value): &(EntryInput, Option<Key>)| value.is_some() || !matches!(input, EntryInput::Value(_));
        Entry {
            fate: fate_of(held || made, ends, held && made && !to_output),
            node: line.map(|line| line.id),
            start: value,
            input: by_name.and_then(|name| on_the_wire(name).0),
            designates: found.count == 1 && line.is_some() && inputs.is_some(),
            unnamed: found.unnamed == 1,
            inputs: inputs.unwrap_or_default().into_iter().map(|input| (input, value_of(input))).filter(tells).collect(),
        }
    }
}

/// What the move does to the route of a wire that starts, or ends, at one of the nodes moved; `between`: whether a wire that does both joins
/// two of them.
fn fate_of(starts: bool, ends: bool, between: bool) -> Fate {
    match (starts, ends) {
        (false, false) => Fate::Stays,
        (true, true) if between => Fate::Shifts,
        _ => Fate::Goes,
    }
}

/// An entry of `layout` that the move can have made name another wire, or none ([`forget_lost`]).
struct Asked<'p> {
    id: Id,
    /// The start and the end that the entry writes now.
    ends: (TerminalRef, TerminalRef),
    /// How many points its route has.
    points: usize,
    /// The body that binds the value where the wire starts ([`Entry::start`]). None for an entry that starts at a label.
    start: Option<&'p [Step]>,
    /// Where the node of its wire is now.
    node: &'p Loc,
    /// [`Entry::unnamed`].
    unnamed: bool,
    /// [`Entry::inputs`], with the names of now.
    inputs: Vec<EntryInput>,
}

/// Rewrites the entries of `layout` that no longer name the wire that they named before the move, and takes out those that cannot name it.
/// Each of the entries `asked` designated one wire before the move, to its `node`.
///
/// - An entry stays when it matches one wire, and that wire starts at the same value and ends at the same input of the same node. Another value can
///   have the name of the start (R-3, or a second name of a wire, spec 5.1), and enter the structure in its place. An arm that comes to yield the
///   value, by any of its names, takes an entry without an input from the wire that enters.
/// - An entry stops naming its wire when its value enters or leaves a structure that has the name of the node, or when a structure takes that
///   name. An entry without an input then takes the one that its wire had before the move, if with it the entry matches one wire, from that value
///   to that node. One value given to several places has one entry for each place. An entry of more than [`MOST_NAMED`] places stays as it is,
///   and so does one whose copies would pass the bound on the points ([`copies`]).
/// - Each name of a value that enters a structure is an input of its own at the edge. An entry to that edge that no longer tells its wire takes
///   the first name that does, also when it wrote another one.
/// - An entry that no input helps goes (commands.md 9.1). Either no entry can name its wire, or the wire is gone: the last node that reads a
///   value inside has left the structure. The entry goes too when the value is also the selector, whose wire still joins the two.
/// - The exception: an entry that matches several inputs of its node stays when its value goes to no other node of that name, and
///   [`crate::keep`] judges it.
/// - An entry stays when the budget of [`Namesakes`] runs out before the answer.
///
/// Only an entry whose end has the name of a structure around one of the frames is asked. No other node gains or loses a wire, or gains a name
/// that an entry has.
fn forget_lost(edit: &mut Edit, judge: &dyn Judge, asked: &[Asked]) -> Result<(), EditError> {
    let as_written: Vec<_> = asked.iter().map(|entry| (entry.ends, entry)).collect();
    let now = matches_of(edit, judge, &as_written)?;
    let lost: Vec<(&Asked, (usize, bool))> =
        asked.iter().zip(now).filter_map(|(entry, now)| Some((entry, now?))).filter(|(_, now)| *now != (1, true)).collect();
    // The file takes the names of the inputs before the entries are read again: an input is known by its name.
    let mut tried = Vec::new();
    let mut inputs_of = Vec::with_capacity(lost.len());
    for (entry, _) in &lost {
        let (from, to) = entry.ends;
        let mut inputs = Vec::with_capacity(entry.inputs.len());
        for input in &entry.inputs {
            inputs.extend(terminal_of(edit, judge, entry.node, *input)?);
        }
        tried.extend(inputs.iter().map(|input| ((from, TerminalRef { terminal: Some(*input), ..to }), *entry)));
        inputs_of.push(inputs);
    }
    let mut found = matches_of(edit, judge, &tried)?.into_iter();
    let mut named: HashMap<Id, Vec<Option<String>>> = HashMap::new();
    for ((entry, (count, joins)), inputs) in lost.into_iter().zip(inputs_of) {
        let found: Vec<Option<(usize, bool)>> = found.by_ref().take(inputs.len()).collect();
        let mut fits: Vec<Terminal> =
            inputs.into_iter().zip(&found).filter(|(_, found)| **found == Some((1, true))).map(|(input, _)| input).collect();
        // The names of one input, not the places of a value.
        if let Some(EntryInput::Value(_)) = entry.inputs.first() {
            fits.truncate(1);
        }
        let left_to_keep = fits.is_empty() && count > 1 && joins;
        if left_to_keep || fits.len() > MOST_NAMED || found.contains(&None) || !copies(&mut edit.points_copied, entry.points, fits.len()) {
            continue;
        }
        named.insert(entry.id, fits.into_iter().map(|input| Some(input.text(&edit.names))).collect());
    }
    if !named.is_empty() {
        crate::keep::rewrite(edit, &named);
    }
    Ok(())
}

/// How many wires each of these entries matches, with the start and the end beside it, and whether it joins the value and the input that it
/// joined before the move. Of an entry that matches several wires, only the node is judged. None for an entry past the budget of [`Namesakes`].
fn matches_of(edit: &Edit, judge: &dyn Judge, entries: &[((TerminalRef, TerminalRef), &Asked)]) -> Result<Vec<Option<(usize, bool)>>, EditError> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let function = edit.body_function()?;
    let nodes_of = entry_index(function, &index(function));
    let items = edit.file.layout.as_ref().map(|layout| layout.items.as_slice()).unwrap_or_default();
    let outputs = OutputWires::of(edit, judge, function, items);
    let mut namesakes: HashMap<(bool, Name), Namesakes> = HashMap::new();
    let mut found = Vec::with_capacity(entries.len());
    for ((from, to), entry) in entries {
        let end = (to.node.is_label, to.node.name);
        let nodes = nodes_of.get(&end).map(Vec::as_slice).unwrap_or_default();
        let namesakes = namesakes.entry(end).or_insert_with(|| outputs.namesakes(nodes));
        // In this order: once `end` spends the last of the budget, `designated` gives none.
        let ends_there = namesakes.end(from, to) == Some(entry.node);
        let designated = namesakes.designated(from, to);
        let starts_there = match (entry.start, designated.as_ref().and_then(|found| found.wire)) {
            (Some(body), Some(wire)) => outputs.wire_read(from.node.name, body) == Some(wire),
            _ => true,
        };
        // An entry that names its input keeps it.
        let same_input = |found: &Designated| to.terminal.is_some() || found.count != 1 || (found.unnamed == 1) == entry.unnamed;
        // A name that enters no more leaves its wire to none: another name of the value has its own. The name that enters is the last of `inputs`.
        let same_name = |found: &Designated| match (found.enters, entry.inputs.last()) {
            (Some(now), Some(EntryInput::Value(was))) => now == *was,
            _ => true,
        };
        found.push(designated.map(|found| (found.count, ends_there && starts_there && same_input(&found) && same_name(&found))));
    }
    Ok(found)
}

/// What an entry writes for the input `input` of the node at `node`. The file takes the name of a parameter that it does not hold yet.
fn terminal_of(edit: &mut Edit, judge: &dyn Judge, node: &Loc, input: EntryInput) -> Result<Option<Terminal>, EditError> {
    let slot = match input {
        EntryInput::Written(terminal) => return Ok(Some(terminal)),
        EntryInput::Value(name) => return Ok(Some(Terminal::Name(name))),
        EntryInput::Unwritten(slot) => slot,
    };
    let text = scope::statement(edit.body_function()?, node).and_then(|line| input_name(edit, judge, line, slot));
    Ok(text.map(|text| entry_of(edit, &text)))
}

/// The label of a line and its name, each with whether it is the label: what an entry of `layout` can call the line.
fn names_of_line(line: &Statement) -> Vec<(bool, Name)> {
    line.label.map(|label| (true, label.name)).into_iter().chain(scope::line_name(line).map(|name| (false, name))).collect()
}

fn key(function: &Function, value: &Value) -> Option<Key> {
    match &value.bound {
        Bound::Input => Some(Key::Input(value.name)),
        Bound::Line(loc, index) => scope::statement(function, loc).map(|statement| Key::Line(statement.id, *index)),
        Bound::Head(loc, sub) => scope::statement(function, loc).map(|statement| Key::Head(statement.id, *sub, value.name)),
    }
}

/// The statement of this id, where it is now.
fn loc_of(function: &Function, id: Id) -> Option<Loc> {
    scope::all(function).into_iter().find(|loc| scope::statement(function, loc).is_some_and(|statement| statement.id == id))
}

/// Where each statement of the function is, by its id: for a state of it that no statement leaves.
pub(crate) fn locs_by_id(function: &Function) -> HashMap<Id, Loc> {
    scope::all(function).into_iter().filter_map(|loc| scope::statement(function, &loc).map(|statement| (statement.id, loc))).collect()
}

/// The structures that hold the body at `path`.
fn ancestors<'a>(function: &'a Function, path: &[Step]) -> Vec<&'a Statement> {
    (0..path.len())
        .filter_map(|depth| {
            let step = path.get(depth)?;
            scope::body(function, path.get(..depth)?)?.statements.get(step.stmt)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use labcraft_types::Limits;

    use super::*;
    use crate::tests::{FILE, Table, text};

    /// A place that reads one value many times is renamed whole, so it gives one read of that value, in the order first met. Two names of one
    /// place are two reads, and so are two places of one name. `check` refuses the `events` (`LC4011`), which a file under repair can hold.
    #[test]
    fn a_place_gives_one_read_for_each_name() {
        let arg = |index| Place::Slot(Slot::Arg(index));
        let yielded = |arm| Place::Slot(Slot::Yield { arm, index: 0 });
        let rows = [
            ("an order wire", "core.add(x, 1, after: (v, w, v, v))", vec![(Place::After, None, "v"), (Place::After, None, "w")]),
            ("an array", "core.abs([v, w, v, v])", vec![(arg(0), None, "v"), (arg(0), None, "w")]),
            (
                "the sources of an `events`",
                "events {\n        v(a) => yield x\n        w(b) => yield x\n        v(c) => yield x\n    }",
                vec![(Place::Source, None, "v"), (Place::Source, None, "w")],
            ),
            ("two arguments", "core.add(v, v)", vec![(arg(0), None, "v"), (arg(1), None, "v")]),
            (
                "two arms",
                "match ok {\n        true => yield v\n        false => yield v\n    }",
                vec![(yielded(0), Some(0), "v"), (yielded(1), Some(1), "v")],
            ),
        ];
        let mut wrong = Vec::new();
        for (case, line, expected) in rows {
            let program = format!(
                "use core\n\nfn f(x: f64, ok: bool) -> (y: f64) {{\n    v = core.abs(x)\n    w = core.mul(x, 2)\n    a = {line}\n    y = core.abs(x)\n}}\n"
            );
            let mut edit = Edit::read(FILE, &text(&program), &Limits::default()).unwrap();
            let near = HashSet::from(["v", "w"].map(|name| edit.intern(name)));
            let function = edit.body_function().unwrap();
            let (reads, _) = reads_of(&edit, &Table, function, &Values::of(function), &near, &HashSet::new());
            let found: Vec<_> = reads.iter().map(|read| (read.place, read.arm, edit.text(read.name))).collect();
            if found != expected {
                wrong.push(format!("{case}: {found:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
