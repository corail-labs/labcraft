//! `fragment.copy` and `fragment.paste` (commands.md 6.7, visual notation 2.6): nodes as the text of a function
//! `clipboard`, in canonical form, and the body of such a text put into a frame. The text is a file of the language, so
//! that an agent, a text editor or a message reads it; what the selection reads from outside it is left out, or gets a
//! hole (9.1), and what the fragment names that the function has already gets a suffix (N-14).
//!
//! Each runs in a time near linear in the size of the function: the nodes, and those that the entries of `layout` name, are found
//! through one index of the lines, the wires that end at an output through one table of the values ([`OutputWires`]), and what is
//! read from outside is taken out in one walk, as the renames of a paste are one pass.

use std::cell::{Cell, LazyCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use labcraft_format::{Lexer, NAMELESS, TokenKind, canonicalize, read};
use labcraft_graph::{
    Arg, Attached, Body, Decl, File, Function, Id, Layout, LayoutItem, LayoutKind, NodeRef, Operand, OrderRef, Path, PathAt, Rhs, Signature,
    Statement, StatementKind, Target, Terminal, TerminalRef, Use,
};
use labcraft_types::{Name, Report};

use crate::add::{add_use, coordinate, in_range};
use crate::bindings::{Bindings, Designated, EntryInput, InsideEnds, Namesakes, OutputWires, WiresLeft, elements};
use crate::delete::{leave_out_holes, sources};
use crate::layout::{Designation, Look, node_item, point_of, shown, value_of};
use crate::model::Edit;
use crate::names::{Ends, Renames, fresh, fresh_copy, rename_each_source, rename_in_bodies, rename_target, taken, taken_for_a_value};
use crate::places::{
    Slot, args, args_mut, bracket_name, hole_where_read, operand, operand_mut, out_of_after, reads_one, slots, slots_apart, value_places, value_slots,
};
use crate::refs::{NodeName, is_node_line, node};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::surround::enters_by_its_name;
use crate::{EditError, Edited, Input, Judge, MAX_COORDINATE, OwnLibrary, Point, Renamed};

/// The largest text of a fragment, copied or pasted *(proposed)*: above it, `file.too_large`, never cut.
pub const MAX_FRAGMENT: usize = 4 << 20;

/// The name of the function of a copied text.
const CLIPBOARD: &str = "clipboard";

fn too_large(parameter: &'static str) -> EditError {
    EditError::new("file.too_large", format!("the text of the fragment is over the limit of {MAX_FRAGMENT} bytes")).of(parameter)
}

/// The statements of a function by their label, or by the name of their line, each with every statement that bears it. A `collect`
/// or an `until` is no node.
pub(crate) type Index = HashMap<(bool, Name), Vec<Loc>>;

pub(crate) fn index(function: &Function) -> Index {
    let mut found: Index = HashMap::new();
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        if let Some(label) = statement.label {
            found.entry((true, label.name)).or_default().push(loc.clone());
        }
        if is_node_line(statement)
            && let Some(name) = scope::line_name(statement)
        {
            found.entry((false, name)).or_default().push(loc);
        }
    }
    found
}

/// `index` as the entries of `layout` read it (spec 11): of several lines of one name, a line that is no node or that has a label
/// leaves the name to the others, as [`crate::refs::designates`] says. A command that is given that name reads `index`,
/// where it names several lines.
pub(crate) fn entry_index(function: &Function, index: &Index) -> Index {
    let (values, outputs) = (scope::value_names(function), scope::output_names(function));
    index_without(function, index, |loc, line| scope::is_no_node(loc, line, &values, &outputs))
}

/// [`entry_index`], where `is_no_node` says which lines are no node.
fn index_without(function: &Function, index: &Index, is_no_node: impl Fn(&Loc, &Statement) -> bool) -> Index {
    let mut found = index.clone();
    for ((is_label, _), locs) in found.iter_mut().filter(|(_, locs)| locs.len() > 1) {
        let keeps = |loc: &Loc, line: &Statement| (*is_label || line.label.is_none()) && !is_no_node(loc, line);
        locs.retain(|loc| scope::statement(function, loc).is_some_and(|line| keeps(loc, line)));
    }
    found
}

/// The names that the lines of several nodes have, those with a label included, each a node ([`scope::is_no_node`]).
pub(crate) fn names_of_several(function: &Function) -> HashSet<Name> {
    let (values, outputs) = (scope::value_names(function), scope::output_names(function));
    let is_node = |loc: &&Loc| scope::statement(function, loc).is_some_and(|line| !scope::is_no_node(loc, line, &values, &outputs));
    let several = |((is_label, name), locs): ((bool, Name), Vec<Loc>)| (!is_label && locs.iter().filter(is_node).count() > 1).then_some(name);
    index(function).into_iter().filter_map(several).collect()
}

/// The one statement that `node` names in an index, if it names one.
pub(crate) fn named_by<'i>(index: &'i Index, node: &NodeRef) -> Option<&'i Loc> {
    match index.get(&(node.is_label, node.name)).map(Vec::as_slice) {
        Some([one]) => Some(one),
        _ => None,
    }
}

/// Where a `wire` entry ends ([`end_of`]).
#[derive(Clone, Copy)]
pub(crate) enum EntryEnd<'i> {
    /// At this node. An array that gives an output is one too: it is a node where that output is not (spec 5.1), in a copy or in a structure.
    Node(&'i Loc),
    /// At the output that this line gives, a node or a second name of a value.
    Given(&'i Loc),
    /// At an output of the function that has the name of this node, if a node has it.
    Output(Option<&'i Loc>),
}

impl<'i> EntryEnd<'i> {
    /// The node where the entry ends, when it ends at one.
    pub fn node(self) -> Option<&'i Loc> {
        match self {
            EntryEnd::Node(node) => Some(node),
            EntryEnd::Given(_) | EntryEnd::Output(_) => None,
        }
    }
}

/// Where the `wire` entry `from -> to` ends, through an [`entry_index`]. A name that is both a node and an output designates the one that the
/// value goes to (spec 11, [`OutputWires::takes`]). None when it ends at no output, and no node or several have the name. Past the budget of
/// [`Namesakes`], an entry that can end at either is given to the node.
pub(crate) fn end_of<'i>(outputs: &OutputWires<'_>, entries: &'i Index, from: &TerminalRef, to: &TerminalRef) -> Option<EntryEnd<'i>> {
    let line = named_by(entries, &to.node);
    let given = outputs.given_by(to.node.name).filter(|(giver, _)| line == Some(*giver));
    let depends = given.is_none() && outputs.takes_by_name(from, to).is_none();
    let past_the_budget = depends && line.is_some_and(|line| !outputs.affords(line));
    if past_the_budget || !outputs.takes(from, to, line) {
        return line.map(EntryEnd::Node);
    }
    Some(match (line, given) {
        (Some(line), Some((_, true))) => EntryEnd::Node(line),
        (Some(line), Some((_, false))) => EntryEnd::Given(line),
        (node, _) => EntryEnd::Output(node),
    })
}

/// How the `layout` section names the node at `loc`, as `layout::designation` does, through the index; through an [`entry_index`],
/// also by a name that other lines leave to the node.
pub(crate) fn designated(index: &Index, function: &Function, loc: &Loc) -> Option<Designation> {
    let statement = scope::statement(function, loc)?;
    if let Some(label) = statement.label {
        return Some(Designation { is_label: true, name: label.name });
    }
    let name = scope::line_name(statement)?;
    matches!(index.get(&(false, name)).map(Vec::as_slice), Some([one]) if one == loc).then_some(Designation { is_label: false, name })
}

/// The `frame … size` entry of a structure of the fragment.
fn frame_item(edit: &mut Edit, named: Designation, size: Point) -> LayoutItem {
    let node = NodeRef { id: edit.id(), is_label: named.is_label, name: named.name };
    let size = labcraft_graph::Point { id: edit.id(), x: coordinate(edit, size.x), y: coordinate(edit, size.y) };
    LayoutItem { id: edit.id(), comments: Attached::default(), kind: LayoutKind::Frame { node: Some(node), size } }
}

/// A point of `layout` moved by `[dx, dy]`, within the bounds of a coordinate or `params.invalid` of `parameter`; one that
/// is not an integer stays as written (`LC5005`).
fn shifted(edit: &mut Edit, point: &mut labcraft_graph::Point, by: Point, parameter: &'static str) -> Result<(), EditError> {
    let (Some(x), Some(y)) = (value_of(edit, &point.x), value_of(edit, &point.y)) else { return Ok(()) };
    let (x, y) = (x.saturating_add(by.x), y.saturating_add(by.y));
    in_range(Point { x, y }, parameter)?;
    point.x = coordinate(edit, x);
    point.y = coordinate(edit, y);
    Ok(())
}

/// The points of a wire of `layout`, with the end of an open one, moved by `by`; nothing of another entry.
pub(crate) fn shift_wire(edit: &mut Edit, kind: &mut LayoutKind, by: Point, parameter: &'static str) -> Result<(), EditError> {
    let (via, end) = match kind {
        LayoutKind::Wire { via, .. } => (via, None),
        LayoutKind::OpenWire { via, at, .. } => (via, Some(at)),
        _ => return Ok(()),
    };
    for point in via.iter_mut().chain(end) {
        shifted(edit, point, by, parameter)?;
    }
    Ok(())
}

/// The libraries that a text calls or names: each name of the text followed by `.`. A string or a comment holds no name.
fn named_before_dot(edit: &Edit, text: &str) -> HashSet<Name> {
    let mut names = edit.names.clone();
    let mut report = Report::for_limits(edit.limits());
    let mut found = HashSet::new();
    let mut previous: Option<Name> = None;
    for token in Lexer::new(text, &mut names, &mut report) {
        let Ok(token) = token else { break };
        match token.kind {
            TokenKind::Dot => {
                if let Some(name) = previous {
                    found.insert(name);
                }
                previous = None;
            }
            TokenKind::Name(name) => previous = Some(name),
            _ => previous = None,
        }
    }
    found
}

/// The name by which the code calls a library that a `use` line brings: its last segment.
fn used_as(used: &Use) -> Name {
    used.path.rest.last().copied().unwrap_or(used.path.first)
}

/// The `use` lines of `uses` whose library the text of the file of `edit` names.
pub(crate) fn needed(edit: &Edit, uses: &[Use]) -> Result<Vec<Use>, EditError> {
    let named = named_before_dot(edit, &edit.render()?);
    Ok(uses.iter().filter(|used| named.contains(&used_as(used))).cloned().collect())
}

/// The names that an operand reads: each value, the first segment of a path (`step` in `step.low`), `[x]`. With `bare`,
/// only a name alone, as a value is read (`x`, not the `Verdict` of `Verdict.Pass`).
pub(crate) fn read_names(operand: &Operand, bare: bool, found: &mut Vec<Name>) {
    match operand {
        Operand::Path(path) if !bare || path.rest.is_empty() => found.push(path.first),
        Operand::Bracket(_, unit) if !bare => found.extend(bracket_name(unit)),
        Operand::Array(_, values) => values.iter().for_each(|value| read_names(value, bare, found)),
        Operand::Path(_) | Operand::Bracket(..) => {}
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// What the statements read, and the labels that their `after:` wait for: two lists, each entry once, where it is first read.
type Reads<R> = (Vec<(R, bool)>, Vec<Name>);

/// The order in which [`reads_of`] lists what the statements read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    /// That of the statements given, each with all its slots, what its arms yield included, before the next one.
    Statements,
    /// That of the text: what an arm yields comes after the lines of the arm, and the lines of a structure before those after it.
    Text,
}

/// Where a statement reads a value: 0 and the index of an argument on its own line, or an arm, by its number from 1, and a part of it.
type Part = (usize, usize);

/// The parts of an arm, or of the body of a loop, in the order of the text: the pattern, the lines, the `yield`.
const PATTERN: usize = 0;
const LINES: usize = 1;
const YIELD: usize = 2;

/// The way to a part of the statement at `loc`, by the index of the statement and the part taken in each body. Ways compare in the order of
/// the text.
fn way(loc: &Loc, (body, part): Part) -> impl Iterator<Item = (usize, usize, usize)> {
    let around = loc.body.iter().map(|step| (step.stmt, step.sub + 1, LINES));
    around.chain(std::iter::once((loc.index, body, part)))
}

/// A read of a statement: where it stands in the text, what is read, and whether that is the source of an arm.
type ReadAt<'l, R> = ((&'l Loc, Part), (R, bool));

