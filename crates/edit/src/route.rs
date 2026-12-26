//! `wire.route` (commands.md 6.7): the `wire … via` entry of a wire (spec 11); and the junction of a branch, which
//! follows its trunk after every command (notation 2.4, 2.5; decision of the owner, 2026-11-17).

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use labcraft_graph::{Attached, Function, Layout, LayoutItem, LayoutKind, NodeRef, Numeral, Terminal, TerminalRef};
use labcraft_types::Name;

use crate::add::coordinate;
use crate::fragment::{self, Index};
use crate::layout::{designate, value_of};
use crate::model::Edit;
use crate::refs::{self, NodeName};
use crate::scope::{self, Loc};
use crate::{EditError, Edited, Judge, Point, WireDrawn};

/// At most this many points in one `via` *(proposed)*.
pub const MAX_VIA: usize = 256;

/// The value, the node and the input of a wire as a command names it: `reading -> verdict.a`, `e3 -> err`,
/// `#settle -> second.after`.
pub(crate) fn parts(name: &str) -> Option<(&str, &str, Option<&str>)> {
    let (value, end) = name.split_once("->")?;
    let end = end.trim();
    let (node, input) = match end.split_once('.') {
        Some((node, input)) => (node, Some(input)),
        None => (end, None),
    };
    Some((value.trim(), node, input))
}

/// The input of a wire as a command names it, its place in plain decimal as the file writes it (spec 5.2): `parts.02` is `parts.2`.
fn plain(input: &str) -> String {
    let (param, piece) = match input.rsplit_once('.') {
        Some((param, piece)) => (Some(param), piece),
        None => (None, input),
    };
    match (param, Terminal::place_of(piece)) {
        (Some(param), Some(place)) => format!("{param}.{place}"),
        (None, Some(place)) => place.to_string(),
        _ => input.to_owned(),
    }
}

/// The nodes of a text by their names, found once, for the first name that needs them, so that many entries stay near linear. The index
/// is not updated: after a command gives a node a label, make a new `Nodes`.
#[derive(Default)]
pub(crate) struct Nodes(OnceCell<Named>);

struct Named {
    /// As a command names them.
    index: Index,
    /// As the entries of `layout` name them.
    entries: Index,
    /// As `@N` names them.
    lines: HashMap<u32, Vec<Loc>>,
    /// The names of several nodes, so that a line that only gives a new name does not count.
    several: HashSet<Name>,
}

/// Who wrote the name of a node. It matters when several lines have that name. A line leaves the name to the others when it has a
/// label, or when it only gives a new name.
#[derive(Clone, Copy)]
enum Writer {
    /// A command. The name designates a node only when every other line leaves it to that node.
    Command,
    /// An entry of `layout`. The name can designate each node that does not leave it, or any of them when all do. The wire of the entry
    /// tells which (spec 11).
    Entry,
}

impl Nodes {
    /// Whether `a` and `b` name the same node of `edit`. They do when they are the same text. They do too when `a` names one line, and
    /// `b`, read as a name that `writer` wrote, can designate its node. The drawing names a node by its line, `@6`, when another line
    /// has its name (commands.md 9.2).
    fn same(&self, edit: &Edit, a: &str, b: &str, writer: Writer) -> bool {
        if a == b {
            return true;
        }
        let Ok(function) = edit.body_function() else { return false };
        let named = self.0.get_or_init(|| Named::of(edit, function));
        matches!(named.find(edit, &NodeName::parse(a)), [one] if named.designates(edit, function, &NodeName::parse(b), one, writer))
    }

    /// The names by which the wire that the drawing of `edit` names `wire` is found again in the drawing of another text, the surest
    /// first. The line of a node changes with the lines above it, so the wire into `@N` has the name of that node: that of its line,
    /// when no other node has it, or else the one that the entries of `layout` give it (spec 11). The drawn name comes last in the second
    /// case, for a node to which the command gives a label, and is the only one of a node that `layout` cannot name.
    fn lasting<'w>(&self, edit: &Edit, wire: &'w str) -> Vec<Cow<'w, str>> {
        let drawn = || vec![Cow::Borrowed(wire)];
        let (Some((value, node, input)), Ok(function)) = (parts(wire), edit.body_function()) else { return drawn() };
        let line = NodeName::parse(node);
        if line.line.is_none() {
            return drawn();
        }
        let named = self.0.get_or_init(|| Named::of(edit, function));
        let [loc] = named.find(edit, &line) else { return drawn() };
        let into = |node: &str| -> Cow<'w, str> { Cow::Owned(format!("{value} -> {}", end_of(node, input))) };
        let own = scope::statement(function, loc).and_then(scope::line_name).filter(|name| !named.several.contains(name));
        if let Some(name) = own {
            return vec![into(edit.text(name))];
        }
        match fragment::designated(&named.entries, function, loc) {
            Some(found) => vec![into(&crate::layout::shown(edit, found)), Cow::Borrowed(wire)],
            None => drawn(),
        }
    }
}

