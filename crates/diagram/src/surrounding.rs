//! The frame of a structure drawn by its two corners (notation 2.7, "A structure in two points"; architecture 15.2): the
//! nodes that the rectangle touches, and the place and the size that the structure takes to hold them with its band and its
//! tabs. The canvas previews it, and `structure.surround` is given it; the command judges it again on the drawing of what
//! it writes, with the room of [`short_of`], and grows it where that drawing needs more.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use labcraft_format::fresh;

use crate::graph::{Base, Edge, Family, StructureKind, Within};
use crate::place::{Margin, TerminalLabel, body_header, body_top, label_zone, name_start};
use crate::reframing::{Names, Source, Ways, inputs, lines};
use crate::route::channel_width;
use crate::routing::{Anchor, Routing, Standing};
use crate::shape::{Drawing, Placed, Port, Shape};
use crate::size;
use crate::style;

/// The grid that a place and a size of `layout` land on (notation 2.4), in hundredths: that of `edit`, whatever grid the
/// style draws.
const GRID: i64 = 800;

/// The arm that an `events` starts from when it has no source yet (notation 2.7), as the text writes it.
pub const FIRST_EVENT: &str = "timeout 1 s";

/// The head of a structure not made yet: its title and its tabs, as the drawing of what is written shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub kind: StructureKind,
    /// `match ?`, `handle err`.
    pub title: String,
    /// The titles of its arms, the first shown; none for a loop.
    pub tabs: Vec<String>,
    /// Its arm waits on a notifier, whose title has the colour of channels (notation 5.3).
    pub channel: bool,
    /// The unit of the element of a `for`, which its terminal shows after its name (`V`); none without one, or not known.
    pub unit: Option<String>,
    /// The dimensions of the element of a `for`: 1 for `row` in `for row in grid`, an array of two; 0 for no array, or not known.
    pub dimensions: u8,
}

impl Head {
    /// That of a structure that starts from a hole (notation 2.7). The element of a `for` and the error of a `handle` are
    /// numbered when `taken` holds their names (N-14), as `structure.surround` numbers them.
    pub fn of_a_hole(kind: StructureKind, taken: &BTreeSet<String>) -> Head {
        let (title, tabs) = match kind {
            StructureKind::Match => ("match ?".to_owned(), vec![other_tab(None)]),
            StructureKind::Handle => ("handle ?".to_owned(), vec!["ok".to_owned(), other_tab(Some(&fresh(OTHER, taken)))]),
            StructureKind::For => (format!("for {} in ?", fresh("item", taken)), Vec::new()),
            StructureKind::Loop => ("loop".to_owned(), Vec::new()),
            StructureKind::Events => ("events".to_owned(), vec![FIRST_EVENT.to_owned()]),
        };
        Head { kind, title, tabs, channel: false, unit: None, dimensions: 0 }
    }

    /// That of a structure that reads a value: `reads`, what its title writes after its keyword (`state`, `reading in
    /// readings`), the element of a `for` already numbered; `arms`, the patterns of its arms as the text writes them, none for
    /// those it has from a hole; `taken` numbers only the names of the arms from a hole. The unit and the dimensions of an
    /// element are for the caller to set.
    pub fn on(kind: StructureKind, reads: &str, arms: &[String], taken: &BTreeSet<String>) -> Head {
        let hole = Head::of_a_hole(kind, taken);
        let title = match kind {
            StructureKind::Loop | StructureKind::Events => hole.title,
            StructureKind::Match | StructureKind::Handle | StructureKind::For => format!("{} {reads}", kind.keyword()),
        };
        let tabs = if arms.is_empty() { hole.tabs } else { arms.iter().map(|arm| caption(arm)).collect() };
        Head { kind, title, tabs, channel: kind == StructureKind::Events && !arms.is_empty(), unit: None, dimensions: 0 }
    }

    /// The most values that the pattern of one of its arms binds, each a terminal on the left of that arm: one for
    /// `level(x)`, and one for a `handle`, whose last arm binds its error to `other`, which its tab does not write (#828).
    fn binds(&self) -> usize {
        let written = self.tabs.iter().filter_map(|tab| tab.split_once('(')).map(|(_, values)| values.split(',').count()).max().unwrap_or(0);
        if self.kind == StructureKind::Handle { written.max(1) } else { written }
    }