/// What the statements at `locs` read, with whether it is the source of an arm, and the labels that they wait for. A read is what `found`
/// gives for a name and the body it is read in: a name of the operands at the slots that `places` gives of a statement, of its `after:`,
/// and of those that `notifiers` gives, each with the place of its arm.
fn reads_of<R: Copy + Eq + Hash>(
    function: &Function,
    locs: &[Loc],
    order: Order,
    bare: bool,
    places: impl Fn(&Statement, &Loc) -> Vec<(Slot, BodyPath)>,
    notifiers: impl Fn(&Statement) -> Vec<(usize, Name)>,
    found: impl Fn(Name, &[Step]) -> Option<R>,
) -> Reads<R> {
    let mut read_at: Vec<ReadAt<R>> = Vec::new();
    let mut labels = Vec::new();
    let mut names = Vec::new();
    for loc in locs {
        let Some(statement) = scope::statement(function, loc) else { continue };
        let source = |(arm, name): (usize, Name)| found(name, &loc.body).map(|read| ((loc, (arm + 1, PATTERN)), (read, true)));
        let mut notifiers = notifiers(statement).into_iter().peekable();
        for (slot, seen_in) in places(statement, loc) {
            // The source of an arm stands before what that arm yields.
            if let Slot::Duration(arm) | Slot::Yield { arm, .. } = slot {
                while let Some(notifier) = notifiers.next_if(|(at, _)| *at <= arm) {
                    read_at.extend(source(notifier));
                }
            }
            if let Some(read) = operand(statement, slot) {
                read_names(read, bare, &mut names);
            }
            let part = match slot {
                Slot::Arg(index) => (0, index),
                Slot::Duration(arm) => (arm + 1, PATTERN),
                Slot::Yield { arm, .. } => (arm + 1, YIELD),
                _ => (0, 0),
            };
            read_at.extend(names.drain(..).filter_map(|name| found(name, &seen_in)).map(|read| ((loc, part), (read, false))));
        }
        read_at.extend(notifiers.filter_map(source));
        for (index, arg) in args(statement).unwrap_or_default().iter().enumerate() {
            let Arg::After { refs, .. } = arg else { continue };
            for reference in refs {
                match reference {
                    OrderRef::Value(read) => read_names(read, bare, &mut names),
                    OrderRef::Label(label) => labels.push(label.name),
                }
            }
            read_at.extend(names.drain(..).filter_map(|name| found(name, &loc.body)).map(|read| ((loc, (0, index)), (read, false))));
        }
    }
    if order == Order::Text {
        read_at.sort_by(|((a, in_a), _), ((b, in_b), _)| way(a, *in_a).cmp(way(b, *in_b)));
    }
    let mut values: Vec<(R, bool)> = read_at.into_iter().map(|(_, read)| read).collect();
    once(&mut values);
    once(&mut labels);
    (values, labels)
}

/// The values that the statements at `locs` read, by their operands, their `after:` and the notifiers that their arms wait on (spec 6.5),
/// as [`reads_of`] lists them: those for which `wanted` gives something. An element is no value, whatever value has its name (R-23).
pub(crate) fn values_read<R: Copy + Eq + Hash>(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    locs: &[Loc],
    order: Order,
    wanted: impl Fn(Name, &[Step]) -> Option<R>,
) -> Reads<R> {
    let named_elements = elements(edit, function);
    let places = |statement: &Statement, loc: &Loc| value_slots(edit, judge, statement, loc, |name, seen_in| wanted(name, seen_in).is_some());
    let notifiers = |statement: &Statement| sources(statement).into_iter().filter(|(_, name)| !named_elements.contains(name)).collect();
    reads_of(function, locs, order, false, places, notifiers, &wanted)
}

/// Whether the statement at `loc` is one of `nodes`, nodes of one frame in the order of the text, or inside one.
pub(crate) fn holds(nodes: &[Loc], loc: &Loc) -> bool {
    let Some(frame) = nodes.first().map(|first| first.body.as_slice()) else { return false };
    let index = loc.body.get(frame.len()).map_or(loc.index, |step| step.stmt);
    loc.body.starts_with(frame) && nodes.binary_search_by_key(&index, |node| node.index).is_ok()
}

/// The nodes that `nodes` names, each once, through the index: by its label or the name of its line; `@N`, a name that
/// names no node or several, as `refs::node` judges it, which says why.
fn resolve(edit: &Edit, nodes_of: &Index, nodes: &[String]) -> Result<Vec<Loc>, EditError> {
    let function = edit.body_function()?;
    let mut found: Vec<Loc> = Vec::with_capacity(nodes.len());
    let mut seen = HashSet::new();
    for text in nodes {
        let parsed = NodeName::parse(text.trim());
        if parsed.text.is_empty() {
            return Err(EditError::invalid("nodes", "a node is named by its label (`#close`), the name of its line, or `@N`"));
        }
        let one = match (parsed.line, edit.names.find(&parsed.text)) {
            (None, Some(name)) => match nodes_of.get(&(parsed.is_label, name)).map(Vec::as_slice) {
                Some([one]) => Some(one.clone()),
                _ => None,
            },
            _ => None,
        };
        let loc = match one {
            Some(loc) => loc,
            None => node(edit, function, &parsed, "nodes")?,
        };
        if seen.insert(loc.clone()) {
            found.push(loc);
        }
    }
    Ok(found)
}

/// Whether a line belongs only in the body of a loop: `next x = …`, `collect`, `until`.
pub(crate) fn loop_only(statement: &labcraft_graph::Statement) -> bool {
    match &statement.kind {
        StatementKind::Gather(_, _) | StatementKind::Until(_) => true,
        StatementKind::Binding { targets, .. } => targets.iter().any(|target| matches!(target, Target::Next(..))),
        StatementKind::Call(_) => false,
    }
}

/// `fragment.copy`: the text of the function `clipboard` that holds the nodes named, and what they hold.
pub(crate) fn copy(edit: &Edit, judge: &dyn Judge, nodes: &[String]) -> Result<String, EditError> {
    let Clipped { mut clip, outside, heard, waited, mut items, second, .. } = clip(edit, judge, nodes, Becomes::Copy)?;
    // What the selection reads from outside: left out, or a hole (9.1). A value that a node outside reads is no output.
    take_out_all(&mut clip, judge, &outside, &waited)?;
    rename_givers(&mut clip, edit, judge, &heard, &mut items)?;
    // The route of a wire goes with what read its value.
    settle_routes(&clip, judge, &mut items, Becomes::Copy)?;
    set_layout(&mut clip, items)?;
    let mut avoided = avoided_in_a_copy(&clip, edit, judge)?;
    holes_apart(&mut clip, judge, &second, &mut avoided)?;
    // The `use` lines that it needs: those of the file whose library the text names.
    clip.file.uses = needed(&clip, &edit.file.uses)?;
    if let Some(own) = judge.shipped_library(&edit.path)
        && qualify(&mut clip, edit, &own)
    {
        add_use(&mut clip, &own.name);
    }
    let text = clip.render()?;
    if text.len() > MAX_FRAGMENT {
        return Err(too_large("nodes"));
    }
    Ok(text)
}

/// What a new name in the copy `clip` of nodes of `edit` cannot be: it is free in the text (N-14), with the libraries that it can name.
fn avoided_in_a_copy(clip: &Edit, edit: &Edit, judge: &dyn Judge) -> Result<BTreeSet<String>, EditError> {
    let mut avoided = taken_for_a_value(clip, judge);
    avoided.extend(names_in_text(clip, clip.body_function()?));
    avoided.extend(crate::imports::imported(edit));
    Ok(avoided)
}

/// The lines that only give a second name (`d = x`, spec 11), which designate no node. `unbound` are the values that the function reads and
/// does not bind.
fn lines_of_second_names(function: &Function, unbound: &[Name]) -> HashSet<Id> {
    let mut values = scope::value_names(function);
    values.extend(unbound);
    let lines = scope::all(function).into_iter().filter_map(|loc| scope::statement(function, &loc));
    lines.filter(|line| scope::only_names(line, &values)).map(|line| line.id).collect()
}

/// Gives a suffix to each line of `second` ([`lines_of_second_names`], found before the values from outside were taken out) that is now a
/// hole, a node (`d = ?`), and shares its name with the one node that the name designated: the entries of `layout` still name that node
/// (spec 11). What reads the line follows. Each new name is free among `avoided`, which takes it. Gives the old and the new names.
fn holes_apart(edit: &mut Edit, judge: &dyn Judge, second: &HashSet<Id>, avoided: &mut BTreeSet<String>) -> Result<Vec<(String, String)>, EditError> {
    let function = edit.body_function()?;
    let is_second = |loc: &&Loc| scope::statement(function, loc).is_some_and(|line| second.contains(&line.id));
    let mut found: Vec<(Name, Loc)> = Vec::new();
    for ((is_label, name), locs) in entry_index(function, &index(function)) {
        let (holes, nodes): (Vec<&Loc>, Vec<&Loc>) = locs.iter().partition(is_second);
        // Two lines of one body with one name (R-1), in a file under repair, stay as they are.
        if let ([node], false) = (nodes.as_slice(), is_label) {
            found.extend(holes.into_iter().filter(|hole| hole.body != node.body).map(|hole| (name, hole.clone())));
        }
    }
    found.sort_by(|(_, a), (_, b)| a.cmp(b));
    let mut renames: Renames = HashMap::new();
    let mut renamed = Vec::with_capacity(found.len());
    // The last name given for each: `avoided` holds those before it, so the next one is looked for after it.
    let mut last: HashMap<Name, String> = HashMap::new();
    for (name, hole) in found {
        let from = edit.text(name).to_owned();
        let to = last.get(&name).and_then(|last| fresh_copy(last, &from, avoided)).unwrap_or_else(|| fresh(&from, avoided));
        avoided.insert(to.clone());
        last.insert(name, to.clone());
        renames.entry(name).or_default().insert(hole.body, edit.intern(&to));
        renamed.push((from, to));
    }
    if !renames.is_empty() {
        rename_in_bodies(edit, judge, &renames)?;
    }
    Ok(renamed)
}

/// Gives a suffix to each line of the copy `clip` that gives an output of a name in `heard`. An arm of the copy waits on the input of that name (R-2),
/// which the text does not bind, so the arm would read the line. No place of the function `edit` reads that line: only the entries of `layout` that
/// name its node follow.
fn rename_givers(clip: &mut Edit, edit: &Edit, judge: &dyn Judge, heard: &HashSet<Name>, items: &mut [Kept]) -> Result<(), EditError> {
    let function = clip.body_function()?;
    let gives = |value: &Value| value.seen_in.is_empty() && heard.contains(&value.name);
    let givers: Vec<Value> = scope::values(function).into_iter().filter(gives).collect();
    if givers.is_empty() {
        return Ok(());
    }
    let mut avoided = avoided_in_a_copy(clip, edit, judge)?;
    let mut renamed: HashMap<(Id, Name), Name> = HashMap::new();
    for value in givers {
        let to = fresh(clip.text(value.name), &avoided);
        let name = clip.intern(&to);
        avoided.insert(to);
        if let Bound::Line(loc, _) = &value.bound
            && let Some(line) = scope::statement(clip.body_function()?, loc)
        {
            renamed.insert((line.id, value.name), name);
        }
        rename_target(clip, &value, name)?;
    }
    for kept in items {
        let end = match &mut kept.item.kind {
            LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => node,
            LayoutKind::Wire { to, .. } => &mut to.node,
            _ => continue,
        };
        if let Some(name) = kept.node.filter(|_| !end.is_label).and_then(|line| renamed.get(&(line, end.name))) {
            end.name = *name;
        }
    }
    Ok(())
}