impl Named {
    fn of(edit: &Edit, function: &Function) -> Named {
        let index = fragment::index(function);
        let entries = fragment::entry_index(function, &index);
        let mut lines: HashMap<u32, Vec<Loc>> = HashMap::new();
        for (loc, line) in &edit.lines {
            if scope::statement(function, loc).is_some_and(refs::is_node_line) {
                lines.entry(*line).or_default().push(loc.clone());
            }
        }
        Named { index, entries, lines, several: fragment::names_of_several(function) }
    }

    /// What [`refs::find_nodes`] finds; those of `@N` in any order.
    fn find(&self, edit: &Edit, name: &NodeName) -> &[Loc] {
        let found = match name.line {
            Some(line) => self.lines.get(&line),
            None => edit.names.find(&name.text).and_then(|text| self.index.get(&(name.is_label, text))),
        };
        found.map(Vec::as_slice).unwrap_or_default()
    }

    /// What [`refs::designates`] says: `name` names the node at `loc`, and every other line of the name leaves it to that node.
    /// In an entry, other nodes without a label can have the name too ([`Writer::Entry`]).
    fn designates(&self, edit: &Edit, function: &Function, name: &NodeName, loc: &Loc, writer: Writer) -> bool {
        match (name.line, self.find(edit, name)) {
            (_, []) => false,
            (_, [one]) => one == loc,
            // No index says which of the nodes that start on one line leave it.
            (Some(_), _) => refs::designates(edit, function, name, loc),
            (None, found) => {
                let left = edit.names.find(&name.text).and_then(|text| self.entries.get(&(name.is_label, text)));
                found.binary_search(loc).is_ok()
                    && left.is_none_or(|left| match writer {
                        Writer::Command => left.iter().all(|other| other == loc),
                        Writer::Entry => left.is_empty() || left.binary_search(loc).is_ok(),
                    })
            }
        }
    }
}

/// The wires drawn that `value -> node.input` names in `edit`: the input left out, every wire of that value to that node;
/// several, those that reach an input without a name (spec 11).
fn named<'a>(
    edit: &Edit,
    nodes: &Nodes,
    drawn: &[&'a WireDrawn],
    value: &str,
    node: &str,
    input: Option<&str>,
    writer: Writer,
) -> Vec<&'a WireDrawn> {
    let found: Vec<&WireDrawn> = drawn
        .iter()
        .copied()
        .filter(|candidate| {
            parts(&candidate.name).is_some_and(|(v, n, i)| {
                // The selector of a `match` is drawn without its place, `n -> m`, and an entry names it `m.0` too (commands.md 9.2).
                v == value && input.is_none_or(|input| Some(input) == i || (input == "0" && i.is_none())) && nodes.same(edit, n, node, writer)
            })
        })
        .collect();
    if found.len() > 1 && input.is_none() {
        let without: Vec<&WireDrawn> =
            found.iter().copied().filter(|candidate| parts(&candidate.name).is_some_and(|(_, _, i)| i.is_none())).collect();
        if without.len() == 1 {
            return without;
        }
    }
    found
}

/// The drawn wires of each value, so that a name costs the wires of its value, not all of them.
pub(crate) type ByValue<'a> = HashMap<&'a str, Vec<&'a WireDrawn>>;

pub(crate) fn by_value(drawn: &[WireDrawn]) -> ByValue<'_> {
    let mut found = ByValue::new();
    for wire in drawn {
        if let Some((value, _, _)) = parts(&wire.name) {
            found.entry(value).or_default().push(wire);
        }
    }
    found
}

/// The input of the notifier of an arm, `source.quit` in `h.source.quit` (commands.md 9.2), as an entry of `layout` names
/// it, by the notifier: `quit` (spec 11).
fn source_input(input: &str) -> Option<&str> {
    input.strip_prefix("source.").filter(|name| labcraft_format::is_name(name))
}

