//! `node.move`, `node.place`, `node.set_view` and `layout.arrange` (commands.md 6.7): the entries of `layout` that fix a
//! node, set its view or route a wire (spec 11), and nothing else of the file, but the label that a node gets when the
//! section cannot name it otherwise (decision of the owner, 2026-11-17).

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_graph::{Attached, Function, Id, Label, Layout, LayoutItem, LayoutKind, NodeRef, Numeral, NumeralKind, Rhs, StatementKind, View};
use labcraft_types::Name;

use crate::add::coordinate;
use crate::bindings::{Namesakes, OutputWires};
use crate::fragment::{self, Index};
use crate::model::Edit;
use crate::names::fresh;
use crate::refs::{self, NodeName};
use crate::scope::{self, Loc};
use crate::{EditError, Edited, Judge, Point};

/// How the `layout` section names a node (spec 11): by its label, or by the name of its line when no other node of the
/// function bears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Designation {
    pub is_label: bool,
    pub name: Name,
}

/// The nodes that a command gives a label to, and the `wire` entries that go with the labels.
#[derive(Default)]
pub(crate) struct Labelled {
    /// Each node with its label, as a command names it.
    pub given: Vec<(Loc, String)>,
    /// Found once, on the text before the first label that needs it: an entry that designates a wire of one node then goes with no label
    /// of another. Between two labels, a command only changes `node` and `frame … size` entries or adds some at the end.
    routes: Option<Routes>,
}

/// The entries of the wires that end at one of several nodes that `layout` can mean by one name.
#[derive(Default)]
struct Routes {
    /// What each name can mean in an entry ([`fragment::entry_index`]).
    nodes: Index,
    /// The entries of each node, by their places in the section.
    ends: HashMap<Loc, Vec<usize>>,
}

impl Routes {
    fn of(edit: &Edit, judge: &dyn Judge) -> Routes {
        let Some(function) = edit.function() else { return Routes::default() };
        let nodes = fragment::entry_index(function, &fragment::index(function));
        let items = || edit.file.layout.iter().flat_map(|layout| &layout.items);
        let outputs = OutputWires::of(edit, judge, function, items());
        let mut namesakes: HashMap<Name, Namesakes> = HashMap::new();
        let mut ends: HashMap<Loc, Vec<usize>> = HashMap::new();
        for (place, item) in items().enumerate() {
            let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
            let Some(several @ [_, _, ..]) = nodes.get(&(false, to.node.name)).filter(|_| !to.node.is_label).map(Vec::as_slice) else { continue };
            if let Some(node) = namesakes.entry(to.node.name).or_insert_with(|| outputs.namesakes(several)).end(from, to) {
                ends.entry(node.clone()).or_default().push(place);
            }
        }
        drop(namesakes);
        Routes { nodes, ends }
    }
}

impl Labelled {
    /// The entries of the wires that end at the node at `loc`, whose line has the name `name`, by their places in the section. None when
    /// `layout` can mean no other node by that name: every other line of it has a label or only gives a new name. Past the budget of
    /// [`Namesakes`] the list has only what was found before, and is never none: with none, every entry to the name would go along.
    pub fn routes_to(&mut self, edit: &Edit, judge: &dyn Judge, loc: &Loc, name: Name) -> Option<Vec<usize>> {
        let routes = self.routes.get_or_insert_with(|| Routes::of(edit, judge));
        let others = routes.nodes.get(&(false, name))?.iter().any(|node| node != loc);
        others.then(|| routes.ends.remove(loc).unwrap_or_default())
    }
}

/// The nodes that a command names, each once, in the order given.
pub(crate) fn locs(edit: &Edit, nodes: &[String], parameter: &'static str) -> Result<Vec<Loc>, EditError> {
    let function = edit.body_function()?;
    let mut found: Vec<Loc> = Vec::with_capacity(nodes.len());
    for name in nodes {
        let parsed = NodeName::parse(name.trim());
        if parsed.text.is_empty() {
            return Err(EditError::invalid(parameter, "a node is named by its label (`#close`), the name of its line, or `@N`"));
        }
        let loc = refs::node(edit, function, &parsed, parameter)?;
        if !found.contains(&loc) {
            found.push(loc);
        }
    }
    Ok(found)
}

/// The designation of the node at `loc`, if the section can name it as it is.
pub(crate) fn designation(edit: &Edit, function: &Function, loc: &Loc) -> Option<Designation> {
    let statement = scope::statement(function, loc)?;
    if let Some(label) = statement.label {
        return Some(Designation { is_label: true, name: label.name });
    }
    let name = scope::line_name(statement)?;
    let parsed = NodeName { text: edit.text(name).to_owned(), is_label: false, line: None };
    (refs::find_nodes(edit, function, &parsed).as_slice() == [loc.clone()]).then_some(Designation { is_label: false, name })
}

/// What a label of a node is made from (N-14): the name of its line, else what it calls, else what it is.
fn label_base(edit: &Edit, function: &Function, loc: &Loc) -> String {
    let Some(statement) = scope::statement(function, loc) else { return "node".to_owned() };
    if let Some(name) = scope::line_name(statement) {
        return edit.text(name).to_owned();
    }
    let callee = match &statement.kind {
        StatementKind::Call(call) => Some(&call.callee),
        StatementKind::Binding { value: Rhs::Call(call), .. } => Some(&call.callee),
        StatementKind::Binding { value: Rhs::Struct(found), .. } => Some(&found.path),
        _ => None,
    };
    if let Some(path) = callee {
        let last = path.rest.last().copied().unwrap_or(path.first);
        return edit.text(last).to_owned();
    }
    // A structure with no name: what it is, which is a reserved word, so not a label alone (`#for_node`).
    match &statement.kind {
        StatementKind::Binding { value: Rhs::Match(_), .. } => "match_node",
        StatementKind::Binding { value: Rhs::Handle(_), .. } => "handle_node",
        StatementKind::Binding { value: Rhs::Events(_), .. } => "events_node",
        StatementKind::Binding { value: Rhs::For(_), .. } => "for_node",
        StatementKind::Binding { value: Rhs::Loop(_), .. } => "loop_node",
        _ => "node",
    }
    .to_owned()
}