    /// The label of the terminal of the element of a `for`: the name that its title writes, `reading` in `for reading in
    /// readings`, and its unit.
    fn element(&self) -> Option<TerminalLabel> {
        let name = self.title.split(' ').nth(1).filter(|_| self.kind == StructureKind::For)?;
        Some(TerminalLabel::new(name_start(Within::Loop, Edge::In, of_dimensions(self.dimensions)), name, self.unit.as_deref(), None))
    }

    /// Whether a terminal of its header reads the value `name`: a selector, or a notifier that an arm waits on. It serves as the
    /// notch of that value (notation 5, 5.3).
    fn reads(&self, name: &str) -> bool {
        match self.kind {
            StructureKind::Match | StructureKind::Handle => self.title.split_once(' ').is_some_and(|(_, read)| read == name),
            StructureKind::Events => self.tabs.iter().any(|tab| tab.split_once('(').is_some_and(|(source, _)| source == name)),
            StructureKind::For | StructureKind::Loop => false,
        }
    }

    /// The width that its title and its tabs need.
    fn width(&self) -> i64 {
        let tabs: Vec<&str> = self.tabs.iter().map(String::as_str).collect();
        crate::header_width(&self.title, None, crate::Family::of_kind(self.kind)).max(crate::tabs_width(&tabs))
    }
}

/// How a tab shows the pattern of an arm (notation 5.2), as the drawing of the arm written does: the variant without its
/// type, `other` for `_` ([`other_of`]).
fn caption(pattern: &str) -> String {
    other_of(pattern).unwrap_or_else(|| {
        let (path, values) = pattern.split_at(pattern.find('(').unwrap_or(pattern.len()));
        format!("{}{values}", path.rsplit('.').next().unwrap_or(path))
    })
}

/// The title of the tab of an arm `_` (notation 5.2): `other`, then the name it binds, `other (err)`; a name `other`,
/// numbered or not (N-14), says it alone, `other2` (#828).
pub fn other_tab(bound: Option<&str>) -> String {
    match bound {
        None => OTHER.to_owned(),
        Some(name) if name.strip_prefix(OTHER).is_some_and(numbered) => name.to_owned(),
        Some(name) => format!("{OTHER} ({name})"),
    }
}

/// Whether what follows `other` in a name is nothing, or a number that N-14 gives: 2 and up, written as it counts.
fn numbered(number: &str) -> bool {
    number.is_empty() || number.parse::<u64>().is_ok_and(|n| n >= 2 && n.to_string() == number)
}

/// [`other_tab`] of the pattern `pattern` as the text writes it, `_` or `_(err)`; none for another pattern.
pub fn other_of(pattern: &str) -> Option<String> {
    match pattern {
        "_" => Some(other_tab(None)),
        _ => pattern.strip_prefix("_(").and_then(|bound| bound.strip_suffix(')')).map(|name| other_tab(Some(name))),
    }
}

/// How a tab names the arm `_`, and the name that the last arm of a new `handle` binds its error to (#828).
pub const OTHER: &str = "other";

/// The margin between the bottom of a structure and its body: that of its arms.
fn margin(kind: StructureKind) -> i64 {
    if kind.loops() { 0 } else { style::frame_pad() }
}

/// The family of an array of so many `dimensions`, or of a value that is none, whatever its elements.
fn of_dimensions(dimensions: u8) -> Family {
    Family { base: Base::Unknown, dimensions }
}

/// What the rectangle of two corners gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surrounding {
    /// The nodes it touches, by their index in [`Drawing::placed`]: `nodes` of `structure.surround`.
    pub nodes: Vec<usize>,
    /// Its box in the drawing, in hundredths: its left, its top, its width and its height.
    pub area: (i64, i64, i64, i64),
    /// The origin of the frame of those nodes, from which its box is on the grid of 8.
    origin: (i64, i64),
}

impl Surrounding {
    /// Its corner, in units of the frame of its nodes: `at` of `structure.surround`.
    pub fn at(&self) -> (i64, i64) {
        ((self.area.0 - self.origin.0) / 100, (self.area.1 - self.origin.1) / 100)
    }