/// The wire drawn that `wire` names: by its name, or by its value and its node alone when one wire joins them, or one
/// of them reaches an input without a name.
fn chosen<'a>(edit: &Edit, nodes: &Nodes, of_value: &ByValue<'a>, wire: &str) -> Result<&'a WireDrawn, EditError> {
    let Some((value, node, input)) = parts(wire) else {
        return Err(EditError::invalid("wire", "a wire is named `value -> node` or `value -> node.input`"));
    };
    let input = input.map(|input| source_input(input).unwrap_or(input));
    let found = named(edit, nodes, of_value.get(value).map_or(&[][..], Vec::as_slice), value, node, input, Writer::Command);
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(EditError::new("edit.unknown", format!("no wire `{value} -> {}` is drawn in this function", end_of(node, input))).of("wire")),
        several => Err(EditError::new("edit.ambiguous", format!("`{value}` reaches `{node}` by several wires: name the input"))
            .of("wire")
            .expecting(several.iter().map(|candidate| candidate.name.clone()).collect())),
    }
}

/// Whether the node `node` is an `events` that an arm of waits on the notifier `name` (spec 6.5).
fn names_a_source(edit: &Edit, function: &labcraft_graph::Function, node: &str, name: &str) -> bool {
    refs::find_nodes(edit, function, &NodeName::parse(node)).iter().any(|loc| {
        crate::scope::statement(function, loc).is_some_and(|statement| {
            match &statement.kind {
            labcraft_graph::StatementKind::Binding { value: labcraft_graph::Rhs::Events(events), .. } => events.arms.iter().any(|arm| {
                matches!(&arm.pattern, labcraft_graph::Pattern::Source { source, .. } if source.rest.is_empty() && edit.text(source.first) == name)
            }),
            _ => false,
        }
        })
    })
}

fn end_of(node: &str, input: Option<&str>) -> String {
    match input {
        Some(input) => format!("{node}.{input}"),
        None => node.to_owned(),
    }
}

/// A name of the file as the `layout` section writes it: `#close` or `dmm`.
fn node_ref(edit: &mut Edit, text: &str) -> NodeRef {
    let (is_label, name) = match text.strip_prefix('#') {
        Some(label) => (true, label),
        None => (false, text),
    };
    let name = edit.intern(name);
    NodeRef { id: edit.id(), is_label, name }
}

fn shown(edit: &Edit, node: &NodeRef) -> String {
    if node.is_label { format!("#{}", edit.text(node.name)) } else { edit.text(node.name).to_owned() }
}

/// An entry of `layout` in text: its value, its node, its input.
pub(crate) type Texts = (String, String, Option<String>);

pub(crate) fn texts_of(edit: &Edit, from: &TerminalRef, to: &TerminalRef) -> Texts {
    (shown(edit, &from.node), shown(edit, &to.node), to.terminal.map(|terminal| terminal.text(&edit.names)))
}

/// The wire drawn that an entry designates, read as spec 11 reads it, its nodes read in `edit`: none when it designates
/// none, or several.
pub(crate) fn designated<'a>(edit: &Edit, nodes: &Nodes, of_value: &ByValue<'a>, (value, node, input): &Texts) -> Option<&'a WireDrawn> {
    let drawn = of_value.get(value.as_str()).map_or(&[][..], Vec::as_slice);
    match named(edit, nodes, drawn, value, node, input.as_deref(), Writer::Entry).as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The indexes of the `wire …` entries of `layout` that designate the wire into the node at `loc`, read before a command
/// gives that node a label. A name that several lines have leaves no entry designating one of them on its own; the wire
/// of the entry, named by `@N` in the drawing, tells which.
pub(crate) fn entries_into(edit: &Edit, judge: &dyn Judge, function: &Function, loc: &Loc) -> Vec<usize> {
    let drawn = judge.wires(&edit.path, &edit.original);
    if drawn.is_empty() {
        return Vec::new();
    }
    let of_value = by_value(&drawn);
    let nodes = Nodes::default();
    let mut found = Vec::new();
    for (index, item) in edit.file.layout.iter().flat_map(|layout| &layout.items).enumerate() {
        let LayoutKind::Wire { from, to, .. } = &item.kind else { continue };
        let Some(wire) = designated(edit, &nodes, &of_value, &texts_of(edit, from, to)) else { continue };
        if ends_at(edit, function, &wire.name, loc) {
            found.push(index);
        }
    }
    found
}

/// Whether the wire drawn, `value -> node`, ends at the node at `loc`: by the line that `@N` names, or by a name that only
/// that node bears.
fn ends_at(edit: &Edit, function: &Function, wire: &str, loc: &Loc) -> bool {
    let Some((_, node, _)) = parts(wire) else { return false };
    let name = NodeName::parse(node);
    match name.line {
        Some(line) => edit.lines.get(loc).copied() == Some(line),
        None => refs::designates(edit, function, &name, loc),
    }
}

