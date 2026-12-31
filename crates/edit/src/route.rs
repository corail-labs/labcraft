//! `wire.route` (commands.md 6.7): the `wire … via` entry of a wire (spec 11); and the junction of a branch, which
//! follows its trunk after every command (notation 2.4, 2.5; decision of the owner, 2026-11-17).

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_graph::{Attached, Function, Id, Layout, LayoutItem, LayoutKind, NodeRef, Numeral, Terminal, TerminalRef};
use labcraft_types::Name;

use crate::add::coordinate;
use crate::fragment::{self, Index};
use crate::layout::{Labelled, designate, value_of};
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
        matches!(named.find(edit, &NodeName::parse(a)), [one] if named.designated(edit, function, &NodeName::parse(b), writer).binary_search(one).is_ok())
    }

    /// The one node that the drawing of `edit` names `node`, none when several lines have that name.
    fn drawn<'n>(&'n self, edit: &Edit, node: &str) -> Option<&'n Loc> {
        let function = edit.body_function().ok()?;
        match self.0.get_or_init(|| Named::of(edit, function)).find(edit, &NodeName::parse(node)) {
            [one] => Some(one),
            _ => None,
        }
    }

    /// [`Named::designated`]; none for a name of no node.
    fn designated(&self, edit: &Edit, node: &str, writer: Writer) -> Cow<'_, [Loc]> {
        let Ok(function) = edit.body_function() else { return Cow::Borrowed(&[]) };
        self.0.get_or_init(|| Named::of(edit, function)).designated(edit, function, &NodeName::parse(node), writer)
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

    /// The nodes that `name` can designate, in order: those to which every other line of the name leaves it, as [`refs::designates`] says.
    /// In an entry, other nodes without a label can have the name too ([`Writer::Entry`]).
    fn designated(&self, edit: &Edit, function: &Function, name: &NodeName, writer: Writer) -> Cow<'_, [Loc]> {
        match (name.line, self.find(edit, name)) {
            (_, found @ ([] | [_])) => Cow::Borrowed(found),
            // No index says which of the nodes that start on one line leave it.
            (Some(_), found) => {
                let mut found: Vec<Loc> = found.iter().filter(|loc| refs::designates(edit, function, name, loc)).cloned().collect();
                found.sort_unstable();
                Cow::Owned(found)
            }
            (None, found) => {
                let left = edit.names.find(&name.text).and_then(|text| self.entries.get(&(name.is_label, text))).map_or(&[][..], Vec::as_slice);
                Cow::Borrowed(match (writer, left) {
                    (_, []) => found,
                    (Writer::Command, [_, _, ..]) => &[],
                    (Writer::Command | Writer::Entry, left) => left,
                })
            }
        }
    }
}