    /// Its size, in units: `size` of `structure.surround`.
    pub fn size(&self) -> (i64, i64) {
        (self.area.2 / 100, self.area.3 / 100)
    }
}

/// A structure of head `head` in the frame `body`, from the corner `from` to the corner `to`, in hundredths of the drawing. Both
/// land on the grid of 8 of that frame, whatever the second one is over. Its box goes past them where it must: up for its
/// band and its tabs, since a new structure is in tabs (notation 5.2), sideways and down for a node half inside.
pub fn surrounding(drawing: &Drawing, head: &Head, body: usize, from: (i64, i64), to: (i64, i64)) -> Option<Surrounding> {
    let kind = head.kind;
    let origin = drawing.bodies.get(body)?.origin;
    let near = |value: i64| (value + GRID / 2).div_euclid(GRID) * GRID;
    let down_to = |value: i64| value.div_euclid(GRID) * GRID;
    let up_to = |value: i64| size::up_to(value, GRID);
    let corner = |(x, y): (i64, i64)| (near(x - origin.0), near(y - origin.1));
    let (from, to) = (corner(from), corner(to));
    let (mut left, mut top) = (from.0.min(to.0), from.1.min(to.1));
    let (mut right, mut bottom) = (from.0.max(to.0), from.1.max(to.1));
    // What the rectangle touches as it was drawn, its edges included, as a selection rectangle takes them (notation 2.6).
    let touched: Vec<(usize, &Placed)> = drawing
        .placed
        .iter()
        .enumerate()
        .filter(|(_, placed)| {
            let (x, y) = (placed.x - origin.0, placed.y - origin.1);
            placed.body == body && x <= right && x + placed.width >= left && y <= bottom && y + placed.height >= top
        })
        .collect();
    let nodes: Vec<usize> = touched.iter().map(|&(at, _)| at).collect();
    let bound = head.binds();
    let within = if kind.loops() { Within::Loop } else { Within::Arm { binds: bound > 0 } };
    let crossing = Crossing::of(drawing, body, &nodes, head, within);
    let (before_arms, after_arms) = crossing.margins(within);
    let above = body_top(kind, true) + body_header(kind, true) + style::frame_pad();
    let below = style::frame_pad() + margin(kind);
    let before = before_arms + room(kind.loops(), !crossing.entering.is_empty());
    let names = crossing.leaving_zone(kind);
    let after = channel(&crossing.leaving) + names + after_arms;
    let standing: HashMap<usize, &Standing> = drawing
        .routing
        .get(body)
        .filter(|_| !nodes.is_empty())
        .into_iter()
        .flat_map(|routing| &routing.nodes)
        .filter_map(|node| Some((node.placed?, node)))
        .collect();
    // The farthest that they reach left of their blocks, and the widest block with what it reaches on its right.
    let mut widest: Option<(i64, i64)> = None;
    for &(at, placed) in &touched {
        let (x, y) = (placed.x - origin.0, placed.y - origin.1);
        let reach =
            standing.get(&at).map_or((0, 0, 0, 0), |node| (node.left, node.right, node.up - placed.over, node.down - (placed.height - placed.over)));
        left = left.min(down_to(x - reach.0 - before));
        top = top.min(down_to(y - reach.2 - above));
        right = right.max(up_to(x + placed.width + reach.1 + after));
        bottom = bottom.max(up_to(y + placed.height + reach.3 + below));
        let (before, wide) = widest.unwrap_or_default();
        widest = Some((before.max(reach.0), wide.max(placed.width + reach.1)));
    }
    // The waypoints of the wires that go in with them, which the frame holds as it holds a track (notation 2.2).
    for (x, y) in inner_vias(drawing, body, &|placed| nodes.binary_search(&placed).is_ok()) {
        left = left.min(down_to(x - style::wire_gap() - before_arms - room(kind.loops(), false)));
        top = top.min(down_to(y - style::track_room() - above));
        right = right.max(up_to(x + style::wire_gap() + names + after_arms));
        bottom = bottom.max(up_to(y + style::wire_gap() + below));
    }
    // The ends of their open wires, which the frame holds as it holds a node (commands.md 9.11).
    for (x, y) in inner_ends(drawing, body, &|placed| nodes.binary_search(&placed).is_ok()) {
        let half = style::terminal() / 2;
        left = left.min(down_to(x - half - before));
        top = top.min(down_to(y - half - above));
        right = right.max(up_to(x + half + style::min_channel() + names + after_arms));
        bottom = bottom.max(up_to(y + half + below));
    }
    // What the automatic placement of the body needs, which no size goes under (spec 11): across, its title, and the names
    // on its two edges around its widest node; down, the terminals of its edges a place apart, and with nodes a place more,
    // since the wires are straightened.
    let entering = crossing.entering_zone(head.element());
    let mut across = head.width().max(entering + channel_width(1) + names) + before_arms + after_arms;
    let terminals = crossing.terminals(kind, bound);
    let down = match (terminals, widest) {
        (0, _) => above + below,
        (count, None) => size::up(above + style::slot() / 2) + (count - 1) * style::slot() + style::slot() / 2 + below,
        (count, Some(_)) => above + below + (count + 1) * style::slot(),
    };
    if let Some((reach, widest)) = widest {
        // Its block on the grid, as the column of a node is (notation 2.2).
        let start = size::up(entering + channel(&crossing.entering) + reach);
        across = across.max(before_arms + start + widest + after);
    }
    right = right.max(left + up_to(across));
    bottom = bottom.max(top + up_to(down));
    Some(Surrounding { nodes, area: (left + origin.0, top + origin.1, right - left, bottom - top), origin })
}