/// Make the entries at `indexes` name their node by `label`, the one that the command gave it.
pub(crate) fn relabel_wire_entries(edit: &mut Edit, indexes: &[usize], label: Name) {
    for &index in indexes {
        if let Some(item) = edit.file.layout.as_mut().and_then(|layout| layout.items.get_mut(index))
            && let LayoutKind::Wire { to, .. } = &mut item.kind
        {
            to.node.is_label = true;
            to.node.name = label;
        }
    }
}

/// The name of the wire drawn that `wire`, as a command names it, designates; none when it designates none, or several.
pub(crate) fn resolve(edit: &Edit, nodes: &Nodes, of_value: &ByValue<'_>, wire: &str) -> Option<String> {
    chosen(edit, nodes, of_value, wire).ok().map(|found| found.name.clone())
}

/// Whether `wire`, as a command names it, names its node by one of `names`, and otherwise than `drawn`, the name of that wire in the
/// drawing.
pub(crate) fn by_one_of(edit: &Edit, names: &HashSet<Name>, wire: &str, drawn: &str) -> bool {
    let (Some((_, node, _)), Some((_, drawn_node, _))) = (parts(wire), parts(drawn)) else { return false };
    node != drawn_node && edit.names.find(node).is_some_and(|name| names.contains(&name))
}

/// Whether the entry `from -> to` of `edit` is the one of `wire`, as `layout.arrange` takes it: the entry designates the
/// wire drawn that `wire` designates, `drawn` (spec 11); with no drawing, the same value, node and input.
pub(crate) fn entry_names(
    edit: &Edit,
    nodes: &Nodes,
    of_value: &ByValue<'_>,
    from: &TerminalRef,
    to: &TerminalRef,
    wire: &str,
    drawn: Option<&str>,
) -> bool {
    let texts = texts_of(edit, from, to);
    if let Some(drawn) = drawn {
        return designated(edit, nodes, of_value, &texts).is_some_and(|found| found.name == drawn);
    }
    let Some((v, n, i)) = parts(wire) else { return false };
    v == texts.0 && texts.2 == i.map(plain) && nodes.same(edit, n, &texts.1, Writer::Command)
}

/// Whether `via` is the points of a route: one at least, no more than a route has, within the bounds of a coordinate.
pub(crate) fn check_via(via: &[Point]) -> Result<(), EditError> {
    if via.is_empty() {
        return Err(EditError::invalid("via", "`via` gives at least one point; `layout.arrange` with `wires` gives a wire its automatic route back"));
    }
    if via.len() > MAX_VIA {
        return Err(EditError::invalid("via", format!("a route has at most {MAX_VIA} points")));
    }
    via.iter().try_for_each(|point| crate::add::in_range(*point, "via"))
}