/// The inputs of the wires looked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Wanted<'a> {
    Any,
    /// The one drawn so; none for an input without a name.
    Input(Option<&'a str>),
    /// Where the value of this name enters a structure by another of its names, which the drawing gives.
    Entering(&'a str),
}

/// The wires of a drawing, found by the names that a command or an entry of `layout` gives them in one text: an entry costs about the wires that it
/// can name, not all those of its value nor all the nodes of its name. Made for the nodes that the text has: after a command gives a node a label,
/// make it again.
pub(crate) struct Wires<'a> {
    nodes: Nodes,
    drawn: &'a [WireDrawn],
    /// By their value and their input: the places in `drawn`, in order, here and below.
    of_value: HashMap<(&'a str, Wanted<'a>), Vec<usize>>,
    /// Those also by the name that the drawing gives their node.
    by_name: HashMap<(&'a str, Wanted<'a>, &'a str), Vec<usize>>,
    /// Those also by their node, by its index in `known`, when the name in the drawing is that of one node.
    by_node: HashMap<(&'a str, Wanted<'a>, usize), Vec<usize>>,
    known: HashMap<Loc, usize>,
    /// The node of each wire, as for `by_node`.
    ends: Vec<Option<Loc>>,
}

impl<'a> Wires<'a> {
    /// `drawn`: the wires of the text of `edit`.
    pub fn of(edit: &Edit, drawn: &'a [WireDrawn]) -> Wires<'a> {
        let mut found = Wires {
            nodes: Nodes::default(),
            drawn,
            of_value: HashMap::new(),
            by_name: HashMap::new(),
            by_node: HashMap::new(),
            known: HashMap::new(),
            ends: Vec::with_capacity(drawn.len()),
        };
        let mut entered = crate::keep::Entered::default();
        for (at, wire) in drawn.iter().enumerate() {
            let Some((value, node, input)) = parts(&wire.name) else {
                found.ends.push(None);
                continue;
            };
            let end = found.nodes.drawn(edit, node).cloned();
            let count = found.known.len();
            let id = end.clone().map(|loc| *found.known.entry(loc).or_insert(count));
            // `k -> y.j` for `j = k` is the wire of `j`, which is named `j -> y.j` too.
            let is_entered = |input: &&str| {
                let (Some(loc), Ok(function)) = (&end, edit.body_function()) else { return false };
                *input != value && labcraft_format::is_name(input) && entered.is_entered(edit, function, loc, (value, input))
            };
            let by_another_name = input.filter(is_entered);
            let entering = by_another_name.map(|_| Wanted::Entering(value));
            for start in std::iter::once(value).chain(by_another_name) {
                for wanted in [Wanted::Any, Wanted::Input(input)].into_iter().chain(entering) {
                    found.of_value.entry((start, wanted)).or_default().push(at);
                    found.by_name.entry((start, wanted, node)).or_default().push(at);
                    if let Some(id) = id {
                        found.by_node.entry((start, wanted, id)).or_default().push(at);
                    }
                }
            }
            found.ends.push(end);
        }
        found
    }

    /// The wires that `value -> node` names with one of the inputs `wanted`, in the order of the drawing; `most` at most.
    fn find(&self, edit: &Edit, (value, node): (&str, &str), wanted: &[Wanted], writer: Writer, most: usize) -> Vec<&'a WireDrawn> {
        let mut found: BTreeSet<usize> = BTreeSet::new();
        let designated = self.nodes.designated(edit, node, writer);
        for &wanted in wanted {
            let Some(all) = self.of_value.get(&(value, wanted)) else { continue };
            found.extend(self.by_name.get(&(value, wanted, node)).into_iter().flatten().take(most));
            // Through the shorter list: many nodes can have one name, and one value many wires.
            if designated.len() < all.len() {
                for id in designated.iter().filter_map(|loc| self.known.get(loc)) {
                    if found.len() >= most {
                        break;
                    }
                    found.extend(self.by_node.get(&(value, wanted, *id)).into_iter().flatten().take(most));
                }
            } else {
                for at in all {
                    if found.len() >= most {
                        break;
                    }
                    if self.ends.get(*at).and_then(Option::as_ref).is_some_and(|loc| designated.binary_search(loc).is_ok()) {
                        found.insert(*at);
                    }
                }
            }
        }
        found.into_iter().take(most).filter_map(|at| self.drawn.get(at)).collect()
    }

    /// The wires drawn that `value -> node.input` names: the input left out, every wire of that value to that node; several, those that reach an
    /// input without a name (spec 11). `most` at most, two or more: two tell that there are several.
    fn named(&self, edit: &Edit, (value, node, input): (&str, &str, Option<&str>), writer: Writer, most: usize) -> Vec<&'a WireDrawn> {
        let wanted = match input {
            None => &[Wanted::Any][..],
            // The selector of a `match` is drawn without its place, `n -> m`, and an entry names it `m.0` too (commands.md 9.2).
            Some("0") => &[Wanted::Input(Some("0")), Wanted::Input(None)],
            Some(_) => &[Wanted::Input(input)],
        };
        let mut found = self.find(edit, (value, node), wanted, writer, most);
        // A name that does not enter the structure is another name of the value that does.
        if let Some(input) = input.filter(|_| found.is_empty()) {
            found = self.find(edit, (value, node), &[Wanted::Entering(input)], writer, most);
        }
        if found.len() > 1 && input.is_none() {
            let without = self.find(edit, (value, node), &[Wanted::Input(None)], writer, 2);
            if without.len() == 1 {
                return without;
            }
        }
        found
    }

    /// The wire drawn that `wire` names: by its name, or by its value and its node alone when one wire joins them, or one
    /// of them reaches an input without a name.
    fn chosen(&self, edit: &Edit, wire: &str) -> Result<&'a WireDrawn, EditError> {
        let Some((value, node, input)) = parts(wire) else {
            return Err(EditError::invalid("wire", "a wire is named `value -> node` or `value -> node.input`"));
        };
        let input = input.map(|input| source_input(input).unwrap_or(input));
        match self.named(edit, (value, node, input), Writer::Command, usize::MAX).as_slice() {
            [one] => Ok(one),
            [] => Err(EditError::new("edit.unknown", format!("no wire `{value} -> {}` is drawn in this function", end_of(node, input))).of("wire")),
            several => Err(EditError::new("edit.ambiguous", format!("`{value}` reaches `{node}` by several wires: name the input"))
                .of("wire")
                .expecting(several.iter().map(|candidate| candidate.name.clone()).collect())),
        }
    }

    /// `wire`, as a command names it, by a name that [`Wires::resolve`] takes: the wire into a `collect` or a `last` by its loop, as an entry of
    /// `layout` names it (spec 11), when its own name designates no node, or is one of `several`.
    pub fn as_entry<'w>(&self, edit: &Edit, judge: &dyn Judge, several: &HashSet<Name>, wire: &'w str, arm: Option<&str>) -> Cow<'w, str> {
        if self.resolve(edit, wire).is_some_and(|drawn| !by_one_of(edit, several, wire, drawn)) {
            return Cow::Borrowed(wire);
        }
        match edit.body_function().and_then(|function| crate::wire::find_in_arm(edit, judge, function, wire, arm)) {
            // The drawing names it by the value where it starts, `k -> total.m` for the notch of `m = k`.
            Ok(crate::wire::Found::Notch(notch)) => {
                let (start, Some((value, node, input))) = (edit.text(notch.start), parts(wire)) else { return Cow::Borrowed(wire) };
                let by_input = format!("{start} -> {node}.{}", input.unwrap_or(value));
                Cow::Owned(if self.resolve(edit, &by_input).is_some() { by_input } else { format!("{start} -> {node}") })
            }
            Ok(found) => crate::wire::by_its_loop(edit, wire, &found),
            Err(_) => Cow::Borrowed(wire),
        }
    }

    /// The wire drawn that an entry designates, read as spec 11 reads it: none when it designates none, or several.
    fn designated(&self, edit: &Edit, (value, node, input): &Texts) -> Option<&'a WireDrawn> {
        match self.named(edit, (value, node, input.as_deref()), Writer::Entry, 2).as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// The name of the wire drawn that the entry `from -> to` designates.
    pub fn designated_name(&self, edit: &Edit, from: &TerminalRef, to: &TerminalRef) -> Option<&'a str> {
        self.designated(edit, &texts_of(edit, from, to)).map(|found| found.name.as_str())
    }

    /// The name of the wire drawn that `wire`, as a command names it, designates; none when it designates none, or several.
    pub fn resolve(&self, edit: &Edit, wire: &str) -> Option<&'a str> {
        self.chosen(edit, wire).ok().map(|found| found.name.as_str())
    }
}