/// Names what `own`, the library of `edit`, declares by the name of that library, in the nodes `clip` copied from it: `write`
/// is `visa.write` elsewhere. A name that is a value of the function, or one of its generic variables, is left as it is.
/// Whether the nodes then name that library, so that they need its `use`.
fn qualify(clip: &mut Edit, edit: &Edit, own: &OwnLibrary) -> bool {
    let (values, generics) = (crate::whole::values_of(&edit.file), crate::whole::generics_of(&edit.file));
    let library: Vec<Name> = own.name.split('.').map(|name| clip.intern(name)).collect();
    let declares: HashSet<Name> = own.declares.iter().map(|name| clip.intern(name)).collect();
    let Some((&first, rest)) = library.split_first() else { return false };
    // A library inside it, which has its own `use`: `tool.sub.h` does not name `tool`.
    let inside: Vec<Vec<Name>> =
        edit.file.uses.iter().map(|used| used.path.segments().collect()).filter(|used: &Vec<Name>| used.len() > library.len()).collect();
    let mut needs_it = false;
    clip.file.paths_mut(None, &mut |at, path: &mut Path| {
        let names_it = declares.contains(&path.first)
            && match at {
                PathAt::Callee | PathAt::Struct | PathAt::Variant => true,
                PathAt::Type => !generics.contains(&path.first),
                PathAt::Operand => !values.contains(&path.first),
                PathAt::Use | PathAt::Category | PathAt::Source => false,
            };
        if names_it {
            path.rest = rest.iter().copied().chain(path.segments()).collect();
            path.first = first;
        }
        // A category of its errors is written with its name already (`scpi.instrument_error`).
        let segments: Vec<Name> = path.segments().collect();
        needs_it |= names_it || (segments.starts_with(&library) && !inside.iter().any(|used| segments.starts_with(used)));
    });
    needs_it
}

/// What the nodes of [`clip`] become.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Becomes {
    /// The text of `fragment.copy`: what they read from outside stays behind.
    Copy,
    /// The function of `function.extract`, whose inputs give what they read from outside, and which takes them out of the caller.
    Function,
}

/// An entry of `layout` that goes with the nodes.
pub(crate) struct Kept {
    pub item: LayoutItem,
    /// Whether it is counted from the top-left corner of the selection, in its frame.
    pub in_frame: bool,
    /// The statement of the node where a wire ends, or of a node selected that the entry names.
    pub node: Option<Id>,
    /// The value where a wire starts, by its index among [`Clipped::bindings`].
    pub start: Option<usize>,
    /// Whether the input that a wire names has its name from that value, which crosses the edge of a structure there (spec 11).
    pub crosses: bool,
    /// Whether the text of the nodes can have no wire for the entry, or several: [`settle_routes`] asks.
    pub unsure: bool,
    /// Whether the value where a wire starts took another name there.
    pub renamed: bool,
    /// Whether a wire ends at an output of the function that `node` gives, not at an input of `node`.
    pub to_output: bool,
}

impl Kept {
    /// An entry that names the structure of the statement `node`, counted in it.
    fn beside(item: LayoutItem, node: Id) -> Kept {
        Kept { item, in_frame: false, node: Some(node), start: None, crosses: false, unsure: false, renamed: false, to_output: false }
    }
}

/// Nodes of one frame as a function of their own, `clipboard`, which `fragment.copy` and `function.extract` (commands.md
/// 9.8) make: its body, what it reads from outside, and its `layout` entries, not in it yet.
pub(crate) struct Clipped {
    /// The function, its signature empty, with no `use` line and no `layout`.
    pub clip: Edit,
    /// The statements selected, in the order of the text.
    pub outer: Vec<Loc>,
    /// Those and every statement they hold, in the order of the text.
    pub held: Vec<Loc>,
    /// The values of the function that the nodes come from, and for each whether the nodes bind it.
    pub bindings: Bindings,
    pub inside: Vec<bool>,
    /// The names of the values that the nodes read and that are bound outside them, an input of the function included, each once.
    pub outside: Vec<Name>,
    /// The names of the notifiers bound outside the nodes that an arm of the nodes waits on (spec 6.5).
    pub heard: HashSet<Name>,
    /// These values by their index among `bindings`, with the notifiers that an arm of the nodes waits on (spec 6.5), which no operand
    /// holds, and the inputs of the function that a node selected reads and binds again as an output of their name (R-2): what enters a
    /// function made of the nodes, in the order of the text where the nodes first read it (commands.md 9.8).
    pub entering: Vec<usize>,
    /// The labels outside that an `after:` of the nodes waits for.
    pub waited: Vec<Name>,
    /// Its `layout` entries: a `node … at` for each node that has a name, and the routes of the wires that it takes. `origin` is
    /// the top-left corner of the selection, in its frame.
    pub items: Vec<Kept>,
    /// The entries of the file that go when the nodes leave their function: those of the nodes, and those of the wires that reach them or
    /// start at a value of theirs.
    pub leaves: HashSet<Id>,
    pub origin: Point,
    /// Whether the drawing placed a node of the selection: `origin` is then where it was.
    pub drawn: bool,
    /// The lines of the function that only give a second name ([`lines_of_second_names`]).
    pub second: HashSet<Id>,
}

/// The names that the lines at `outer` give a wire a second time (`x = y`, spec 11): a call in their place gives a value of its own under each.
/// They decide when the name is that of an input too: a reader of the name then sees the input, not the line (R-2). They are asked by name
/// alone, for an entry that ends at a node, so one from a value of that name in another body goes as well.
fn second_names(function: &Function, outer: &[Loc]) -> HashSet<Name> {
    let lines = outer.iter().filter_map(|loc| scope::statement(function, loc));
    let only_name = lines.filter(|line| matches!(&line.kind, StatementKind::Binding { value: Rhs::Operand(Operand::Path(_)), .. }));
    only_name.flat_map(scope::targets).collect()
}

/// The `wire` entries of a function, asked which value each carries and whether it goes with the nodes at `outer`.
struct Carried<'a, 'o, 'e> {
    function: &'a Function,
    outer: &'a [Loc],
    /// Whether the nodes leave the function ([`Becomes::Function`]).
    moves: bool,
    bindings: &'a Bindings,
    inside: &'a [bool],
    /// The names of the values that the nodes, or what they hold, bind.
    bound_inside: &'a HashSet<Name>,
    /// The names of the other values.
    bound_outside: &'a HashSet<Name>,
    /// The names that the nodes themselves bind, in their frame.
    top: &'a HashSet<Name>,
    nodes_of: &'a Index,
    entries_of: &'a Index,
    outputs: &'o OutputWires<'e>,
    inside_ends: InsideEnds,
    /// [`second_names`].
    second_names: HashSet<Name>,
    namesakes: HashMap<Name, Namesakes<'o, 'e, 'a>>,
    /// Whether a line is one of the nodes at `outer`, or inside one.
    is_held: &'a dyn Fn(&Loc) -> bool,
    /// The wires once the nodes have left, found for the first entry that ends at an output.
    left: Option<WiresLeft<'o, 'e, 'a>>,
    /// The line of each node where a wire ends.
    lines: HashMap<&'a Loc, Option<&'a Statement>>,
}

impl Carried<'_, '_, '_> {
    /// Whether the entry `item`, `from -> to`, leaves the function with the nodes, and the entry as it goes with them.
    fn wire(&mut self, item: &LayoutItem, from: &TerminalRef, to: &TerminalRef) -> (bool, Option<Kept>) {
        let (function, outputs, entries_of, moves) = (self.function, self.outputs, self.entries_of, self.moves);
        let is_held = |loc: &&Loc| (self.is_held)(loc);
        let is_inside = |id: usize| self.inside.get(id).is_some_and(|inside| *inside);
        let name = from.node.name;
        let ended = end_of(outputs, entries_of, from, to);
        // Of several nodes of one name, the one where the entry ends, which a copy does not look for.
        let several = entries_of.get(&(false, to.node.name)).filter(|nodes| moves && ended.is_none() && !to.node.is_label && nodes.len() > 1);
        let told = several.and_then(|nodes| self.namesakes.entry(to.node.name).or_insert_with(|| outputs.namesakes(nodes)).end(from, to));
        // An entry that ends at an output goes to a new function with the line that gives the output, and not to a copy. An array that gives the
        // output is a node for `end_of`, which finds no end beside several nodes of the name of the output.
        let giver = outputs.given_by(to.node.name).map(|(line, _)| line);
        let can_take = moves && outputs.takes_by_name(from, to) != Some(false);
        let at_output = can_take
            && match ended {
                Some(EntryEnd::Given(_) | EntryEnd::Output(_)) => true,
                Some(EntryEnd::Node(node)) => giver == Some(node),
                None => told.is_none(),
            };
        let node = match giver.filter(|_| at_output) {
            Some(line) => self.outer.binary_search(line).ok().and_then(|at| self.outer.get(at)),
            None => ended.and_then(EntryEnd::node).or(told),
        };
        let end = node.filter(is_held);
        if !moves && end.is_none() {
            return (false, None);
        }
        let line = node.and_then(|loc| *self.lines.entry(loc).or_insert_with(|| scope::statement(function, loc)));
        // The value that the wire carries: at the end of a structure from inside, the one that is read there; to an output of the function,
        // the one that its line gives, or that the output takes by the name; else the one that the node sees (R-3).
        let inside_of = line.filter(|_| !at_output || matches!(ended, Some(EntryEnd::Given(_))));
        let from_inside = inside_of.and_then(|line| self.inside_ends.end(line.id, from, to)).map(|end| end.value);
        let seen = || {
            let beside = match ended {
                Some(EntryEnd::Output(node)) => node,
                _ if at_output => None,
                _ => return self.bindings.read(name, &node?.body),
            };
            let of_its_line = outputs.value_given(name);
            if name == to.node.name {
                return of_its_line;
            }
            // The body of the function gives the wire that name, or that of the node beside the output does, or a line whose name reads an
            // input (R-2).
            let in_a_body = |body: &[Step]| self.bindings.read(name, body);
            let values = [in_a_body(&[]), beside.and_then(|node| in_a_body(&node.body)), of_its_line];
            values.into_iter().flatten().find(|id| outputs.is_taken(*id, to.node.name))
        };
        let start = from_inside.or_else(seen).filter(|_| !from.node.is_label);
        let label = named_by(self.nodes_of, &from.node).filter(|_| from.node.is_label).filter(is_held);
        let by_name = self.bound_inside.contains(&name);
        // An output that a node gives, or a second name of the wire, given in a body that its end does not see.
        let by_name_alone = by_name && (self.top.contains(&name) || !self.bound_outside.contains(&name));
        let is_gone = self.is_held;
        let made = match start {
            _ if from.node.is_label => label.is_some(),
            Some(id) => is_inside(id),
            // The value that has the name inside can be another one than the wire of the node carries, which a value outside names (R-3).
            None => {
                let stays = |node| self.left.get_or_insert_with(|| outputs.once_gone(is_gone)).reaches(from, node);
                by_name_alone && (end.is_some() || !node.is_some_and(stays))
            }
        };
        let leaves = if at_output {
            // The value that the body of the function reads by the name is asked about first. Else the entry stays while a value that stays names
            // its wire.
            let read = self.bindings.read(name, &[]).filter(|id| outputs.is_taken(*id, to.node.name));
            let left = self.left.get_or_insert_with(|| outputs.once_gone(is_gone));
            read.is_some_and(is_inside) || left.names(from, to).map_or(end.is_some() || by_name_alone, |is_named| !is_named)
        } else {
            // The entry can write another name of the value that a line which goes gave to its wire.
            let mut loses =
                || moves && node.is_some_and(|node| self.left.get_or_insert_with(|| outputs.once_gone(is_gone)).loses(from, to, Some(node)));
            made || end.is_some() || (self.second_names.contains(&name) && !from.node.is_label) || loses()
        };
        let Some(end) = end else { return (leaves, None) };
        let frame = self.outer.first().map_or(0, |loc| loc.body.len());
        let in_a_structure = from_inside.is_some() || end.body.len() > frame || label.is_some_and(|loc| loc.body.len() > frame);
        let goes = match start {
            _ if from.node.is_label => made,
            // An input of the new function gives a value from outside: the part of its wire inside a structure stays drawn.
            Some(_) if moves => made || in_a_structure,
            _ => by_name,
        };
        let sure = told.is_none() && made && (from.node.is_label || start.is_some());
        let kept = || Kept {
            item: item.clone(),
            in_frame: !in_a_structure,
            node: line.map(|line| line.id),
            start,
            crosses: to.terminal == Some(Terminal::Name(name)) && line.is_some_and(|line| enters_by_its_name(line, name)),
            unsure: !sure,
            renamed: false,
            to_output: at_output,
        };
        (leaves, goes.then(kept))
    }
}

/// A wire as an entry would name it.
pub(crate) struct Asked {
    pub from: TerminalRef,
    pub to: TerminalRef,
    /// The node where it ends, for a name that several nodes can have; none to read `to` as an entry.
    pub node: Option<Loc>,
}