/// `wire.route`: the wire named goes through the points of `via`, in the frame of the wire (spec 11): its `wire … via`
/// entry, made or changed. The node it reaches gets a label when the section could not name it otherwise. The notifier of
/// an arm, `h.source.quit`, is written `wire quit -> h.quit`; a `yield` that several arms give, named with its `arm`, keeps
/// its automatic route (spec 11).
pub(crate) fn route(edit: &mut Edit, judge: &dyn Judge, wire: &str, arm: Option<&str>, via: &[Point], edited: &mut Edited) -> Result<(), EditError> {
    check_via(via)?;
    let function = edit.body_function()?.clone();
    match arm {
        // Named with its arm, as `wire.disconnect` names it.
        Some(arm) => {
            crate::wire::find_in_arm(edit, judge, &function, wire, Some(arm))?;
        }
        // The `yield` of several arms: named by `arm` (9.2).
        None => {
            if let Err(error) = crate::wire::find(edit, judge, &function, wire)
                && error.code == "edit.ambiguous"
                && error.parameter == Some("arm")
            {
                return Err(error);
            }
        }
    }
    let drawn = judge.wires(&edit.path, &edit.original);
    if drawn.is_empty() {
        return Err(EditError::invalid("wire", "the function is not drawn now, so no wire of it can be routed"));
    }
    let of_value = by_value(&drawn);
    let nodes = Nodes::default();
    let found = match chosen(edit, &nodes, &of_value, wire) {
        // A `yield` that the name of its `layout` entry would not tell apart: from the other arms, or from the selector.
        Err(error) if arm.is_some() && error.code == "edit.ambiguous" => {
            let several = matches!(
                crate::wire::find(edit, judge, &function, wire),
                Err(error) if error.code == "edit.ambiguous" && error.parameter == Some("arm")
            );
            let why = if several { "is yielded by several arms" } else { "names the selector of its structure too" };
            return Err(EditError::invalid(
                "arm",
                format!("`{}` {why}: the `layout` section keeps the automatic route of such a wire (spec 11)", crate::cut(wire)),
            ));
        }
        found => found?.clone(),
    };
    // The wire is found also by a name that the other lines leave to its node. A name of several lines names no node for a command, all
    // the same (commands.md 9.2).
    if let Some((_, node, _)) = parts(wire)
        && let Err(error) = refs::node(edit, edit.body_function()?, &NodeName::parse(node), "wire")
        && error.code == "edit.ambiguous"
    {
        return Err(error);
    }
    let Some((value, node, input)) = parts(&found.name) else { return Err(EditError::internal("a wire drawn with no name")) };
    if input.is_some_and(|input| !labcraft_format::is_name(input)) {
        return Err(EditError::invalid("wire", "`wire.route` does not write an entry that ends at a place yet (spec 11): edit the `layout` section"));
    }
    // The input only when the value reaches that node by several wires (spec 11).
    let alone = of_value
        .get(value)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|other| parts(&other.name).is_some_and(|(_, n, _)| nodes.same(edit, n, node, Writer::Command)))
        .count()
        == 1;
    let (value, node, input) = (value.to_owned(), node.to_owned(), input.map(str::to_owned));
    let function = edit.body_function()?;
    let source = input.as_deref().is_some_and(|input| input == value && names_a_source(edit, function, &node, input));
    let output = input.is_none() && function.signature.outputs.iter().any(|output| edit.text(output.name) == node) && {
        let name = NodeName::parse(&node);
        refs::find_nodes(edit, function, &name).is_empty()
    };
    let to_node = if output {
        node_ref(edit, &node)
    } else {
        let loc = refs::node(edit, function, &NodeName::parse(&node), "wire")?;
        let mut labelled = Vec::new();
        let designation = designate(edit, judge, &loc, &mut labelled)?;
        for (loc, label) in labelled {
            if let Some(line) = edit.lines.get(&loc) {
                edited.renamed.push(crate::Renamed { file: edit.path.clone(), from: format!("@{line}"), to: label });
            }
        }
        NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name }
    };
    // The notifier of an arm by its name, always: the input names the source (decision of the owner, 2026-12-09, #666).
    let terminal = match input.as_deref() {
        Some(input) if !alone || source => Some(crate::refs::entry_of(edit, input)),
        _ => None,
    };
    let from = TerminalRef { id: edit.id(), node: node_ref(edit, &value), terminal: None };
    let to = TerminalRef { id: edit.id(), node: to_node, terminal };
    let points: Vec<labcraft_graph::Point> =
        via.iter().map(|point| labcraft_graph::Point { id: edit.id(), x: coordinate(edit, point.x), y: coordinate(edit, point.y) }).collect();
    let (layout_id, item_id) = (edit.id(), edit.id());
    let mut layout = edit.file.layout.take().unwrap_or(Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    // The entries that designate this wire go: a wire has one entry (`LC5007`); the new one takes the place of the first.
    // An entry without its input designates the wire that spec 11 gives it, not every wire of its value to that node. The node
    // reached can have a new label, by which the entries name it now.
    let nodes = Nodes::default();
    let mut at = None;
    let mut index = 0;
    layout.items.retain(|item| {
        let keep = match &item.kind {
            LayoutKind::Wire { from: old_from, to: old_to, .. } => {
                designated(edit, &nodes, &of_value, &texts_of(edit, old_from, old_to)).is_none_or(|other| other.name != found.name)
            }
            LayoutKind::Node { .. }
            | LayoutKind::OpenWire { .. }
            | LayoutKind::Frame { .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Element { .. }
            | LayoutKind::Container { .. } => true,
        };
        if !keep && at.is_none() {
            at = Some(index);
        }
        if keep {
            index += 1;
        }
        keep
    });
    let item = LayoutItem { id: item_id, comments: Attached::default(), kind: LayoutKind::Wire { from, to, via: points } };
    match at {
        Some(at) if at <= layout.items.len() => layout.items.insert(at, item),
        _ => layout.items.push(item),
    }
    edit.file.layout = Some(layout);
    edited.names.insert("wire", found.name.clone());
    Ok(())
}

/// Where a junction lies on its trunk: the trunk by its names ([`Nodes::lasting`]), the index of its segment, the distance from
/// the start of that segment, in hundredths, and how many segments the trunk has; and the branch, by its value, its name and its
/// frame (`body`) before the command.
struct OnTrunk {
    entry: usize,
    trunk: Vec<String>,
    body: usize,
    value: String,
    branch: String,
    segment: usize,
    along: i64,
    segments: usize,
}

/// The segment of `path` that `at` lies on first, and how far along it.
fn segment_of(path: &[(i64, i64)], at: (i64, i64)) -> Option<(usize, i64)> {
    path.windows(2).enumerate().find_map(|(index, pair)| {
        let (&a, &b) = (pair.first()?, pair.get(1)?);
        let within = |p: i64, q: i64, r: i64| p.min(q) <= r && r <= p.max(q);
        let on = (a.0 == b.0 && at.0 == a.0 && within(a.1, b.1, at.1)) || (a.1 == b.1 && at.1 == a.1 && within(a.0, b.0, at.0));
        on.then(|| (index, (at.0 - a.0).abs() + (at.1 - a.1).abs()))
    })
}

/// The point `along` from the start of the segment `segment` of `path`, cut to its length; none when the path has another
/// number of segments, or that segment another direction.
fn along_segment(path: &[(i64, i64)], segment: usize, along: i64, segments: usize, vertical: bool) -> Option<(i64, i64)> {
    if path.len().saturating_sub(1) != segments {
        return None;
    }
    let (&a, &b) = (path.get(segment)?, path.get(segment + 1)?);
    if (a.0 == b.0) != vertical {
        return None;
    }
    let length = (b.0 - a.0).abs() + (b.1 - a.1).abs();
    let step = along.min(length);
    Some((a.0 + (b.0 - a.0).signum() * step, a.1 + (b.1 - a.1).signum() * step))
}

/// An entry with waypoints: its index in the section, its two ends and its points in units.
type Routed = (usize, TerminalRef, TerminalRef, Vec<(i64, i64)>);

/// An entry with waypoints in text: its index in the section, its ends, its points in units.
type Kept = (usize, Texts, Vec<(i64, i64)>);

/// The entries with waypoints of a file.
fn routes(edit: &Edit) -> Vec<Routed> {
    let Some(layout) = &edit.file.layout else { return Vec::new() };
    layout
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let LayoutKind::Wire { from, to, via } = &item.kind else { return None };
            if via.is_empty() {
                return None;
            }
            let points = via.iter().map(|point| Some((value_of(edit, &point.x)?, value_of(edit, &point.y)?))).collect::<Option<Vec<_>>>()?;
            Some((index, *from, *to, points))
        })
        .collect()
}