/// The frame previewed (notation 2.7): its band with its title, and its tabs, without its ground, which would hide the nodes
/// it takes; its edge is for the canvas, dashed. `body`: the frame it goes in.
pub fn previewed(drawing: &Drawing, head: &Head, body: usize, area: (i64, i64, i64, i64)) -> Vec<Shape> {
    let depth = drawing.trace.bodies.get(body).map_or(0, |plan| plan.depth);
    crate::head_shapes(head, area, depth)
}

/// What crosses the edge of a structure put around some nodes of one body, each value once, by how far what its terminal shows, a
/// name and a unit, reaches from that edge.
struct Crossing {
    /// The values that the nodes read from outside: the notches on its left. Each with its dimensions.
    entering: Vec<(i64, u8)>,
    /// The values that the nodes make and that are read outside: the terminals on its right.
    leaving: Vec<(i64, u8)>,
    /// Whether one of those that enter does so by a terminal of the header.
    by_header: bool,
}

impl Crossing {
    fn of(drawing: &Drawing, body: usize, nodes: &[usize], head: &Head, within: Within) -> Crossing {
        // The walk of the reads is as long as the drawing: none for an empty structure.
        if nodes.is_empty() {
            return Crossing { entering: Vec::new(), leaving: Vec::new(), by_header: false };
        }
        let held: HashSet<usize> = nodes.iter().copied().collect();
        let ways = Ways::of(drawing);
        // Whether the new structure would hold what stands in the body `inner`, by its node there: one of `nodes`, or what one of them holds.
        let holds = |inner: usize, node: Option<usize>| {
            let node = if inner == body {
                node
            } else {
                let way = ways.between(inner, body);
                way.out_of.filter(|_| way.into.is_none())
            };
            node.is_some_and(|node| held.contains(&node))
        };
        let of_held = |port: &&Port| !port.frame && !port.input && port.placed.is_some_and(|placed| held.contains(&placed));
        let made: HashSet<&str> = drawing.ports.iter().filter(of_held).map(|port| port.name.as_str()).collect();
        let names = Names::of(drawing);
        // By group, the terminal where its wires start.
        let gives = |port: &&Port| !port.input && !port.notch;
        let starts: HashMap<usize, &Port> = drawing.ports.iter().filter(gives).filter_map(|port| Some((port.group?, port))).collect();
        // Each value once, with its dimensions.
        let (mut entering, mut leaving) = (BTreeMap::new(), BTreeMap::new());
        // The line of a second name (`k = x`) reads a value too, with no port: `x` leaves a structure around its node, or enters one around the
        // structure that holds the line.
        for read in inputs(drawing).into_iter().chain(lines(drawing)) {
            let to = holds(read.body, read.node(drawing));
            // Only a value that the nodes make can leave them.
            if !to && !made.contains(read.name) {
                continue;
            }
            let Some(source) = names.source(read.body, read.name) else { continue };
            let from = match source {
                Source::Port(port) => drawing.ports.get(port).is_some_and(|port| holds(port.body, port.placed.filter(|_| !port.frame))),
                Source::Line(line) => holds(line, None),
                Source::Node(_) => continue,
            };
            let crossed = match (from, to) {
                (false, true) => &mut entering,
                (true, false) => &mut leaving,
                _ => continue,
            };
            // Those of its terminal; for the name of a line, which has none, of the terminal where the wire of its reader starts.
            let given = match source {
                Source::Port(port) => drawing.ports.get(port),
                _ => read.port.and_then(|port| drawing.ports.get(port)?.group).and_then(|group| starts.get(&group).copied()),
            };
            let dimensions = given.map_or(0, |port| crate::ports::dimensions_of(&port.family));
            let known: &mut u8 = crossed.entry((source, read.name)).or_default();
            *known = dimensions.max(*known);
        }
        // What the terminal of a value shows: its name, or for a second name (`k = x`) what its line reads; and its unit.
        let label = |edge: Edge, ((source, name), dimensions): ((Source, &str), u8)| {
            let (shown, unit) = match source {
                Source::Port(port) => (name, drawing.ports.get(port).and_then(|port| port.unit.as_deref())),
                Source::Line(line) => match drawing.bodies.get(line).and_then(|found| found.undrawn_names.get(name)) {
                    Some((shown, unit)) if !shown.is_empty() => (shown.as_str(), unit.as_deref()),
                    _ => (name, None),
                },
                Source::Node(_) => (name, None),
            };
            let start = name_start(within, edge, of_dimensions(dimensions));
            (TerminalLabel::new(start, shown, unit, None).reach(), dimensions)
        };
        Crossing {
            by_header: entering.keys().any(|&(_, name)| head.reads(name)),
            entering: entering.into_iter().map(|value| label(Edge::Notch, value)).collect(),
            leaving: leaving.into_iter().map(|value| label(Edge::Yield, value)).collect(),
        }
    }