/// The line of a node, a wire that ends there, and its input as [`Designated::input`] gives it: two entries with the same are `LC5007`.
type NodeWire = (Id, usize, Option<Terminal>);

/// The wires of a function, asked which of them the text leaves for an entry. The nodes of each name are read once, and the line that gives an
/// output only when it is one of them.
pub(crate) struct Left<'o, 'e, 'n> {
    outputs: &'o OutputWires<'e>,
    entries_of: &'n Index,
    nodes: HashMap<(bool, Name), Namesakes<'o, 'e, 'n>>,
}

impl<'o, 'e, 'n> Left<'o, 'e, 'n> {
    pub fn of(outputs: &'o OutputWires<'e>, entries_of: &'n Index) -> Left<'o, 'e, 'n> {
        Left { outputs, entries_of, nodes: HashMap::new() }
    }

    /// The wires that the entry `from -> to` matches, but for that to an output: those to any node that the end of the entry can mean count.
    /// None past the budget of [`Namesakes`].
    fn designated(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<Designated> {
        self.namesakes(to).designated(from, to)
    }

    /// [`Namesakes::end`].
    fn end(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<&'n Loc> {
        self.namesakes(to).end(from, to)
    }

    fn namesakes(&mut self, to: &TerminalRef) -> &mut Namesakes<'o, 'e, 'n> {
        let (outputs, end) = (self.outputs, (to.node.is_label, to.node.name));
        let nodes = self.entries_of.get(&end).map(Vec::as_slice).unwrap_or_default();
        self.nodes.entry(end).or_insert_with(|| outputs.namesakes(nodes))
    }

    /// The one wire into a node of `function` that the entry designates. None for an entry that designates several wires, or none, for one that
    /// ends at an output or numbers no place of the several that its value reaches, and past the budget.
    fn node_wire(&mut self, function: &Function, from: &TerminalRef, to: &TerminalRef) -> Option<NodeWire> {
        let (outputs, entries_of) = (self.outputs, self.entries_of);
        let nodes = entries_of.get(&(to.node.is_label, to.node.name)).map(Vec::as_slice).unwrap_or_default();
        wire_among(outputs, self.namesakes(to), nodes, function, from, to)
    }

    /// The node and the wire of the entry, which ends at a node: also when the entry numbers no place of the several that its value reaches there.
    pub fn wire_into(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<(&'n Loc, usize)> {
        let found = self.designated(from, to)?;
        let entries_of = self.entries_of;
        let loc = entries_of.get(&(to.node.is_label, to.node.name))?.get(found.node)?;
        (!self.outputs.takes(from, to, Some(loc))).then_some((loc, found.wire?))
    }

    /// The `wire` entries of `items` that designate one of the wires `asked`, whatever names of its value they write (`LC5007`). None for an
    /// `asked` that designates several wires, or none. An entry past the budget of [`Namesakes`] is not among them.
    pub fn of_wires<'i>(&mut self, function: &Function, asked: &[Asked], items: impl Iterator<Item = &'i LayoutItem>) -> HashSet<Id> {
        let outputs = self.outputs;
        let end = |to: &TerminalRef| (to.node.is_label, to.node.name);
        let ends: HashSet<(bool, Name)> = asked.iter().map(|wire| end(&wire.to)).collect();
        let (mut wires, mut placed, mut given) = (HashSet::new(), HashSet::new(), HashSet::new());
        for Asked { from, to, node } in asked {
            let wire = match node {
                Some(node) => {
                    let alone = std::slice::from_ref(node);
                    wire_among(outputs, &mut outputs.namesakes(alone), alone, function, from, to)
                }
                None => self.node_wire(function, from, to),
            };
            match wire {
                Some((node, wire, input)) => {
                    wires.insert((node, wire, input));
                    if matches!(input, Some(Terminal::Place(_))) {
                        placed.insert((node, wire));
                    }
                }
                None => given.extend(outputs.end_given(from, to)),
            }
        }
        let mut found = HashSet::new();
        for item in items {
            let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
            if !ends.contains(&end(to)) {
                continue;
            }
            let is_asked = match self.node_wire(function, from, to) {
                // An input without a name, as the selector of a structure, has its place too.
                Some((node, wire, None)) => wires.contains(&(node, wire, None)) || placed.contains(&(node, wire)),
                Some((node, wire, Some(input))) => {
                    wires.contains(&(node, wire, Some(input))) || (matches!(input, Terminal::Place(_)) && wires.contains(&(node, wire, None)))
                }
                None => outputs.end_given(from, to).is_some_and(|end| given.contains(&end)),
            };
            if is_asked {
                found.insert(item.id);
            }
        }
        found
    }

    /// Whether a wire is left for the entry. Past the budget, one can be.
    fn is_left(&mut self, from: &TerminalRef, to: &TerminalRef) -> bool {
        self.designated(from, to).is_none_or(|found| found.count > 0)
    }

    /// Whether several wires match the entry, all to nodes, so that it designates none (`LC5006`). Past the budget, it is taken to
    /// designate one.
    pub fn is_ambiguous(&mut self, from: &TerminalRef, to: &TerminalRef) -> bool {
        self.outputs.takes_by_name(from, to) == Some(false) && self.designated(from, to).is_some_and(|found| found.count > 1)
    }
}

/// [`Left::node_wire`], for an entry that ends at one of `nodes`, those of `namesakes`.
fn wire_among(
    outputs: &OutputWires<'_>,
    namesakes: &mut Namesakes<'_, '_, '_>,
    nodes: &[Loc],
    function: &Function,
    from: &TerminalRef,
    to: &TerminalRef,
) -> Option<NodeWire> {
    let found = namesakes.designated(from, to)?;
    let (wire, loc) = (found.wire?, nodes.get(found.node)?);
    let node = scope::statement(function, loc)?.id;
    let is_one = !outputs.takes(from, to, Some(loc)) && !several_places(namesakes, from, to, &found);
    is_one.then_some((node, wire, found.input))
}

/// Whether the entry, which designates `found`, stands for several places of its value in an array or in a variadic parameter (spec 11). Past
/// the budget, it can.
fn several_places(namesakes: &Namesakes<'_, '_, '_>, from: &TerminalRef, to: &TerminalRef, found: &Designated) -> bool {
    let node = TerminalRef { terminal: None, ..*to };
    let Some(inputs) = namesakes.inputs(from, &node, found, usize::MAX) else { return true };
    let is_meant = |input: &&EntryInput| match input {
        EntryInput::Written(terminal) => to.terminal.is_none() || terminal.param().map(Terminal::Name) == to.terminal,
        EntryInput::Unwritten(_) => to.terminal.is_none(),
        EntryInput::Value(_) => false,
    };
    inputs.iter().filter(is_meant).count() > 1
}

/// Whether the entry `from -> to`, without a terminal, has to name its input to designate a wire that has one: `check` matches several wires, by a
/// second name of the value too, or one to an input without a name, which such an entry designates (spec 11).
pub(crate) fn needs_its_input(edit: &Edit, judge: &dyn Judge, from: &TerminalRef, to: &TerminalRef) -> Result<bool, EditError> {
    let function = edit.body_function()?;
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, edit.file.layout.iter().flat_map(|layout| &layout.items));
    let found = Left::of(&outputs, &entries_of).designated(from, to);
    Ok(found.is_some_and(|found| found.count > 1 || found.unnamed > 0))
}

/// The `wire` entries that designate the wire of the entry `from -> to` ([`Left::of_wires`]).
pub(crate) fn of_one_wire(edit: &Edit, judge: &dyn Judge, from: &TerminalRef, to: &TerminalRef) -> Result<HashSet<Id>, EditError> {
    of_these_wires(edit, judge, &[Asked { from: *from, to: *to, node: None }])
}

/// The `wire` entries that designate one of the wires `asked` ([`Left::of_wires`]).
pub(crate) fn of_these_wires(edit: &Edit, judge: &dyn Judge, asked: &[Asked]) -> Result<HashSet<Id>, EditError> {
    let end = |to: &TerminalRef| (to.node.is_label, to.node.name);
    let ends: HashSet<(bool, Name)> = asked.iter().map(|wire| end(&wire.to)).collect();
    let at_an_end = |item: &LayoutItem| matches!(&item.kind, LayoutKind::Wire { to, .. } if ends.contains(&end(to)));
    let items = || edit.file.layout.iter().flat_map(|layout| &layout.items);
    if !items().any(at_an_end) {
        return Ok(HashSet::new());
    }
    let function = edit.body_function()?;
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, items());
    Ok(Left::of(&outputs, &entries_of).of_wires(function, asked, items()))
}

/// The node of each `wire`, `node` and `frame` entry that names one of these nodes by the name of its line, by the id of the entry, before a
/// command renames the line and leaves the name to another value or to an output ([`follow_names`]). An entry that ends at an output is not
/// among them, nor one that designates no node, or several.
pub(crate) fn nodes_named(edit: &Edit, judge: &dyn Judge, is_renamed: impl Fn(Name) -> bool) -> Result<HashMap<Id, Loc>, EditError> {
    let mut found = HashMap::new();
    let Some(layout) = &edit.file.layout else { return Ok(found) };
    let is_asked = |node: &NodeRef| !node.is_label && is_renamed(node.name);
    let asked = |item: &LayoutItem| match &item.kind {
        LayoutKind::Wire { to, .. } => is_asked(&to.node),
        LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => is_asked(node),
        _ => false,
    };
    if !layout.items.iter().any(asked) {
        return Ok(found);
    }
    let function = edit.body_function()?;
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, &layout.items);
    let mut left = Left::of(&outputs, &entries_of);
    for item in layout.items.iter().filter(|item| asked(item)) {
        let node = match &item.kind {
            LayoutKind::Wire { from, to, .. } => left.wire_into(from, to).map(|(loc, _)| loc),
            LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => named_by(&entries_of, node),
            _ => None,
        };
        found.extend(node.map(|loc| (item.id, loc.clone())));
    }
    Ok(found)
}

/// The ends of the entries of `layout` that name `value`, a value of a line, by the id of the entry, before a command renames it and leaves its
/// name to other values: those of the wires that start at it, whatever other name of its value their end reads, and those that end at its line,
/// a node or what gives an output. By a second name (`v = g`), another value of the name can be on the same wire: the entry starts at the one
/// that the name reads where the entry ends (R-2, R-3). An entry that designates no wire, or several, names none of them, nor does an open wire:
/// of a name of several values, it starts at an input or at none ([`crate::open::owners`]).
pub(crate) fn entries_of(edit: &Edit, judge: &dyn Judge, value: &Value) -> Result<HashMap<Id, Ends>, EditError> {
    let mut found = HashMap::new();
    let (Some(layout), Bound::Line(line, _)) = (&edit.file.layout, &value.bound) else { return Ok(found) };
    let is_named = |node: &NodeRef| !node.is_label && node.name == value.name;
    let asked = |item: &LayoutItem| match &item.kind {
        LayoutKind::Wire { from, to, .. } => is_named(&from.node) || is_named(&to.node),
        LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => is_named(node),
        _ => false,
    };
    if !layout.items.iter().any(asked) {
        return Ok(found);
    }
    let function = edit.body_function()?;
    let nodes_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, &layout.items);
    let mut left = Left::of(&outputs, &nodes_of);
    let own = outputs.id_of(value);
    let wire = own.and_then(|id| outputs.wire_of(id));
    let is_another = |id: usize| Some(id) != own && outputs.wire_of(id) == wire;
    let inside_ends = LazyCell::new(|| outputs.inside_ends(is_another));
    let read_at = |node: &Loc, from: &TerminalRef, to: &TerminalRef| {
        let inside = scope::statement(function, node).and_then(|line| inside_ends.end(line.id, from, to));
        outputs.value_read(value.name, &inside.map_or_else(|| node.body.clone(), |end| node.sub(end.sub)))
    };
    let gives = |output: Name| outputs.given_by(output).is_some_and(|(giver, _)| giver == line);
    for item in layout.items.iter().filter(|item| asked(item)) {
        let ends = match &item.kind {
            LayoutKind::Wire { from, to, .. } => match left.wire_into(from, to) {
                Some((node, carried)) => {
                    let starts = is_named(&from.node) && wire == Some(carried) && !read_at(node, from, to).is_some_and(is_another);
                    Ends { starts, ends: node == line }
                }
                None if outputs.end_given(from, to).is_some() => {
                    let is_taken = wire.is_some_and(|wire| outputs.takes_wire(wire, to.node.name));
                    let starts = is_taken && !outputs.value_read(value.name, &[]).is_some_and(is_another);
                    Ends { starts, ends: gives(to.node.name) }
                }
                None => Ends::default(),
            },
            LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => {
                Ends { starts: false, ends: named_by(&nodes_of, node) == Some(line) }
            }
            _ => continue,
        };
        found.insert(item.id, ends);
    }
    Ok(found)
}