/// The designation of the node at `loc`, after giving it a label when the section could not name it: a node with no
/// name, or with a name of several bodies (commands.md 9.2; decision of the owner, 2026-11-17). The label is the name of
/// its line or of what it calls, numbered when another label has it (N-14). The entries of the wires that end at the node name it by the
/// label from then on, and so do its other entries when the other lines of that name only give a new name or have a label.
pub(crate) fn designate(edit: &mut Edit, judge: &dyn Judge, loc: &Loc, labelled: &mut Labelled) -> Result<Designation, EditError> {
    let function = edit.body_function()?;
    if let Some(found) = designation(edit, function, loc) {
        return Ok(found);
    }
    let named = scope::statement(function, loc).and_then(scope::line_name).map(|name| {
        let parsed = NodeName { text: edit.text(name).to_owned(), is_label: false, line: None };
        (name, labelled.routes_to(edit, judge, loc, name), refs::designates(edit, function, &parsed, loc))
    });
    let found = designate_new(edit, loc, labelled)?;
    if let Some((line_name, routes, places)) = named {
        crate::rename::by_label(edit, judge, loc, (line_name, found.name), routes, places);
    }
    Ok(found)
}

/// As [`designate`], but the entries stay as they are: for a structure or a call that takes the place of nodes. An entry of its name
/// is that of one of those nodes, and would be a second one for the structure or the call (`LC5007`).
pub(crate) fn designate_new(edit: &mut Edit, loc: &Loc, labelled: &mut Labelled) -> Result<Designation, EditError> {
    let function = edit.body_function()?;
    if let Some(found) = designation(edit, function, loc) {
        return Ok(found);
    }
    let base = label_base(edit, function, loc);
    let taken: BTreeSet<String> = scope::labels(function).into_iter().map(|(label, _)| edit.text(label).to_owned()).collect();
    let label = fresh(&base, &taken);
    if !labcraft_format::is_name(&label) {
        return Err(EditError::internal(format!("`{label}` is no label: a bug of `edit`")));
    }
    let name = edit.intern(&label);
    let id = edit.id();
    let statement = scope::statement_mut(edit.body_function_mut()?, loc).ok_or_else(|| EditError::internal("a node named went away"))?;
    statement.label = Some(Label { id, name });
    labelled.given.push((loc.clone(), format!("#{label}")));
    Ok(Designation { is_label: true, name })
}

/// The name of a node as a command names it now.
pub(crate) fn shown(edit: &Edit, designation: Designation) -> String {
    if designation.is_label { format!("#{}", edit.text(designation.name)) } else { edit.text(designation.name).to_owned() }
}

/// The value of a coordinate of `layout`; none for one that is not an integer (`LC5005`).
pub(crate) fn value_of(edit: &Edit, numeral: &Numeral) -> Option<i64> {
    let NumeralKind::Int(text) = numeral.kind else { return None };
    let digits: String = edit.text(text).chars().filter(|letter| *letter != '_').collect();
    let value = digits.parse::<i64>().ok()?;
    Some(if numeral.negative { -value } else { value })
}

/// The index of the `node` entry that designates the node at `loc`, by its label or the name of its line.
pub(crate) fn entry_of(edit: &Edit, function: &Function, loc: &Loc) -> Option<usize> {
    let layout = edit.file.layout.as_ref()?;
    layout.items.iter().position(|item| {
        let LayoutKind::Node { node, .. } = &item.kind else { return false };
        designates(edit, function, node, loc)
    })
}

/// The index of the `frame … size` entry of the structure at `loc`, by its label or the name of its line.
pub(crate) fn frame_entry_of(edit: &Edit, function: &Function, loc: &Loc) -> Option<usize> {
    let layout = edit.file.layout.as_ref()?;
    layout.items.iter().position(|item| {
        let LayoutKind::Frame { node: Some(node), .. } = &item.kind else { return false };
        designates(edit, function, node, loc)
    })
}

/// Whether `node`, as an entry of `layout` names it, designates the node at `loc` and no other. The node at `loc` is
/// asked first whether it bears that name, as [`refs::find_nodes`] asks each node: the other nodes are looked through only
/// for an entry that may be its, so that a move of many nodes does not look through the whole function for each entry.
fn designates(edit: &Edit, function: &Function, node: &NodeRef, loc: &Loc) -> bool {
    let text = edit.text(node.name);
    let Some(wanted) = edit.names.find(text) else { return false };
    let bears = scope::statement(function, loc).is_some_and(|statement| refs::bears(statement, wanted, node.is_label));
    bears && {
        let parsed = NodeName { text: text.to_owned(), is_label: node.is_label, line: None };
        refs::designates(edit, function, &parsed, loc)
    }
}

/// What a `node` entry says beside the place of the node: its size, of a constant enlarged by hand, and its view (spec 11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub size: Option<Point>,
    pub view: Option<View>,
}