/// The input of the notifier of an arm, `source.quit` in `h.source.quit` (commands.md 9.2), as an entry of `layout` names
/// it, by the notifier: `quit` (spec 11).
fn source_input(input: &str) -> Option<&str> {
    input.strip_prefix("source.").filter(|name| labcraft_format::is_name(name))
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

/// The wire that the drawing of `edit` names `wire`, as an entry would name it. Its node gets no label for it: `layout` can have no name of the
/// node, which is given beside it. None for a wire drawn with no name.
pub(crate) fn asked(edit: &mut Edit, wire: &str) -> Option<fragment::Asked> {
    let (value, node, input) = parts(wire)?;
    let function = edit.body_function().ok()?;
    let found = refs::node(edit, function, &NodeName::parse(node), "wires").ok();
    let named = found.and_then(|loc| {
        let line = scope::statement(function, &loc)?;
        let (is_label, name) = line.label.map(|label| (true, label.name)).or_else(|| scope::line_name(line).map(|name| (false, name)))?;
        Some((loc, is_label, name))
    });
    let from = TerminalRef { id: edit.id(), node: node_ref(edit, value), terminal: None };
    let (loc, node) = match named {
        Some((loc, is_label, name)) => (Some(loc), NodeRef { id: edit.id(), is_label, name }),
        None => (None, node_ref(edit, node)),
    };
    let terminal = input.map(|input| refs::entry_of(edit, input));
    Some(fragment::Asked { from, to: TerminalRef { id: edit.id(), node, terminal }, node: loc })
}

/// An entry of `layout` in text: its value, its node, its input.
pub(crate) type Texts = (String, String, Option<String>);

pub(crate) fn texts_of(edit: &Edit, from: &TerminalRef, to: &TerminalRef) -> Texts {
    (shown(edit, &from.node), shown(edit, &to.node), to.terminal.map(|terminal| terminal.text(&edit.names)))
}

/// Whether `wire`, as a command names it, names its node by one of `names`, and otherwise than `drawn`, the name of that wire in the
/// drawing.
pub(crate) fn by_one_of(edit: &Edit, names: &HashSet<Name>, wire: &str, drawn: &str) -> bool {
    let (Some((_, node, _)), Some((_, drawn_node, _))) = (parts(wire), parts(drawn)) else { return false };
    node != drawn_node && edit.names.find(node).is_some_and(|name| names.contains(&name))
}

/// The node that an entry writes, with the id of the entry.
type WrittenNode = (String, Id);

/// The `wire` entries of a text by what they write, for a wire that the drawing does not give: those of its value and its input, whose node it names.
pub(crate) struct Written {
    nodes: Nodes,
    entries: HashMap<(String, Option<String>), Vec<WrittenNode>>,
}

impl Written {
    pub fn of(edit: &Edit) -> Written {
        let mut entries: HashMap<(String, Option<String>), Vec<WrittenNode>> = HashMap::new();
        for item in edit.file.layout.iter().flat_map(|layout| &layout.items) {
            if let LayoutKind::Wire { from, to, .. } = &item.kind {
                let (value, node, input) = texts_of(edit, from, to);
                entries.entry((value, input)).or_default().push((node, item.id));
            }
        }
        Written { nodes: Nodes::default(), entries }
    }

    /// The ids of the entries of `wire`, as a command names it.
    pub fn named(&self, edit: &Edit, wire: &str) -> Vec<Id> {
        let Some((value, node, input)) = parts(wire) else { return Vec::new() };
        let found = self.entries.get(&(value.to_owned(), input.map(plain))).into_iter().flatten();
        found.filter(|(name, _)| self.nodes.same(edit, node, name, Writer::Command)).map(|(_, id)| *id).collect()
    }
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
    // Several lines of the name take the value (9.2).
    let mut shared = None;
    match arm {
        // Named with its arm, as `wire.disconnect` names it.
        Some(arm) => {
            crate::wire::find_in_arm(edit, judge, &function, wire, Some(arm))?;
        }
        // The `yield` of several arms: named by `arm` (9.2).
        None => {
            if let Err(error) = crate::wire::find(edit, judge, &function, wire)
                && error.code == "edit.ambiguous"
            {
                if error.parameter == Some("arm") {
                    return Err(error);
                }
                shared = Some(error);
            }
        }
    }
    let drawn = judge.wires(&edit.path, &edit.original);
    if drawn.is_empty() {
        return Err(EditError::invalid("wire", "the function is not drawn now, so no wire of it can be routed"));
    }
    let wires = Wires::of(edit, &drawn);
    let wire = &*wires.as_entry(edit, judge, &crate::fragment::names_of_several(&function), wire, arm);
    let found = match wires.chosen(edit, wire) {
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
        // The drawing names each of those lines by itself.
        Err(error) if error.code == "edit.unknown" => return Err(shared.unwrap_or(error)),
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
    let alone = wires.find(edit, (value, node), &[Wanted::Any], Writer::Command, 2).len() == 1;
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
        let mut labelled = Labelled::default();
        let designation = designate(edit, judge, &loc, &mut labelled)?;
        crate::layout::labels_given(edit, &labelled.given, edited);
        NodeRef { id: edit.id(), is_label: designation.is_label, name: designation.name }
    };
    let from = TerminalRef { id: edit.id(), node: node_ref(edit, &value), terminal: None };
    let mut to = TerminalRef { id: edit.id(), node: to_node, terminal: None };
    // The notifier of an arm by its name, always: the input names the source (decision of the owner, 2026-12-09, #666). The drawing gives a
    // wire one name, so another one by a second name of the value is asked for apart.
    if let Some(input) = input.as_deref()
        && (!alone || source || fragment::needs_its_input(edit, judge, &from, &to)?)
    {
        to.terminal = Some(crate::refs::entry_of(edit, input));
    }
    let points: Vec<labcraft_graph::Point> =
        via.iter().map(|point| labcraft_graph::Point { id: edit.id(), x: coordinate(edit, point.x), y: coordinate(edit, point.y) }).collect();
    let (layout_id, item_id) = (edit.id(), edit.id());
    // Those that write another name of its value too, by which the drawing does not know the wire.
    let same = fragment::of_one_wire(edit, judge, &from, &to)?;
    let mut layout = edit.file.layout.take().unwrap_or(Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    // The entries that designate this wire go: a wire has one entry (`LC5007`); the new one takes the place of the first.
    // An entry without its input designates the wire that spec 11 gives it, not every wire of its value to that node. The node
    // reached can have a new label, by which the entries name it now.
    let wires = Wires::of(edit, &drawn);
    let mut at = None;
    let mut index = 0;
    layout.items.retain(|item| {
        let keep = match &item.kind {
            LayoutKind::Wire { from: old_from, to: old_to, .. } => {
                !same.contains(&item.id) && wires.designated_name(edit, old_from, old_to).is_none_or(|other| other != found.name)
            }
            LayoutKind::Node { .. }
            | LayoutKind::OpenWire { .. }
            | LayoutKind::Frame { .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Notch { .. }
            | LayoutKind::Output { .. }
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

/// The wires that the trunk of a junction is looked for among: those of one value in one body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Net<'a> {
    /// The body, and the point where the wires start: one end in the body that binds the value, by whatever names it is read, and inside a
    /// structure one notch for each name read. The wires of two values start at two, also when both have one name: an input and an output
    /// (R-2), or a value that hides another (R-3).
    From(usize, (i64, i64)),
    /// The body and the name of the value, where no wire tells the start: for an open wire, and for an entry that names no wire drawn.
    Named(usize, &'a str),
}

impl<'a> Net<'a> {
    fn of(wire: &'a WireDrawn) -> Net<'a> {
        wire.path.first().map_or(Net::Named(wire.body, &wire.value), |start| Net::From(wire.body, *start))
    }

    /// Those that `wire` is in: by its start, and by the name by which its reader reads it.
    fn all_of(wire: &'a WireDrawn) -> impl Iterator<Item = Net<'a>> {
        std::iter::once(Net::of(wire)).chain(parts(&wire.name).map(|(value, _, _)| Net::Named(wire.body, value)))
    }
}

/// A point of a net, in hundredths.
type At<'a> = (Net<'a>, (i64, i64));

/// Of each of `points`, the first wires of its net that go through it, up to two of different names: one of them is not the branch whose
/// junction the point is. Each segment meets the points that lie on it alone, and a point that has its wires is met no more.
fn through<'a>(wires: impl IntoIterator<Item = &'a WireDrawn>, points: &HashSet<At<'a>>) -> HashMap<At<'a>, Vec<&'a WireDrawn>> {
    let mut across: BTreeSet<(Net, i64, i64)> = points.iter().map(|&(net, (x, y))| (net, y, x)).collect();
    let mut down: BTreeSet<(Net, i64, i64)> = points.iter().map(|&(net, (x, y))| (net, x, y)).collect();
    let mut found: HashMap<At, Vec<&WireDrawn>> = HashMap::new();
    for wire in wires {
        for net in Net::all_of(wire) {
            for pair in wire.path.windows(2) {
                let &[a, b] = pair else { continue };
                let mut met: Vec<(i64, i64)> = Vec::new();
                if a.1 == b.1 {
                    met.extend(across.range((net, a.1, a.0.min(b.0))..=(net, a.1, a.0.max(b.0))).map(|&(_, y, x)| (x, y)));
                }
                if a.0 == b.0 {
                    met.extend(down.range((net, a.0, a.1.min(b.1))..=(net, a.0, a.1.max(b.1))).map(|&(_, x, y)| (x, y)));
                }
                for (x, y) in met {
                    let here = found.entry((net, (x, y))).or_default();
                    if here.iter().all(|other| other.name != wire.name) {
                        here.push(wire);
                    }
                    if here.len() == 2 {
                        across.remove(&(net, y, x));
                        down.remove(&(net, x, y));
                    }
                }
            }
        }
    }
    found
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
/// own), its value, the net whose wires its trunk is one of, and its point in hundredths.
type Branch<'a> = (usize, Option<&'a WireDrawn>, &'a str, Net<'a>, (i64, i64));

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
    let wires_before = Wires::of(&old, &drawn_before);
    let mut branches: Vec<Branch<'_>> = kept
        .iter()
        .filter_map(|(entry, texts, points)| {
            let &(x, y) = points.first()?;
            let branch = wires_before.designated(&old, texts)?;
            Some((*entry, Some(branch), branch.value.as_str(), Net::of(branch), (x.saturating_mul(100), y.saturating_mul(100))))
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
        Some((*entry, None, value.as_str(), Net::Named(body, value), hundredths(&first)))
    }));
    // A branch runs along its trunk up to its junction: the trunk of another branch is a wire without a junction of its
    // own, when one goes through that point, since the path of a branch follows its junction only after this pass.
    let with_junction: std::collections::HashSet<&str> = branches.iter().filter_map(|(_, branch, _, _, _)| branch.map(|b| b.name.as_str())).collect();
    let points: HashSet<At> = branches.iter().map(|&(_, _, _, net, at)| (net, at)).collect();
    let without_junction = through(drawn_before.iter().filter(|wire| !with_junction.contains(wire.name.as_str())), &points);
    let any = through(&drawn_before, &points);
    let mut junctions: Vec<(OnTrunk, bool, (i64, i64))> = Vec::new();
    for (entry, branch, value, net, at) in branches {
        let name = branch.map_or("", |branch| branch.name.as_str());
        let here = [&without_junction, &any].into_iter().filter_map(|wires| wires.get(&(net, at))).flatten();
        let trunk = here.copied().find(|other| other.name != name);
        let Some((trunk, (segment, along))) = trunk.and_then(|trunk| Some((trunk, segment_of(&trunk.path, at)?))) else { continue };
        let vertical = matches!((trunk.path.get(segment), trunk.path.get(segment + 1)), (Some(a), Some(b)) if a.0 == b.0);
        let segments = trunk.path.len().saturating_sub(1);
        let names = wires_before.nodes.lasting(&old, &trunk.name).into_iter().map(Cow::into_owned).collect();
        let (value, branch) = (value.to_owned(), name.to_owned());
        junctions.push((OnTrunk { entry, trunk: names, body: trunk.body, value, branch, segment, along, segments }, vertical, at));
    }
    if junctions.is_empty() {
        return Ok(after);
    }
    let drawn_after = judge.wires(path, &after);
    if drawn_after.is_empty() {
        return Ok(after);
    }
    // The names of each text are read in the nodes of that text.
    let wires_after = Wires::of(&edit, &drawn_after);
    // A name is the one of a wire in its frame: a value bound in two arms has the same names in both.
    let by_name: HashMap<(usize, Cow<'_, str>), &WireDrawn> = drawn_after
        .iter()
        .flat_map(|drawn| wires_after.nodes.lasting(&edit, &drawn.name).into_iter().map(move |name| ((drawn.body, name), drawn)))
        .collect();
    let trunk_of = |junction: &OnTrunk| junction.trunk.iter().find_map(|name| by_name.get(&(junction.body, Cow::Borrowed(name.as_str()))).copied());
    // The net and the name of each branch that has no wire of the name of its trunk now, as its entry designates it in the text after.
    let left: Vec<Option<(Net<'_>, &str)>> = junctions
        .iter()
        .map(|(junction, _, _)| {
            if trunk_of(junction).is_some() {
                return None;
            }
            let own = match edit.file.layout.as_ref().and_then(|layout| layout.items.get(junction.entry)) {
                Some(LayoutItem { kind: LayoutKind::Wire { from, to, .. }, .. }) => wires_after.designated(&edit, &texts_of(&edit, from, to)),
                _ => None,
            };
            Some(own.map_or((Net::Named(junction.body, &junction.value), junction.branch.as_str()), |own| (Net::of(own), own.name.as_str())))
        })
        .collect();
    let points: HashSet<At> = junctions.iter().zip(&left).filter_map(|((_, _, at), left)| Some((left.as_ref()?.0, *at))).collect();
    let on_the_point = through(&drawn_after, &points);
    // The names of the wires of each net, two at most: one of them is not the branch.
    let mut names_of: HashMap<Net, Vec<&str>> = HashMap::new();
    for wire in drawn_after.iter().filter(|_| !points.is_empty()) {
        for net in Net::all_of(wire) {
            let names = names_of.entry(net).or_default();
            if names.len() < 2 && !names.contains(&wire.name.as_str()) {
                names.push(&wire.name);
            }
        }
    }
    let mut changed = false;
    let mut emptied = Vec::new();
    let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
    for ((junction, vertical, at), left) in junctions.iter().zip(&left) {
        let (vertical, at) = (*vertical, *at);
        let moved = match trunk_of(junction) {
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
                // None: the branch is alone, it keeps its whole route. One through the point: the junction is still one,
                // on a part that did not move. Otherwise the trunk moved or was renamed: the point goes.
                let Some((net, name)) = left else { continue };
                let others = names_of.get(net).into_iter().flatten().any(|other| other != name);
                let still_on = on_the_point.get(&(*net, at)).into_iter().flatten().any(|other| other.name != *name);
                if !others || still_on {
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