/// Gives each entry of `nodes`, as [`nodes_named`] found them, the name that the line of its node has now.
pub(crate) fn follow_names(edit: &mut Edit, nodes: &HashMap<Id, Loc>) -> Result<(), EditError> {
    if nodes.is_empty() {
        return Ok(());
    }
    let function = edit.body_function()?;
    let name_of = |loc: &Loc| scope::statement(function, loc).and_then(scope::line_name);
    let names: HashMap<Id, Name> = nodes.iter().filter_map(|(id, loc)| Some((*id, name_of(loc)?))).collect();
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        let Some(name) = names.get(&item.id) else { continue };
        match &mut item.kind {
            LayoutKind::Wire { to, .. } => to.node.name = *name,
            LayoutKind::Node { node, .. } | LayoutKind::Frame { node: Some(node), .. } => node.name = *name,
            _ => {}
        }
    }
    Ok(())
}

/// The `wire` entries to a name that several nodes have, before a command takes some nodes away: by the id of each that a wire to these nodes
/// matches, whether the node where that wire ends is one that `goes`. [`crate::keep`] follows the entries to the other names.
pub(crate) fn to_namesakes(edit: &Edit, judge: &dyn Judge, goes: &dyn Fn(&Loc) -> bool) -> Result<HashMap<Id, bool>, EditError> {
    let mut found = HashMap::new();
    let Some(layout) = &edit.file.layout else { return Ok(found) };
    let function = edit.body_function()?;
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, &layout.items);
    let mut left = Left::of(&outputs, &entries_of);
    for item in &layout.items {
        let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
        let is_shared = entries_of.get(&(to.node.is_label, to.node.name)).is_some_and(|nodes| nodes.len() > 1);
        if !is_shared || outputs.takes_by_name(from, to) != Some(false) {
            continue;
        }
        if left.designated(from, to).is_some_and(|matched| matched.count > 0) {
            found.insert(item.id, left.end(from, to).is_some_and(goes));
        }
    }
    Ok(found)
}

/// Takes out of `layout` the entries of `before`, as [`to_namesakes`] gave them, whose node went or that no wire matches any more.
pub(crate) fn forget_unwired(edit: &mut Edit, judge: &dyn Judge, before: &HashMap<Id, bool>) -> Result<(), EditError> {
    if before.is_empty() {
        return Ok(());
    }
    let mut gone: HashSet<Id> = HashSet::new();
    if let Some(layout) = &edit.file.layout {
        let function = edit.body_function()?;
        let entries_of = entry_index(function, &index(function));
        let outputs = OutputWires::of(edit, judge, function, &layout.items);
        let mut left = Left::of(&outputs, &entries_of);
        for item in &layout.items {
            if let (LayoutKind::Wire { from, to, .. }, Some(went)) = (&item.kind, before.get(&item.id))
                && (*went || !left.is_left(from, to))
            {
                gone.insert(item.id);
            }
        }
    }
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !gone.contains(&item.id));
    }
    Ok(())
}

/// The nodes that `nodes` names, in one frame, as a function `clipboard`, for what they become.
pub(crate) fn clip(edit: &Edit, judge: &dyn Judge, nodes: &[String], becomes: Becomes) -> Result<Clipped, EditError> {
    let moves = becomes == Becomes::Function;
    let verb = if moves { "moved into a function" } else { "copied" };
    let function = edit.body_function()?;
    let nodes_of = index(function);
    let mut outer = resolve(edit, &nodes_of, nodes)?;
    outer.sort();
    let Some(body_path) = outer.first().map(|first| first.body.clone()) else {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    };
    if outer.iter().any(|loc| loc.body != body_path) {
        return Err(EditError::invalid("nodes", format!("the nodes {verb} are in one frame: the body of the function, of a loop, or an arm")));
    }
    let frame = body_path.len();
    if outer.iter().filter_map(|loc| scope::statement(function, loc)).any(loop_only) {
        return Err(EditError::invalid(
            "nodes",
            format!("a `next`, a `collect` or an `until` stays in its loop: the nodes {verb} make the body of a function, which holds none (R-6)"),
        ));
    }
    // Each selected statement by its index in its body, with its place in the function `clipboard`.
    let position: HashMap<usize, usize> = outer.iter().enumerate().map(|(at, loc)| (loc.index, at)).collect();
    let is_held = |loc: &Loc| holds(&outer, loc);
    let held: Vec<Loc> = scope::all(function).into_iter().filter(is_held).collect();

    // The values, and which of them the selection binds. Whether a place reads one of these is asked of the value, never of its name: a
    // value bound inside can hide one from outside (R-3).
    let bindings = Bindings::of(scope::values(function));
    let inside: Vec<bool> =
        bindings.values.iter().map(|value| matches!(&value.bound, Bound::Line(loc, _) | Bound::Head(loc, _) if is_held(loc))).collect();
    let is_inside = |id: usize| inside.get(id).is_some_and(|inside| *inside);
    let names_bound = |wanted: bool| -> HashSet<Name> {
        bindings.values.iter().zip(&inside).filter(|(_, inside)| **inside == wanted).map(|(value, _)| value.name).collect()
    };
    let (bound_inside, bound_outside) = (names_bound(true), names_bound(false));
    // The names that the nodes selected bind in their frame.
    let top: HashSet<Name> = outer.iter().filter_map(|loc| scope::statement(function, loc)).flat_map(scope::targets).collect();

    let entries_of = entry_index(function, &nodes_of);
    let layout = || edit.file.layout.iter().flat_map(|layout| &layout.items);
    let outputs = OutputWires::of(edit, judge, function, layout());
    let wired = layout().any(|item| matches!(item.kind, LayoutKind::Wire { .. }));
    let mut carried = Carried {
        function,
        outer: &outer,
        moves,
        bindings: &bindings,
        inside: &inside,
        bound_inside: &bound_inside,
        bound_outside: &bound_outside,
        top: &top,
        nodes_of: &nodes_of,
        entries_of: &entries_of,
        outputs: &outputs,
        inside_ends: if wired { InsideEnds::of(function, &bindings, &bindings.wires(function), is_inside) } else { InsideEnds::default() },
        second_names: second_names(function, &outer),
        namesakes: HashMap::new(),
        is_held: &is_held,
        left: None,
        lines: HashMap::new(),
    };
    // The entries of `layout` of what is copied, each read once: the place and the view of a node, the route of a wire
    // between the nodes selected or inside what they hold (an order wire from a label too), with whether it is in the
    // frame of the selection.
    let mut entries: HashMap<Loc, (Option<Point>, Look)> = HashMap::new();
    let owned = crate::open::owners(edit, function);
    let mut sizes: HashMap<Loc, Point> = HashMap::new();
    let mut wires: Vec<Kept> = Vec::new();
    let mut leaves: HashSet<Id> = HashSet::new();
    for item in layout() {
        match &item.kind {
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {}
            // A notch goes with its structure, when the text made has its value too (`set_layout`), and an output with its own.
            LayoutKind::Notch { node, .. } | LayoutKind::Output { node, .. } => {
                let held = named_by(&entries_of, node).filter(|loc| is_held(loc)).and_then(|loc| scope::statement(function, loc));
                if let Some(statement) = held {
                    leaves.insert(item.id);
                    wires.push(Kept::beside(item.clone(), statement.id));
                }
            }
            LayoutKind::Frame { node: Some(node), size } => {
                let Some(loc) = named_by(&entries_of, node).filter(|loc| is_held(loc)) else { continue };
                leaves.insert(item.id);
                if let (Some(x), Some(y)) = (value_of(edit, &size.x), value_of(edit, &size.y)) {
                    sizes.insert(loc.clone(), Point { x, y });
                }
            }
            LayoutKind::Node { node, at, size, view } => {
                let Some(loc) = named_by(&entries_of, node).filter(|loc| is_held(loc)) else { continue };
                leaves.insert(item.id);
                let at = at.as_ref().and_then(|point| point_of(edit, point));
                let size = size.as_ref().and_then(|size| point_of(edit, size));
                entries.insert(loc.clone(), (at, Look { size, view: *view }));
            }
            // An open wire goes with the node that gives its value, or that binds it for one of its bodies.
            LayoutKind::OpenWire { from, .. } => {
                let Some(value) = owned.get(from) else {
                    // Several bodies bind the name, or none.
                    if !bound_outside.contains(from) {
                        leaves.insert(item.id);
                    }
                    continue;
                };
                let (loc, in_frame) = match &value.bound {
                    Bound::Line(loc, _) => (loc, loc.body.len() == frame),
                    Bound::Head(loc, _) => (loc, false),
                    Bound::Input => continue,
                };
                if is_held(loc) {
                    leaves.insert(item.id);
                    let start = bindings.read(*from, &value.seen_in);
                    wires.push(Kept {
                        item: item.clone(),
                        in_frame,
                        node: None,
                        start,
                        crosses: false,
                        unsure: false,
                        renamed: false,
                        to_output: false,
                    });
                }
            }
            LayoutKind::Wire { from, to, .. } => {
                let (leaving, kept) = carried.wire(item, from, to);
                leaves.extend(leaving.then_some(item.id));
                wires.extend(kept);
            }
        }
    }
    drop(carried);

    // Where each node is, before anything moves: its entry, or where the drawing places it; none when it is not drawn.
    let free = held.iter().any(|loc| entries.get(loc).is_none_or(|(fixed, _)| fixed.is_none()));
    let drawn = if free { judge.places(&edit.path, &edit.original) } else { Vec::new() };
    let mut on_line: HashMap<u32, Vec<&crate::Place>> = HashMap::new();
    let mut by_name: HashMap<&str, &crate::Place> = HashMap::new();
    for place in &drawn {
        on_line.entry(place.line).or_default().push(place);
        by_name.entry(place.name.as_str()).or_insert(place);
    }
    let mut at: Vec<(Loc, Point, Look)> = Vec::new();
    for loc in &held {
        let (fixed, look) = entries.get(loc).copied().unwrap_or_default();
        let point = fixed.or_else(|| {
            // As `layout::drawn_at` finds it.
            let name = designated(&nodes_of, function, loc).map(|named| shown(edit, named));
            let here = edit.lines.get(loc).and_then(|line| on_line.get(line)).map(Vec::as_slice).unwrap_or_default();
            crate::layout::pick_place(here, name.as_deref(), |name| by_name.get(name).copied()).map(|place| place.at)
        });
        let Some(point) = point else { continue };
        at.push((loc.clone(), point, look));
    }
    // The selected ones are counted from the top-left corner of the selection.
    let corner =
        |pick: fn(&Point) -> i64| at.iter().filter(|(loc, _, _)| loc.body.len() == frame).map(|(_, point, _)| pick(point)).min().unwrap_or(0);
    let origin = Point { x: corner(|point| point.x), y: corner(|point| point.y) };

    // What the selection reads from outside.
    let enters = |name: Name, seen_in: &[Step]| match bindings.read(name, seen_in) {
        Some(id) => (!is_inside(id)).then_some((name, Some(id))),
        // A body beside the reader alone binds the name, in a file under repair: no value enters, and a copy leaves the name out.
        None => bound_outside.contains(&name).then_some((name, None)),
    };
    // The inputs of a new function are in the order of the text (commands.md 9.8). A copy takes its values out in that of the statements: which
    // one goes first tells whether an argument is left out or gets a hole.
    let order = if moves { Order::Text } else { Order::Statements };
    let (read, waited) = values_read(edit, judge, function, &held, order, enters);
    let waited: HashSet<Name> = waited.into_iter().collect();
    // Without the notifiers: a copy keeps the name of a source, which has no hole (spec 14.5). A name that a line of the copy binds there too
    // is taken out only when its readers read the input of the function that has the name of an output (R-2): the copy has no such input.
    let is_input = |id: usize| bindings.values.get(id).is_some_and(|value| value.bound == Bound::Input);
    let is_taken_out = |name: &Name, id: Option<usize>| !top.contains(name) || id.is_some_and(is_input);
    let outside: Vec<Name> =
        read.iter().filter(|((name, id), is_source)| !is_source && is_taken_out(name, *id)).map(|((name, _), _)| *name).collect();
    let heard: HashSet<Name> = read.iter().filter(|(_, is_source)| *is_source).map(|((name, _), _)| *name).collect();
    let mut entering: Vec<usize> = read.into_iter().filter_map(|((_, id), _)| id).collect();
    once(&mut entering);
    let labels: Vec<Name> =
        scope::labels(function).into_iter().filter(|(label, loc)| !is_held(loc) && waited.contains(label)).map(|(label, _)| label).collect();

    // The function `clipboard`: the selected statements, in the order of the text.
    let statements = outer.iter().filter_map(|loc| scope::statement(function, loc).cloned()).collect();
    let mut clip = edit.derived(File {
        version: 1,
        header_comment: None,
        use_comments: Vec::new(),
        uses: Vec::new(),
        decl: Decl::Function(Function {
            id: function.id,
            comments: Attached::default(),
            name: function.name,
            signature: Signature { generics: Vec::new(), params: Vec::new(), params_end: Vec::new(), outputs: Vec::new(), outputs_end: Vec::new() },
            open: None,
            body: Body { statements, end: Vec::new() },
        }),
        panel: None,
        layout: None,
        terminals: None,
        outline: None,
        icon: None,
        end: Vec::new(),
    });
    let name = clip.intern(CLIPBOARD);
    clip.body_function_mut()?.name = name;

    // Its `layout`: a `node … at` entry for each node that has a name, and the routes of the wires between them.
    let clip_function = clip.body_function()?.clone();
    // A second name of a value that stays behind is still one here (`d = step.low`), though nothing binds `step` any more.
    let second = lines_of_second_names(function, &[]);
    let clip_nodes = index_without(&clip_function, &index(&clip_function), |_, line| second.contains(&line.id));
    let mut items = Vec::new();
    let drawn = at.iter().any(|(loc, _, _)| loc.body.len() == frame);
    for (loc, point, look) in at {
        let selected = loc.body.get(frame).map_or(loc.index, |step| step.stmt);
        let Some(&place_index) = position.get(&selected) else { continue };
        // In the function `clipboard`, the body path of `loc` starts at the selected statement, now at `place_index`.
        let mut body: Vec<Step> = loc.body.get(frame..).map(<[Step]>::to_vec).unwrap_or_default();
        let place = match body.first_mut() {
            Some(first) => {
                first.stmt = place_index;
                Loc { body, index: loc.index }
            }
            None => Loc { body, index: place_index },
        };
        let Some(named) = designated(&clip_nodes, &clip_function, &place) else { continue };
        let point = if loc.body.len() == frame { Point { x: point.x - origin.x, y: point.y - origin.y } } else { point };
        if in_range(point, "nodes").is_err() {
            return Err(EditError::invalid(
                "nodes",
                format!("the nodes selected are more than {MAX_COORDINATE} apart: a copy counts them from their top-left corner"),
            ));
        }
        let in_frame = loc.body.len() == frame;
        let node = clip_function.body.statements.get(place_index).filter(|_| in_frame).map(|line| line.id);
        let kept = |item: LayoutItem, in_frame: bool| Kept {
            item,
            in_frame,
            node,
            start: None,
            crosses: false,
            unsure: false,
            renamed: false,
            to_output: false,
        };
        items.push(kept(node_item(&mut clip, named, point, look), in_frame));
        if let Some(size) = sizes.get(&loc).copied() {
            items.push(kept(frame_item(&mut clip, named, size), false));
        }
    }
    for mut wire in wires {
        if wire.in_frame {
            shift_wire(&mut clip, &mut wire.item.kind, Point { x: -origin.x, y: -origin.y }, "nodes")?;
        }
        items.push(wire);
    }
    Ok(Clipped { clip, outer, held, bindings, inside, outside, heard, entering, waited: labels, items, leaves, origin, drawn, second })
}