/// A point of `layout` in integers; none when a coordinate is not one (`LC5005`).
pub(crate) fn point_of(edit: &Edit, point: &labcraft_graph::Point) -> Option<Point> {
    Some(Point { x: value_of(edit, &point.x)?, y: value_of(edit, &point.y)? })
}

/// A point as `layout` writes it.
pub(crate) fn written(edit: &mut Edit, point: Point) -> labcraft_graph::Point {
    labcraft_graph::Point { id: edit.id(), x: coordinate(edit, point.x), y: coordinate(edit, point.y) }
}

/// A `node … at` entry, with its size and its view when it has them.
pub(crate) fn node_item(edit: &mut Edit, named: Designation, at: Point, look: Look) -> LayoutItem {
    let node = NodeRef { id: edit.id(), is_label: named.is_label, name: named.name };
    let at = Some(written(edit, at));
    let size = look.size.map(|size| written(edit, size));
    LayoutItem { id: edit.id(), comments: Attached::default(), kind: LayoutKind::Node { node, at, size, view: look.view } }
}

/// Where the `node` entry of the node at `loc` fixes it, in its frame; none for a free node.
pub(crate) fn fixed_at(edit: &Edit, function: &Function, loc: &Loc) -> Option<Point> {
    let index = entry_of(edit, function, loc)?;
    let item = edit.file.layout.as_ref()?.items.get(index)?;
    let LayoutKind::Node { at: Some(at), .. } = &item.kind else { return None };
    point_of(edit, at)
}

/// Where a free node is, in its frame, as the drawing of the text before the operation places it (architecture 12.3).
pub(crate) fn drawn_at(
    edit: &Edit,
    judge: &dyn Judge,
    places: &mut Option<Vec<crate::Place>>,
    loc: &Loc,
    parameter: &'static str,
) -> Result<Point, EditError> {
    let function = edit.body_function()?;
    let all = places.get_or_insert_with(|| judge.places(&edit.path, &edit.original));
    let line = edit.lines.get(loc).copied();
    let name = designation(edit, function, loc).map(|found| shown(edit, found));
    // By its line and its name: a structure and a node it holds can start on one line; by its line alone when it is
    // the one node there; by its name otherwise.
    let on_line: Vec<&crate::Place> = all.iter().filter(|place| line.is_some_and(|line| place.line == line)).collect();
    let found = pick_place(&on_line, name.as_deref(), |name| all.iter().find(|place| place.name == name));
    match found {
        Some(place) => Ok(place.at),
        None => Err(EditError::invalid(
            parameter,
            "the function is not drawn now, so a node placed automatically has no place to move from: `node.place` gives one",
        )),
    }
}

/// Where the drawing has a node, among the places drawn on its line, `here`: by its line and its name, by its line alone
/// when it is the one node there, by its name otherwise (`elsewhere`), since a structure and a node it holds can start on
/// one line.
pub(crate) fn pick_place<'p>(
    here: &[&'p crate::Place],
    name: Option<&str>,
    elsewhere: impl Fn(&str) -> Option<&'p crate::Place>,
) -> Option<&'p crate::Place> {
    let named = |place: &&&crate::Place| name.is_some_and(|name| place.name == name);
    let alone = match here {
        [one] => Some(*one),
        _ => None,
    };
    here.iter().find(named).copied().or(alone).or_else(|| elsewhere(name?))
}

/// Fixes the node of this designation at `at`: its `node … at` entry, made or changed, its size and its view kept (spec 11).
pub(crate) fn fix(edit: &mut Edit, loc: &Loc, designation: Designation, at: Point, parameter: &'static str) -> Result<(), EditError> {
    crate::add::in_range(at, parameter)?;
    let point = labcraft_graph::Point { id: edit.id(), x: coordinate(edit, at.x), y: coordinate(edit, at.y) };
    let node = NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name };
    let index = entry_of(edit, edit.body_function()?, loc);
    let (layout_id, item_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    match index.and_then(|index| layout.items.get_mut(index)) {
        Some(item) => {
            if let LayoutKind::Node { node: named, at: place, .. } = &mut item.kind {
                *named = node;
                *place = Some(point);
            }
        }
        None => {
            layout.items.push(LayoutItem {
                id: item_id,
                comments: Attached::default(),
                kind: LayoutKind::Node { node, at: Some(point), size: None, view: None },
            });
        }
    }
    Ok(())
}

/// The names of the nodes, as a command names them now, for `names.nodes`; and each node that got a label in `renamed`,
/// from its line to its label, so that a selection follows it.
fn report(edit: &Edit, locs: &[Loc], labelled: &[(Loc, String)], edited: &mut Edited) -> Result<Vec<String>, EditError> {
    let function = edit.body_function()?;
    let names: Vec<String> = locs.iter().filter_map(|loc| designation(edit, function, loc).map(|found| shown(edit, found))).collect();
    labels_given(edit, labelled, edited);
    Ok(names)
}

/// Each node that got a label, in `renamed`, from its line to its label.
pub(crate) fn labels_given(edit: &Edit, labelled: &[(Loc, String)], edited: &mut Edited) {
    for (loc, label) in labelled {
        if let Some(line) = edit.lines.get(loc) {
            edited.renamed.push(crate::Renamed { file: edit.path.clone(), from: format!("@{line}"), to: label.clone() });
        }
    }
}

/// The grid of 8 of a frame, counted from its origin (notation 2.2), in units. Two other places round to it and must
/// agree: the placement of `diagram` (`style::grid()`) and the moves of `editor` (`rerouting::snap`); `edit` does not
/// depend on either.
const GRID: i64 = 8;

