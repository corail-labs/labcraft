//! The frame of a structure drawn by its two corners (notation 2.7, "A structure in two points"; architecture 15.2): the
//! nodes that the rectangle touches, and the place and the size that the structure takes to hold them with its band and its
//! tabs. The canvas previews it, and `structure.surround` is given it; the command judges it again on the drawing of what
//! it writes, with the room of [`short_of`], and grows it where that drawing needs more.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::Family;
use crate::graph::StructureKind;
use crate::place::{TerminalLabel, body_header, body_top, label_zone};
use crate::reframing::{Bound, Source, Spot, lifted, reads};
use crate::route::channel_width;
use crate::routing::{Anchor, Standing};
use crate::shape::{Drawing, Placed};
use crate::size;
use crate::style;

/// The grid that a place and a size of `layout` land on (notation 2.4), in hundredths: that of `edit`, whatever grid the
/// style draws.
const GRID: i64 = 800;

/// The structure that a hole starts, as its title writes it.
fn title(kind: StructureKind) -> &'static str {
    match kind {
        StructureKind::Match => "match ?",
        StructureKind::Handle => "handle ?",
        StructureKind::For => "for item in ?",
        StructureKind::Loop => "loop",
        StructureKind::Events => "events",
    }
}

/// The margin between the edge of a structure and its body, on its left, its right and its bottom: that of its arms.
fn margin(kind: StructureKind) -> i64 {
    if kind.loops() { 0 } else { style::frame_pad() }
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

/// A structure of `kind` in the frame `body`, from the corner `from` to the corner `to`, in hundredths of the drawing. Both
/// land on the grid of 8 of that frame, whatever the second one is over. Its box goes past them where it must: up for its
/// band and its tabs, since a new structure is in tabs (notation 5.2), sideways and down for a node half inside.
pub fn surrounding(drawing: &Drawing, kind: StructureKind, body: usize, from: (i64, i64), to: (i64, i64)) -> Option<Surrounding> {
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
    let crossing = Crossing::of(drawing, body, &nodes);
    let margin = margin(kind);
    let above = body_top(kind, true) + body_header(kind, true) + style::frame_pad();
    let below = style::frame_pad() + margin;
    let before = margin + room(kind.loops(), !crossing.entering.is_empty());
    let names = crossing.leaving_zone(kind);
    let after = channel(&crossing.leaving) + names + margin;
    let standing: HashMap<usize, &Standing> =
        drawing.routing.get(body).into_iter().flat_map(|routing| &routing.nodes).filter_map(|node| Some((node.placed?, node))).collect();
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
        left = left.min(down_to(x - style::wire_gap() - margin - room(kind.loops(), false)));
        top = top.min(down_to(y - style::track_room() - above));
        right = right.max(up_to(x + style::wire_gap() + names + margin));
        bottom = bottom.max(up_to(y + style::wire_gap() + below));
    }
    // What the automatic placement of the body needs, which no size goes under (spec 11): across, its title, and the names
    // on its two edges around its widest node; down, the terminals of its edges a place apart, and a place more, since the
    // wires are straightened.
    let mut across = crate::header_width(title(kind), None, Family::of_kind(kind)) + 2 * margin;
    let mut down = above + below;
    if let Some((reach, widest)) = widest {
        // Its block on the grid, as the column of a node is (notation 2.2).
        let start = size::up(crossing.entering_zone(kind) + channel(&crossing.entering) + reach);
        across = across.max(margin + start + widest + after);
        down += match crossing.terminals(kind) {
            0 => 0,
            count => (count + 1) * style::slot(),
        };
    }
    right = right.max(left + up_to(across));
    bottom = bottom.max(top + up_to(down));
    Some(Surrounding { nodes, area: (left + origin.0, top + origin.1, right - left, bottom - top), origin })
}

/// What crosses the edge of a structure put around some nodes of one body, each value once, by the width of its name with
/// its unit.
struct Crossing {
    /// The values that the nodes read from outside: the notches on its left.
    entering: Vec<i64>,
    /// The values that the nodes make and that are read outside: the terminals on its right.
    leaving: Vec<i64>,
}