    /// How far its arms start from its left edge, and end from its right one: none in a loop, whose frame is its body.
    fn margins(&self, within: Within) -> (i64, i64) {
        let Within::Arm { binds } = within else { return (0, 0) };
        let of = |values: &[(i64, u8)], narrow: bool| Margin::of(values.iter().map(|&(_, dimensions)| of_dimensions(dimensions)), narrow);
        // The first value enters at the height of its name; a second one, a place below its own, takes a vertical, and so does
        // one that enters by the header, above it.
        let verticals = i64::from(self.entering.len() > 1 || self.by_header);
        (of(&self.entering, binds || self.entering.is_empty()).width(verticals), of(&self.leaving, self.leaving.is_empty()).width(0))
    }

    /// What the names on the left of the body take, each with its unit: those of the values that enter, and in a `for` that
    /// of its `element`.
    fn entering_zone(&self, element: Option<TerminalLabel>) -> i64 {
        label_zone(self.entering.iter().map(|&(reach, _)| reach).chain(element.map(|label| label.reach())).max())
    }

    /// What the names on the right of the body take: those of its outputs, and in a `loop` its `until` with its hole.
    fn leaving_zone(&self, kind: StructureKind) -> i64 {
        let until = (kind == StructureKind::Loop).then(|| {
            let hole = crate::constant::Constant::hole();
            let family = Family { base: Base::Bool, dimensions: 0 };
            TerminalLabel::new(name_start(Within::Loop, Edge::Until, family), "until", None, Some((&hole, family))).reach()
        });
        label_zone(self.leaving.iter().map(|&(reach, _)| reach).chain(until).max())
    }