/// `value` on the line of the grid of its frame at or after it.
pub(crate) fn up_to_grid(value: i64) -> i64 {
    value.saturating_add(GRID - 1).div_euclid(GRID).saturating_mul(GRID)
}

/// `value` on the nearest line of the grid of its frame, the larger one on a tie.
pub(crate) fn on_grid(value: i64) -> i64 {
    value.saturating_add(GRID / 2).div_euclid(GRID).saturating_mul(GRID)
}

/// `node.move`: the nodes of one frame, each fixed where it goes. The first goes by about `by`, to the nearest point of
/// the grid of 8 of its frame, so that a node that the section put off it comes back to it; the others go as far, so
/// that the group keeps its shape (notation 2.4, 2.6; decision of the owner, 2026-11-25). A move that comes to nothing
/// changes nothing.
pub(crate) fn move_nodes(edit: &mut Edit, judge: &dyn Judge, nodes: &[String], by: Point, edited: &mut Edited) -> Result<(), EditError> {
    if nodes.is_empty() {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    }
    let locs = locs(edit, nodes, "nodes")?;
    if locs.iter().any(|loc| locs.first().is_some_and(|first| first.body != loc.body)) {
        return Err(EditError::invalid("nodes", "the nodes of one move are in one frame: those of another frame move apart"));
    }
    if by == (Point { x: 0, y: 0 }) {
        let names = report(edit, &locs, &[], edited)?;
        edited.lists.insert("nodes", names);
        return Ok(());
    }
    let mut places = None;
    let mut from = Vec::with_capacity(locs.len());
    for loc in &locs {
        let function = edit.body_function()?;
        let at = match fixed_at(edit, function, loc) {
            Some(at) => at,
            None => drawn_at(edit, judge, &mut places, loc, "nodes")?,
        };
        from.push(at);
    }
    // How far the first one goes to land on the grid; the group, as far.
    let Some(&lead) = from.first() else { return Err(EditError::invalid("nodes", "`nodes` names at least one node")) };
    let landed =
        Point { x: on_grid(lead.x.saturating_add(by.x)).saturating_sub(lead.x), y: on_grid(lead.y.saturating_add(by.y)).saturating_sub(lead.y) };
    if landed == (Point { x: 0, y: 0 }) {
        let names = report(edit, &locs, &[], edited)?;
        edited.lists.insert("nodes", names);
        return Ok(());
    }
    let mut labelled = Labelled::default();
    for (loc, at) in locs.iter().zip(from) {
        let designation = designate(edit, judge, loc, &mut labelled)?;
        let to = Point { x: at.x.saturating_add(landed.x), y: at.y.saturating_add(landed.y) };
        fix(edit, loc, designation, to, "by")?;
    }
    let names = report(edit, &locs, &labelled.given, edited)?;
    edited.lists.insert("nodes", names);
    Ok(())
}

/// `frame.resize`: the size of the frame of the function, or of the structure `inside`, from its origin (spec 11): its
/// `frame … size` entry, made or changed. A size under what the frame holds is refused, with the least size, when the
/// function is drawn. No size removes the entry: the size is automatic again (notation 2.4).
pub(crate) fn resize(edit: &mut Edit, judge: &dyn Judge, inside: Option<&str>, size: Option<Point>, edited: &mut Edited) -> Result<(), EditError> {
    if let Some(size) = size {
        is_size(size)?;
    }
    // The structure, and the index of the entry that sizes it now, found by the structure it names, whatever its spelling.
    let loc = match inside {
        None => None,
        Some(inside) => {
            let locs = locs(edit, &[inside.to_owned()], "inside")?;
            let Some(loc) = locs.first().cloned() else { return Err(EditError::invalid("inside", "`inside` names a structure")) };
            let function = edit.body_function()?;
            let structure = scope::statement(function, &loc).is_some_and(|statement| {
                matches!(
                    &statement.kind,
                    StatementKind::Binding { value: Rhs::Loop(_) | Rhs::For(_) | Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_), .. }
                )
            });
            if !structure {
                return Err(EditError::invalid("inside", format!("`{inside}` is no structure: only a structure has a frame of its own")));
            }
            Some(loc)
        }
    };
    let at = match &loc {
        None => edit
            .file
            .layout
            .as_ref()
            .and_then(|layout| layout.items.iter().position(|item| matches!(item.kind, LayoutKind::Frame { node: None, .. }))),
        Some(loc) => frame_entry_of(edit, edit.body_function()?, loc),
    };
    // No size: its entry goes, and nothing else changes (notation 2.4).
    let Some(size) = size else {
        if let (Some(at), Some(layout)) = (at, &mut edit.file.layout) {
            layout.items.remove(at);
            if layout.items.is_empty() && layout.end.is_empty() {
                edit.file.layout = None;
            }
        }
        return Ok(());
    };
    // The least size, from the drawing of the text before.
    let frames = judge.frames(&edit.path, &edit.original);
    let least = match &loc {
        None => frames.iter().find(|frame| frame.structure.is_none()).map(|frame| frame.least),
        Some(loc) => least_of(edit, &frames, loc)?,
    };
    if let Some(least) = least
        && (size.x < least.x || size.y < least.y)
    {
        return Err(EditError::invalid(
            "size",
            format!("[{}, {}] is smaller than what the frame holds: its least size is [{}, {}]", size.x, size.y, least.x, least.y),
        ));
    }
    let node = match &loc {
        None => None,
        Some(loc) => {
            let mut labelled = Labelled::default();
            let designation = designate(edit, judge, loc, &mut labelled)?;
            let names = report(edit, std::slice::from_ref(loc), &labelled.given, edited)?;
            edited.lists.insert("nodes", names);
            Some(NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name })
        }
    };
    put_size(edit, node, size, at);
    Ok(())
}