impl Crossing {
    fn of(drawing: &Drawing, body: usize, nodes: &[usize]) -> Crossing {
        // The walk of the reads is as long as the drawing: none for an empty structure.
        if nodes.is_empty() {
            return Crossing { entering: Vec::new(), leaving: Vec::new() };
        }
        let held: HashSet<usize> = nodes.iter().copied().collect();
        let at = |placed: usize| drawing.placed.get(placed).map_or(0, |found| found.body);
        let spot = |port: usize| {
            let port = drawing.ports.get(port)?;
            Some(Spot { body: port.body, node: port.placed.filter(|_| !port.frame) })
        };
        let holds = |spot: Spot| lifted(drawing, &at, spot, body).is_some_and(|node| held.contains(&node));
        let (mut entering, mut leaving) = (BTreeSet::new(), BTreeSet::new());
        for read in reads(drawing, &Bound::of(drawing)).iter().filter(|read| !read.order) {
            let Source::Port(source) = read.source else { continue };
            let (Some(from), Some(to)) = (spot(source), spot(read.reader)) else { continue };
            match (holds(from), holds(to)) {
                (false, true) => entering.insert(source),
                (true, false) => leaving.insert(source),
                _ => false,
            };
        }
        let widths = |ports: BTreeSet<usize>| {
            let named = ports.into_iter().filter_map(|port| drawing.ports.get(port));
            named.map(|port| TerminalLabel::new(&port.name, port.unit.as_deref(), None).width()).collect()
        };
        Crossing { entering: widths(entering), leaving: widths(leaving) }
    }

    /// What the names on the left of the body take: those of the values that enter, and in a `for` that of its clause.
    fn entering_zone(&self, kind: StructureKind) -> i64 {
        let clause = (kind == StructureKind::For).then(|| TerminalLabel::new("item", None, None).width());
        label_zone(self.entering.iter().copied().chain(clause).max())
    }

    /// What the names on the right of the body take: those of its outputs, and in a `loop` its `until` with its hole.
    fn leaving_zone(&self, kind: StructureKind) -> i64 {
        let until = (kind == StructureKind::Loop).then(|| TerminalLabel::new("until", None, Some(labcraft_graph::HOLE)).width());
        label_zone(self.leaving.iter().copied().chain(until).max())
    }

    /// How many places the terminals of its edges take, one below the other (notation 5).
    fn terminals(&self, kind: StructureKind) -> i64 {
        let count = if kind.loops() {
            // One list for its two edges: its `until`, or the clause of a `for`, with what crosses them.
            self.entering.len() + self.leaving.len() + 1
        } else {
            self.entering.len().max(self.leaving.len())
        };
        i64::try_from(count).unwrap_or(0)
    }
}

/// The widest that the channel of these wires is, each on a vertical of its own.
fn channel(wires: &[i64]) -> i64 {
    channel_width(u32::try_from(wires.len()).unwrap_or(0))
}

/// The waypoints that the file gives the wires of `body` between two nodes that `held` holds, by their index in
/// [`Drawing::placed`].
fn inner_vias(drawing: &Drawing, body: usize, held: &dyn Fn(usize) -> bool) -> Vec<(i64, i64)> {
    let Some(routing) = drawing.routing.get(body) else { return Vec::new() };
    let holds = |anchor: &Anchor| match anchor {
        Anchor::Node(local) => routing.nodes.get(*local).and_then(|node| node.placed).is_some_and(held),
        Anchor::Left | Anchor::Right => false,
    };
    let inside = |ends: &Option<(Anchor, _, Anchor, _)>| ends.as_ref().is_some_and(|(from, _, to, _)| holds(from) && holds(to));
    routing.ends.iter().zip(&routing.vias).filter(|(ends, _)| inside(ends)).filter_map(|(_, via)| via.as_ref()).flatten().copied().collect()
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
        for node in &routing.nodes {
            short.0 = short.0.max(room(of.looping, entered) - (node.x - node.left));
            short.1 = short.1.max(of.header + style::frame_pad() - (node.y - node.up));
        }
    }
    // An arm that stands lower than another has that much more above its corner: no more than the frame rose.
    (short.0, short.1.min(structure.over))
}