/// An open wire with waypoints: its index in the section, its value, its end and its points in units.
type Opened = (usize, String, (i64, i64), Vec<(i64, i64)>);

/// An open wire with waypoints, as `was_open` compares it: its value, its end and its points.
type OpenedAt = (String, (i64, i64), Vec<(i64, i64)>);

/// A junction to follow: its entry, the wire drawn that it branches from (none for an open wire, drawn of no wire of its
/// own), its value, the body whose wires its trunk is, and its point in hundredths.
type Branch<'a> = (usize, Option<&'a WireDrawn>, String, usize, (i64, i64));

/// The open wires of a file with waypoints. Their first point is the junction of a branch (notation 2.4).
fn opened(edit: &Edit) -> Vec<Opened> {
    let Some(layout) = &edit.file.layout else { return Vec::new() };
    layout
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let LayoutKind::OpenWire { from, via, at, .. } = &item.kind else { return None };
            if via.is_empty() {
                return None;
            }
            let points = via.iter().map(|point| Some((value_of(edit, &point.x)?, value_of(edit, &point.y)?))).collect::<Option<Vec<_>>>()?;
            let end = (value_of(edit, &at.x)?, value_of(edit, &at.y)?);
            Some((index, edit.text(*from).to_owned(), end, points))
        })
        .collect()
}