/// A size of `layout`: within the bounds of a coordinate and at least 1 each way, or `params.invalid` of `size`.
pub(crate) fn is_size(size: Point) -> Result<(), EditError> {
    crate::add::in_range(size, "size")?;
    if size.x < 1 || size.y < 1 {
        return Err(EditError::invalid("size", format!("[{}, {}] is no size: a width and a height are at least 1", size.x, size.y)));
    }
    Ok(())
}

/// The `frame … size` entry of the structure `node`, or of the function, in place of the entry at `at` if there is one.
pub(crate) fn put_size(edit: &mut Edit, node: Option<NodeRef>, size: Point, at: Option<usize>) {
    let point = labcraft_graph::Point { id: edit.id(), x: coordinate(edit, size.x), y: coordinate(edit, size.y) };
    let (layout_id, item_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    let item = LayoutItem { id: item_id, comments: Attached::default(), kind: LayoutKind::Frame { node, size: point } };
    match at.filter(|&at| at < layout.items.len()) {
        Some(at) => {
            if let Some(slot) = layout.items.get_mut(at) {
                *slot = item;
            }
        }
        None => layout.items.push(item),
    }
}

/// `terminal.move` (commands.md 6.7): writes `input x at y` or `output x at y` with `y` as given (spec 11), in place of
/// the entry that the terminal has, whose comments it keeps. The grid and the room between terminals are rules of the
/// gesture (notation 2.4), not of the command.
pub(crate) fn move_terminal(edit: &mut Edit, terminal: &crate::Terminal, y: i64, edited: &mut Edited) -> Result<(), EditError> {
    crate::add::in_range(Point { x: 0, y }, "y")?;
    let at = crate::signature::find(edit, terminal)?;
    let signature = &edit.body_function()?.signature;
    let output = matches!(terminal, crate::Terminal::Output(_));
    let name = match output {
        false => signature.params.get(at).map(|param| param.name),
        true => signature.outputs.get(at).map(|found| found.name),
    }
    .ok_or_else(|| EditError::internal("a terminal that went"))?;
    edited.names.insert("terminal", terminal.shown());
    let height = coordinate(edit, y);
    let (layout_id, item_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    let of_it = |kind: &LayoutKind| matches!(kind, LayoutKind::Terminal { output: found, name: named, .. } if *found == output && *named == name);
    // A second entry of the terminal (`LC5007`) goes: the one written is its entry.
    let mut seen = false;
    layout.items.retain(|item| {
        let second = of_it(&item.kind) && seen;
        seen |= of_it(&item.kind);
        !second
    });
    let entry = layout.items.iter_mut().find_map(|item| match &mut item.kind {
        LayoutKind::Terminal { output: kind, name: named, y } if *kind == output && *named == name => Some(y),
        _ => None,
    });
    match entry {
        Some(entry) => *entry = height,
        None => layout.items.push(LayoutItem { id: item_id, comments: Attached::default(), kind: LayoutKind::Terminal { output, name, y: height } }),
    }
    Ok(())
}

/// The least size of the structure at `loc` among the frames drawn: the one that starts on its line, or among several
/// there the one of its name as the drawing names it (the name of its line, `@N`) or as a command does (its label).
fn least_of(edit: &Edit, frames: &[crate::FrameDrawn], loc: &Loc) -> Result<Option<Point>, EditError> {
    let function = edit.body_function()?;
    let line = edit.lines.get(loc).copied();
    let on_line: Vec<&crate::FrameDrawn> = frames.iter().filter(|frame| frame.structure.is_some() && Some(frame.line) == line).collect();
    if let [one] = on_line.as_slice() {
        return Ok(Some(one.least));
    }
    let mut names: Vec<String> = Vec::new();
    names.extend(designation(edit, function, loc).map(|found| shown(edit, found)));
    names.extend(scope::statement(function, loc).and_then(scope::line_name).map(|name| edit.text(name).to_owned()));
    names.extend(line.map(|line| format!("@{line}")));
    Ok(on_line.iter().find(|frame| frame.structure.as_ref().is_some_and(|name| names.contains(name))).map(|frame| frame.least))
}

/// `node.place`: one node at `at` in its frame, fixed.
pub(crate) fn place_node(edit: &mut Edit, judge: &dyn Judge, node: &str, at: Point, edited: &mut Edited) -> Result<(), EditError> {
    let locs = locs(edit, &[node.to_owned()], "node")?;
    let Some(loc) = locs.first() else { return Err(EditError::invalid("node", "`node` names a node")) };
    let function = edit.body_function()?;
    if fixed_at(edit, function, loc) == Some(at) {
        edited.names.insert("node", designation(edit, function, loc).map(|found| shown(edit, found)).unwrap_or_default());
        return Ok(());
    }
    let mut labelled = Labelled::default();
    let designation = designate(edit, judge, loc, &mut labelled)?;
    fix(edit, loc, designation, at, "at")?;
    let names = report(edit, &locs, &labelled.given, edited)?;
    edited.names.insert("node", names.into_iter().next().unwrap_or_default());
    Ok(())
}

/// `node.set_view`: `view standard` or `view compact` on each node, or none with `default` (spec 11). An entry left with
/// neither a place nor a view goes.
pub(crate) fn set_view(edit: &mut Edit, judge: &dyn Judge, nodes: &[String], view: Option<View>, edited: &mut Edited) -> Result<(), EditError> {
    if nodes.is_empty() {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    }
    let locs = locs(edit, nodes, "nodes")?;
    let mut labelled = Labelled::default();
    for loc in &locs {
        let function = edit.body_function()?;
        let index = entry_of(edit, function, loc);
        match (index, view) {
            (None, None) => {}
            (Some(index), _) => {
                if let Some(item) = edit.file.layout.as_mut().and_then(|layout| layout.items.get_mut(index))
                    && let LayoutKind::Node { view: shown, .. } = &mut item.kind
                {
                    *shown = view;
                }
            }
            (None, Some(view)) => {
                let designation = designate(edit, judge, loc, &mut labelled)?;
                let node = NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name };
                let (item_id, layout_id) = (edit.id(), edit.id());
                let item = LayoutItem {
                    id: item_id,
                    comments: Attached::default(),
                    kind: LayoutKind::Node { node, at: None, size: None, view: Some(view) },
                };
                let layout = edit.file.layout.get_or_insert_with(|| Layout {
                    id: layout_id,
                    comments: Attached::default(),
                    items: Vec::new(),
                    end: Vec::new(),
                });
                layout.items.push(item);
            }
        }
    }
    drop_empty(edit);
    let names = report(edit, &locs, &labelled.given, edited)?;
    edited.lists.insert("nodes", names);
    Ok(())
}

/// The smallest size of a constant enlarged by hand, in units (decision of the owner, 2026-12-16): its box, 12 high for one line (notation 2.7),
/// on the grid by which its corner moves.
const LEAST_SIZE: Point = Point { x: 2 * GRID, y: 2 * GRID };

/// `node.resize`: the size of a named constant that is a text or an array (spec 11), on its `node … at` entry, the constant
/// placed where it stands when it has none. No size removes it, and the place stays.
pub(crate) fn resize_node(edit: &mut Edit, judge: &dyn Judge, node: &str, size: Option<Point>, edited: &mut Edited) -> Result<(), EditError> {
    let locs = locs(edit, &[node.to_owned()], "node")?;
    let Some(loc) = locs.first() else { return Err(EditError::invalid("node", "`node` names a node")) };
    let function = edit.body_function()?;
    if !crate::add::Sizes::of(function).has(loc) {
        return Err(EditError::invalid(
            "node",
            format!("`{}` is no named constant that is a text or an array: only those have a size (spec 11)", crate::cut(node.trim())),
        ));
    }
    let mut labelled = Labelled::default();
    if let Some(size) = size {
        crate::add::in_range(size, "size")?;
        if size.x < LEAST_SIZE.x || size.y < LEAST_SIZE.y {
            return Err(EditError::invalid(
                "size",
                format!("[{}, {}] does not hold one line: the smallest size is [{}, {}]", size.x, size.y, LEAST_SIZE.x, LEAST_SIZE.y),
            ));
        }
        if fixed_at(edit, function, loc).is_none() {
            let at = drawn_at(edit, judge, &mut None, loc, "node")?;
            let designation = designate(edit, judge, loc, &mut labelled)?;
            fix(edit, loc, designation, at, "node")?;
        }
    }
    let wanted = size.map(|size| written(edit, size));
    let index = entry_of(edit, edit.body_function()?, loc);
    if let Some(item) = index.and_then(|index| edit.file.layout.as_mut()?.items.get_mut(index))
        && let LayoutKind::Node { size, .. } = &mut item.kind
    {
        *size = wanted;
    }
    let names = report(edit, &locs, &labelled.given, edited)?;
    edited.names.insert("node", names.into_iter().next().unwrap_or_default());
    Ok(())
}

/// After a command, a size goes from a node that can have none now: a constant of another type, an array that a wire
/// reaches (commands.md 9.11). Its place stays.
pub(crate) fn drop_sizes(edit: &mut Edit) -> Result<(), EditError> {
    let function = edit.body_function()?;
    let sized = |item: &LayoutItem| matches!(item.kind, LayoutKind::Node { size: Some(_), .. });
    let Some(layout) = edit.file.layout.as_ref().filter(|layout| layout.items.iter().any(sized)) else { return Ok(()) };
    let nodes_of = crate::fragment::index(function);
    let mut sizes = crate::add::Sizes::of(function);
    let gone: HashSet<usize> = layout
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| match &item.kind {
            LayoutKind::Node { node, size: Some(_), .. } => crate::fragment::named_by(&nodes_of, node).is_some_and(|loc| !sizes.has(loc)),
            _ => false,
        })
        .map(|(index, _)| index)
        .collect();
    for (index, item) in edit.file.layout.iter_mut().flat_map(|layout| layout.items.iter_mut().enumerate()) {
        if gone.contains(&index)
            && let LayoutKind::Node { size, .. } = &mut item.kind
        {
            *size = None;
        }
    }
    Ok(())
}