/// Takes out of `items` the entries that have no wire in the function of `clip` as it is written. A copy asks only of the unsure ones, whose
/// wire can have lost its reader or its start there. In a new function, whose outputs are other ones, another entry can lose its wire too, or
/// a value can go to the output that has the name of its node; an unsure entry stays only when it names one wire (`LC5006`), and of two
/// entries of one wire (`LC5007`) one goes. A sure entry that names several wires, or none, stays when a wire of its value reaches the node,
/// and no other entry goes because of it. An entry past the budget of [`Namesakes`] stays.
pub(crate) fn settle_routes(clip: &Edit, judge: &dyn Judge, items: &mut Vec<Kept>, becomes: Becomes) -> Result<(), EditError> {
    let is_asked = |kept: &&Kept| (kept.unsure || becomes == Becomes::Function) && matches!(kept.item.kind, LayoutKind::Wire { .. });
    let asked: HashSet<Id> = items.iter().filter(is_asked).filter_map(|kept| kept.node).collect();
    if asked.is_empty() {
        return Ok(());
    }
    let function = clip.body_function()?;
    let place = |loc: Loc| {
        let id = scope::statement(function, &loc)?.id;
        asked.contains(&id).then_some((id, loc))
    };
    let places: HashMap<Id, Loc> = scope::all(function).into_iter().filter_map(place).collect();
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(clip, judge, function, items.iter().map(|kept| &kept.item));
    let mut left = Left::of(&outputs, &entries_of);
    let mut named: HashSet<(Id, usize, Option<Terminal>)> = HashSet::new();
    let mut gone: HashSet<Id> = HashSet::new();
    // The sure entries first: of two entries of one wire, the unsure one goes.
    for unsure in [false, true] {
        for kept in items.iter().filter(is_asked).filter(|kept| kept.unsure == unsure) {
            let LayoutKind::Wire { from, to, .. } = &kept.item.kind else { continue };
            let Some((id, loc)) = kept.node.and_then(|id| places.get_key_value(&id)) else { continue };
            if becomes == Becomes::Copy {
                gone.extend((!left.is_left(from, to)).then_some(kept.item.id));
                continue;
            }
            let Some(found) = left.designated(from, to) else { continue };
            let is_its_own = |wire: usize| !kept.renamed || outputs.wire_read(from.node.name, &loc.body) == Some(wire);
            let fits = if outputs.takes(from, to, Some(loc)) {
                // The terminal of the output has no name, like the end of a `yield`: when the wire reaches such an end of the node too, the
                // entry could mean either.
                loc.body.is_empty() && found.unnamed == 0
            } else {
                found.reaches
                    && match found.wire {
                        // A line `err = err2` gives the wire of `err2` the name of the input `err` too: the one wire that matches can be that
                        // one, and the route would go to it.
                        Some(wire) => (!unsure || is_its_own(wire)) && named.insert((*id, wire, found.input)),
                        None => !unsure,
                    }
            };
            if !fits {
                gone.insert(kept.item.id);
            }
        }
    }
    items.retain(|kept| !gone.contains(&kept.item.id));
    Ok(())
}

/// Takes out of the `layout` section each entry of `moved`, which a command has renamed, that designates a wire that another entry designates
/// already (`LC5007`), whatever names of its value the two write. One that names several wires, or none, one that numbers no place of the several
/// that its value reaches, whose place [`crate::keep`] writes, and one past the budget of [`Namesakes`], stay. An entry of `entering`, some of
/// `moved`, goes too when no wire is left for it.
pub(crate) fn one_per_wire(edit: &mut Edit, judge: &dyn Judge, moved: &HashSet<Id>, entering: &HashSet<Id>) -> Result<(), EditError> {
    let gone = named_in_vain(edit, judge, moved, entering)?;
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !gone.contains(&item.id));
    }
    Ok(())
}

/// The entries that [`one_per_wire`] takes out.
fn named_in_vain(edit: &Edit, judge: &dyn Judge, moved: &HashSet<Id>, entering: &HashSet<Id>) -> Result<HashSet<Id>, EditError> {
    let mut gone: HashSet<Id> = HashSet::new();
    let Some(layout) = &edit.file.layout else { return Ok(gone) };
    let end_of = |item: &LayoutItem| match &item.kind {
        LayoutKind::Wire { to, .. } => Some((to.node.is_label, to.node.name)),
        _ => None,
    };
    let ends: HashSet<(bool, Name)> = layout.items.iter().filter(|item| moved.contains(&item.id)).filter_map(end_of).collect();
    let asked: Vec<&LayoutItem> = layout.items.iter().filter(|item| end_of(item).is_some_and(|end| ends.contains(&end))).collect();
    if asked.len() <= ends.len() && entering.is_empty() {
        // Each is alone at its end.
        return Ok(gone);
    }
    let function = edit.body_function()?;
    let entries_of = entry_index(function, &index(function));
    let outputs = OutputWires::of(edit, judge, function, &layout.items);
    let mut left = Left::of(&outputs, &entries_of);
    let mut named: HashSet<NodeWire> = HashSet::new();
    // The entries that the command left as they were first: of two entries of one wire, the one renamed goes.
    for is_moved in [false, true] {
        for item in asked.iter().filter(|item| moved.contains(&item.id) == is_moved) {
            let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
            let is_twice = left.node_wire(function, from, to).is_some_and(|wire| !named.insert(wire)) && is_moved;
            if is_twice || (entering.contains(&item.id) && !left.is_left(from, to)) {
                gone.insert(item.id);
            }
        }
    }
    Ok(gone)
}

/// The `layout` section of `edit`: the entries of `items`, or none. Those of the notches take the names of the text made, or go.
pub(crate) fn set_layout(edit: &mut Edit, items: Vec<Kept>) -> Result<(), EditError> {
    let items: Vec<LayoutItem> = items.into_iter().map(|kept| kept.item).collect();
    if !items.is_empty() {
        let id = edit.id();
        edit.file.layout = Some(Layout { id, comments: Attached::default(), items, end: Vec::new() });
        crate::notches::follow(edit)?;
    }
    Ok(())
}

/// The entries of `items` that are counted from the corner of the selection, moved by `by`.
pub(crate) fn shift_items(edit: &mut Edit, items: &mut [Kept], by: Point) -> Result<(), EditError> {
    items.iter_mut().filter(|kept| kept.in_frame).try_for_each(|kept| shift_entry(edit, &mut kept.item, by, "nodes"))
}

/// An entry moved by `by`: the place of a node, the points of a wire, with the end of an open one.
pub(crate) fn shift_entry(edit: &mut Edit, item: &mut LayoutItem, by: Point, parameter: &'static str) -> Result<(), EditError> {
    match &mut item.kind {
        LayoutKind::Node { at: Some(point), .. } => shifted(edit, point, by, parameter),
        other => shift_wire(edit, other, by, parameter),
    }
}

/// Takes out of the function of `edit` each value and each label that it reads without binding them: left out, or a
/// hole (9.1), as `node.delete` takes out what a node gave. One walk for all of them, which writes what one walk for each, in
/// the order given, would write: each value has its turn.
pub(crate) fn take_out_all(edit: &mut Edit, judge: &dyn Judge, values: &[Name], labels: &[Name]) -> Result<(), EditError> {
    if values.is_empty() && labels.is_empty() {
        return Ok(());
    }
    let function = edit.body_function()?.clone();
    let turns: HashMap<Name, usize> = values.iter().enumerate().map(|(turn, name)| (*name, turn)).collect();
    let labels: HashSet<Name> = labels.iter().copied().collect();
    let bindings = Bindings::of(scope::values(&function));
    // The turn of the value from outside that `name` reads in the body `seen_in`: none where a body between them binds the name (R-3).
    let turn_of = |name: Name, seen_in: &[Step]| -> Option<usize> {
        let turn = *turns.get(&name)?;
        let nearest = bindings.read(name, seen_in).and_then(|id| bindings.values.get(id));
        nearest.is_none_or(|value| value.seen_in.is_empty()).then_some(turn)
    };
    // An element parameter is no value: it is read where an element is named too (spec 10.1), and no value is read there.
    let element_params: HashSet<Name> = function.signature.params.iter().filter(|param| param.element).map(|param| param.name).collect();
    for loc in scope::all(&function) {
        let Some(statement) = scope::statement(&function, &loc) else { continue };
        let mut holes: HashMap<usize, usize> = HashMap::new();
        for of_elements in [false, true] {
            if of_elements && element_params.is_empty() {
                continue;
            }
            let turn_here = |name: Name, seen_in: &[Step]| turn_of(name, seen_in).filter(|_| element_params.contains(&name) == of_elements);
            let apart = |input: &Input| input.takes_no_value() && !(of_elements && input.element);
            let found = slots_apart(edit, judge, statement, &loc, apart, |name, seen_in| turn_here(name, seen_in).is_some());
            let Some(target) = scope::statement_mut(edit.body_function_mut()?, &loc) else { continue };
            for (slot, seen_in) in found {
                let Some(read) = operand_mut(target, slot) else { continue };
                // What becomes a hole as a whole reads one name.
                let turn = Cell::new(0);
                hole_where_read(read, &|name| turn_here(name, &seen_in).inspect(|found| turn.set(*found)).is_some());
                if let (Operand::Hole(_), Slot::Arg(index)) = (read, slot) {
                    holes.insert(index, turn.get());
                }
            }
        }
        let args = args(statement).unwrap_or_default();
        if !holes.is_empty() {
            leave_out_holes(edit, judge, left_out_in_turn(args, &holes).into_iter().map(|index| (loc.clone(), index)).collect())?;
        }
        if args.iter().any(|arg| matches!(arg, Arg::After { .. }))
            && let Some(args) = scope::statement_mut(edit.body_function_mut()?, &loc).and_then(args_mut)
        {
            out_of_after(args, |reference| match reference {
                OrderRef::Value(read) => reads_one(read, &|name| turn_of(name, &loc.body).is_some()),
                OrderRef::Label(label) => labels.contains(&label.name),
            });
        }
    }
    Ok(())
}