    /// How many places the terminals of its edges take, one below the other (notation 5); `bound`: the values that an arm
    /// binds, beside those that enter.
    fn terminals(&self, kind: StructureKind, bound: usize) -> i64 {
        let count = if kind.loops() {
            // One list for its two edges: its `until`, or the clause of a `for`, with what crosses them.
            self.entering.len() + self.leaving.len() + 1
        } else {
            (self.entering.len() + bound).max(self.leaving.len())
        };
        i64::try_from(count).unwrap_or(0)
    }
}

/// The widest that the channel of these wires is, each on a vertical of its own.
fn channel(wires: &[(i64, u8)]) -> i64 {
    channel_width(u32::try_from(wires.len()).unwrap_or(0))
}

/// Whether a wire of `routing` starts or ends at a node that `held` holds, by its index in [`Drawing::placed`].
fn is_at(routing: &Routing, anchor: &Anchor, held: &dyn Fn(usize) -> bool) -> bool {
    match anchor {
        Anchor::Node(local) => routing.nodes.get(*local).and_then(|node| node.placed).is_some_and(held),
        Anchor::Left | Anchor::Right => false,
    }
}

/// The waypoints that the file gives the wires of `body` between two nodes that `held` holds, and the open wires of one.
fn inner_vias(drawing: &Drawing, body: usize, held: &dyn Fn(usize) -> bool) -> Vec<(i64, i64)> {
    let Some(routing) = drawing.routing.get(body) else { return Vec::new() };
    let holds = |anchor: &Anchor| is_at(routing, anchor, held);
    let inside = |ends: &Option<(Anchor, _, Anchor, _)>| ends.as_ref().is_some_and(|(from, _, to, _)| holds(from) && holds(to));
    let wired = routing.ends.iter().zip(&routing.vias).filter(|(ends, _)| inside(ends)).filter_map(|(_, via)| via.as_ref()).flatten();
    let open = routing.opens.iter().filter(|(from, ..)| holds(from)).filter_map(|(.., points)| Some(points.split_last()?.1)).flatten();
    wired.chain(open).copied().collect()
}

/// The free ends of the open wires of `body` that start at a node that `held` holds.
fn inner_ends(drawing: &Drawing, body: usize, held: &dyn Fn(usize) -> bool) -> Vec<(i64, i64)> {
    let Some(routing) = drawing.routing.get(body) else { return Vec::new() };
    routing.opens.iter().filter(|(from, ..)| is_at(routing, from, held)).filter_map(|(.., points)| points.last().copied()).collect()
}

/// How far left of the body of a structure, in hundredths, its nodes must stay from what they reach: its margin in a loop,
/// whose body is its frame, and a channel for the wires that enter it.
fn room(loops: bool, entered: bool) -> i64 {
    let margin = if loops { style::frame_pad() } else { 0 };
    if entered { margin + style::min_channel() } else { margin }
}

/// How far, in hundredths, the structure `placed` must go to the left, and up, for its frame to hold what its nodes reach
/// where they stand: their pills and the channel of the wires that enter, their labels under its band and its tabs. What
/// a wire that goes over them takes is not counted: the frame rises for it, as it does when a wire is routed again.
pub fn short_of(drawing: &Drawing, placed: usize) -> (i64, i64) {
    let Some(structure) = drawing.placed.get(placed) else { return (0, 0) };
    let mut short = (0, 0);
    for &body in &structure.holds {
        let (Some(of), Some(routing)) = (drawing.bodies.get(body), drawing.routing.get(body)) else { continue };
        let entered = routing.ends.iter().flatten().any(|(from, ..)| *from == Anchor::Left);
        for (x, _) in inner_vias(drawing, body, &|_| true) {
            short.0 = short.0.max(room(of.looping, false) - (x - style::wire_gap()));
        }
        for (x, y) in inner_ends(drawing, body, &|_| true) {
            let half = style::terminal() / 2;
            short.0 = short.0.max(room(of.looping, entered) - (x - half));
            short.1 = short.1.max(of.header + style::frame_pad() - (y - half));
        }
        for node in &routing.nodes {
            short.0 = short.0.max(room(of.looping, entered) - (node.x - node.left));
            short.1 = short.1.max(of.header + style::frame_pad() - (node.y - node.up));
        }
    }
    // An arm that stands lower than another has that much more above its corner: no more than the frame rose.
    (short.0, short.1.min(structure.over))
}