/// Removes the `node` entries with neither a place nor a view, and the section when nothing is left in it.
pub(crate) fn drop_empty(edit: &mut Edit) {
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !matches!(item.kind, LayoutKind::Node { at: None, view: None, .. }));
        if layout.items.is_empty() && layout.end.is_empty() && layout.comments == Attached::default() {
            edit.file.layout = None;
        }
    }
}

/// `layout.arrange` (commands.md 9.1): removes the entries of what it arranges, and the automatic placement places it
/// again around the rest. The nodes and the routes of the wires between them, the routes of `wires`, the terminals; with
/// none of these, the whole function. A `node` entry keeps its view (spec 11): arranging places, it does not change a
/// view. The size of a constant goes with its place. An open wire keeps its end and loses its points: those of the nodes
/// arranged, those of `wires` (`value -> ?`), or all with the whole function (9.11).
pub(crate) fn arrange(
    edit: &mut Edit,
    judge: &dyn Judge,
    nodes: Option<&[String]>,
    wires: &[labcraft_types::WireName],
    terminals: &[String],
    branch: Option<&[scope::Step]>,
) -> Result<(), EditError> {
    let whole = nodes.is_none() && wires.is_empty() && terminals.is_empty() && branch.is_none();
    let function = edit.body_function()?;
    let parsed: Vec<Option<crate::Terminal>> = terminals.iter().map(|name| crate::Terminal::parse(name)).collect();
    let (mut of_notches, mut outputs) = (Vec::new(), Vec::new());
    for (name, terminal) in terminals.iter().zip(&parsed) {
        match terminal.as_ref().map(|terminal| (terminal.notch(), terminal.output_of())) {
            Some((Some(notch), _)) => of_notches.push(notch),
            Some((None, Some(output))) => outputs.push(output),
            Some((None, None)) | None => crate::select::terminal(edit, function, name)?,
        }
    }
    let asked_notches = crate::notches::asked(edit, judge, &of_notches)?;
    let asked_outputs = crate::outputs::asked(edit, &outputs)?;
    let (open, wires): (Vec<&labcraft_types::WireName>, Vec<&labcraft_types::WireName>) =
        wires.iter().partition(|wire| crate::open::is_open(&wire.wire));
    let mut straight: HashSet<Name> = HashSet::new();
    for wire in open {
        straight.insert(crate::open::named(edit, &wire.wire).map_err(|error| error.of("wires"))?);
    }
    // The routes of the wires named, as `wire.disconnect` names them, or as `wire.route` does: a wire that an entry
    // routes, into a structure or to its `until` too. Each name stands for the wire drawn that it designates (spec 11).
    let drawn = if wires.is_empty() { Vec::new() } else { judge.wires(&edit.path, &edit.original) };
    let drawing = crate::route::Wires::of(edit, &drawn);
    // A name of several nodes names none for a command (commands.md 9.2): the wire found by it is taken only when an entry has that name.
    let several = if drawn.is_empty() { HashSet::new() } else { crate::fragment::names_of_several(function) };
    let names: Vec<Cow<str>> = match drawn.is_empty() {
        true => wires.iter().map(|wire| Cow::Borrowed(wire.wire.as_str())).collect(),
        false => wires.iter().map(|wire| drawing.as_entry(edit, judge, &several, &wire.wire, wire.arm.as_deref())).collect(),
    };
    // A `yield` named with its arm keeps its automatic route (spec 11): no entry names it, and the arm settles which.
    let resolved: Vec<(&str, Option<&str>)> = names.iter().map(|name| (&**name, drawing.resolve(edit, name))).collect();
    let taken: HashSet<&str> = resolved.iter().filter_map(|(_, drawn)| *drawn).collect();
    // A wire that the drawing does not give stands for the entries that write it.
    let written = std::cell::LazyCell::new(|| crate::route::Written::of(edit));
    let mut undrawn: HashSet<Id> = HashSet::new();
    for (wire, (name, drawn)) in wires.iter().zip(&resolved) {
        refs::split_wire(name).map_err(|error| error.of("wires"))?;
        let is_drawn = drawn.is_some_and(|drawn| !crate::route::by_one_of(edit, &several, name, drawn));
        let entries = if is_drawn { Vec::new() } else { written.named(edit, name) };
        if drawn.is_none() {
            undrawn.extend(&entries);
        }
        if !is_drawn && entries.is_empty() {
            crate::wire::find_in_arm(edit, judge, function, name, wire.arm.as_deref()).map_err(|error| match error.parameter {
                Some(_) => error.of("wires"),
                None => error,
            })?;
        }
    }
    // The drawing gives a wire one name, and an entry can write another name of its value (spec 11).
    let asked: Vec<fragment::Asked> = resolved.iter().filter_map(|(_, drawn)| crate::route::asked(edit, (*drawn)?)).collect();
    let mut locs = match nodes {
        Some(nodes) => locs(edit, nodes, "nodes")?,
        None => Vec::new(),
    };
    // A branch: every node of that body, and of the bodies inside it (`inside`, `arm`).
    if let Some(branch) = branch {
        let function = edit.body_function()?;
        let inside: Vec<Loc> = scope::all(function).into_iter().filter(|loc| loc.body.starts_with(branch) && !locs.contains(loc)).collect();
        locs.extend(inside);
    }
    let function = edit.body_function()?;
    // What names the nodes arranged: their labels, the names of their lines and the values they bind, for the wires
    // between them.
    let mut named: HashSet<Name> = HashSet::new();
    let mut entries: HashSet<usize> = HashSet::new();
    for loc in &locs {
        if let Some(statement) = scope::statement(function, loc) {
            named.extend(statement.label.map(|label| label.name));
            named.extend(scope::targets(statement));
        }
        entries.extend(entry_of(edit, function, loc));
        entries.extend(frame_entry_of(edit, function, loc));
    }
    straight.extend(crate::open::owners(edit, function).into_iter().filter_map(|(name, value)| match &value.bound {
        scope::Bound::Line(loc, _) if locs.contains(loc) => Some(name),
        scope::Bound::Head(..) if branch.is_some_and(|branch| value.seen_in.starts_with(branch)) => Some(name),
        _ => None,
    }));
    // The notches of a structure arranged go back to their automatic heights, and those named.
    let notches = crate::notches::arranged(edit, judge, function, &|loc, notch| whole || locs.contains(loc) || asked_notches.contains(notch));
    // So do their outputs.
    let of_structures = crate::outputs::arranged(edit, function, &|loc| locs.contains(loc), &asked_outputs);
    let Some(mut layout) = edit.file.layout.take() else { return Ok(()) };
    let mut items = std::mem::take(&mut layout.items);
    // A wire that goes to an output is not between two nodes, whatever node has the name of that output (spec 11).
    let function = edit.body_function()?;
    let entries_of = fragment::entry_index(function, &fragment::index(function));
    let outputs = OutputWires::of(edit, judge, function, &items);
    let mut left = fragment::Left::of(&outputs, &entries_of);
    let same = if asked.is_empty() { HashSet::new() } else { left.of_wires(function, &asked, items.iter()) };
    let arranged: HashSet<&Loc> = locs.iter().collect();
    let started = if locs.is_empty() { HashSet::new() } else { outputs.started_at(&|loc| arranged.contains(loc)) };
    for (index, item) in items.iter_mut().enumerate() {
        match &mut item.kind {
            LayoutKind::Node { at, size, .. } => {
                if whole || entries.contains(&index) {
                    *at = None;
                    *size = None;
                }
            }
            LayoutKind::OpenWire { from, via, .. } => {
                if whole || straight.contains(from) {
                    via.clear();
                }
            }
            LayoutKind::Wire { .. }
            | LayoutKind::Frame { .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Notch { .. }
            | LayoutKind::Output { .. }
            | LayoutKind::Element { .. }
            | LayoutKind::Container { .. } => {}
        }
    }
    // A structure arranged takes its automatic size again, and the frame of the function with the whole function.
    let mut index = 0;
    items.retain(|item| {
        let keep = !matches!(item.kind, LayoutKind::Frame { .. }) || !(whole || entries.contains(&index));
        index += 1;
        keep
    });
    // A terminal arranged goes back to its automatic place, and every terminal with the whole function.
    items.retain(|item| match &item.kind {
        LayoutKind::Terminal { output, name, .. } => {
            // `input  x` names `input x`, as `select::terminal` reads it.
            let named = |found: &crate::Terminal| found.name() == edit.text(*name) && matches!(found, crate::Terminal::Output(_)) == *output;
            !(whole || parsed.iter().flatten().any(named))
        }
        LayoutKind::Notch { .. } => !notches.contains(&item.id),
        LayoutKind::Output { .. } => !(whole || of_structures.contains(&item.id)),
        LayoutKind::Node { .. }
        | LayoutKind::OpenWire { .. }
        | LayoutKind::Frame { .. }
        | LayoutKind::Element { .. }
        | LayoutKind::Container { .. } => true,
        LayoutKind::Wire { from, to, .. } => {
            let between = named.contains(&to.node.name)
                && match named.contains(&from.node.name) {
                    true => fragment::end_of(&outputs, &entries_of, from, to).is_none_or(|end| end.node().is_some()),
                    // A second name of a value that one of the nodes gives.
                    false => left.wire_into(from, to).is_some_and(|(node, wire)| arranged.contains(node) && started.contains(&wire)),
                };
            // The drawing gives a wire one name, so it does not tell that a second name of the value makes an entry ambiguous (spec 11).
            let routed = !resolved.is_empty()
                && (undrawn.contains(&item.id)
                    || same.contains(&item.id)
                    || drawing.designated_name(edit, from, to).is_some_and(|name| taken.contains(name)) && !left.is_ambiguous(from, to));
            !(whole || between || routed)
        }
    });
    layout.items = items;
    edit.file.layout = Some(layout);
    drop_empty(edit);
    Ok(())
}

/// Gives a label to each node that `lines` names by its line (`@N`) and that the `layout` section cannot name, in one
/// pass over the text, so that the lines name the nodes of that text whatever canonical form then moves: what
/// `commands.batch` does before its commands (commands.md 6.7; decision of the owner, 2026-11-17). Each line that names
/// one node gives how a command names it now, `@N` first; a line that names none, or several, is left to the commands. That of a `collect` or
/// a `last` gives its loop, with its place there: `#n@0`.
pub(crate) fn label_lines(edit: &mut Edit, judge: &dyn Judge, lines: &[u32]) -> Result<Vec<(String, String, bool)>, EditError> {
    let mut named = Vec::new();
    let mut labelled = Labelled::default();
    for &line in lines {
        let function = edit.body_function()?;
        let name = NodeName { text: format!("@{line}"), is_label: false, line: Some(line) };
        let found_here = refs::find_nodes(edit, function, &name);
        // A `collect` or a `last` has no label: its loop gets one, and the line names it by its place there.
        if let Some(gather) = crate::wire::gather_on(edit, function, line) {
            let holder = crate::wire::loop_of(&gather)?;
            let place = crate::wire::gathers_of(function, &holder).iter().position(|loc| *loc == gather).unwrap_or_default();
            let holder_line = edit.lines.get(&holder).copied();
            let before = labelled.given.len();
            let designation = designate(edit, judge, &holder, &mut labelled)?;
            let holder = shown(edit, designation);
            named.push((format!("@{line}"), format!("{holder}@{place}"), false));
            if let Some(holder_line) = holder_line.filter(|_| labelled.given.len() > before) {
                named.push((format!("@{holder_line}"), holder, true));
            }
            continue;
        }
        let [loc] = found_here.as_slice() else { continue };
        let loc = loc.clone();
        let before = labelled.given.len();
        let designation = designate(edit, judge, &loc, &mut labelled)?;
        named.push((format!("@{line}"), shown(edit, designation), labelled.given.len() > before));
    }
    Ok(named)
}