/// Of the arguments that became `holes`, by their index with the turn of the value that each read, those that can go at their turn: a
/// positional one is judged once, and stays when the one after it is still there then ([`leave_out_args`](crate::places::leave_out_args)).
fn left_out_in_turn(args: &[Arg], holes: &HashMap<usize, usize>) -> Vec<usize> {
    let mut found = Vec::new();
    // The turn at which the positional argument after this one can go; `usize::MAX` for one that stays.
    let mut after = 0;
    for (index, arg) in args.iter().enumerate().rev() {
        let Arg::Value { name, .. } = arg else { continue };
        let turn = holes.get(&index).copied();
        if turn.is_some_and(|turn| name.is_some() || turn >= after) {
            found.push(index);
        }
        if name.is_none() {
            after = turn.unwrap_or(usize::MAX);
        }
    }
    found
}

/// Each once, in the order first met.
pub(crate) fn once<T: Copy + Eq + Hash>(found: &mut Vec<T>) {
    let mut seen = HashSet::new();
    found.retain(|one| seen.insert(*one));
}

/// What the fragment reads without binding it where it reads it: its inputs, a name read alone that no line of its body
/// binds (a reader inside a structure that binds it sees that one, R-3), the labels its `after:` waits for and that it
/// lacks.
fn unbound(function: &Function) -> (Vec<Name>, Vec<Name>) {
    let at_top: HashSet<Name> = function.body.statements.iter().flat_map(scope::targets).collect();
    let labels: HashSet<Name> = scope::labels(function).into_iter().map(|(label, _)| label).collect();
    let (read, waited) = reads_of(function, &scope::all(function), Order::Statements, true, slots, |_| Vec::new(), |name, _| Some(name));
    let mut values: Vec<Name> = function.signature.params.iter().map(|param| param.name).collect();
    values.extend(read.into_iter().map(|(name, _)| name).filter(|name| !at_top.contains(name)));
    once(&mut values);
    (values, waited.into_iter().filter(|label| !labels.contains(label)).collect())
}

/// The names that the lines of a text read, the first name of a path and the source of an arm included. A paste takes out a value that the text
/// reads and does not bind, but keeps these two as written: a value of the text that took such a name would be read there.
pub(crate) fn names_in_text(edit: &Edit, function: &Function) -> Vec<String> {
    let (read, _) = reads_of(function, &scope::all(function), Order::Statements, false, slots, sources, |name, _| Some(name));
    read.into_iter().map(|(name, _)| edit.text(name).to_owned()).collect()
}

/// Renames, in one pass, each line of the function of `edit` whose name `values` maps, with each reader that sees one
/// of these lines (not the carry, the pattern or the clause of a structure that hides it, R-3), each label that
/// `labels` maps with the `after:` that wait for it, their entries of `layout`, with the input that a `wire` entry names by such a value, and
/// the outputs of the function, which tell a `wire` entry that ends at one ([`end_of`]).
fn rename_all(edit: &mut Edit, judge: &dyn Judge, values: &HashMap<Name, Name>, labels: &HashMap<Name, Name>) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    // The names that the lines of each body bind.
    let mut bound: HashMap<Vec<Step>, HashSet<Name>> = HashMap::new();
    for loc in &scope::all(&function) {
        if let Some(statement) = scope::statement(&function, loc) {
            bound.entry(loc.body.clone()).or_default().extend(scope::targets(statement));
        }
    }
    let inputs: HashSet<Name> = function.signature.params.iter().map(|param| param.name).collect();
    // An element that the text declares is no value, whatever line has its name (R-23).
    let declared = elements(edit, &function);
    // Whether a reader in the body `reader` sees a line that binds `name`, and not a head that hides it, nor an input of its name (R-2).
    let sees_line = |name: Name, reader: &[Step]| -> bool {
        for depth in (0..=reader.len()).rev() {
            let Some(path) = reader.get(..depth) else { return false };
            if path.is_empty() && inputs.contains(&name) {
                return false;
            }
            if bound.get(path).is_some_and(|names| names.contains(&name)) {
                return true;
            }
            let Some((last, outer)) = path.split_last() else { return false };
            let held = scope::body(&function, outer).and_then(|body| body.statements.get(last.stmt));
            if held.is_some_and(|statement| scope::head_names(statement, last.sub).contains(&name)) {
                return false;
            }
        }
        false
    };
    let rename_reads = |read: &mut Operand, seen_in: &[Step]| {
        let mut names = Vec::new();
        read_names(read, false, &mut names);
        for name in names {
            if let Some(to) = values.get(&name)
                && sees_line(name, seen_in)
            {
                crate::places::rename_read(read, name, *to);
            }
        }
    };
    // The entries whose input has the name of a value that crosses the edge of a structure there, or of the notifier of an arm (spec 11), each
    // with the name that this value takes.
    let inputs_renamed: HashMap<Id, Name> = {
        let entries = || edit.file.layout.iter().flat_map(|layout| &layout.items);
        let entries_of = entry_index(&function, &index(&function));
        let outputs = OutputWires::of(edit, judge, &function, entries());
        let mut left = Left::of(&outputs, &entries_of);
        let input_renamed = |item: &LayoutItem| {
            let LayoutKind::Wire { from, to, .. } = &item.kind else { return None };
            let Some(Terminal::Name(input)) = to.terminal else { return None };
            let renamed = *values.get(&input)?;
            let node = left.end(from, to)?;
            let follows = enters_by_its_name(scope::statement(&function, node)?, input) && sees_line(input, &node.body);
            follows.then_some((item.id, renamed))
        };
        entries().filter_map(input_renamed).collect()
    };
    let places = value_places(edit, judge, &function, |name, _| values.contains_key(&name));
    let target = edit.body_function_mut()?;
    for (loc, slots_of) in &places {
        let Some(statement) = scope::statement_mut(target, loc) else { continue };
        if let Some(label) = &mut statement.label
            && let Some(to) = labels.get(&label.name)
        {
            label.name = *to;
        }
        if let StatementKind::Binding { targets, .. } = &mut statement.kind {
            for each in targets.iter_mut() {
                if let Target::Name(_, name) = each
                    && let Some(to) = values.get(name)
                {
                    *name = *to;
                }
            }
        }
        for (slot, seen_in) in slots_of {
            if let Some(read) = operand_mut(statement, *slot) {
                rename_reads(read, seen_in);
            }
        }
        for arg in args_mut(statement).into_iter().flat_map(|args| args.iter_mut()) {
            let Arg::After { refs, .. } = arg else { continue };
            for reference in refs.iter_mut() {
                match reference {
                    OrderRef::Value(read) => rename_reads(read, &loc.body),
                    OrderRef::Label(label) => {
                        if let Some(to) = labels.get(&label.name) {
                            label.name = *to;
                        }
                    }
                }
            }
        }
        // The sources of all the arms are read in the body that holds the `events` (spec 6.5), so each name is asked about once.
        let mut seen: HashMap<Name, bool> = HashMap::new();
        rename_each_source(statement, |name| {
            let to = values.get(&name).copied().filter(|_| !declared.contains(&name))?;
            seen.entry(name).or_insert_with(|| sees_line(name, &loc.body)).then_some(to)
        });
    }
    for output in &mut target.signature.outputs {
        output.name = values.get(&output.name).copied().unwrap_or(output.name);
    }
    let of = |node: &mut NodeRef| {
        let map = if node.is_label { labels } else { values };
        if let Some(to) = map.get(&node.name) {
            node.name = *to;
        }
    };
    for item in edit.file.layout.iter_mut().flat_map(|layout| layout.items.iter_mut()) {
        match &mut item.kind {
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {}
            LayoutKind::Notch { node, value: name, .. } | LayoutKind::Output { node, output: name, .. } => {
                of(node);
                *name = values.get(name).copied().unwrap_or(*name);
            }
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => of(node),
            LayoutKind::Wire { from, to, .. } => {
                of(&mut from.node);
                of(&mut to.node);
                if let Some(input) = inputs_renamed.get(&item.id) {
                    to.terminal = Some(Terminal::Name(*input));
                }
            }
            LayoutKind::OpenWire { from, .. } => *from = values.get(from).copied().unwrap_or(*from),
        }
    }
    Ok(())
}

/// The named constants of a function (`limit = 240 V`), by name.
fn constants(edit: &Edit, judge: &dyn Judge, function: &Function) -> HashSet<Name> {
    let mut found = HashSet::new();
    for loc in scope::all(function) {
        if let Some(StatementKind::Binding { targets, value: Rhs::Operand(held) }) = scope::statement(function, &loc).map(|line| &line.kind)
            && let [Target::Name(_, name)] = targets.as_ref()
            && (crate::add::is_constant(held) || crate::add::names_a_function(edit, judge, held))
        {
            found.insert(*name);
        }
    }
    found
}

/// Of the constants `among` of the function of `edit`, those whose name nobody chose, each with what it is named after
/// (notation 2.7, "Its name"): an input that it feeds, or `constant`.
fn unchosen(edit: &Edit, judge: &dyn Judge, among: &HashSet<Name>) -> Result<HashMap<Name, String>, EditError> {
    let function = edit.body_function()?;
    let mut found: HashMap<Name, String> = HashMap::new();
    for &name in &constants(edit, judge, function) {
        if among.contains(&name) && labcraft_format::numbering_after(edit.text(name), NAMELESS).is_some() {
            found.insert(name, NAMELESS.to_owned());
        }
    }
    let mut read = Vec::new();
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let mut callable = None;
        let mut position = 0;
        for (slot, _) in slots(statement, &loc) {
            // An argument by its position, counted here: `input_name` counts them again for each.
            let at = match slot {
                Slot::Arg(index) if matches!(args(statement).and_then(|args| args.get(index)), Some(Arg::Value { name: None, .. })) => {
                    position += 1;
                    Some(position - 1)
                }
                _ => None,
            };
            read.clear();
            if let Some(operand) = operand(statement, slot) {
                read_names(operand, true, &mut read);
            }
            read.retain(|name| among.contains(name) && !found.contains_key(name));
            if read.is_empty() {
                continue;
            }
            let base = match at {
                Some(at) => callable
                    .get_or_insert_with(|| crate::delete::callee(edit, judge, statement))
                    .as_ref()
                    .and_then(|callable| callable.inputs.get(at).or(callable.inputs.last().filter(|input| input.variadic)))
                    .map(|input| input.name.clone()),
                None => crate::wire::input_name(edit, judge, statement, slot),
            };
            let Some(base) = base else { continue };
            for &name in &read {
                if labcraft_format::numbering_after(edit.text(name), &base).is_some() {
                    found.insert(name, base.clone());
                }
            }
        }
    }
    Ok(found)
}