/// After a command, each junction follows its trunk (notation 2.5): the first point of a branch that lay on a wire of
/// its value keeps its distance from the start of that segment of the trunk, cut to its length; when the trunk no
/// longer has that segment, the point goes, and the junction is automatic again. When no wire after the command has
/// a name of the trunk (a wire is named by its reader, which the command may have renamed), the other wires of the
/// value in the frame of the branch decide (decision of the owner, 2026-11-25): one that goes through the point keeps
/// it where it is; some, but none through the point, drop it, as for a trunk that moved; none, the trunk was removed and
/// the branch is alone, so it keeps its whole route. A branch whose entry the command changed is as the command left
/// it. Part of the same step as the command. `drawn`: the wires of `before`, when they were asked already.
pub(crate) fn follow(
    path: &str,
    before: &str,
    after: String,
    drawn: Option<Vec<WireDrawn>>,
    judge: &dyn Judge,
    limits: &labcraft_types::Limits,
) -> Result<String, EditError> {
    if before == after {
        return Ok(after);
    }
    let mut edit = Edit::read(path, &after, limits)?;
    let now = routes(&edit);
    let now_open = opened(&edit);
    if now.is_empty() && now_open.is_empty() {
        return Ok(after);
    }
    let old = Edit::read(path, before, limits)?;
    // The entries in text, each read in its own file: the two texts do not share their names.
    let was: std::collections::HashSet<(Texts, Vec<(i64, i64)>)> =
        routes(&old).into_iter().map(|(_, from, to, points)| (texts_of(&old, &from, &to), points)).collect();
    // The entries that the command left as they were, or that only name their input now (`keep`).
    let kept: Vec<Kept> = now
        .into_iter()
        .map(|(entry, from, to, points)| (entry, texts_of(&edit, &from, &to), points))
        .filter(|(_, (value, node, input), points)| {
            let old = |input: Option<String>| was.contains(&((value.clone(), node.clone(), input), points.clone()));
            old(input.clone()) || (input.is_some() && old(None))
        })
        .collect();
    // The open wires that the command left as they were: a branch from a wire starts at its first point.
    let was_open: std::collections::HashSet<OpenedAt> = opened(&old).into_iter().map(|(_, value, end, points)| (value, end, points)).collect();
    let kept_open: Vec<Opened> =
        now_open.into_iter().filter(|(_, value, end, points)| was_open.contains(&(value.clone(), *end, points.clone()))).collect();
    if kept.is_empty() && kept_open.is_empty() {
        return Ok(after);
    }
    let drawn_before = drawn.unwrap_or_else(|| judge.wires(path, before));
    let of_value = by_value(&drawn_before);
    // The names of each text are read in the nodes of that text.
    let (nodes_before, nodes_after) = (Nodes::default(), Nodes::default());
    let mut branches: Vec<Branch<'_>> = kept
        .iter()
        .filter_map(|(entry, texts, points)| {
            let &(x, y) = points.first()?;
            let branch = designated(&old, &nodes_before, &of_value, texts)?;
            Some((*entry, Some(branch), branch.value.clone(), branch.body, (x.saturating_mul(100), y.saturating_mul(100))))
        })
        .collect();
    // An open branch takes the body that binds its value, as the drawing of the text before the command has it: its
    // trunk is a wire of its value in that body alone, through its junction (`None`).
    let open_before = if kept_open.is_empty() { Vec::new() } else { judge.open_wires(path, before) };
    // The first open wire of each value, end and waypoints, by the key of the lookup below (one map, not a scan per wire).
    let mut open_bodies: std::collections::HashMap<OpenedAt, usize> = std::collections::HashMap::new();
    for open in open_before {
        open_bodies.entry((open.value, open.at, open.via)).or_insert(open.body);
    }
    let hundredths = |&(x, y): &(i64, i64)| (x.saturating_mul(100), y.saturating_mul(100));
    branches.extend(kept_open.iter().filter_map(|(entry, value, end, points)| {
        let &first = points.first()?;
        let through = points.iter().map(hundredths).collect::<Vec<_>>();
        let &body = open_bodies.get(&(value.clone(), hundredths(end), through))?;
        Some((*entry, None, value.clone(), body, hundredths(&first)))
    }));
    // A branch runs along its trunk up to its junction: the trunk of another branch is a wire without a junction of its
    // own, when one goes through that point, since the path of a branch follows its junction only after this pass.
    let with_junction: std::collections::HashSet<&str> = branches.iter().filter_map(|(_, branch, _, _, _)| branch.map(|b| b.name.as_str())).collect();
    let mut junctions: Vec<(OnTrunk, bool, (i64, i64))> = Vec::new();
    for (entry, branch, value, body, at) in branches {
        let wires = of_value.get(value.as_str()).map_or(&[][..], Vec::as_slice);
        let name = branch.map_or("", |branch| branch.name.as_str());
        let on = |other: &&WireDrawn| other.name != name && other.body == body;
        let trunk = wires
            .iter()
            .copied()
            .filter(on)
            .filter(|other| !with_junction.contains(other.name.as_str()))
            .chain(wires.iter().copied().filter(on))
            .find_map(|other| segment_of(&other.path, at).map(|(segment, along)| (other, segment, along)));
        let Some((trunk, segment, along)) = trunk else { continue };
        let vertical = matches!((trunk.path.get(segment), trunk.path.get(segment + 1)), (Some(a), Some(b)) if a.0 == b.0);
        let segments = trunk.path.len().saturating_sub(1);
        let names = nodes_before.lasting(&old, &trunk.name).into_iter().map(Cow::into_owned).collect();
        junctions.push((OnTrunk { entry, trunk: names, body: trunk.body, value, branch: name.to_owned(), segment, along, segments }, vertical, at));
    }
    if junctions.is_empty() {
        return Ok(after);
    }
    let drawn_after = judge.wires(path, &after);
    if drawn_after.is_empty() {
        return Ok(after);
    }
    let of_value_after = by_value(&drawn_after);
    // A name is the one of a wire in its frame: a value bound in two arms has the same names in both.
    let by_name: HashMap<(usize, Cow<'_, str>), &WireDrawn> = drawn_after
        .iter()
        .flat_map(|drawn| nodes_after.lasting(&edit, &drawn.name).into_iter().map(move |name| ((drawn.body, name), drawn)))
        .collect();
    let mut changed = false;
    let mut emptied = Vec::new();
    let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
    for (junction, vertical, at) in junctions {
        let trunk = junction.trunk.iter().find_map(|name| by_name.get(&(junction.body, Cow::Borrowed(name.as_str()))));
        let moved = match trunk {
            // The trunk is still there. At the same distance along the same segment; or where it was, when it still lies
            // on the trunk (a part of it that did not move); otherwise it goes. A point that the file cannot write on the
            // trunk, off the grid of units, goes too.
            Some(trunk) => along_segment(&trunk.path, junction.segment, junction.along, junction.segments, vertical)
                .or_else(|| segment_of(&trunk.path, at).map(|_| at))
                .map(|(x, y)| (unit(x), unit(y)))
                .filter(|&(x, y)| segment_of(&trunk.path, (x.saturating_mul(100), y.saturating_mul(100))).is_some()),
            // No wire after the command has the name of the trunk: it was removed, or its reader was renamed. The other
            // wires of the value in the frame of the branch, as drawn after the command, tell which (notation 2.5,
            // decision of the owner, 2026-11-25).
            None => {
                let own = match edit.file.layout.as_ref().and_then(|layout| layout.items.get(junction.entry)) {
                    Some(LayoutItem { kind: LayoutKind::Wire { from, to, .. }, .. }) => {
                        designated(&edit, &nodes_after, &of_value_after, &texts_of(&edit, from, to))
                    }
                    _ => None,
                };
                let (body, value, name) = own.map_or((junction.body, junction.value.as_str(), junction.branch.as_str()), |own| {
                    (own.body, own.value.as_str(), own.name.as_str())
                });
                let others = of_value_after.get(value).map_or(&[][..], Vec::as_slice).iter().filter(|other| other.body == body && other.name != name);
                // None: the branch is alone, it keeps its whole route. One through the point: the junction is still one,
                // on a part that did not move. Otherwise the trunk moved or was renamed: the point goes.
                let mut others = others.peekable();
                if others.peek().is_none() || others.any(|other| segment_of(&other.path, at).is_some()) {
                    continue;
                }
                None
            }
        };
        let first: Option<(Numeral, Numeral)> = moved.map(|(x, y)| (coordinate(&mut edit, x), coordinate(&mut edit, y)));
        let Some(layout) = edit.file.layout.as_mut() else { break };
        let Some(item) = layout.items.get_mut(junction.entry) else { continue };
        // An open wire with no point left is still written (`wire a -> ? at …`), so only a wire's entry goes with its last one.
        let (via, is_wire) = match &mut item.kind {
            LayoutKind::Wire { via, .. } => (via, true),
            LayoutKind::OpenWire { via, .. } => (via, false),
            _ => continue,
        };
        match first {
            Some((x, y)) => {
                if let Some(point) = via.first_mut()
                    && (point.x != x || point.y != y)
                {
                    point.x = x;
                    point.y = y;
                    changed = true;
                }
            }
            None => {
                if !via.is_empty() {
                    via.remove(0);
                    changed = true;
                    if via.is_empty() && is_wire {
                        emptied.push(junction.entry);
                    }
                }
            }
        }
    }
    if !changed {
        return Ok(after);
    }
    // The entries that this pass left with no point go; one that the file writes with none stays.
    if let Some(layout) = edit.file.layout.as_mut() {
        let mut index = 0;
        layout.items.retain(|_| {
            index += 1;
            !emptied.contains(&(index - 1))
        });
    }
    crate::layout::drop_empty(&mut edit);
    edit.finish()
}