/// The fragment, in `edit` in place of the file: what it reads from outside taken out, its names free in the function
/// (`taken`, with those of its open wires, `left_open`; `unchosen`, its constants whose name nobody chose there) and, but for its
/// labels, none that R-1 refuses there (`refused`), and the entries of its `layout` that come, moved so that its top-left corner
/// is at `at`; with the `use` lines it needs.
fn prepare(
    edit: &mut Edit,
    judge: &dyn Judge,
    (taken, refused): (&BTreeSet<String>, &BTreeSet<String>),
    (left_open, unchosen_there): (&HashSet<Name>, &HashMap<Name, String>),
    at: Point,
    edited: &mut Edited,
    file: &str,
) -> Result<(Vec<LayoutItem>, Vec<Use>), EditError> {
    let held = constants(edit, judge, edit.body_function()?);
    let unchosen_here = unchosen(edit, judge, &held)?;
    let (values, waited) = unbound(edit.body_function()?);
    let second = lines_of_second_names(edit.body_function()?, &values);
    take_out_all(edit, judge, &values, &waited)?;
    let mut avoided: BTreeSet<String> = taken.union(refused).cloned().collect();
    avoided.extend(crate::names::taken(edit));
    avoided.extend(names_in_text(edit, edit.body_function()?));
    let apart = holes_apart(edit, judge, &second, &mut avoided)?;
    edited.renamed.extend(apart.into_iter().map(|(from, to)| Renamed { file: file.to_owned(), from, to }));
    crate::open::heads_alone(edit, judge, (taken, refused), left_open, edited, file)?;

    // A name of a line or a label already taken in the function gets a suffix, and its readers in the fragment follow
    // (N-14); a suffix is free in the function and in the fragment, the names that its structures bind included. The suffix of a value is
    // none of the names that the fragment reads either; that of a label can be, since no such name reads a label. A line, which is a value, that
    // bears a name that R-1 refuses in the function gets a suffix too.
    let function = edit.body_function()?.clone();
    let mut names: Vec<(Name, bool)> =
        scope::values(&function).into_iter().filter(|value| matches!(value.bound, Bound::Line(..))).map(|value| (value.name, false)).collect();
    names.extend(scope::labels(&function).into_iter().map(|(label, _)| (label, true)));
    let mut seen = HashSet::new();
    names.retain(|named| seen.insert(*named));
    let mut all: BTreeSet<String> = taken.clone();
    all.extend(scope::values(&function).into_iter().map(|value| edit.text(value.name).to_owned()));
    all.extend(names.iter().map(|(name, _)| edit.text(*name).to_owned()));
    let mut all_for_a_value: BTreeSet<String> = all.union(refused).cloned().collect();
    all_for_a_value.extend(names_in_text(edit, &function));
    let (mut value_map, mut label_map) = (HashMap::new(), HashMap::new());
    for (name, is_label) in names {
        let from = edit.text(name).to_owned();
        if !taken.contains(&from) && (is_label || !refused.contains(&from)) {
            continue;
        }
        // A constant whose name nobody chose takes the next one of the same base, and its name stays hidden (notation 2.7).
        let base = unchosen_here.get(&name).or_else(|| unchosen_there.get(&name)).filter(|_| !is_label);
        let all_here = if is_label { &all } else { &all_for_a_value };
        let to = base.and_then(|base| fresh_copy(&from, base, all_here)).unwrap_or_else(|| fresh(&from, all_here));
        all.insert(to.clone());
        all_for_a_value.insert(to.clone());
        let to_name = edit.intern(&to);
        if is_label {
            label_map.insert(name, to_name);
            edited.renamed.push(Renamed { file: file.to_owned(), from: format!("#{from}"), to: format!("#{to}") });
        } else {
            value_map.insert(name, to_name);
            edited.renamed.push(Renamed { file: file.to_owned(), from, to });
        }
    }
    rename_all(edit, judge, &value_map, &label_map)?;

    // Of its `layout`, the `node` entries of its nodes and the `wire` entries between them (an order wire from one of
    // its labels too); the rest stays behind.
    let function = edit.body_function()?.clone();
    let nodes_of = index(&function);
    let entries_of = entry_index(&function, &nodes_of);
    let bound: HashSet<Name> = scope::values(&function).into_iter().filter(|value| value.bound != Bound::Input).map(|value| value.name).collect();
    let labels: HashSet<Name> = scope::labels(&function).into_iter().map(|(label, _)| label).collect();
    // Each with whether it is counted in the frame of the fragment, not in that of a structure.
    let mut kept: Vec<(LayoutItem, bool)> = Vec::new();
    let owned = crate::open::owners(edit, &function);
    let entries = edit.file.layout.take().map(|layout| layout.items).unwrap_or_default();
    let outputs = OutputWires::of(edit, judge, &function, &entries);
    let bindings = LazyCell::new(|| Bindings::of(scope::values(&function)));
    let ends = LazyCell::new(|| InsideEnds::of(&function, &bindings, &bindings.wires(&function), |_| false));
    let mut left = Left::of(&outputs, &entries_of);
    for item in entries {
        let (loc, wire) = match &item.kind {
            // The terminals of the frame of the clipboard are not those of this one.
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {
                continue;
            }
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => (named_by(&entries_of, node), None),
            LayoutKind::Wire { from, to, .. } => (end_of(&outputs, &entries_of, from, to).and_then(EntryEnd::node), Some((*from, *to))),
            LayoutKind::Notch { node, value: name, .. } | LayoutKind::Output { node, output: name, .. } => {
                if named_by(&entries_of, node).is_some() && bound.contains(name) {
                    kept.push((item, false));
                }
                continue;
            }
            LayoutKind::OpenWire { from, .. } => {
                match owned.get(from).map(|value| &value.bound) {
                    Some(Bound::Line(loc, _)) => kept.push((item, loc.body.is_empty())),
                    Some(Bound::Head(..)) => kept.push((item, false)),
                    Some(Bound::Input) | None => {}
                }
                continue;
            }
        };
        let Some(loc) = loc else { continue };
        let mut outer = loc.body.is_empty();
        if let Some((from, to)) = wire {
            let name = from.node.name;
            if !(if from.node.is_label { &labels } else { &bound }).contains(&name) {
                continue;
            }
            // The name of a value that is not pasted can be that of a value of a body that the reader does not see (R-3): the entry comes
            // when a wire is left for it.
            let seen = bindings.read(name, &loc.body).and_then(|id| bindings.values.get(id)).is_some_and(|value| value.bound != Bound::Input);
            if !from.node.is_label && !seen && !left.is_left(&from, &to) {
                continue;
            }
            let label = named_by(&nodes_of, &from.node).filter(|_| from.node.is_label);
            let is_inside = || scope::statement(&function, loc).is_some_and(|line| ends.end(line.id, &from, &to).is_some());
            outer = outer && label.is_none_or(|label| label.body.is_empty()) && !is_inside();
        }
        kept.push((item, outer));
    }
    drop(left);
    let corner = |pick: fn(&labcraft_graph::Point) -> &labcraft_graph::Numeral| {
        kept.iter()
            .filter_map(|(item, outer)| match &item.kind {
                LayoutKind::Node { at: Some(point), .. } if *outer => value_of(edit, pick(point)),
                _ => None,
            })
            .min()
    };
    let by = match (corner(|point| &point.x), corner(|point| &point.y)) {
        (Some(x), Some(y)) => Point { x: at.x.saturating_sub(x), y: at.y.saturating_sub(y) },
        _ => Point { x: 0, y: 0 },
    };
    let mut items = Vec::with_capacity(kept.len());
    for (mut item, outer) in kept {
        if outer {
            match &mut item.kind {
                LayoutKind::Node { at: Some(point), .. } => shifted(edit, point, by, "at")?,
                LayoutKind::Node { at: None, .. }
                | LayoutKind::Frame { .. }
                | LayoutKind::Terminal { .. }
                | LayoutKind::Notch { .. }
                | LayoutKind::Output { .. }
                | LayoutKind::Element { .. }
                | LayoutKind::Container { .. } => {}
                wire @ (LayoutKind::Wire { .. } | LayoutKind::OpenWire { .. }) => shift_wire(edit, wire, by, "at")?,
            }
        }
        items.push(item);
    }
    let uses = needed(edit, &edit.file.uses)?;
    Ok((items, uses))
}

/// `fragment.paste`: the body of the function that `text` holds, at the end of the body `frame` of the function of `edit`.
pub(crate) fn paste(edit: &mut Edit, judge: &dyn Judge, text: &str, at: Point, frame: &[Step], edited: &mut Edited) -> Result<(), EditError> {
    if text.len() > MAX_FRAGMENT {
        return Err(too_large("text"));
    }
    in_range(at, "at")?;
    let limits = edit.limits().clone();
    let reading = read(text.as_bytes(), &mut edit.names, &limits);
    let Some(fragment) = reading.file else {
        let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
        return Err(EditError::invalid("text", format!("the text does not parse: {why}")));
    };
    let mut changes = Report::for_limits(&limits);
    let mut fragment = canonicalize(fragment, &reading.source_map, &mut edit.names, &mut changes);
    edit.adopt(&mut fragment);
    let Decl::Function(function) = &fragment.decl else {
        return Err(EditError::invalid("text", "the text holds no function with a body, so it has nothing to paste"));
    };
    if function.body.statements.iter().any(loop_only) {
        return Err(EditError::invalid(
            "text",
            "a `next`, a `collect` or an `until` stands only in a loop body, so the body of a function holds none (R-6)",
        ));
    }
    // A library that the paste may import takes its name too (R-1, `a` for `use a.b`), as one already in the file does.
    let mut taken = taken(edit);
    taken.extend(fragment.uses.iter().map(|used| edit.text(used.path.first).to_owned()));
    let mut refused = crate::names::refused(edit, judge);
    refused.extend(edit.file.uses.iter().chain(&fragment.uses).map(|used| edit.text(used.path.first).to_owned()));
    let path = edit.path.clone();
    let left_open: HashSet<Name> = crate::open::names(edit).collect();
    // A constant copied alone feeds nothing in the text: what it is named after is in the function that it came from, when
    // that is this one.
    let copied = constants(edit, judge, function);
    let unchosen = unchosen(edit, judge, &copied)?;
    // The fragment is edited as the file of `edit`, in the names of the file, then the file comes back whatever happens.
    let own = std::mem::replace(&mut edit.file, fragment);
    let own_lines = std::mem::take(&mut edit.lines);
    let prepared = prepare(edit, judge, (&taken, &refused), (&left_open, &unchosen), at, edited, &path);
    let fragment = std::mem::replace(&mut edit.file, own);
    edit.lines = own_lines;
    let (items, uses) = prepared?;

    let Decl::Function(pasted) = fragment.decl else { return Err(EditError::internal("the fragment lost its function")) };
    // A value of the file named after a library that the paste imports takes a suffix (#317) before the fragment comes
    // in: every `a.x` of the file reads that value then, while an `a.x` of the fragment names the library.
    let before = crate::imports::imported(edit);
    let imports: Vec<String> = uses.iter().map(|used| edit.text(used.path.first).to_owned()).filter(|library| !before.contains(library)).collect();
    let brought: BTreeSet<String> = scope::values(&pasted)
        .into_iter()
        .map(|value| value.name)
        .chain(scope::labels(&pasted).into_iter().map(|(label, _)| label))
        .map(|name| edit.text(name).to_owned())
        .collect();
    crate::imports::rename_values(edit, judge, &imports, None, &brought, edited)?;
    for used in uses {
        let same = |other: &Use| other.path.first == used.path.first && other.path.rest == used.path.rest;
        if !edit.file.uses.iter().any(same) {
            edit.file.uses.push(Use { line: None, ..used });
        }
    }
    let body = scope::body_mut(edit.body_function_mut()?, frame).ok_or_else(|| EditError::internal("a frame that went"))?;
    let start = body.statements.len();
    body.statements.extend(pasted.body.statements);
    let end = body.statements.len();
    if !items.is_empty() {
        let id = edit.id();
        // Their ids are those of the fragment, which the entries of the file may bear too.
        let items: Vec<LayoutItem> = items.into_iter().map(|item| LayoutItem { id: edit.id(), ..item }).collect();
        edit.file.layout.get_or_insert_with(|| Layout { id, comments: Attached::default(), items: Vec::new(), end: Vec::new() }).items.extend(items);
    }
    let function = edit.body_function()?;
    let nodes_of = index(function);
    let names: Vec<String> = (start..end)
        .filter_map(|index| designated(&nodes_of, function, &Loc { body: frame.to_vec(), index }).map(|named| shown(edit, named)))
        .collect();
    edited.lists.insert("nodes", names);
    Ok(())
}
