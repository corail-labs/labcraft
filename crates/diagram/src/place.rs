//! Step 3 (`docs/architecture.md`, 11.3): placement (notation 2.1). Each body is placed on its own, the innermost
//! first, so that a structure is a node of the size of its frame in the body around it:
//!
//! - **columns**: a node stands in the column after the last of the nodes that feed it; a node with no input just
//!   before its leftmost reader, or in the last column;
//! - **the error chain** on one line, the axis: the longest chain of error pairs from where the error enters the body;
//! - **stacks**: every other node above the chain in its column, in the order that a fixed number of sweeps of
//!   barycentres gives, ties broken by the canonical order of lines;
//! - **the terminals of the frame** in their order, each at the height of what it feeds or what feeds it, as far as
//!   the order allows, `err` on the axis;
//! - **the `layout` section**: a node that it places keeps its place; a node that it does not place goes right of what
//!   feeds it, and one off the chain that would cover another node moves up above that node;
//! - **the notches** of each frame in the order of the height of what feeds them outside (S1, notation 5): once with
//!   the order of the text, then once more with that order when it differs.
//!
//! Every step is linear in the nodes and the wires of a body, but for the sorts of a column.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

use labcraft_graph::BlockSide;

use crate::constant::{self, Constant, ConstantBox};
use crate::crossing::{self, Crossing};
use crate::graph::{BodyOf, Edge, End, Family, FrameTerminal, Graph, Kind, Node, StructureKind, Terminal, Within};
use crate::route::{self, At, Routed, Side};
use crate::routing::{Anchor, Columns, Routing, Standing};
use crate::shape::WireStyle;
use crate::size::{self, Sized, Text};
use crate::style;
/// Sweeps of barycentres, each one way then the other.
const SWEEPS: usize = 4;

/// The name of a terminal of a frame, its unit and the box of its constant, what an arm yields (notation 2.7). The default of an
/// input of the function stands outside ([`default_outside`]).
pub struct TerminalLabel {
    /// From the edge of its frame to where it starts on the left, or ends on the right.
    pub start: i64,
    pub name: Text,
    pub unit: Option<Text>,
    /// Whether that is what its type has that is not known, a unit or the type itself (notation 3.4).
    pub unknown_type: bool,
    pub constant: Option<Box<ConstantBox>>,
}

/// What stands after the name of a terminal of a frame: its unit, in brackets, or what is not known of its type.
fn unit_text(text: &str) -> Text {
    Text::new(text, crate::size::any_text(), crate::size::small())
}

/// Where the parts of a label start, each right of the one before.
pub struct LabelAt {
    pub name: i64,
    pub unit: i64,
    pub constant: i64,
    /// Where its name ends, its unit included.
    pub named: i64,
}

impl TerminalLabel {
    pub fn of(found: &FrameTerminal) -> TerminalLabel {
        let terminal = &found.terminal;
        let start = name_start(found.within, found.edge, terminal.family);
        let unknown = terminal.seldom().unknown_type.as_deref().map(unit_text);
        let label = TerminalLabel::new(start, &terminal.name, terminal.unit.as_deref(), None);
        let constant = ConstantBox::at(terminal).filter(|_| found.edge != Edge::Input).map(Box::new);
        TerminalLabel { unknown_type: unknown.is_some(), unit: unknown.or(label.unit), constant, ..label }
    }

    pub fn new(start: i64, name: &str, unit: Option<&str>, constant: Option<(&Constant, Family)>) -> TerminalLabel {
        TerminalLabel {
            start,
            name: Text::new(name, crate::size::any_text(), crate::size::medium()),
            unit: unit.map(|unit| unit_text(&format!("[{unit}]"))),
            unknown_type: false,
            constant: constant.map(|(constant, family)| Box::new(ConstantBox::of(constant, family))),
        }
    }

    /// How far the box of what is not known goes past it on each side, off the name and off what comes after.
    fn around_unit(&self) -> i64 {
        if self.unknown_type { crate::size::AROUND_A_NAME } else { 0 }
    }

    /// How far it reaches from the edge of its frame.
    pub fn reach(&self) -> i64 {
        self.start + self.width()
    }

    pub fn width(&self) -> i64 {
        self.name.width
            + self.unit.as_ref().map_or(0, |unit| style::padding() + unit.width + 2 * self.around_unit())
            + self.constant.as_ref().map_or(0, |constant| style::grid() + constant.width)
    }

    /// Where the routes of the wires that reach it end, before its name, on the right edge of a frame that is at 0 (notation 5).
    pub fn route_end(&self) -> i64 {
        -self.reach() - style::padding()
    }

    /// Where its parts are, inside the frame whose edge on its side, the right one when `right`, is at `x`.
    pub fn at(&self, right: bool, x: i64) -> LabelAt {
        let name = if right { x - self.reach() } else { x + self.start };
        let unit = name + self.name.width + style::padding() + self.around_unit();
        let named = self.unit.as_ref().map_or(name + self.name.width, |found| unit + found.width + self.around_unit());
        LabelAt { name, unit, constant: named + style::grid(), named }
    }
}

/// From the edge of the frame of a body to the name of its terminal `edge`, which carries a `family` (notation 5): past the
/// square of the function or of a loop and its terminal inside, and there the name of an element parameter and of an `until`
/// too, so that its names start on one line. In
/// an arm, where nothing stands on the edge, near where the arms start; but for an outer value beside those that the arms
/// bind, whose terminals are there.
pub fn name_start(within: Within, edge: Edge, family: Family) -> i64 {
    let near = (style::label_start() - style::grid()).max(0);
    match (within, edge) {
        // The mark of an element has no bracket.
        (Within::Function, Edge::Element) => style::crossing() / 2 + style::terminal() + style::padding(),
        // The bracket of an array, one for each dimension, reaches further.
        (Within::Function | Within::Loop, _) => {
            style::crossing() / 2 + style::terminal() + style::padding() * (1 + i64::from(family.dimensions.min(4)))
        }
        (Within::Arm { .. }, Edge::Yield) | (Within::Arm { binds: false }, _) => near,
        (Within::Arm { binds: true }, _) => style::label_start(),
    }
}

/// How far the terminals of the frame of a body reach into it, the furthest `furthest` ([`TerminalLabel::reach`]): none
/// without a terminal.
pub fn label_zone(furthest: Option<i64>) -> i64 {
    furthest.map_or(0, |furthest| furthest + style::grid())
}

/// From the corner of a structure to that of its first body: its title, and the row of its tabs (notation 5). A loop is the
/// frame of its body.
pub fn body_top(kind: StructureKind, tabs: bool) -> i64 {
    match (kind.loops(), tabs) {
        (true, _) => 0,
        (false, true) => style::frame_header() + style::tab_row() + style::frame_pad(),
        (false, false) => style::frame_header() + style::frame_pad(),
    }
}

/// The height of the header of a body of a structure: the title of a loop, that of an arm, or what stands for it in tabs.
pub fn body_header(kind: StructureKind, tabs: bool) -> i64 {
    match (kind.loops(), tabs) {
        (true, _) => style::frame_header(),
        (false, true) => style::tab_arm_header(),
        (false, false) => style::arm_header(),
    }
}

/// Where a node is: the top-left corner of its block, and its place in the columns of its body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeAt {
    pub x: i64,
    pub y: i64,
    pub column: u32,
    pub rank: u32,
}

/// Where the frame of a body is: the function's, a loop's (the frame of its structure), an arm's place in its `match`,
/// which draws no box of its own (notation 5.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameAt {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    /// The height of its title.
    pub header: i64,
    /// The heights of its terminals, from its top.
    pub left: Vec<i64>,
    pub right: Vec<i64>,
    /// The depth of nesting: 0 for the function.
    pub depth: u32,
    /// The height of its main error chain.
    pub axis: Option<i64>,
    /// Whether the file places a node of it: the rules that say "never" then hold only as far as they can (notation
    /// 2.1).
    pub from_file: bool,
    /// The origin of the coordinates of `layout` in it (spec 11): the top-left corner of the frame that the automatic
    /// placement draws, which stays when the frame grows up or to the left.
    pub origin: (i64, i64),
    /// For the frame of the function, the size its content needs from its origin, whatever `frame size` (spec 11).
    pub least: Option<(i64, i64)>,
    /// For the frame of the function, the size that `frame size` fixes (spec 11).
    pub size: Option<(i64, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    /// By node; a node of a body that was not placed has none.
    pub nodes: Vec<Option<NodeAt>>,
    /// By body.
    pub frames: Vec<FrameAt>,
    /// The wires of each body, routed, by net; empty once the shapes of the drawing are made from them.
    pub routes: Vec<Vec<Routed>>,
    /// The open wires of each body, in the order of [`Graph::opens`].
    pub opens: Vec<Vec<OpenPlaced>>,
    /// What the routes of each body were made from, for the preview of a drag (architecture 12.4).
    pub routings: Vec<Routing>,
}

/// A body placed, from the top-left corner of its frame.
#[derive(Clone, Debug, Default)]
struct BodyPlace {
    width: i64,
    height: i64,
    header: i64,
    nodes: Vec<(usize, NodeAt)>,
    left: Vec<i64>,
    right: Vec<i64>,
    axis: Option<i64>,
    /// How far the frame grows above its corner, to hold what a placed node pushed up out of it: the positions of the
    /// file stay measured from the corner (spec 11).
    rise: i64,
    /// How far the frame grows left of its corner, to hold what the file places there: `width` does not count it.
    lean: i64,
    /// Its wires, from the corner.
    routes: Vec<Routed>,
    /// Its open wires, from the corner.
    opens: Vec<OpenPlaced>,
    from_file: bool,
    routing: Routing,
}

/// The error pair of a node: its input and its output on its bottom line (notation 3.1), or those of a structure, where the
/// input of a `handle` is at its header (5.2).
pub fn pair_of(node: &Node<'_>) -> Option<(usize, usize)> {
    if let Kind::Structure(structure) = &node.kind {
        return structure.pair;
    }
    let lines = size::lines(&node.inputs, &node.outputs);
    match lines.last() {
        Some(&(Some(input), Some(output)))
            if node.inputs.get(input).is_some_and(|terminal| terminal.family == crate::graph::Family::ERROR)
                && node.outputs.get(output).is_some_and(|terminal| terminal.family == crate::graph::Family::ERROR) =>
        {
            Some((input, output))
        }
        _ => None,
    }
}

/// The widths that titles need: of each body's frame, and of the header of each `match` or `handle`, by node.
#[derive(Clone, Debug, Default)]
pub struct Titles {
    pub bodies: Vec<i64>,
    pub structures: HashMap<usize, i64>,
    /// The `match` and `handle` nodes drawn in tabs.
    pub tabs: std::collections::HashSet<usize>,
    /// How far the names of the values that enter a structure of arms and that nothing reads ([`unread_labels`]) reach into each arm, by node.
    pub unread: HashMap<usize, i64>,
}

/// Places every body, the innermost first; `sized` gets the size of each structure, from its frame. `titles` is the
/// width that the title of each body needs, `origin` where the frame of the function goes.
pub fn place(graph: &Graph<'_>, sized: &mut [Sized], titles: &Titles, origin: (i64, i64)) -> Placement {
    // Once with the notches in the order of the text, then, when what feeds them outside asks for another order, once
    // more with that order (S1, notation 5): a fixed number of passes.
    let first = place_with(graph, sized, titles, origin, None);
    let ranks = notch_ranks(graph, sized, &first);
    let slots: Vec<Vec<Vec<crate::graph::Slot>>> = graph.bodies.iter().zip(&ranks).map(|(frame, ranks)| ordered_slots(frame, ranks)).collect();
    // In tabs, entries at one height go in the order of what feeds them (`clear_of_bound`), known after the first pass.
    let tied = titles.tabs.iter().any(|&node| feeders_reorder(graph, node, &ranks));
    if !tied && graph.bodies.iter().zip(&slots).all(|(frame, slots)| *slots == frame.slots) {
        return first;
    }
    place_with(graph, sized, titles, origin, Some((&slots, &ranks)))
}

/// For each body, the height of what feeds each of its notches from outside (`notch_ranks`), followed through the frames
/// around it to the outermost, so that nested frames follow one order.
type Ranks = [Vec<Option<i64>>];

/// The height of what feeds each input of the structure `node` from outside, as `ranks` gives it for its notches in its
/// arms (`notch_ranks`): the highest of them; none for an input that no notch takes, or before the first pass.
fn feeders_of(graph: &Graph<'_>, node: usize, ranks: Option<&Ranks>) -> Vec<Option<i64>> {
    let Some((found, structure)) = graph.nodes.get(node).and_then(|found| match &found.kind {
        Kind::Structure(structure) => Some((found, structure)),
        _ => None,
    }) else {
        return Vec::new();
    };
    structure
        .inputs_at
        .iter()
        .map(|at| at.iter().filter_map(|&(arm, left)| ranks?.get(*found.bodies.get(arm)?)?.get(left).copied().flatten()).min())
        .collect()
}

/// Whether what feeds the inputs of the structure `node` in tabs from outside is in another order than the text reads
/// them, so that two of its entries at one height would change places.
fn feeders_reorder(graph: &Graph<'_>, node: usize, ranks: &Ranks) -> bool {
    // As `clear_of_bound` sorts them, the terminals of the header left out: one whose feeder is not known after the others.
    let header = match graph.nodes.get(node).map(|found| &found.kind) {
        Some(Kind::Structure(structure)) => structure.header_inputs(),
        _ => 0,
    };
    let keys: Vec<i64> = feeders_of(graph, node, Some(ranks)).into_iter().skip(header).map(|feeder| feeder.unwrap_or(i64::MAX)).collect();
    keys.windows(2).any(|pair| matches!(pair, [above, below] if above > below))
}

/// For each body, the height of what feeds each of its notches from outside, by the index of its terminal on the left.
fn notch_ranks(graph: &Graph<'_>, sized: &[Sized], placement: &Placement) -> Vec<Vec<Option<i64>>> {
    let mut ranks: Vec<Vec<Option<i64>>> = graph.bodies.iter().map(|body| vec![None; body.left.len()]).collect();
    for (outer, body) in graph.bodies.iter().enumerate() {
        for wire in &body.wires {
            let End::Node { node, terminal } = wire.to else { continue };
            let Some(found) = graph.nodes.get(node) else { continue };
            let Kind::Structure(structure) = &found.kind else { continue };
            let y = match wire.from {
                End::Node { node: from, terminal: output } => {
                    placement.nodes.get(from).copied().flatten().and_then(|at| Some(at.y + sized.get(from)?.outputs.get(output)?.1))
                }
                // A terminal on the left of a frame: what feeds it from outside, already known since a body comes after
                // the one that holds its structure, so that nested frames follow one order; else its own height.
                End::Left(index) => ranks
                    .get(outer)
                    .and_then(|ranks| ranks.get(index))
                    .copied()
                    .flatten()
                    .or_else(|| placement.frames.get(outer).and_then(|frame| Some(frame.y + frame.left.get(index)?))),
                End::Order(_) | End::Right(_) => None,
            };
            let Some(y) = y else { continue };
            for &(position, left) in structure.inputs_at.get(terminal).map_or(&[][..], Vec::as_slice) {
                let Some(&inner) = found.bodies.get(position) else { continue };
                if let Some(slot) = ranks.get_mut(inner).and_then(|ranks| ranks.get_mut(left)) {
                    // The highest of what feeds it, when several wires do.
                    *slot = Some(slot.map_or(y, |known| known.min(y)));
                }
            }
        }
    }
    ranks
}

/// The slots of a frame, its notches ordered by the height of what feeds them outside, a tie keeping the order of the
/// text, so that their wires do not cross outside (S1, notation 5); its error stays where it is.
fn ordered_slots(frame: &BodyOf, ranks: &[Option<i64>]) -> Vec<Vec<crate::graph::Slot>> {
    let rank = |slot: &crate::graph::Slot| -> Option<i64> {
        let left = slot.left.filter(|&left| slot.right.is_none() && Some(left) != frame.pair.0)?;
        frame.left.get(left).filter(|terminal| terminal.edge == crate::graph::Edge::Notch)?;
        ranks.get(left).copied().flatten()
    };
    frame
        .slots
        .iter()
        .map(|list| {
            // The notches, each with its rank and its place in the list; sorted by rank, the sort keeping a tie in order,
            // they take the same places.
            let mut moved: Vec<(i64, usize, crate::graph::Slot)> =
                list.iter().enumerate().filter_map(|(place, slot)| Some((rank(slot)?, place, *slot))).collect();
            let places: Vec<usize> = moved.iter().map(|&(_, place, _)| place).collect();
            moved.sort_by_key(|&(rank, _, _)| rank);
            let mut out = list.clone();
            for (place, (_, _, slot)) in places.into_iter().zip(moved) {
                if let Some(at) = out.get_mut(place) {
                    *at = slot;
                }
            }
            out
        })
        .collect()
}

/// Places every body, with the slots of `slots` instead of those of each frame when it is given.
fn place_with(
    graph: &Graph<'_>,
    sized: &mut [Sized],
    titles: &Titles,
    origin: (i64, i64),
    order: Option<(&[Vec<Vec<crate::graph::Slot>>], &Ranks)>,
) -> Placement {
    let count = graph.bodies.len();
    let mut bodies: Vec<BodyPlace> = vec![BodyPlace::default(); count];
    // Where each body of a structure is in the block of its structure, and how wide its frame is.
    let mut offsets: Vec<(i64, i64, i64)> = vec![(0, 0, 0); count];
    let lay = |sized: &[Sized], index: usize, header: i64, lean: i64| {
        let title = titles.bodies.get(index).copied().unwrap_or(0);
        let own = graph.bodies.get(index).map_or(&[][..], |body| body.slots.as_slice());
        let slots = order.and_then(|(slots, _)| slots.get(index)).map_or(own, Vec::as_slice);
        let owner = graph.bodies.get(index).filter(|body| body.arm.is_some()).and_then(|body| body.owner);
        let unread = owner.and_then(|owner| titles.unread.get(&owner)).copied();
        layout_body(graph, index, sized, (header, title, lean), slots, unread)
    };
    for index in (0..count).rev() {
        let Some(body) = graph.bodies.get(index) else { continue };
        for &node in &body.nodes {
            if let Some(found) = graph.nodes.get(node)
                && let Kind::Structure(structure) = &found.kind
            {
                // The arms share their left edge: that of the one that grows the furthest to the left.
                let lean = found.bodies.iter().filter_map(|&arm| bodies.get(arm)).map(|placed| placed.lean).max().unwrap_or(0);
                for &arm in &found.bodies {
                    if let Some(slot) = bodies.get_mut(arm)
                        && slot.lean < lean
                    {
                        *slot = lay(sized, arm, body_header(structure.kind, titles.tabs.contains(&node)), lean);
                    }
                }
                size_structure(graph, node, &mut bodies, &mut offsets, sized, (titles, order.map(|(_, ranks)| ranks)));
            }
        }
        let header = match body.owner.and_then(|owner| Some((owner, &graph.nodes.get(owner)?.kind))) {
            Some((owner, Kind::Structure(structure))) => body_header(structure.kind, titles.tabs.contains(&owner)),
            _ => style::frame_header(),
        };
        if let Some(slot) = bodies.get_mut(index) {
            *slot = lay(sized, index, header, 0);
        }
    }
    let least = bodies.first().map(|placed| (offsets.first().map_or(0, |offset| offset.2).max(placed.width), placed.height));
    // `frame size (w, h)`: the frame of the function at least that large, from its origin (spec 11).
    if let (Some((width, height)), Some(placed), Some(offset)) = (graph.frame_size, bodies.first_mut(), offsets.first_mut()) {
        placed.height = placed.height.max(height);
        offset.2 = offset.2.max(width);
    }
    // From the function inwards: each frame at its place, then its nodes.
    let mut placement = Placement {
        nodes: vec![None; graph.nodes.len()],
        frames: vec![FrameAt::default(); count],
        routes: vec![Vec::new(); count],
        opens: vec![Vec::new(); count],
        routings: vec![Routing::default(); count],
    };
    let mut corners: Vec<(i64, i64, u32)> = vec![(0, 0, 0); count];
    if let Some(first) = corners.first_mut() {
        *first = (origin.0, origin.1, 0);
    }
    // What the routes of each body were made from, for the preview of a drag: the placement keeps it.
    for (slot, placed) in placement.routings.iter_mut().zip(bodies.iter_mut()) {
        *slot = std::mem::take(&mut placed.routing);
    }
    for index in 0..count {
        let (Some(body), Some(placed), Some(&(x, y, depth))) = (graph.bodies.get(index), bodies.get_mut(index), corners.get(index)) else { continue };
        let width = offsets.get(index).map_or(0, |offset| offset.2).max(placed.width);
        let (rise, lean) = (placed.rise, placed.lean);
        if let Some(frame) = placement.frames.get_mut(index) {
            *frame = FrameAt {
                x: x - lean,
                y: y - rise,
                width: width + lean,
                height: placed.height + rise,
                header: placed.header,
                left: placed.left.iter().map(|at| at + rise).collect(),
                right: placed.right.iter().map(|at| at + rise).collect(),
                depth,
                axis: placed.axis.map(|axis| y + axis),
                from_file: placed.from_file,
                origin: (x, y),
                least: if index == 0 { least } else { None },
                size: if index == 0 { graph.frame_size } else { None },
            };
        }
        if let Some(slot) = placement.routes.get_mut(index) {
            *slot = std::mem::take(&mut placed.routes).into_iter().map(|routed| routed.stretched(width - placed.width).moved(x, y)).collect();
        }
        if let Some(slot) = placement.opens.get_mut(index) {
            let moved = |points: &[(i64, i64)]| points.iter().map(|point| (point.0 + x, point.1 + y)).collect();
            *slot = placed.opens.iter().map(|open| OpenPlaced { path: moved(&open.path), trunk: moved(&open.trunk) }).collect();
        }
        for &(node, at) in &placed.nodes {
            let absolute = NodeAt { x: x + at.x, y: y + at.y, ..at };
            if let Some(slot) = placement.nodes.get_mut(node) {
                *slot = Some(absolute);
            }
            // A body is one level deeper than the body around its structure; the arms of a `match` have no box of their
            // own, so they take the level of its frame (notation 5.2).
            for &inner in graph.nodes.get(node).map_or(&[][..], |node| node.bodies.as_slice()) {
                let (dx, dy, _) = offsets.get(inner).copied().unwrap_or_default();
                if let Some(corner) = corners.get_mut(inner) {
                    *corner = (absolute.x + dx, absolute.y + dy, depth + 1);
                }
            }
        }
        let _ = body;
    }
    placement
}

/// The heights of the `count` outputs of a structure on the right edge of its frame, whose terminals are at `right`: each
/// of the first `given` at its terminal. One that its bodies do not give (a line that binds more names than the structure
/// gives, `LC2103`, or a `match` with no arm) has none: it leaves the edge at the first height up from the middle of the
/// frame, `middle`, that is 8 from every terminal of the edge and from the outputs before it, so that their wires keep 8
/// apart (notation 2.2); past the top of the edge, `room.0`, at the first such height down from the middle, as far as
/// `room.1`; past both, on up.
pub(crate) fn edge_outputs(count: usize, given: usize, right: &[i64], middle: i64, room: (i64, i64)) -> Vec<i64> {
    let gap = style::wire_gap();
    let mut sorted = right.to_vec();
    sorted.sort_unstable();
    // Each way the height only moves on, so each terminal is passed once: going up from the bottom one, going down from
    // the top one.
    let mut above = sorted.iter().rev().copied().peekable();
    let mut below = sorted.iter().copied().peekable();
    let (mut up, mut down) = (middle, middle + gap);
    (0..count)
        .map(|output| {
            if output < given
                && let Some(&y) = right.get(output)
            {
                return y;
            }
            while let Some(&terminal) = above.peek() {
                if terminal <= up - gap {
                    break;
                }
                if terminal < up + gap {
                    up = terminal - gap;
                }
                above.next();
            }
            if up < room.0 {
                while let Some(&terminal) = below.peek() {
                    if terminal >= down + gap {
                        break;
                    }
                    if terminal > down - gap {
                        down = terminal + gap;
                    }
                    below.next();
                }
                if down <= room.1 {
                    down += gap;
                    return down - gap;
                }
            }
            up -= gap;
            up + gap
        })
        .collect()
}

/// The size of a structure from its bodies, and where they are in it: a loop is the frame of its body; a `match` or a
/// `handle` unfolded stacks its arms, the last at the bottom, on the axis (notation 5.2). A `frame … size` entry makes it
/// at least that large (spec 11): a loop its body, a `match` unfolded every arm as wide and its last arm higher, a
/// `match` in tabs every arm the whole box.
fn size_structure(
    graph: &Graph<'_>,
    node: usize,
    bodies: &mut [BodyPlace],
    offsets: &mut [(i64, i64, i64)],
    sized: &mut [Sized],
    (titles, ranks): (&Titles, Option<&Ranks>),
) {
    let Some(found) = graph.nodes.get(node) else { return };
    let Kind::Structure(structure) = &found.kind else { return };
    let block = match structure.kind {
        StructureKind::Loop | StructureKind::For => {
            let Some(&body) = found.bodies.first() else { return };
            let least = bodies.get(body).map_or((0, 0), |placed| (placed.width, placed.height));
            if let (Some((_, height)), Some(placed)) = (found.size, bodies.get_mut(body)) {
                placed.height = placed.height.max(height);
            }
            let Some(placed) = bodies.get(body) else { return };
            let width = found.size.map_or(placed.width, |(width, _)| placed.width.max(width));
            // What the frame grows upward stands above the block, as a label does: the block starts at the origin of
            // the coordinates of `layout` in its frame, which so stays where its structure is (spec 11).
            let (rise, lean) = (placed.rise, placed.lean);
            // What it grows to the left is in the block, whose corner stands that much further left.
            let mut block = Sized::new(lean + width, placed.height, Vec::new());
            block.over = rise;
            block.back = lean;
            block.least = least;
            block.inputs = (0..found.inputs.len())
                .map(|input| {
                    let left = structure.inputs_at.get(input).and_then(|at| at.first()).map(|&(_, left)| left);
                    let outside = crossing_in(graph, found, structure, input).map_or(0, |crossing| -crossing.outside_at());
                    (outside, left.and_then(|left| placed.left.get(left).copied()).unwrap_or(placed.height / 2))
                })
                .collect();
            // The outputs are the `next` of its registers and what it collects, the first terminals of its right edge;
            // its `until` comes after them and is none.
            let given = graph.bodies.get(body).map_or(0, BodyOf::given);
            let room = (0, placed.axis.unwrap_or(placed.height) - style::wire_gap());
            let gives = |output: usize| output < given;
            block.outputs = edge_outputs(found.outputs.len(), given, &placed.right, placed.height / 2, room)
                .into_iter()
                .enumerate()
                .map(|(output, y)| (lean + width + if gives(output) { crossing::terminal_at() } else { 0 }, y))
                .collect();
            let frame = graph.bodies.get(body);
            block.right = room_outside(frame.into_iter().flat_map(|frame| frame.right.iter().filter_map(Crossing::of)));
            // The first value of a register given as a constant: its pill outside, left of its terminal (notation 5.1).
            let pills =
                block.inputs.iter().enumerate().filter_map(|(input, at)| Some(outside_constant(graph, found, structure, input)?.reach() - at.0));
            block.left = pills.max().unwrap_or(0);
            if let Some(offset) = offsets.get_mut(body) {
                *offset = (lean, 0, width);
            }
            block
        }
        StructureKind::Match | StructureKind::Handle | StructureKind::Events if titles.tabs.contains(&node) => {
            tabs_block(graph, structure, found, node, bodies, offsets, (titles, &feeders_of(graph, node, ranks)))
        }
        StructureKind::Match | StructureKind::Handle | StructureKind::Events => {
            let header_width = titles.structures.get(&node).copied().unwrap_or(0);
            let widest = found.bodies.iter().filter_map(|&body| bodies.get(body)).map(|placed| placed.width).max().unwrap_or(0);
            let width = size::up(widest.max(header_width));
            // A height asked for: what the arms lack goes to the last one. What an arm grows upward does not count: the
            // height is measured from the origin (spec 11).
            let first = body_top(structure.kind, false).max(below_header(structure));
            let stacked = |bodies: &[BodyPlace]| {
                found.bodies.iter().filter_map(|&body| bodies.get(body)).fold(first, |y, placed| y + placed.height + style::arm_gap())
            };
            let framed = |stack: i64| (stack - style::arm_gap() + style::frame_pad()).max(style::frame_header() + 2 * style::frame_pad());
            let natural = framed(stacked(bodies));
            if let Some((_, asked)) = found.size
                && let Some(last) = found.bodies.last().and_then(|&body| bodies.get_mut(body))
            {
                last.height += (asked - natural).max(0);
            }
            let bodies: &[BodyPlace] = bodies;
            let mut y = stacked(bodies);
            let mut height = framed(y);
            // Each arm at the corner it has when no arm grows upward, so that its origin stays (spec 11); an arm that grows
            // upward pushes those above it up, as far as it needs, and the header with them (`Sized::over`). From the last.
            let mut corners: Vec<(usize, i64)> = Vec::with_capacity(found.bodies.len());
            let mut arms: Vec<(i64, &BodyPlace)> = Vec::with_capacity(found.bodies.len());
            let mut floor = i64::MAX;
            for (body, placed) in found.bodies.iter().rev().filter_map(|&body| Some((body, bodies.get(body)?))) {
                y -= placed.height + style::arm_gap();
                let corner = y.min(floor.saturating_sub(placed.height));
                corners.push((body, corner));
                arms.push((corner, placed));
                floor = corner - placed.rise - style::arm_gap();
            }
            corners.reverse();
            arms.reverse();
            // No arm: nothing above the header.
            let over = if floor == i64::MAX { 0 } else { (first - style::arm_gap() - floor).max(0) };
            let mut block = Sized::new(0, height, Vec::new());
            block.over = over;
            block.left = own_pills(structure, found);
            let last = arms.last();
            // The last arm is on the axis (notation 5.2): the error enters and leaves on that line, whichever arm reads it, but
            // for the selector of a `handle`.
            let axis = last.and_then(|(y, placed)| placed.axis.map(|axis| y + axis));
            block.right = room_outside(found.outputs.iter().map(Crossing::passing));
            block.inputs = frame_inputs(structure, found.inputs.len(), None, axis, style::frame_header() / 2 - over, |arm, left| {
                let (y, placed) = arms.get(arm)?;
                Some(y + placed.left.get(left).copied()?)
            });
            // The heights that `layout` gives are those of the tabs: the arms are elsewhere here (notation 5.2).
            let bound = bound_heights(graph, found.bodies.iter().zip(&arms).map(|(&body, &(corner, placed))| (body, corner, placed)));
            if let Some(lowest) = stand_unread(&structure.unread, &mut block.inputs, None, (structure.header_inputs(), &bound), (first, axis)) {
                height = height.max(lowest + style::frame_pad());
                block.height = height;
            }
            let outer_outputs = frame_outputs(found.outputs.len(), height, last.map(|&(y, placed)| (y, placed)));
            // Between the edge of the frame and where the arms start: a value that enters by a notch goes on to its name in
            // each arm that reads it, and what each arm yields to the output of the frame, a vertical each where they
            // are not at one height.
            let entering: Vec<(i64, Vec<i64>)> = block
                .inputs
                .iter()
                .enumerate()
                .map(|(input, &(_, outer))| {
                    let at = structure.inputs_at.get(input).map_or(&[][..], Vec::as_slice);
                    (outer, at.iter().filter_map(|&(arm, left)| Some(arms.get(arm)?.0 + arms.get(arm)?.1.left.get(left)?)).collect())
                })
                .collect();
            let leaving: Vec<(i64, Vec<i64>)> = outer_outputs
                .iter()
                .enumerate()
                .map(|(output, &outer)| (outer, arms.iter().filter_map(|(y, placed)| Some(y + placed.right.get(output)?)).collect()))
                .collect();
            let margins = Margins::of(graph, found, structure);
            let (left_slots, left_gap) = gap_slots(&entering, |index| index, margins.left);
            // On the right, the later outputs stand further left: their wires from the upper arms cross fewer verticals.
            let (right_slots, right_gap) = gap_slots(&leaving, |index| leaving.len() - 1 - index, margins.right);
            block.least = (left_gap + width + right_gap, natural);
            let width = found.size.map_or(width, |(asked, _)| width.max(asked - left_gap - right_gap));
            let placed_at = corners.iter().zip(&arms).map(|(&(body, corner), &(_, placed))| (body, corner, placed));
            let (body_right, frame_width) = arms_across(&mut block, offsets, placed_at, (left_gap, width, right_gap), &outer_outputs);
            for (input, ((outer, arms_at), slot)) in entering.iter().zip(&left_slots).enumerate() {
                let from = (margin_start(structure, input), *outer);
                left_margin_wire(
                    margin_style(family_of(&found.inputs, input)),
                    from,
                    arms_at,
                    margins.left.vertical(*slot),
                    left_gap,
                    &mut block.shapes,
                );
            }
            for (output, ((outer, arms_at), slot)) in leaving.iter().zip(&right_slots).enumerate() {
                let across = (body_right, right_vertical(body_right, *slot), frame_width - crossing::terminal_at());
                right_margin_wire(margin_style(family_of(&found.outputs, output)), *outer, arms_at, across, &mut block.shapes);
            }
            block
        }
    };
    let mut block = block;
    // The pills of the wires that end on its edge, at a carry, a selector or an outer value read inside (notation 3.3, 4.2);
    // and the room that the squares take outside (2.2).
    block.reaches = (0..found.inputs.len()).map(|input| pills_before(graph, found, structure, input)).collect();
    let pills = block.reaches.iter().flatten().map(|&(reach, _)| reach);
    let squares = room_outside((0..found.inputs.len()).filter_map(|input| crossing_in(graph, found, structure, input)));
    block.left = pills.fold(block.left.max(squares), i64::max);
    // A label above the frame, as above a block (notation 3.1); an order wire from it starts right after it.
    if let Some(label) = &found.label {
        let over = block.over;
        block.above = style::label_above() + size::line_height(crate::size::medium());
        let width = Text::new(&format!("{label}:"), crate::size::any_text(), crate::size::medium()).width;
        let line = size::line_height(crate::size::medium());
        block.label_end = Some((width + style::padding(), -over - style::label_above() - line / 2));
        block.label = Some((0, -over - style::label_above() - line, width, line));
    }
    if let Some(slot) = sized.get_mut(node) {
        *slot = block;
    }
}

/// A `match` or a `handle` in tabs (notation 5.2): its arms on one another, each from the same corner, their
/// error chains on one axis, in a frame as large as the largest; the wires of its margins, each arm its own, so that the
/// arm shown is drawn as if it were alone.
fn tabs_block(
    graph: &Graph<'_>,
    structure: &crate::graph::Structure,
    found: &Node<'_>,
    node: usize,
    bodies: &mut [BodyPlace],
    offsets: &mut [(i64, i64, i64)],
    (titles, feeders): (&Titles, &[Option<i64>]),
) -> Sized {
    let header_width = titles.structures.get(&node).copied().unwrap_or(0);
    let widest = found.bodies.iter().filter_map(|&body| bodies.get(body)).map(|placed| placed.width).max().unwrap_or(0);
    let width = size::up(widest.max(header_width));
    let top = body_top(structure.kind, true).max(below_header(structure));
    // The highest axis, from the corner of each box: every arm moves down until its axis meets it. What an arm grows
    // upward does not count: it goes above, over the header if need be, which then stands higher (`Sized::over`), so that
    // the corner of each arm stays where it is (spec 11).
    let reach = found.bodies.iter().filter_map(|&body| bodies.get(body)).filter_map(|placed| placed.axis).max();
    let corner_of = |placed: &BodyPlace| match (reach, placed.axis) {
        (Some(reach), Some(axis)) => top + reach - axis,
        _ => top,
    };
    let natural = (found.bodies.iter().filter_map(|&body| bodies.get(body)).map(|placed| corner_of(placed) + placed.height).max().unwrap_or(top)
        + style::frame_pad())
    .max(top + style::frame_pad());
    // A height asked for: every arm down to the bottom of the box.
    if let Some((_, asked)) = found.size {
        for &body in &found.bodies {
            let Some(placed) = bodies.get_mut(body) else { continue };
            let corner = corner_of(placed);
            placed.height = placed.height.max(asked - style::frame_pad() - corner);
        }
    }
    let bodies: &[BodyPlace] = bodies;
    let mut arms = Vec::new();
    let mut over = 0;
    for &body in &found.bodies {
        let Some(placed) = bodies.get(body) else { continue };
        let corner = match (reach, placed.axis) {
            (Some(reach), Some(axis)) => top + reach - axis,
            _ => top,
        };
        over = over.max(placed.rise - (corner - top));
        arms.push((body, corner, placed));
    }
    let height =
        (arms.iter().map(|(_, corner, placed)| corner + placed.height).max().unwrap_or(top) + style::frame_pad()).max(top + style::frame_pad());
    let axis = reach.map(|reach| top + reach);
    let last = arms.last();
    let outputs_in = |height: i64| frame_outputs(found.outputs.len(), height, last.map(|&(_, corner, placed)| (corner, placed)));
    // Those of a structure with an output that `layout` places.
    let placed_outputs = graph.outputs_at.get(&node).map(|fixed| {
        let mut outputs = outputs_in(height);
        let error = found.bodies.last().and_then(|&body| graph.bodies.get(body)).and_then(|arm| arm.pair.1);
        fix_outputs(&mut outputs, fixed, error);
        outputs
    });
    // A notch or an output that `layout` places above the arms pushes the header up, as an arm that grows does.
    let fixed = graph.notches_at.get(&node);
    let on_the_edges = fixed.into_iter().flat_map(HashMap::values).chain(placed_outputs.iter().flatten());
    over = over.max(on_the_edges.map(|y| top - y).max().unwrap_or(0));
    let mut inputs = frame_inputs(structure, found.inputs.len(), fixed, axis, style::frame_header() / 2 - over, |arm, left| {
        let (_, corner, placed) = arms.get(arm)?;
        Some(corner + placed.left.get(left).copied()?)
    });
    // The values that the arms bind on the left edge, which no entry stands in front of (notation 5).
    let bound = bound_heights(graph, arms.iter().copied());
    stand_unread(&structure.unread, &mut inputs, fixed, (structure.header_inputs(), &bound), (top, axis));
    let lowest = clear_of_bound(structure, &mut inputs, (&bound, feeders), fixed, axis, top);
    let lowest = placed_outputs.iter().flatten().copied().fold(lowest, i64::max);
    // The frame holds an entry that went down below its arms, and an output placed there.
    let height = height.max(lowest + style::frame_pad());
    let natural = natural.max(lowest + style::frame_pad());
    let mut block = Sized::new(0, height, Vec::new());
    block.over = over;
    block.left = own_pills(structure, found);
    block.right = room_outside(found.outputs.iter().map(Crossing::passing));
    block.inputs = inputs;
    let is_placed = placed_outputs.is_some();
    let outer_outputs = placed_outputs.unwrap_or_else(|| outputs_in(height));
    // Each arm: what enters it by a notch, and what it yields to the outputs. Only the inputs it reads, so that a `match`
    // of many arms that all read one value costs its readers, not arms times inputs.
    let mut entering: Vec<Vec<(i64, Vec<i64>)>> = vec![Vec::new(); arms.len()];
    let mut slot_of: Vec<Vec<usize>> = vec![Vec::new(); arms.len()];
    for (input, &(_, outer)) in block.inputs.iter().enumerate() {
        for &(arm, left) in structure.inputs_at.get(input).map_or(&[][..], Vec::as_slice) {
            let (Some((_, corner, placed)), Some(lists), Some(inputs)) = (arms.get(arm), entering.get_mut(arm), slot_of.get_mut(arm)) else {
                continue;
            };
            let Some(y) = placed.left.get(left) else { continue };
            if inputs.last() != Some(&input) {
                inputs.push(input);
                lists.push((outer, Vec::new()));
            }
            if let Some((_, ys)) = lists.last_mut() {
                ys.push(corner + y);
            }
        }
    }
    let leaving: Vec<Vec<(i64, Vec<i64>)>> = arms
        .iter()
        .map(|(_, corner, placed)| {
            outer_outputs
                .iter()
                .enumerate()
                .map(|(output, &outer)| (outer, placed.right.get(output).map(|y| corner + y).into_iter().collect()))
                .collect()
        })
        .collect();
    let margins = Margins::of(graph, found, structure);
    let left: Vec<(Vec<Option<u32>>, i64)> = entering
        .iter()
        .map(|lists| {
            let rank = margin_ranks(lists);
            gap_slots(lists, |index| rank.get(index).copied().unwrap_or(index), margins.left)
        })
        .collect();
    let right: Vec<(Vec<Option<u32>>, i64)> = leaving
        .iter()
        .map(|lists| {
            // An output that `layout` places can stand at the height where an arm yields another: the order of the left margin, from the edge.
            let rank = if is_placed { margin_ranks(lists) } else { (0..lists.len()).collect() };
            gap_slots(lists, |index| lists.len() - 1 - rank.get(index).copied().unwrap_or(index), margins.right)
        })
        .collect();
    let left_gap = left.iter().map(|(_, gap)| *gap).max().unwrap_or(style::frame_pad());
    let right_gap = right.iter().map(|(_, gap)| *gap).max().unwrap_or(style::frame_pad());
    block.least = (left_gap + width + right_gap, natural);
    let width = found.size.map_or(width, |(asked, _)| width.max(asked - left_gap - right_gap));
    let (body_right, frame_width) = arms_across(&mut block, offsets, arms.iter().copied(), (left_gap, width, right_gap), &outer_outputs);
    for (arm, ((lists, (slots, _)), (out_lists, (out_slots, _)))) in entering.iter().zip(&left).zip(leaving.iter().zip(&right)).enumerate() {
        let mut shapes = Vec::new();
        let inputs = slot_of.get(arm).map_or(&[][..], Vec::as_slice);
        for ((&input, (outer, arms_at)), slot) in inputs.iter().zip(lists).zip(slots) {
            let from = (margin_start(structure, input), *outer);
            left_margin_wire(margin_style(family_of(&found.inputs, input)), from, arms_at, margins.left.vertical(*slot), left_gap, &mut shapes);
        }
        for (output, ((outer, arms_at), slot)) in out_lists.iter().zip(out_slots).enumerate() {
            let across = (body_right, right_vertical(body_right, *slot), frame_width - crossing::terminal_at());
            right_margin_wire(margin_style(family_of(&found.outputs, output)), *outer, arms_at, across, &mut shapes);
        }
        if let Some(slot) = block.arms.get_mut(arm) {
            *slot = shapes;
        } else {
            block.arms.push(shapes);
        }
    }
    block
}

/// Sets the arms of a structure across its block, unfolded or in tabs: a margin of `left_gap`, the arms, `width` wide from
/// their origin, a margin of `right_gap`, then the outputs, at the heights `outputs`. Each of `arms` is a body, the height
/// of its corner and its placement. What they grow to the left, all of them as far (`place_with`), is in the block. Gives
/// the right edge of the arms and that of the block. Each output is at the terminal outside of its square (notation 5).
fn arms_across<'a>(
    block: &mut Sized,
    offsets: &mut [(i64, i64, i64)],
    arms: impl Iterator<Item = (usize, i64, &'a BodyPlace)> + Clone,
    (left_gap, width, right_gap): (i64, i64, i64),
    outputs: &[i64],
) -> (i64, i64) {
    let lean = arms.clone().map(|(_, _, placed)| placed.lean).max().unwrap_or(0);
    block.back = lean;
    for (body, corner, _) in arms {
        if let Some(offset) = offsets.get_mut(body) {
            *offset = (left_gap + lean, corner, width);
        }
    }
    let body_right = left_gap + lean + width;
    let frame_width = body_right + right_gap;
    block.width = frame_width;
    block.outputs = outputs.iter().map(|&y| (frame_width + crossing::terminal_at(), y)).collect();
    (body_right, frame_width)
}

/// Where the inputs of a `match`, a `handle` or an `events` stand on the left edge of its frame, unfolded or in tabs
/// (notation 5.2, 5.3): the selector on the top line, that of a `handle` too, so that no notch of an arm meets it; the
/// terminals of an `events` from the top line down; the one that carries the error on the axis; the others at the notch of
/// the last arm that reads them. `notch`
/// gives the height of the notch `left` of the arm `arm`, from the top of the frame; `header`, the middle of its header,
/// which stands higher when an arm grows upward (`Sized::over`). Those of the header are on the edge, the others at the
/// terminal outside of their square (5).
fn frame_inputs(
    structure: &crate::graph::Structure,
    count: usize,
    fixed: Option<&HashMap<usize, i64>>,
    axis: Option<i64>,
    header: i64,
    notch: impl Fn(usize, usize) -> Option<i64>,
) -> Vec<(i64, i64)> {
    let entry = structure.pair.map(|(input, _)| input);
    (0..count)
        .map(|input| {
            // From the middle of its header down, a place apart (notation 5.3).
            if input < structure.header_inputs() {
                return (0, header + i64::try_from(input).unwrap_or(0) * style::slot());
            }
            let outside = -crossing::terminal_at();
            if let Some(&y) = fixed.and_then(|fixed| fixed.get(&input)) {
                return (outside, y);
            }
            if let (Some(axis), true) = (axis, entry == Some(input)) {
                return (outside, axis);
            }
            let at = structure.inputs_at.get(input).map_or(&[][..], Vec::as_slice);
            (outside, at.iter().rev().find_map(|&(arm, left)| notch(arm, left)).unwrap_or(header))
        })
        .collect()
}

/// In tabs, keeps the entries of outer values clear of the values that the arms bind on the left edge, so that none reads
/// as what gives such a value (notation 5). From the highest, each entry stands at least a place (`place.slot`) below the
/// one before, so that they keep their order and their wires do not cross, and a place from every value that an arm
/// binds and every terminal that stays: by whole places from its notch, at the first such height from there down, above
/// the error that enters on the axis; when none is free there, the first one up, as high as `top`, where the arms start, and
/// no higher than the entry before allows. An entry that is free where it is stays, unless it leaves no height above the
/// axis to those after it: it goes up then ([`lowest_heights`]). Those that do not all hold there go under the axis.
/// Entries at one height go in the order of the height of what feeds them, `feeders`, then of the text (notation 5).
/// The terminals of the header, the error and the notches that `layout` places, `placed`, stay where they are. Returns the height of the lowest entry.
fn clear_of_bound(
    structure: &crate::graph::Structure,
    inputs: &mut [(i64, i64)],
    (bound, feeders): (&[i64], &[Option<i64>]),
    placed: Option<&HashMap<usize, i64>>,
    axis: Option<i64>,
    top: i64,
) -> i64 {
    let slot = style::slot();
    let entry = structure.pair.map(|(input, _)| input).filter(|_| axis.is_some());
    let stays = |input: usize| Some(input) == entry || placed.is_some_and(|placed| placed.contains_key(&input));
    let moves = |input: usize| input >= structure.header_inputs() && !stays(input);
    // What stays, sorted: whether a height is less than a place from one of them is a search, so that many entries that
    // pass many bound values cost their number squared, not cubed.
    let mut fixed: Vec<i64> =
        bound.iter().copied().chain(inputs.iter().enumerate().filter(|&(input, _)| !moves(input)).map(|(_, &(_, y))| y)).collect();
    fixed.sort_unstable();
    let free = |y: i64| !fixed.get(fixed.partition_point(|&other| other <= y - slot)).is_some_and(|&other| other < y + slot);
    let mut order: Vec<usize> = (0..inputs.len()).filter(|&input| moves(input)).collect();
    order.sort_by_key(|&input| (inputs.get(input).map_or(0, |at| at.1), feeders.get(input).copied().flatten().unwrap_or(i64::MAX), input));
    // The lowest height above the axis, when there is one.
    let floor = axis.map(|axis| axis - slot);
    let caps = floor.map(|floor| lowest_heights(&order, inputs, floor, top, free)).unwrap_or_default();
    let mut previous: Option<i64> = None;
    for (rank, input) in order.into_iter().enumerate() {
        let Some(at) = inputs.get_mut(input) else { continue };
        let from = at.1;
        // The first height a whole number of places from the notch that is a place below the entry before.
        let start = previous.map_or(from, |previous| from + ((previous + slot - from).max(0) + slot - 1) / slot * slot);
        let down = (0..).map(|step| start + step * slot);
        // No lower than what leaves room above the axis for the entries after it: that height is free, and the first one up
        // when none is down to it.
        let capped = caps.get(rank).map(|&cap| down.clone().take_while(|&y| y <= cap).find(|&y| free(y)).unwrap_or(cap));
        // Under the axis, or with none anywhere below.
        let under = || down.skip_while(|&y| floor.is_some_and(|floor| y <= floor)).find(|&y| free(y));
        let y = capped.or_else(under).unwrap_or(start);
        at.1 = y;
        previous = Some(y);
    }
    inputs.iter().map(|&(_, y)| y).max().unwrap_or(0)
}

/// The lowest height that each entry of `order` can take so that those after it still have one, down to `floor`, a place
/// above the axis: for the first entries that hold between `top` and `floor`, whose notch is not under it. Each stands a
/// whole number of places from its notch, at a height that is `free`, a place at least below the one before. An entry
/// whose notch is above `top`, in an arm that grows upward (`Sized::over`), can stay there.
pub(crate) fn lowest_heights(order: &[usize], inputs: &[(i64, i64)], floor: i64, top: i64, free: impl Fn(i64) -> bool) -> Vec<i64> {
    let slot = style::slot();
    let notches = order.iter().map(|&input| inputs.get(input).map_or(i64::MAX, |at| at.1));
    let mut highest = i64::MIN;
    let held: Vec<i64> = notches
        .take_while(|&notch| notch <= floor)
        .map_while(|notch| {
            let from = highest.max(top.min(notch));
            let first = from + (notch - from).rem_euclid(slot);
            let y = (0..).map(|step| first + step * slot).take_while(|&y| y <= floor).find(|&y| free(y))?;
            highest = y + slot;
            Some(notch)
        })
        .collect();
    let mut lowest = floor;
    let mut caps: Vec<i64> = held
        .iter()
        .rev()
        .map_while(|&notch| {
            let last = lowest - (lowest - notch).rem_euclid(slot);
            let y = (0..).map(|step| last - step * slot).take_while(|&y| y >= top.min(notch)).find(|&y| free(y))?;
            lowest = y - slot;
            Some(y)
        })
        .collect();
    caps.reverse();
    caps
}

/// Where the arms of an `events` start at the highest, from the top of its frame: a place below the last of its
/// terminals, which stand a place apart from the middle of its header (notation 5.3), so that no notch of an arm meets
/// one; none without them. The arms of a `match` or a `handle` start where they did (5.2).
fn below_header(structure: &crate::graph::Structure) -> i64 {
    match i64::try_from(structure.header_inputs()).unwrap_or(0) {
        count if count > 0 && structure.kind == StructureKind::Events => style::frame_header() / 2 + count * style::slot(),
        _ => 0,
    }
}

/// How far the pills that a `match`, a `handle` or an `events` draws left of its header reach out of its frame.
fn own_pills(structure: &crate::graph::Structure, found: &Node<'_>) -> i64 {
    (0..structure.header_inputs())
        .filter_map(|input| header_constant(structure, input, found.inputs.get(input)?))
        .map(|constant| constant.reach())
        .max()
        .unwrap_or(0)
}

/// The constant that the input `index` of a structure shows on a pill left of its header: the duration of the `timeout`
/// of an `events` (notation 5.3), a hole (2.5) and a name not known (3.4), what a `match` or a `handle` looks at included; another constant
/// selector is in the title alone.
fn header_constant(structure: &crate::graph::Structure, index: usize, input: &Terminal) -> Option<OutsideConstant> {
    let shows = index < structure.header_inputs() && (structure.kind == StructureKind::Events || input.is_hole() || input.is_unknown());
    if shows { OutsideConstant::of(input) } else { None }
}

/// The constant that the input `index` of the structure `node` shows outside its frame: what [`header_constant`] says, and
/// for a loop the first value of a register; the start of a range is in its box, not outside (notation 5.1).
pub fn outside_constant(graph: &Graph<'_>, node: &Node<'_>, structure: &crate::graph::Structure, index: usize) -> Option<OutsideConstant> {
    let input = node.inputs.get(index)?;
    if !structure.kind.loops() {
        return header_constant(structure, index, input);
    }
    if graph.range_of(node, index).is_some() { None } else { OutsideConstant::of(input) }
}

/// Where the pill of each wire into the input `index` of the structure `node` stands ([`Sized::reaches`]), in the order of the text
/// (notation 3.3): the first 8 left of what is at the terminal, the box of a range or that of an array written there included, each
/// other one past the one before. The two wired bounds of a range enter at two heights, the end a place below its start (5.1). The
/// next input is further than a pill is high.
fn pills_before(graph: &Graph<'_>, node: &Node<'_>, structure: &crate::graph::Structure, index: usize) -> Vec<(i64, i64)> {
    let pills = node.inputs.get(index).map_or(&[][..], |input| input.seldom().pills.as_slice());
    if pills.is_empty() {
        return Vec::new();
    }
    let range = graph.range_of(node, index);
    // From the edge, where the route of the wire ends.
    let crossing = crossing_in(graph, node, structure, index);
    let constant = outside_constant(graph, node, structure, index);
    let taken = match (&crossing, constant) {
        (Some(crossing), Some(constant)) => crossing.outside_at() + constant.reach(),
        (Some(crossing), None) => crossing.reach_outside(),
        (None, Some(constant)) => constant.reach(),
        (None, None) => style::terminal() / 2,
    };
    let (at_the_height, below) = pills.split_at(if range.is_some() { 1 } else { pills.len() });
    let mut placed = Vec::new();
    let mut starts = Vec::with_capacity(pills.len());
    for (texts, down) in [(at_the_height, 0), (below, style::compact_pitch())] {
        let sizes = texts.iter().map(|text| size::pill_size(text));
        starts.extend(size::beside(&mut placed, down, -taken - style::grid(), sizes, BlockSide::Left));
    }
    starts.into_iter().map(|start| (-start, 0)).collect()
}

/// The heights of the outputs of a `match` or `handle` frame: those of the last arm, given as its corner and its place;
/// with no arm, as [`edge_outputs`] says.
fn frame_outputs(count: usize, height: i64, last: Option<(i64, &BodyPlace)>) -> Vec<i64> {
    let right: Vec<i64> = last.map(|(corner, placed)| placed.right.iter().map(|y| corner + y).collect()).unwrap_or_default();
    edge_outputs(count, right.len(), &right, height / 2, (0, height - style::wire_gap()))
}

/// The family of a terminal of a frame, the error one when it is not there.
fn family_of(terminals: &[crate::graph::Terminal], index: usize) -> crate::graph::Family {
    terminals.get(index).map_or(crate::graph::Family::ERROR, |terminal| terminal.family)
}

/// What crosses the edge at the input `index` of the structure `node`: the square of a value given to a loop, or of an outer
/// value read in an arm; none for the terminals of a header, which are on the edge.
pub(crate) fn crossing_in<'g>(graph: &'g Graph<'_>, node: &Node<'_>, structure: &crate::graph::Structure, index: usize) -> Option<Crossing<'g>> {
    if structure.kind.loops() {
        let &(_, left) = structure.inputs_at.get(index)?.first()?;
        return Crossing::of(graph.bodies.get(*node.bodies.first()?)?.left.get(left)?);
    }
    node.inputs.get(index).filter(|_| index >= structure.header_inputs()).map(Crossing::passing)
}

/// The room that squares on an edge take in the channel beside it, which keeps its own margin after their terminals
/// (notation 2.2): none without a square.
fn room_outside<'t>(crossings: impl Iterator<Item = Crossing<'t>>) -> i64 {
    crossings.map(|crossing| size::up(crossing.reach_outside()) - style::wire_gap()).max().unwrap_or(0).max(0)
}

/// How the margin between an edge of a structure and its arms is laid out (notation 2.2).
#[derive(Clone, Copy)]
pub(crate) struct Margin {
    /// From the edge to its first vertical, past the squares and their terminals inside.
    first: i64,
    /// Whether the arms can start as near as its narrowest without a vertical: nothing named there, or names as far from
    /// where the arms start as on another frame.
    narrow: bool,
}

impl Margin {
    /// That of an edge which values of these families cross.
    pub(crate) fn of(crossing: impl Iterator<Item = Family>, narrow: bool) -> Margin {
        let least = crossing::terminal_at() + style::terminal() / 2;
        Margin { first: size::up(crossing.map(crossing::reach_inside).fold(least, i64::max)), narrow }
    }

    /// How wide it is with so many verticals side by side: past the squares, 8 for each vertical and 8 for one at least,
    /// unless it is `narrow`.
    pub(crate) fn width(&self, verticals: i64) -> i64 {
        let kept = if self.narrow { verticals } else { verticals.max(1) };
        (self.first + style::wire_gap() * kept).max(style::frame_pad())
    }

    /// Where the vertical `slot` of the margin on the left stands.
    fn vertical(&self, slot: Option<u32>) -> i64 {
        self.first + style::wire_gap() * i64::from(slot.unwrap_or(0))
    }
}

/// The margins of a `match`, a `handle` or an `events`.
struct Margins {
    left: Margin,
    right: Margin,
}

impl Margins {
    fn of(graph: &Graph<'_>, node: &Node<'_>, structure: &crate::graph::Structure) -> Margins {
        let arms = || node.bodies.iter().filter_map(|&body| graph.bodies.get(body));
        let binds = |terminal: &FrameTerminal| matches!(terminal.within, Within::Arm { binds: true });
        Margins {
            left: Margin::of(
                node.inputs.iter().skip(structure.header_inputs()).map(|input| input.family),
                arms().all(|arm| arm.left.iter().all(binds)),
            ),
            right: Margin::of(node.outputs.iter().map(|output| output.family), node.outputs.is_empty()),
        }
    }
}

/// Where the wire of the input `input` of a structure starts in its margin on the left: at the terminal inside of its square,
/// or on the edge for a terminal of the header, which serves as its notch.
fn margin_start(structure: &crate::graph::Structure, input: usize) -> i64 {
    if input < structure.header_inputs() { 0 } else { crossing::terminal_at() }
}

/// How a wire of a margin is drawn, on the fill of the frame.
fn margin_style(family: crate::graph::Family) -> WireStyle {
    size::wire_style(family, "frame.fill.1")
}

/// The wire of a value that enters a frame at `from`, to its names in the arms at the heights `arms_at`, by the vertical `x`
/// of the margin on the left, `left_gap` wide.
pub(crate) fn left_margin_wire(style: WireStyle, from: (i64, i64), arms_at: &[i64], x: i64, left_gap: i64, shapes: &mut Vec<crate::shape::Shape>) {
    let branches: Vec<Vec<(i64, i64)>> =
        arms_at.iter().map(|&arm_y| route::simplify(vec![from, (x, from.1), (x, arm_y), (left_gap, arm_y)])).collect();
    gap_shapes(&branches, style, shapes);
}

/// Where the vertical `slot` of the margin on the right stands, which begins at `body_right`; the first one for a wire that has none.
pub(crate) fn right_vertical(body_right: i64, slot: Option<u32>) -> i64 {
    body_right + style::wire_gap() + style::wire_gap() * i64::from(slot.unwrap_or(0))
}

/// The wire of what the arms yield at `arms_at` to the output of a frame at `outer`, across the margin on the right: from where it begins,
/// by the vertical at `x`, to `end`, the terminal inside of the square of that output (notation 5).
pub(crate) fn right_margin_wire(
    style: WireStyle,
    outer: i64,
    arms_at: &[i64],
    (body_right, x, end): (i64, i64, i64),
    shapes: &mut Vec<crate::shape::Shape>,
) {
    let branches: Vec<Vec<(i64, i64)>> =
        arms_at.iter().map(|&arm_y| route::simplify(vec![(body_right, arm_y), (x, arm_y), (x, outer), (end, outer)])).collect();
    gap_shapes(&branches, style, shapes);
}

/// The order of the verticals in the left margin of an arm in tabs, from the edge, each wire given as the height of its
/// entry and those of its notches: first the wires that go down, from the lowest entry, then those that go up, from the
/// highest, so that few cross. A wire that reaches a notch at the height of the entry of another comes after it, whatever
/// that order says: before it, the end of one would run along the start of the other (notation 2.2). Two wires that each
/// reach the height of the other cannot both come after: the order above decides.
fn margin_ranks(lists: &[(i64, Vec<i64>)]) -> Vec<usize> {
    let mut entries: Vec<(i64, usize)> = lists.iter().enumerate().map(|(index, (outer, _))| (*outer, index)).collect();
    entries.sort_unstable();
    let goes_down = |index: usize| lists.get(index).is_some_and(|(outer, ys)| ys.iter().any(|y| y > outer));
    let down = entries.iter().rev().map(|&(_, index)| index).filter(|&index| goes_down(index));
    let up = entries.iter().map(|&(_, index)| index).filter(|&index| !goes_down(index));
    // The wires whose entry is at a notch of `index`, less than a vertical away: they come before it.
    let before = |index: usize| {
        let notches = lists.get(index).map_or(&[][..], |(_, ys)| ys.as_slice());
        let entries = &entries;
        notches.iter().flat_map(move |&y| {
            let from = entries.partition_point(|&(outer, _)| outer <= y - style::wire_gap());
            entries.iter().skip(from).take_while(move |&&(outer, _)| outer < y + style::wire_gap()).map(|&(_, other)| other)
        })
    };
    let mut ranks = vec![0; lists.len()];
    let mut seen = vec![false; lists.len()];
    let mut next = 0;
    // A wire waits on the stack, with what it asks for above it, until all of that has its rank.
    let mut stack = Vec::new();
    for first in down.chain(up) {
        stack.push((first, false));
        while let Some((index, asked)) = stack.pop() {
            if asked {
                if let Some(rank) = ranks.get_mut(index) {
                    *rank = next;
                }
                next += 1;
            } else if seen.get_mut(index).is_some_and(|seen| !std::mem::replace(seen, true)) {
                stack.push((index, true));
                stack.extend(before(index).map(|other| (other, false)));
            }
        }
    }
    ranks
}

/// The slots of the verticals in a margin of a `match`, taken in the order that `rank` gives, and how wide the margin
/// is ([`Margin::width`]).
fn gap_slots(lists: &[(i64, Vec<i64>)], rank: impl Fn(usize) -> usize, margin: Margin) -> (Vec<Option<u32>>, i64) {
    let mut order: Vec<usize> = (0..lists.len()).collect();
    order.sort_by_key(|&index| rank(index));
    let mut intervals = Vec::new();
    let mut which = Vec::new();
    for &index in &order {
        let Some((outer, ys)) = lists.get(index) else { continue };
        let low = ys.iter().copied().chain([*outer]).min().unwrap_or(*outer);
        let high = ys.iter().copied().chain([*outer]).max().unwrap_or(*outer);
        if low < high {
            intervals.push((low, high));
            which.push(index);
        }
    }
    let assigned = route::assign_slots(&intervals);
    let mut slots = vec![None; lists.len()];
    for (&index, &slot) in which.iter().zip(&assigned) {
        if let Some(entry) = slots.get_mut(index) {
            *entry = Some(slot);
        }
    }
    let count = i64::from(assigned.iter().map(|slot| slot + 1).max().unwrap_or(0));
    (slots, margin.width(count))
}

/// The wires of a margin of a `match`, with their junction points.
fn gap_shapes(branches: &[Vec<(i64, i64)>], style: WireStyle, shapes: &mut Vec<crate::shape::Shape>) {
    shapes.extend(branches.iter().map(|points| crate::shape::Shape::Wire { points: points.clone(), style }));
    shapes.extend(route::junctions(branches).into_iter().map(|(x, y)| crate::shape::Shape::Circle {
        x,
        y,
        radius: 300,
        paint: crate::shape::Paint::fill(style.token),
    }));
}

/// The constant given to an input of a structure, or the default of one of the function, outside, left of it, joined to it by a
/// line (notation 2, 2.7, 5.1).
pub struct OutsideConstant {
    boxed: ConstantBox,
    family: Family,
}

impl OutsideConstant {
    /// A hole, on an input of any type.
    pub fn hole() -> OutsideConstant {
        let family = Family { base: crate::graph::Base::Unknown, dimensions: 0 };
        OutsideConstant { boxed: ConstantBox::of(&Constant::hole(), family), family }
    }

    fn of(input: &Terminal) -> Option<OutsideConstant> {
        ConstantBox::at(input).map(|boxed| OutsideConstant { boxed, family: input.family })
    }

    /// How far it reaches left of its terminal.
    pub fn reach(&self) -> i64 {
        style::terminal() / 2 + style::grid() + self.boxed.width
    }

    /// Its box, its terminal at `(x, y)`.
    pub fn area(&self, x: i64, y: i64) -> crate::shape::Area {
        (x - self.reach(), self.boxed.top(y), self.boxed.width, self.boxed.height)
    }

    pub fn shapes(&self, x: i64, y: i64) -> Vec<crate::shape::Shape> {
        let start = x - self.reach();
        let mut shapes = self.boxed.shapes(start, y);
        shapes.push(self.boxed.lead((start + self.boxed.width, y), (x - constant::lead_end(self.family), y)));
        shapes
    }
}

/// The default of an input of the function, outside of its frame (notation 2), or the `?` in the place of one, and how far outside the
/// edge the terminal is that it is joined to. None for another terminal, and for a variadic input.
pub fn default_outside(found: &FrameTerminal) -> Option<(OutsideConstant, i64)> {
    if found.edge != Edge::Input {
        return None;
    }
    let required = || OutsideConstant { boxed: ConstantBox::no_default(), family: found.terminal.family };
    let outside = OutsideConstant::of(&found.terminal).or_else(|| found.is_required().then(required))?;
    Some((outside, Crossing::of(found)?.outside_at()))
}

/// The height of a terminal of a node, from the top of its block.
fn input_y(sized: &Sized, terminal: usize) -> i64 {
    sized.inputs.get(terminal).map_or(sized.height / 2, |at| at.1)
}

fn output_y(sized: &Sized, terminal: usize) -> i64 {
    sized.outputs.get(terminal).map_or(sized.height / 2, |at| at.1)
}

/// The height of a node of the chain that stands on the axis: the input of its error pair, or the output of a structure of arms, whose error
/// can enter elsewhere: by the selector of a `handle`, at its header (notation 5.2), or by a notch that `layout` places.
fn on_the_axis(graph: &Graph<'_>, node: Option<&usize>, sized: &Sized, (input, output): (usize, usize)) -> i64 {
    let kind = node.and_then(|&node| graph.nodes.get(node)).map(|node| &node.kind);
    let of_arms = matches!(kind, Some(Kind::Structure(structure)) if !structure.kind.loops());
    sized.outputs.get(output).filter(|_| of_arms).map_or_else(|| input_y(sized, input), |at| at.1)
}

/// The state of a body while it is placed: local indices are positions in the canonical order of the body.
struct Body<'g> {
    graph: &'g Graph<'g>,
    /// Its place in [`Graph::bodies`].
    index: usize,
    nodes: &'g [usize],
    local: HashMap<usize, usize>,
    sized: Vec<&'g Sized>,
    /// The top of each block, from the axis.
    y: Vec<i64>,
    /// The heights of the terminals of the frame while the nodes are ordered: their places, 24 apart, the last on the
    /// axis.
    pseudo_left: Vec<i64>,
    pseudo_right: Vec<i64>,
    /// Whether the stacking counts what the frame of a structure grows upward (#315): not while the corner of the frame
    /// is found (`vertical`).
    risen: bool,
}

impl Body<'_> {
    fn local_of(&self, end: &End) -> Option<usize> {
        match end {
            End::Node { node, .. } | End::Order(node) => self.local.get(node).copied(),
            End::Left(_) | End::Right(_) => None,
        }
    }

    /// The height of where a wire starts.
    fn start_y(&self, end: &End) -> i64 {
        match end {
            End::Node { node, terminal } => {
                self.local.get(node).map_or(0, |&local| self.top(local) + self.sized.get(local).map_or(0, |sized| output_y(sized, *terminal)))
            }
            End::Order(node) => self.local.get(node).map_or(0, |&local| self.top(local)),
            End::Left(index) => self.pseudo_left.get(*index).copied().unwrap_or(0),
            End::Right(index) => self.pseudo_right.get(*index).copied().unwrap_or(0),
        }
    }

    /// The height of the input `terminal` of `node`, from the corner of its block. While the body is not `risen`, an input
    /// on a header is where the header stands when no arm grows upward, so that the corner of the frame does not count it.
    fn input_at(&self, node: usize, sized: &Sized, terminal: usize) -> i64 {
        let on_header =
            || matches!(self.graph.nodes.get(node).map(|node| &node.kind), Some(Kind::Structure(structure)) if terminal < structure.header_inputs());
        let back = if !self.risen && sized.over > 0 && on_header() { sized.over } else { 0 };
        input_y(sized, terminal) + back
    }

    /// The height of where a wire ends.
    fn end_y(&self, end: &End) -> i64 {
        match end {
            End::Node { node, terminal } => self
                .local
                .get(node)
                .map_or(0, |&local| self.top(local) + self.sized.get(local).map_or(0, |sized| self.input_at(*node, sized, *terminal))),
            other => self.start_y(other),
        }
    }

    fn top(&self, local: usize) -> i64 {
        self.y.get(local).copied().unwrap_or(0)
    }

    fn height(&self, local: usize) -> i64 {
        self.sized.get(local).map_or(0, |sized| sized.height)
    }

    fn above(&self, local: usize) -> i64 {
        self.sized.get(local).map_or(0, |sized| sized.above)
    }

    /// How far a node reaches above the corner of its block: its label, and what the frame of a structure grows upward
    /// (`Sized::over`), which its column and the routes go round.
    fn reach_up(&self, local: usize) -> i64 {
        self.sized.get(local).map_or(0, |sized| sized.reach_up())
    }

    /// How far a node reaches above the corner of its block for the stacking: `reach_up`, or its label alone when the
    /// body is not `risen`.
    fn up(&self, local: usize) -> i64 {
        if self.risen { self.reach_up(local) } else { self.above(local) }
    }

    /// How far a node reaches below the corner of its block: its block, and what it draws under it, the label of a block
    /// with a top side (notation 3.2).
    fn reach_down(&self, local: usize) -> i64 {
        self.sized.get(local).map_or(0, |sized| sized.height + sized.below)
    }

    /// Stacks a column from the bottom: its node of the chain, the output of its pair on the axis, then the others in order, each 24
    /// above what the one below reaches up (`Body::up`).
    fn stack(&mut self, chain: Option<(usize, i64)>, members: &[usize], has_axis: bool) {
        if let Some((local, pair)) = chain
            && let Some(y) = self.y.get_mut(local)
        {
            *y = -pair;
        }
        let mut limit = self.floor(chain, has_axis).unwrap_or(0);
        for &member in members {
            let top = limit - self.reach_down(member);
            if let Some(y) = self.y.get_mut(member) {
                *y = top;
            }
            limit = top - self.up(member) - style::stack();
        }
    }

    /// The lowest that the bottom of the first node stacked in a column may reach: 24 above what its node of the chain
    /// reaches up (`Body::up`), where that one stands, or 40 above the axis; none in a function with no axis, where the
    /// stack starts at the bottom (0).
    fn floor(&self, chain: Option<(usize, i64)>, has_axis: bool) -> Option<i64> {
        match chain {
            Some((local, _)) => Some(self.top(local) - self.up(local) - style::stack()),
            None if has_axis => Some(-style::off_axis()),
            None => None,
        }
    }

    /// By wire: those that go into a terminal on the right past the pill of another one ([`crate::past_pills`]), with that terminal, and the
    /// side of the pill they pass: under it when they start lower than the wire of the pill, so that the two do not cross.
    fn past_pills(&self, wires: &[crate::graph::Wire]) -> BTreeMap<usize, (usize, Side)> {
        let starts = |wire: usize| wires.get(wire).map_or(0, |wire| self.start_y(&wire.from));
        let side = |wire: usize, other: usize| if starts(wire) > starts(other) { Side::Bottom } else { Side::Top };
        crate::past_pills(self.graph, self.index).into_iter().map(|(wire, (terminal, first))| (wire, (terminal, side(wire, first)))).collect()
    }

    /// How far the wires go up and down, summed: what the sweeps make small.
    fn score(&self, wires: &[crate::graph::Wire]) -> i64 {
        wires.iter().fold(0i64, |sum, wire| sum.saturating_add((self.start_y(&wire.from) - self.end_y(&wire.to)).abs()))
    }
}

/// Places one body, from the top-left corner of its frame, whose header is `header` high and whose title needs `title`
/// across. `lean`: how far its frame grows to the left with the arm of its structure that grows the furthest; 0 to work out
/// how far its own content needs. `unread`: how far the names that its structure puts in each arm reach (`Titles::unread`).
fn layout_body(
    graph: &Graph<'_>,
    index: usize,
    sized: &[Sized],
    (header, title, lean): (i64, i64, i64),
    slots: &[Vec<crate::graph::Slot>],
    unread: Option<i64>,
) -> BodyPlace {
    let Some(frame) = graph.bodies.get(index) else { return BodyPlace::default() };
    let nodes = frame.nodes.as_slice();
    let count = nodes.len();
    let empty = Sized::new(0, 0, Vec::new());
    let mut body = Body {
        graph,
        index,
        nodes,
        local: nodes.iter().enumerate().map(|(local, &node)| (node, local)).collect(),
        sized: nodes.iter().map(|&node| sized.get(node).unwrap_or(&empty)).collect(),
        y: vec![0; count],
        pseudo_left: vec![0; frame.left.len()],
        pseudo_right: vec![0; frame.right.len()],
        risen: true,
    };
    for list in slots {
        let last = list.len().saturating_sub(1);
        for (place, slot) in list.iter().enumerate() {
            let y = -((last - place) as i64) * style::slot();
            if let Some(at) = slot.left.and_then(|left| body.pseudo_left.get_mut(left)) {
                *at = y;
            }
            if let Some(at) = slot.right.and_then(|right| body.pseudo_right.get_mut(right)) {
                *at = y;
            }
        }
    }
    let wires = frame.wires.as_slice();
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (wire_index, wire) in wires.iter().enumerate() {
        if let Some(list) = body.local_of(&wire.to).and_then(|local| incoming.get_mut(local)) {
            list.push(wire_index);
        }
        if let Some(list) = body.local_of(&wire.from).and_then(|local| outgoing.get_mut(local)) {
            list.push(wire_index);
        }
    }
    let columns = columns(&body, wires, &incoming, &outgoing);
    let chain = chain(&body, frame, wires);
    // An error that crosses the body with no node on its way still has its line.
    let has_axis = !chain.is_empty() || frame.pair.0.is_some() || frame.pair.1.is_some();
    let column_count = columns.iter().copied().max().map_or(0, |last| last + 1);
    let mut chain_of: Vec<Option<(usize, i64)>> = vec![None; column_count];
    for &local in &chain {
        let pair = nodes.get(local).and_then(|&node| graph.nodes.get(node)).and_then(pair_of);
        let pair_y = pair.and_then(|pair| body.sized.get(local).map(|sized| on_the_axis(graph, nodes.get(local), sized, pair))).unwrap_or(0);
        if let Some(slot) = columns.get(local).and_then(|&column| chain_of.get_mut(column)) {
            *slot = Some((local, pair_y));
        }
    }
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); column_count];
    for (local, &column) in columns.iter().enumerate() {
        if chain_of.get(column).copied().flatten().is_some_and(|(on_chain, _)| on_chain == local) {
            continue;
        }
        if let Some(list) = members.get_mut(column) {
            list.push(local);
        }
    }
    let sources: Vec<(End, bool)> = wires.iter().map(|wire| (wire.from, wire.family == crate::graph::Family::ERROR)).collect();
    let vias: Vec<Option<Vec<(i64, i64)>>> = (0..wires.len()).map(|wire| graph.vias.get(&(index, wire)).cloned()).collect();
    let pass = |body: &mut Body<'_>, members: Vec<Vec<usize>>, sweeps: usize| {
        vertical(body, frame, slots, &incoming, &outgoing, &columns, &chain_of, members, sweeps, has_axis, &sources, &vias)
    };
    // The corner of the frame, and the order of its columns, are what they are when no frame inside grows upward, as
    // without the nodes that the file places in them (notation 2.1, "A partial `layout` section"): its top comes from
    // heights that do not count it, and the frame grows upward to hold what does (`rise`). Then the columns, in that
    // order, are stacked on what a frame grows upward, so that the straightening sees where the nodes end.
    let (corner, members, left, right, plan) = if body.sized.iter().any(|sized| sized.over > 0) {
        body.risen = false;
        let (members, left, right, plan) = pass(&mut body, members, SWEEPS);
        let corner = top_of(&body, &left, &right, plan.highest);
        body.risen = true;
        let (members, left, right, plan) = pass(&mut body, members, 0);
        (Some(corner), members, left, right, plan)
    } else {
        let (members, left, right, plan) = pass(&mut body, members, SWEEPS);
        (None, members, left, right, plan)
    };
    // Across: each column as wide as its widest node, its blocks aligned on the left, each channel as wide as its wires.
    let zone = |terminals: &[FrameTerminal]| label_zone(terminals.iter().map(|terminal| TerminalLabel::of(terminal).reach()).max());
    let left_zone = zone(&frame.left).max(label_zone(unread));
    let mut right_zone = zone(&frame.right);
    // The pills of the wires into a terminal on the right, before its name.
    for (wire, reach) in crate::right_pills(graph, index) {
        if let Some(terminal) = wires.get(wire).and_then(|wire| wire_right(frame, wire)) {
            right_zone = right_zone.max(TerminalLabel::of(terminal).reach() + style::padding() + reach + style::grid());
        }
    }
    let mut x_of = vec![0i64; count];
    let mut channel_at = vec![0i64; column_count + 2];
    let mut x = left_zone;
    let mut by_column: Vec<Vec<usize>> = vec![Vec::new(); column_count];
    for (local, &column) in columns.iter().enumerate() {
        if let Some(list) = by_column.get_mut(column) {
            list.push(local);
        }
    }
    for (column, in_column) in by_column.iter().enumerate() {
        if let Some(at) = channel_at.get_mut(column + 1) {
            *at = x;
        }
        x += plan.channel(column + 1);
        let reach_left = in_column.iter().filter_map(|&local| body.sized.get(local)).map(|sized| sized.left).max().unwrap_or(0);
        let reach_right = in_column.iter().filter_map(|&local| body.sized.get(local)).map(|sized| sized.width + sized.right).max().unwrap_or(0);
        // The blocks of the column on the grid of 8 of its frame, counted from its origin, as the main chain is (notation
        // 2.2): the channel before it grows by less than 8, the room it gives its wires left where it was.
        let start = size::up(x + reach_left);
        for &local in in_column {
            if let Some(at) = x_of.get_mut(local) {
                *at = start;
            }
        }
        x = start + reach_right;
    }
    if let Some(at) = channel_at.get_mut(column_count + 1) {
        *at = x;
    }
    x += plan.channel(column_count + 1);
    let width = size::up((x + right_zone).max(title).max(left_zone + plan.channel(1) + right_zone));
    // Down: from the header, a margin, what is highest, what is lowest, a margin.
    let bottoms = (0..count)
        .map(|local| body.top(local) + body.reach_down(local))
        .chain(left.iter().chain(&right).map(|y| y + style::slot() / 2))
        .chain(plan.lowest.map(|track| track + style::wire_gap()));
    let top = corner.unwrap_or_else(|| top_of(&body, &left, &right, plan.highest));
    let bottom = bottoms.max().unwrap_or(0);
    // The main chain on the grid of its frame, counted from its origin (notation 2.2): the nodes placed, the nodes moved
    // by hand and the segments dragged share one grid, so a segment dragged to the height of a terminal is level with it.
    let mut shift = size::up(header + style::frame_pad() - top);
    // In the frame of the function, the axis goes through the first node of the chain, where the file puts it (notation
    // 2.1). In a loop or an arm, it stays where the placement puts it, which the structure aligns on the chain outside: a
    // node fixed off it goes where it is put, and the chain bends to reach it (decision of the owner, 2026-11-17).
    if index == 0
        && let Some(&first) = chain.first()
        && let Some(at) = nodes.get(first).and_then(|&node| graph.nodes.get(node)).and_then(|node| node.at)
    {
        shift = at.1 - body.top(first);
    }
    let mut height = shift + bottom + style::frame_pad();
    let mut placed: Vec<(usize, NodeAt)> = Vec::with_capacity(count);
    let ranks = ranks(&members, &chain_of);
    for local in 0..count {
        let Some(&node) = nodes.get(local) else { continue };
        let column = columns.get(local).copied().unwrap_or(0);
        let rank = ranks.get(&local).copied().unwrap_or(0);
        placed.push((node, NodeAt { x: x_of.get(local).copied().unwrap_or(0), y: body.top(local) + shift, column: column as u32, rank }));
    }
    let mut width = width;
    keep_placed(&body, &mut placed, &members, &chain_of, &columns, (wires, &incoming), &plan);
    let mut highest = header + style::frame_pad();
    for (local, (_, at)) in placed.iter().enumerate() {
        let Some(sized) = body.sized.get(local) else { continue };
        // Right of a node that the file places: the channel after its column, then the names of the terminals on the
        // right, as automatic placement leaves them (notation 2.1).
        let after = columns.get(local).map_or(0, |&column| plan.channel(column + 2)).max(style::min_channel());
        width = width.max(size::up(at.x + sized.width + sized.right + after + right_zone));
        height = height.max(at.y + sized.height + sized.below + style::frame_pad());
        highest = highest.min(at.y - sized.reach_up());
    }
    // The waypoints that the file gives a wire are in the frame of that wire (spec 11): the frame of every body, the
    // function's included, holds them as it holds a track (notation 2.2, #653, #681), above with room for the name of the
    // wire, growing upward from its origin as for a node placed there; below, 8 then its margin; on the right, 8 then the
    // names of its terminals.
    let opens = graph.opens.get(&index).map_or(&[][..], Vec::as_slice);
    let with_waypoints = vias.iter().flatten().count() + opens.iter().filter(|open| !open.via.is_empty()).count();
    for (x, y) in waypoints(&vias, opens) {
        width = width.max(size::up(x + style::wire_gap() + right_zone));
        height = height.max(y + style::wire_gap() + style::frame_pad());
        highest = highest.min(y - style::track_room());
    }
    // The end of an open wire is held as a node is, in the frame of the function too (commands.md 9.11).
    for &(x, y) in opens.iter().map(|open| &open.at) {
        let half = style::terminal() / 2;
        width = width.max(size::up(x + half + style::min_channel() + right_zone));
        height = height.max(y + half + style::frame_pad());
        highest = highest.min(y - half);
    }
    // The wires, where the nodes ended.
    let mut left_at: Vec<i64> = left.iter().map(|y| y + shift).collect();
    let mut right_at: Vec<i64> = right.iter().map(|y| y + shift).collect();
    // The terminals that the file places, at their height; the others around them (spec 11). The frame holds them all,
    // and a terminal at the height of a node raised over a frame grown upward (#315).
    if index == 0 {
        fix_terminals(&mut left_at, &graph.terminals_at.left);
        fix_terminals(&mut right_at, &graph.terminals_at.right);
    } else if let Some(owner) = frame.owner.filter(|_| frame.arm.is_none()) {
        if let Some(fixed) = graph.notches_at.get(&owner) {
            fix_notches(frame, (&mut left_at, &mut right_at), fixed);
        }
        if let Some(fixed) = graph.outputs_at.get(&owner) {
            fix_loop_outputs(frame, (&mut left_at, &mut right_at), fixed, graph.notches_at.get(&owner));
        }
    }
    for y in left_at.iter().chain(&right_at) {
        height = height.max(y + style::slot() / 2 + style::frame_pad());
        highest = highest.min(y - style::slot() / 2);
    }
    let mut routing = Routing {
        nodes: placed
            .iter()
            .enumerate()
            .map(|(local, &(node, at))| {
                let sized = body.sized.get(local).copied().unwrap_or(&empty);
                Standing {
                    x: at.x,
                    y: at.y,
                    width: sized.width,
                    left: sized.left,
                    right: sized.right,
                    up: body.reach_up(local),
                    down: body.reach_down(local),
                    block: (-sized.over, sized.height),
                    placed: None,
                    label: sized.label,
                    caption: sized.caption,
                    fixed: graph.nodes.get(node).is_some_and(|node| node.at.is_some()),
                }
            })
            .collect(),
        ends: to_the_pills(graph, index, sized, wire_ends(&body, frame, &left_at, &right_at)),
        across: wires.iter().map(|wire| across(graph, frame, sized, wire)).collect(),
        inset: if frame.left.iter().any(FrameTerminal::crosses) { crossing::terminal_at() } else { 0 },
        sources,
        vias,
        opens: opens
            .iter()
            .filter_map(|open| {
                let (anchor, at) = wire_start(&body, frame, &left_at, &open.from)?;
                Some((anchor, at, open.via.iter().copied().chain([open.at]).collect()))
            })
            .collect(),
        axis: has_axis.then_some(shift),
        origin: shift,
        left_zone,
        lean: 0,
        width,
        bodies: graph.bodies.len(),
        drawn: Vec::new(),
        columns: None,
    };
    // A node that the file places is, for the routes, in the column where it stands: its wires take the channels beside
    // it and go round it there, not where the automatic placement had put it (the owner's trial, 2026-11-17). Then the
    // columns of the routes are those the nodes make where they stand, and each channel the gap between two of them; the
    // frame grows to hold the last one.
    let fixed = nodes.iter().any(|&node| graph.nodes.get(node).is_some_and(|node| node.at.is_some()));
    let lean = if lean > 0 { lean } else { size::up(grown_left(&routing, opens, index == 0)) };
    routing.lean = lean;
    let (plan, routes) = if fixed {
        let (plan, routes, wide) = routing.routes_where_they_stand(&routing.nodes, Some(right_zone));
        (width, routing.width) = (wide, wide);
        (plan, routes)
    } else {
        // Its frame may still grow to the left, for a waypoint or with another arm: its wires keep their routes.
        let (plan, routes) = routing.routes_in(&columns, column_count, &channel_at, &[]);
        routing.columns = Some(Columns { of: columns, count: column_count, channel_at });
        (plan, routing.drawn_to_the_left_edge(routes))
    };
    if let Some(track) = plan.highest {
        highest = highest.min(track - style::track_room());
    }
    if let Some(track) = plan.lowest {
        height = height.max(track + style::wire_gap() + style::frame_pad());
    }
    // The body of a structure grows in steps of the grid of the tracks: a track that goes over the structure, on that
    // grid, then rises as much as the structure does, and the frame keeps its origin (decision of the owner, 2026-11-22).
    if index != 0 {
        height = size::up(size::up_to(height, style::wire_gap()));
    }
    let rise = size::up(header + style::frame_pad() - highest);
    // The free corners of the open wires go round what those of the wires with waypoints go round, on a budget of their
    // own ([`route::CORNERS`]).
    let (walls, mut left) = (crate::routing::walls(&routing.nodes), route::CORNERS);
    // Past the budget of the wires with waypoints of a body, the open wires run from their source, as the others do.
    let hosts = if with_waypoints <= route::MAX_BRANCHES { routes.as_slice() } else { &[] };
    let opens = opens.iter().map(|open| open_path(&body, frame, (&left_at, lean), (&placed, hosts), open, (&walls, &mut left))).collect();
    BodyPlace {
        width,
        height,
        header,
        nodes: placed,
        left: left_at,
        right: right_at,
        axis: has_axis.then_some(shift),
        rise,
        lean,
        routes,
        opens,
        from_file: fixed,
        routing,
    }
}

/// The waypoints that the file gives the wires of a body, open ones included.
fn waypoints<'a>(vias: &'a [Option<Vec<(i64, i64)>>], opens: &'a [crate::graph::OpenWire]) -> impl Iterator<Item = (i64, i64)> + 'a {
    vias.iter().flatten().flatten().chain(opens.iter().flat_map(|open| &open.via)).copied()
}

/// How far the frame of a body grows left of its origin to hold what stands there (spec 11): a node with its pills, the
/// free end of an open wire, a waypoint. It grows only for one past its left edge, a terminal on that edge not counting,
/// or, in the function, for a node that the file places nearer than `place.stack` (24) to the terminals inside that edge, or to
/// the edge when it has none (notation 2.1): nearer, a wire has no way between the two; then as far as the right edge goes on its side: the names of its terminals, then the channel of their wires
/// before a node, 8 before a waypoint.
fn grown_left(routing: &Routing, opens: &[crate::graph::OpenWire], of_function: bool) -> i64 {
    let near = if of_function { routing.inset + style::stack() } else { 0 };
    let reach = |node: &crate::routing::Standing| node.x - node.left;
    let half = style::terminal() / 2;
    let past = routing.nodes.iter().any(|node| reach(node) < -half || (node.fixed && node.x < near));
    let nodes = routing.nodes.iter().map(reach).min().filter(|_| past).map(|left| routing.first_channel() - left);
    let ends = opens.iter().map(|open| open.at.0 - half).min().filter(|&left| left < near).map(|left| style::min_channel() - left);
    let gap = style::wire_gap();
    let bends = waypoints(&routing.vias, opens).map(|(x, _)| x).min().filter(|&x| x < gap).map(|x| gap - x);
    [nodes, ends, bends].into_iter().flatten().max().map_or(0, |beyond| (routing.left_zone + beyond).max(0))
}

/// The heights of a body, from the axis: its columns stacked in the order of `members`, reordered by `sweeps` sweeps
/// and straightened, then the terminals of its frame, and the first plan of its wires, which says how wide each channel
/// must be (notation 2.1, 2.2); with the order of the columns. With `body.risen`, what the frame of a structure grows
/// upward is stacked on as a label is (#315).
#[allow(clippy::too_many_arguments)]
fn vertical(
    body: &mut Body<'_>,
    frame: &BodyOf,
    slots: &[Vec<crate::graph::Slot>],
    incoming: &[Vec<usize>],
    outgoing: &[Vec<usize>],
    columns: &[usize],
    chain_of: &[Option<(usize, i64)>],
    mut members: Vec<Vec<usize>>,
    sweeps: usize,
    has_axis: bool,
    sources: &[(End, bool)],
    vias: &[Option<Vec<(i64, i64)>>],
) -> (Vec<Vec<usize>>, Vec<i64>, Vec<i64>, route::Plan) {
    let wires = frame.wires.as_slice();
    let column_count = chain_of.len();
    let count = body.y.len();
    let stack_all = |body: &mut Body<'_>, members: &[Vec<usize>]| {
        for (column, list) in members.iter().enumerate() {
            body.stack(chain_of.get(column).copied().flatten(), list, has_axis);
        }
    };
    stack_all(body, &members);
    // Sweeps: the key of a node is the mean height of the other ends of its wires, one way then the other.
    let mut best = (body.score(wires), members.clone());
    for _ in 0..sweeps {
        for forward in [true, false] {
            let order: Vec<usize> = if forward { (0..column_count).collect() } else { (0..column_count).rev().collect() };
            for column in order {
                let Some(list) = members.get(column) else { continue };
                let mut keyed: Vec<(i64, usize)> = list
                    .iter()
                    .map(|&local| {
                        let ends = if forward { incoming.get(local) } else { outgoing.get(local) };
                        let (sum, count) = ends.into_iter().flatten().filter_map(|&wire| wires.get(wire)).fold((0i64, 0i64), |(sum, count), wire| {
                            let y = if forward { body.start_y(&wire.from) } else { body.end_y(&wire.to) };
                            (sum.saturating_add(y), count + 1)
                        });
                        let key = if count > 0 { sum / count } else { body.top(local) + body.height(local) / 2 };
                        (key, local)
                    })
                    .collect();
                // The lowest first, nearest the axis; a tie keeps the canonical order.
                keyed.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                let sorted: Vec<usize> = keyed.into_iter().map(|(_, local)| local).collect();
                body.stack(chain_of.get(column).copied().flatten(), &sorted, has_axis);
                if let Some(list) = members.get_mut(column) {
                    *list = sorted;
                }
            }
            let score = body.score(wires);
            if score < best.0 {
                best = (score, members.clone());
            }
        }
    }
    let members = best.1;
    stack_all(body, &members);
    straighten(body, wires, incoming, columns, &members, chain_of, has_axis);
    // The terminals of the frame, from the axis: each at the height of the first thing it meets.
    let mut left = vec![0i64; frame.left.len()];
    let mut right = vec![0i64; frame.right.len()];
    // The first wire from each terminal on the left, and into each on the right.
    let mut first_from: Vec<Option<usize>> = vec![None; frame.left.len()];
    let mut first_into: Vec<Option<usize>> = vec![None; frame.right.len()];
    for (index, wire) in wires.iter().enumerate() {
        if let End::Left(at) = wire.from
            && let Some(slot @ None) = first_from.get_mut(at)
        {
            *slot = Some(index);
        }
        if let End::Right(at) = wire.to
            && let Some(slot @ None) = first_into.get_mut(at)
        {
            *slot = Some(index);
        }
    }
    // By terminal on the right: whether a wire goes past its pill, above and below it.
    let past_pills = body.past_pills(wires);
    let mut passed = vec![(false, false); frame.right.len()];
    for &(terminal, side) in past_pills.values() {
        if let Some((above, below)) = passed.get_mut(terminal) {
            *if side == Side::Bottom { below } else { above } = true;
        }
    }
    for list in slots {
        let prefer: Vec<Option<i64>> = list
            .iter()
            .map(|slot| {
                let from_left = slot
                    .left
                    .and_then(|left| first_from.get(left).copied().flatten())
                    .and_then(|wire| wires.get(wire))
                    .map(|wire| body.end_y(&wire.to));
                let from_right = slot
                    .right
                    .and_then(|right| first_into.get(right).copied().flatten())
                    .and_then(|wire| wires.get(wire))
                    .map(|wire| body.start_y(&wire.from));
                from_left.or(from_right)
            })
            .collect();
        let pinned: Vec<bool> = list
            .iter()
            .map(|slot| has_axis && ((slot.left.is_some() && slot.left == frame.pair.0) || (slot.right.is_some() && slot.right == frame.pair.1)))
            .collect();
        // Only an error goes below the main chain (notation 2.2): a terminal of any other family stays above it, even
        // the last of its edge, or the one that a type left unknown.
        let caps: Vec<Option<i64>> = list
            .iter()
            .map(|slot| {
                let error =
                    |terminal: Option<&FrameTerminal>| terminal.is_some_and(|terminal| terminal.terminal.family == crate::graph::Family::ERROR);
                let any_error = error(slot.left.and_then(|at| frame.left.get(at))) || error(slot.right.and_then(|at| frame.right.get(at)));
                (has_axis && !any_error).then_some(-style::slot())
            })
            .collect();
        let passed_at = |slot: &crate::graph::Slot| slot.right.and_then(|right| passed.get(right).copied()).unwrap_or_default();
        let gaps: Vec<i64> = list.iter().zip(list.iter().skip(1)).map(|(upper, lower)| slots_apart(passed_at(upper).1, passed_at(lower).0)).collect();
        let heights = resolve(&prefer, &pinned, &caps, &gaps);
        for (slot, y) in list.iter().zip(heights) {
            if let Some(at) = slot.left.and_then(|index| left.get_mut(index)) {
                *at = y;
            }
            if let Some(at) = slot.right.and_then(|index| right.get_mut(index)) {
                *at = y;
            }
        }
    }
    // The plan of the wires, on the heights alone: how wide each channel must be (notation 2.2).
    let ys: Vec<i64> = (0..count).map(|local| body.top(local)).collect();
    // What a frame grows upward is in its block when the stacking counts it (#315).
    let blocks = column_blocks(body, columns, column_count, &ys);
    let ends = crate::routing::ends_in(&wire_ends(body, frame, &left, &right), column_count, 0, |local| {
        let column = *columns.get(local)?;
        Some(((column, column), (0, *ys.get(local)?)))
    });
    let axis = has_axis.then_some(0);
    let mut plan = route::plan(&route::BodyIn {
        ends: &ends,
        sources,
        columns: column_count,
        blocks: &blocks,
        over: &[],
        tight: &[],
        axis,
        placed: false,
        vias,
        origin: 0,
    });
    // The frame holds the way past a pill as it holds a track.
    for ends in past_pills.keys().filter_map(|&wire| ends.get(wire).copied().flatten()) {
        plan.hold((ends.to.approach, ends.to.approach));
    }
    (members, left, right, plan)
}

/// The top of what a body holds, from the axis: its nodes with their labels, the terminals of its frame and the tracks
/// of the plan of its wires.
fn top_of(body: &Body<'_>, left: &[i64], right: &[i64], highest: Option<i64>) -> i64 {
    (0..body.y.len())
        .map(|local| body.top(local) - body.above(local))
        .chain(left.iter().chain(right).map(|y| y - style::slot() / 2))
        .chain(highest.map(|track| track - style::track_room()))
        .min()
        .unwrap_or(0)
}

/// Straightens the main wire of each node, column by column from the left (notation 2.1): a node moves to the height
/// where the wire into its first input that a node feeds is straight, when its column has room for it. The stack keeps
/// its order and its gaps; the node of the chain does not move, and nothing goes below it or into the gap above the axis;
/// a move is kept only when the column, with the nodes above stacked on it, goes at most `place.straighten` past the
/// height that the whole body takes as stacked: inside it, a move costs nothing. Bottom up, so that of two nodes of a
/// column that want one height, the lower takes it.
fn straighten(
    body: &mut Body<'_>,
    wires: &[crate::graph::Wire],
    incoming: &[Vec<usize>],
    columns: &[usize],
    members: &[Vec<usize>],
    chain_of: &[Option<(usize, i64)>],
    has_axis: bool,
) {
    let budget = style::straighten();
    if budget == 0 {
        return;
    }
    // How far the body reaches up and down as stacked: a move inside it makes the drawing no taller.
    let span = |body: &Body<'_>, local: usize| (body.top(local) - body.up(local), body.top(local) + body.reach_down(local));
    let stacked = (0..body.y.len()).map(|local| span(body, local)).fold((i64::MAX, i64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    for (column, list) in members.iter().enumerate() {
        let chain = chain_of.get(column).copied().flatten();
        // The lowest that the bottom of the next node may reach, as `Body::stack` starts: none in a function with no axis,
        // before its first node, which may then go below the bottom.
        let mut limit = body.floor(chain, has_axis);
        // What the nodes above each one add to the column when they stack on it.
        let mut rest = 0;
        let mut rests = vec![0; list.len()];
        for (index, &member) in list.iter().enumerate().rev() {
            if let Some(at) = rests.get_mut(index) {
                *at = rest;
            }
            rest += style::stack() + body.reach_down(member) + body.up(member);
        }
        for (&member, rest) in list.iter().zip(rests) {
            let (up, below) = (body.up(member), body.reach_down(member));
            let packed = limit.unwrap_or(0) - below;
            // How far the column, with this node at `top` and the nodes above stacked on it, goes past the body as stacked.
            let grown = |top: i64| (stacked.0 - (top - up - rest)).max(0) + (top + below - stacked.1).max(0);
            let top = main_wire_top(body, wires, incoming, columns, member)
                .filter(|&wanted| (limit.is_none() || wanted <= packed) && grown(wanted) <= budget)
                .unwrap_or(packed);
            if let Some(y) = body.y.get_mut(member) {
                *y = top;
            }
            limit = Some(top - up - style::stack());
        }
    }
}

/// The top of a node at which the wire into its first input that a node of the body feeds is straight. An input fed by
/// a terminal of the frame does not count: the terminal goes to the height of the first node it feeds (notation 2.1);
/// nor does a node of a column that is not before it, which is not straightened yet.
fn main_wire_top(body: &Body<'_>, wires: &[crate::graph::Wire], incoming: &[Vec<usize>], columns: &[usize], member: usize) -> Option<i64> {
    let sized = body.sized.get(member)?;
    let column = columns.get(member)?;
    let before = |local: usize| columns.get(local).is_some_and(|other| other < column);
    incoming
        .get(member)?
        .iter()
        .filter_map(|&index| wires.get(index))
        .filter_map(|wire| match (wire.from, wire.to) {
            (End::Node { .. }, End::Node { node, terminal }) if body.local_of(&wire.from).is_some_and(before) => Some((terminal, node, wire)),
            _ => None,
        })
        .min_by_key(|(terminal, ..)| *terminal)
        .map(|(terminal, node, wire)| body.start_y(&wire.from) - body.input_at(node, sized, terminal))
}

/// The terminals of one edge at the heights that `fixed` gives (spec 11), and the others in their order, each where the
/// placement put it unless it comes within a place (24) of one above it, fixed or not: then it goes down past it.
fn fix_terminals(heights: &mut [i64], fixed: &HashMap<usize, i64>) {
    if fixed.is_empty() {
        return;
    }
    let mut taken: Vec<i64> = Vec::with_capacity(fixed.len());
    for (&place, &y) in fixed {
        if let Some(at) = heights.get_mut(place) {
            *at = y;
            taken.push(y);
        }
    }
    taken.sort_unstable();
    let mut free: Vec<(i64, usize)> =
        heights.iter().enumerate().filter(|(place, _)| !fixed.contains_key(place)).map(|(place, &y)| (y, place)).collect();
    free.sort_unstable();
    let mut above: Option<i64> = None;
    // The heights only go down: a cursor over the fixed ones, sorted, keeps the work linear.
    let mut cursor = 0;
    for (wanted, place) in free {
        let mut y = above.map_or(wanted, |above| wanted.max(above + style::slot()));
        // Past every fixed terminal too near, from the top: each one moved past can bring the next one near.
        loop {
            while taken.get(cursor).is_some_and(|&other| other <= y - style::slot()) {
                cursor += 1;
            }
            match taken.get(cursor) {
                Some(&other) if other < y + style::slot() => y = other + style::slot(),
                _ => break,
            }
        }
        if let Some(at) = heights.get_mut(place) {
            *at = y;
        }
        above = Some(y);
    }
}

/// The notches of a loop at the heights that `fixed` gives (spec 11), and what else is on its edges around them, as [`fix_terminals`] does:
/// the two squares of a register stay at one height, and the error on the axis, unless the entry is its own.
fn fix_notches(frame: &BodyOf, (left, right): (&mut [i64], &mut [i64]), fixed: &HashMap<usize, i64>) {
    let error = frame.pair.0.and_then(|error| Some((error, *left.get(error)?)));
    let stays = error.into_iter().chain(fixed.iter().map(|(&place, &y)| (place, y))).collect();
    fix_terminals(left, &stays);
    let registers = frame.slots.iter().flatten().filter_map(|slot| slot.left.zip(slot.right));
    let across: HashMap<usize, i64> = registers.filter_map(|(from, to)| Some((to, *left.get(from)?))).collect();
    if across.iter().any(|(place, y)| right.get(*place) != Some(y)) {
        fix_terminals(right, &across);
    }
}

/// The outputs of a structure at the heights that `fixed` gives (spec 11), and the others on its right edge around them, as [`fix_terminals`]
/// does. `error`, the error on the axis, keeps its height, the lowest: when an output that stood above it would come down to it or past it,
/// the outputs go up from there instead, each a place at least above the one below.
fn fix_outputs(heights: &mut [i64], fixed: &HashMap<usize, i64>, error: Option<usize>) {
    let mut kept: HashMap<usize, i64> = error.into_iter().filter_map(|place| Some((place, *heights.get(place)?))).collect();
    kept.extend(fixed);
    let slot = style::slot();
    let axis = error.and_then(|error| kept.get(&error)).copied();
    let above: Vec<usize> = heights.iter().enumerate().filter(|(_, y)| axis.is_some_and(|axis| **y < axis)).map(|(place, _)| place).collect();
    fix_terminals(heights, &kept);
    let Some(axis) = axis else { return };
    let mut free: Vec<(i64, usize)> =
        above.into_iter().filter(|place| !kept.contains_key(place)).filter_map(|place| Some((*heights.get(place)?, place))).collect();
    free.sort_unstable();
    if free.last().is_none_or(|&(y, _)| y <= axis - slot) {
        return;
    }
    let mut taken: Vec<i64> = kept.into_values().collect();
    taken.sort_unstable();
    let mut limit = axis - slot;
    // The heights only go up: what is under one of them is met once.
    for (wanted, place) in free.into_iter().rev() {
        let mut y = wanted.min(limit);
        while let Some(&other) = taken.last() {
            if other < y + slot {
                if other <= y - slot {
                    break;
                }
                y = other - slot;
            }
            taken.pop();
        }
        if let Some(at) = heights.get_mut(place) {
            *at = y;
        }
        limit = y - slot;
    }
}

/// The outputs of a loop at the heights that `fixed` gives (spec 11), and what else is on its edges around them. A register near one goes
/// first, clear of the outputs and of the notches that the file places: its two squares stay at one height. The error on the axis stays.
fn fix_loop_outputs(frame: &BodyOf, (left, right): (&mut [i64], &mut [i64]), fixed: &HashMap<usize, i64>, notches: Option<&HashMap<usize, i64>>) {
    let error = frame.pair.1;
    let both = frame.slots.iter().flatten().filter_map(|slot| slot.left.zip(slot.right));
    let registers: Vec<(usize, usize)> = both.filter(|&(_, to)| Some(to) != error).collect();
    let before: Vec<i64> = registers.iter().filter_map(|&(_, to)| right.get(to).copied()).collect();
    let axis = error.and_then(|error| right.get(error).copied());
    let around = fixed.values().chain(notches.into_iter().flat_map(HashMap::values)).chain(&axis);
    let mut heights = before.clone();
    heights.extend(around);
    let placed = heights.iter().copied().enumerate().skip(before.len()).collect();
    let last = axis.map(|_| heights.len() - 1);
    fix_outputs(&mut heights, &placed, last);
    let mut on_the_right = fixed.clone();
    on_the_right.extend(registers.iter().map(|&(_, to)| to).zip(heights.iter().copied()));
    fix_outputs(right, &on_the_right, error);
    if heights.starts_with(&before) {
        return;
    }
    let mut on_the_left: HashMap<usize, i64> = notches.cloned().unwrap_or_default();
    on_the_left.extend(registers.iter().map(|&(from, _)| from).zip(heights));
    fix_outputs(left, &on_the_left, frame.pair.0);
}

/// The names of the outer values that enter a structure of arms and that nothing reads, by input, as they stand among those of its arms.
pub fn unread_labels(node: &Node<'_>, structure: &crate::graph::Structure) -> Vec<(usize, TerminalLabel)> {
    let label = |&place: &usize| {
        let input = node.inputs.get(place)?;
        let start = name_start(structure.within, Edge::Notch, input.family);
        Some((place, TerminalLabel::new(start, &input.name, input.unit.as_deref(), None)))
    };
    structure.unread.iter().filter_map(label).collect()
}

/// The heights of the values that the arms of a structure bind on their left, each arm given as its body, its corner and its place.
fn bound_heights<'a>(graph: &Graph<'_>, arms: impl Iterator<Item = (usize, i64, &'a BodyPlace)>) -> Vec<i64> {
    let of_arm = |(body, corner, placed): (usize, i64, &'a BodyPlace)| {
        let left = graph.bodies.get(body).map_or(&[][..], |frame| frame.left.as_slice());
        let bound = left.iter().zip(&placed.left).filter(|(terminal, _)| terminal.edge == Edge::Bound);
        bound.map(|(_, y)| corner + y).collect::<Vec<i64>>()
    };
    arms.flat_map(of_arm).collect()
}

/// The heights of the notches of a structure of arms that nothing reads and that `fixed` does not place: each a place below the lowest one
/// before and the values that the arms bind, `bound`, clear of the error on the axis (notation 5.2). Returns the lowest of them.
fn stand_unread(
    unread: &[usize],
    inputs: &mut [(i64, i64)],
    fixed: Option<&HashMap<usize, i64>>,
    (header, bound): (usize, &[i64]),
    (top, axis): (i64, Option<i64>),
) -> Option<i64> {
    let slot = style::slot();
    let mut waiting: Vec<usize> = unread.iter().copied().filter(|place| !fixed.is_some_and(|fixed| fixed.contains_key(place))).collect();
    waiting.sort_unstable();
    let stands = |place: usize, y: i64| place >= header && waiting.binary_search(&place).is_err() && Some(y) != axis;
    let others = inputs.iter().enumerate().filter(|&(place, &(_, y))| stands(place, y)).map(|(_, &(_, y))| y);
    let mut before = others.chain(bound.iter().copied()).max();
    let mut lowest = None;
    for place in waiting {
        let mut y = before.map_or(top + slot, |before| before + slot);
        if let Some(axis) = axis.filter(|&axis| (y - axis).abs() < slot) {
            y = axis + slot;
        }
        if let Some(at) = inputs.get_mut(place) {
            at.1 = y;
        }
        before = Some(y);
        lowest = before;
    }
    lowest
}

/// The terminal on the right of the frame that a wire reaches, if it reaches one.
fn wire_right<'f>(frame: &'f BodyOf, wire: &crate::graph::Wire) -> Option<&'f FrameTerminal> {
    match wire.to {
        End::Right(at) => frame.right.get(at),
        _ => None,
    }
}

/// The top and the bottom of each node that each column holds, what is above it included, by column from the left edge
/// (0) to the right edge (`n + 1`): node `local` from `ys[local]`; with `risen`, what the frame of a structure grows
/// upward too.
fn column_blocks(body: &Body<'_>, columns: &[usize], column_count: usize, ys: &[i64]) -> Vec<Vec<(i64, i64)>> {
    let mut blocks: Vec<Vec<(i64, i64)>> = vec![Vec::new(); column_count + 2];
    for (local, &column) in columns.iter().enumerate() {
        if let (Some(&y), Some(list)) = (ys.get(local), blocks.get_mut(column + 1)) {
            list.push((y - body.up(local), y + body.reach_down(local)));
        }
    }
    blocks
}

/// How far outside the edge of a structure its terminal `end` is, that of a square there (notation 5): 0 on the edge, and for
/// another end. The wires are routed from the edge, `leaves` for those that leave it: what goes round the structure so stays
/// clear of its squares.
fn outside(graph: &Graph<'_>, sized: Option<&Sized>, end: &End, leaves: bool) -> i64 {
    let End::Node { node, terminal } = *end else { return 0 };
    let Some(sized) = sized.filter(|_| graph.nodes.get(node).is_some_and(|node| matches!(node.kind, Kind::Structure(_)))) else { return 0 };
    let past = if leaves { sized.outputs.get(terminal).map(|at| at.0 - sized.width) } else { sized.inputs.get(terminal).map(|at| -at.0) };
    past.unwrap_or(0).max(0)
}

/// How far the terminals of a wire of the body `of` are from where its route starts and ends (notation 5): inside the edge of
/// the frame, or outside that of a structure.
pub(crate) fn across(graph: &Graph<'_>, of: &BodyOf, sized: &[Sized], wire: &crate::graph::Wire) -> (i64, i64) {
    let at = |end: &End, leaves: bool| match *end {
        End::Node { node, .. } => outside(graph, sized.get(node), end, leaves),
        _ => of.across(end),
    };
    (at(&wire.from, true), at(&wire.to, false))
}

/// Where the wires of `end` leave it, its node by its place in the body, whose corner the point is measured from.
fn wire_start(body: &Body<'_>, frame: &BodyOf, left: &[i64], end: &End) -> Option<(Anchor, At)> {
    let node = |node: usize| -> Option<(Anchor, &Sized)> {
        let local = *body.local.get(&node)?;
        Some((Anchor::Node(local), *body.sized.get(local)?))
    };
    match *end {
        End::Node { node: index, terminal } => {
            let (anchor, sized) = node(index)?;
            let &(dx, dy) = sized.outputs.get(terminal)?;
            let dx = dx - outside(body.graph, Some(sized), end, true);
            // An output on the left or the top edge (spec 11.2): out of its side, then over the block to its right edge, on
            // its own lane above the block, which the node reserves; one on the bottom edge under the block (#254).
            if let Some((side, lane, beside)) = sized.lanes.1.get(terminal).copied().flatten() {
                let over = sized.lane_level(side, lane, 0);
                let right = sized.width;
                let head = if side == labcraft_graph::BlockSide::Left {
                    let out = dx - beside;
                    [(dx, dy), (out, dy), (out, over)]
                } else {
                    [(dx, dy), (dx, over), (dx, over)]
                };
                return Some((anchor, At { head: Some(head), ..At::side(right, over, Side::Right) }));
            }
            Some((anchor, At::side(dx, dy, Side::Right)))
        }
        // An order wire from a label starts right after the label.
        End::Order(index) => {
            let (anchor, sized) = node(index)?;
            let (dx, dy) = sized.label_end.unwrap_or((sized.width, style::grid()));
            Some((anchor, At::side(dx, dy, Side::Right)))
        }
        End::Left(index) => {
            let terminal = frame.left.get(index)?;
            Some((Anchor::Left, At::side(TerminalLabel::of(terminal).reach() + style::padding(), *left.get(index)?, Side::Right)))
        }
        End::Right(_) => None,
    }
}

/// An open wire placed: its path, empty when its start is not drawn, and for a branch the wire of its value up to its
/// junction, where its path starts, which the wires of its value draw (notation 2.4, #853); empty for one that runs from its
/// source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenPlaced {
    pub path: Vec<(i64, i64)>,
    pub trunk: Vec<(i64, i64)>,
}

/// The path of an open wire from the corner of the frame: from its value through its waypoints to its free end, as a wire
/// with waypoints goes (`route::waypoints_from`): across then down to the first, then by the corner that goes round
/// `walls`, its end the last waypoint, as the wire by clicks shows it before the double-click (notation 2.2, 2.7, #834).
/// One whose first waypoint lies on a wire of its value, among `routes`, is a branch of it (notation 2.4): its path starts
/// at that point, its junction, and turns from there as from the end of the trunk that comes there, as its preview did
/// (#853); none is looked for when `routes` is empty, past the budget of the wires with waypoints of a body
/// ([`route::MAX_BRANCHES`]). Empty when its start is not drawn.
fn open_path(
    body: &Body<'_>,
    frame: &BodyOf,
    (left, lean): (&[i64], i64),
    (placed, routes): (&[(usize, NodeAt)], &[Routed]),
    open: &crate::graph::OpenWire,
    (walls, budget): (&[crate::detour::Extent], &mut usize),
) -> OpenPlaced {
    let trunk = open.via.first().and_then(|&junction| {
        let of_its_value = |routed: &&Routed| routed.wires.iter().any(|&wire| frame.wires.get(wire).is_some_and(|wire| wire.from == open.from));
        routes.iter().filter(of_its_value).flat_map(|routed| &routed.branches).find_map(|branch| route::prefix_to(branch, junction))
    });
    // A junction at the start of the wire of its value is its source: the wire runs from there.
    let trunk = trunk.filter(|trunk| trunk.first() != open.via.first());
    if let Some(trunk) = trunk {
        let mut points = trunk.clone();
        let waypoints: Vec<(i64, i64)> = open.via.iter().skip(1).copied().chain([open.at]).collect();
        route::from_junction(&mut points, &waypoints, walls, budget);
        // The trunk is drawn by the wires of its value; the open wire from its junction on.
        let path = route::simplify_keeping(points.split_off(trunk.len().saturating_sub(1)), &open.via);
        return OpenPlaced { path, trunk };
    }
    let start = wire_start(body, frame, left, &open.from).and_then(|(anchor, at)| match anchor {
        Anchor::Node(local) => placed.get(local).map(|(_, node)| at.moved(node.x, node.y)),
        Anchor::Left => Some(at.moved(-lean, 0)),
        Anchor::Right => None,
    });
    let Some(start) = start else { return OpenPlaced::default() };
    let mut points: Vec<(i64, i64)> = start.head.into_iter().flatten().chain([(start.x, start.y)]).collect();
    let waypoints: Vec<(i64, i64)> = open.via.iter().copied().chain([open.at]).collect();
    route::from_source(&mut points, &waypoints, walls, budget);
    OpenPlaced { path: route::simplify_keeping(points, &open.via), trunk: Vec::new() }
}

/// Where each wire of a body leaves and reaches its terminals: at a node, from the corner of its block; at a terminal of
/// the frame, past its name, on the right from the width of the frame ([`Routing`]).
fn wire_ends(body: &Body<'_>, frame: &BodyOf, left: &[i64], right: &[i64]) -> Vec<Option<(Anchor, At, Anchor, At)>> {
    let node = |node: usize| -> Option<(Anchor, &Sized)> {
        let local = *body.local.get(&node)?;
        Some((Anchor::Node(local), *body.sized.get(local)?))
    };
    let finish = |end: &End| -> Option<(Anchor, At)> {
        match *end {
            End::Node { node: index, terminal } => {
                let (anchor, sized) = node(index)?;
                let dx = sized.inputs.get(terminal)?.0 + outside(body.graph, Some(sized), end, false);
                let dy = body.input_at(index, sized, terminal);
                // An input on the top edge is reached from above; one on the right edge from above too, beside that edge, then
                // into it (spec 11.2): each on its own lane above the block, which the node reserves. One on the bottom edge
                // is reached from below, on its lane under the block (#254).
                if let Some((side, lane, beside)) = sized.lanes.0.get(terminal).copied().flatten() {
                    if side == labcraft_graph::BlockSide::Bottom {
                        return Some((anchor, At { approach: sized.lane_level(side, lane, 0), ..At::side(dx, dy, Side::Bottom) }));
                    }
                    let over = sized.lane_level(side, lane, 0);
                    if side == labcraft_graph::BlockSide::Right {
                        let beside = dx + beside;
                        return Some((anchor, At { approach: over, foot: Some((dx, dy)), ..At::side(beside, dy, Side::Top) }));
                    }
                    return Some((anchor, At { approach: over, ..At::side(dx, dy, Side::Top) }));
                }
                Some((anchor, At::side(dx, dy, Side::Left)))
            }
            End::Order(index) => {
                let (anchor, sized) = node(index)?;
                Some(match sized.order {
                    // On the top edge of a compact block, where its outline crosses it, lower than the box on a tall D
                    // (notation 3.2): reached from above, 8 past what is above the box of the node, wherever the
                    // edge lies in it (2.2, #691).
                    Some((dx, dy)) if dx > 0 => (anchor, At { approach: -sized.above - style::wire_gap(), ..At::side(dx, dy, Side::Top) }),
                    Some((dx, dy)) => (anchor, At::side(dx, dy, Side::Left)),
                    None => (anchor, At::side(0, sized.height / 2, Side::Left)),
                })
            }
            End::Right(index) => {
                let terminal = frame.right.get(index)?;
                let x = TerminalLabel::of(terminal).route_end();
                Some((Anchor::Right, At::side(x, *right.get(index)?, Side::Left)))
            }
            End::Left(_) => None,
        }
    };
    let past_pills = body.past_pills(&frame.wires);
    frame
        .wires
        .iter()
        .enumerate()
        .map(|(index, wire)| {
            let (from_anchor, from) = wire_start(body, frame, left, &wire.from)?;
            let (to_anchor, mut to) = finish(&wire.to)?;
            // The end of a range whose two bounds are wires enters a place below its start (notation 5.1).
            if let (End::Node { node, terminal }, Some(read)) = (wire.to, wire.read)
                && body
                    .graph
                    .nodes
                    .get(node)
                    .is_some_and(|found| matches!(&found.kind, Kind::Structure(structure) if structure.is_range_end(terminal, read)))
            {
                to.y += style::compact_pitch();
                to.approach += style::compact_pitch();
            }
            // Past the pill of another wire, beside it, then to the height of the terminal between the two (notation 2.2).
            if let Some(&(_, side)) = past_pills.get(&index) {
                let approach = if side == Side::Bottom { to.y + beside_pill() } else { to.y - beside_pill() };
                to = At { approach, foot: Some((to.x, to.y)), ..At::side(to.x - style::grid(), to.y, side) };
            }
            Some((from_anchor, from, to_anchor, to))
        })
        .collect()
}

/// `ends`, the ends of the wires of the body `index`, each on the left of what it reaches with where the pills that stand there start (notation
/// 3.3): its own, or for a wire without one those of the others that end at the same point, or the box of the array whose element it is; and where
/// a wire comes to its height to enter them, 8 left of all that stands before the node, or before the right edge of the frame.
fn to_the_pills(
    graph: &Graph<'_>,
    index: usize,
    sized: &[Sized],
    mut ends: Vec<Option<(Anchor, At, Anchor, At)>>,
) -> Vec<Option<(Anchor, At, Anchor, At)>> {
    let mut outermost: HashMap<(Anchor, i64, i64), i64> = HashMap::new();
    let pills = crate::pill_places(graph, index, sized).into_iter().map(|(wire, (reach, _))| (wire, reach));
    // Before the right edge, the box stands past the name of its terminal, where the route ends.
    let boxes = crate::array_boxes(graph, index, sized).into_iter().map(|(wire, (left, ..))| (wire, (-left).max(0)));
    for (wire, reach) in pills.chain(boxes) {
        if let Some(&Some((.., anchor, to))) = ends.get(wire)
            && to.side == Side::Left
        {
            let most = outermost.entry((anchor, to.x, to.y)).or_insert(reach);
            *most = reach.max(*most);
        }
    }
    if outermost.is_empty() {
        return ends;
    }
    let right = ends.iter().flatten().filter(|(.., anchor, _)| *anchor == Anchor::Right);
    let right = right.map(|&(.., anchor, to)| to.x - outermost.get(&(anchor, to.x, to.y)).copied().unwrap_or(0)).min().unwrap_or(0);
    let nodes = graph.bodies.get(index).map_or(&[][..], |of| &of.nodes[..]);
    let wires = graph.bodies.get(index).map_or(&[][..], |of| &of.wires[..]);
    for (wire, end) in wires.iter().zip(&mut ends) {
        let Some((.., anchor, to)) = end else { continue };
        let Some(&starts) = outermost.get(&(*anchor, to.x, to.y)) else { continue };
        let edge = match *anchor {
            Anchor::Node(local) => nodes.get(local).and_then(|&node| sized.get(node)).map_or(0, |found| -found.left),
            Anchor::Left | Anchor::Right => right,
        };
        let stops = match wire.to {
            End::Node { node, .. } => outside(graph, sized.get(node), &wire.to, false),
            _ => 0,
        };
        to.pills = Some(route::PillsBefore { starts, clear: starts.max(to.x - edge) + style::grid(), stops });
    }
    ends
}

/// The column of each node (notation 2.1), by its place in the canonical order.
fn columns(body: &Body<'_>, wires: &[crate::graph::Wire], incoming: &[Vec<usize>], outgoing: &[Vec<usize>]) -> Vec<usize> {
    let count = body.nodes.len();
    let fed: Vec<bool> = incoming.iter().map(|list| !list.is_empty()).collect();
    let mut column: Vec<Option<i64>> = vec![None; count];
    for local in 0..count {
        if !fed.get(local).copied().unwrap_or(false) {
            continue;
        }
        let mut at = 0;
        for wire in incoming.get(local).into_iter().flatten().filter_map(|&wire| wires.get(wire)) {
            // Only what comes before in the order: a body that cannot be ordered keeps its written order.
            if let Some(from) = body.local_of(&wire.from).filter(|&from| from < local && fed.get(from).copied().unwrap_or(false))
                && let Some(Some(before)) = column.get(from)
            {
                at = at.max(before + 1);
            }
        }
        if let Some(slot) = column.get_mut(local) {
            *slot = Some(at);
        }
    }
    let last = column.iter().flatten().copied().max().unwrap_or(0);
    let mut opened = false;
    for local in 0..count {
        if fed.get(local).copied().unwrap_or(false) {
            continue;
        }
        let readers = outgoing.get(local).into_iter().flatten().filter_map(|&wire| wires.get(wire)).filter_map(|wire| body.local_of(&wire.to));
        let at = readers.filter_map(|reader| column.get(reader).copied().flatten()).min().map_or(last, |leftmost| leftmost - 1);
        opened |= at < 0;
        if let Some(slot) = column.get_mut(local) {
            *slot = Some(at);
        }
    }
    column.into_iter().map(|at| usize::try_from(at.unwrap_or(0) + i64::from(opened)).unwrap_or(0)).collect()
}

/// The main error chain of a body (notation 2.1), by local index: the longest chain of error pairs from where the error
/// enters the body; on a tie, the one that reaches where it leaves, then the first in the canonical order.
fn chain(body: &Body<'_>, frame: &crate::graph::BodyOf, wires: &[crate::graph::Wire]) -> Vec<usize> {
    let count = body.nodes.len();
    let pairs: Vec<Option<(usize, usize)>> = body.nodes.iter().map(|&node| body.graph.nodes.get(node).and_then(pair_of)).collect();
    let pair = |local: usize| pairs.get(local).copied().flatten();
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut starts = Vec::new();
    let mut ends = vec![false; count];
    for wire in wires {
        match (wire.from, wire.to) {
            (End::Node { node: from, terminal: out }, End::Node { node: to, terminal: input }) => {
                let (Some(&a), Some(&b)) = (body.local.get(&from), body.local.get(&to)) else { continue };
                if b > a
                    && pair(a).is_some_and(|(_, output)| output == out)
                    && pair(b).is_some_and(|(entry, _)| entry == input)
                    && let Some(list) = next.get_mut(a)
                {
                    list.push(b);
                }
            }
            (End::Left(left), End::Node { node, terminal }) if Some(left) == frame.pair.0 => {
                if let Some(&local) = body.local.get(&node)
                    && pair(local).is_some_and(|(entry, _)| entry == terminal)
                {
                    starts.push(local);
                }
            }
            (End::Node { node, terminal }, End::Right(right)) if Some(right) == frame.pair.1 => {
                if let Some(&local) = body.local.get(&node)
                    && pair(local).is_some_and(|(_, output)| output == terminal)
                    && let Some(end) = ends.get_mut(local)
                {
                    *end = true;
                }
            }
            _ => {}
        }
    }
    if starts.is_empty() {
        // No error enters: the first node, in the order, whose error input is not wired. One whose error output is not wired
        // either (`t0, _ = time.now()`) is on no chain, and starts one only when there is no other.
        let mut wired = vec![(false, false); count];
        for wire in wires {
            if let End::Node { node, terminal } = wire.to
                && let Some(&local) = body.local.get(&node)
                && pair(local).is_some_and(|(entry, _)| entry == terminal)
                && let Some((entry, _)) = wired.get_mut(local)
            {
                *entry = true;
            }
            if let End::Node { node, terminal } = wire.from
                && let Some(&local) = body.local.get(&node)
                && pair(local).is_some_and(|(_, output)| output == terminal)
                && let Some((_, output)) = wired.get_mut(local)
            {
                *output = true;
            }
        }
        let first = |with_output: bool| (0..count).find(|&local| pair(local).is_some() && wired.get(local) == Some(&(false, with_output)));
        starts.extend(first(true).or_else(|| first(false)));
    }
    // From the last: the length of the best chain from each node, whether it reaches the end, and what follows.
    let mut best: Vec<(usize, bool, Option<usize>)> = vec![(0, false, None); count];
    for local in (0..count).rev() {
        if pair(local).is_none() {
            continue;
        }
        let mut found = (1, ends.get(local).copied().unwrap_or(false), None);
        for &after in next.get(local).into_iter().flatten() {
            let Some(&(length, reaches, _)) = best.get(after) else { continue };
            let better = (length + 1, reaches) > (found.0, found.1)
                || ((length + 1, reaches) == (found.0, found.1) && found.2.is_some_and(|other| after < other));
            if better {
                found = (length + 1, reaches, Some(after));
            }
        }
        if let Some(slot) = best.get_mut(local) {
            *slot = found;
        }
    }
    let mut start: Option<usize> = None;
    for &candidate in &starts {
        let Some(&(length, reaches, _)) = best.get(candidate) else { continue };
        let better = match start.and_then(|start| best.get(start).map(|found| (start, found))) {
            None => true,
            Some((start, &(other_length, other_reaches, _))) => {
                (length, reaches) > (other_length, other_reaches) || ((length, reaches) == (other_length, other_reaches) && candidate < start)
            }
        };
        if better {
            start = Some(candidate);
        }
    }
    let mut chain = Vec::new();
    let mut current = start;
    while let Some(local) = current {
        chain.push(local);
        current = best.get(local).and_then(|found| found.2);
    }
    chain
}

/// The rank of each node in its column, from the bottom: the node of the chain first.
fn ranks(members: &[Vec<usize>], chain_of: &[Option<(usize, i64)>]) -> HashMap<usize, u32> {
    let mut ranks = HashMap::new();
    for (column, list) in members.iter().enumerate() {
        let on_chain = chain_of.get(column).copied().flatten();
        if let Some((local, _)) = on_chain {
            ranks.insert(local, 0);
        }
        let first = u32::from(on_chain.is_some());
        for (rank, &local) in list.iter().enumerate() {
            ranks.insert(local, first + rank as u32);
        }
    }
    ranks
}

/// How far above or below a pill a wire of another value goes past it, from the middle of the pill: 8 from it, on the grid of 8.
fn beside_pill() -> i64 {
    size::up(style::pill_height() / 2 + style::wire_gap())
}

/// Between two terminals of one list, one above the other: more when a wire goes past the pill of the upper one `under` it, or past that of the
/// lower one `over` it, so that it keeps 8 from what stands at the height of the other, and from the wire past the pill there.
fn slots_apart(under: bool, over: bool) -> i64 {
    let room = match (under, over) {
        (false, false) => 0,
        (true, true) => 2 * beside_pill() + style::wire_gap(),
        _ => 2 * beside_pill(),
    };
    style::slot().max(room)
}

/// The heights of the terminals of one list, from the top: each where it prefers, at least as far below the one before as `gaps` says of
/// the two, a pinned one on the axis, none lower than its cap.
pub(crate) fn resolve(prefer: &[Option<i64>], pinned: &[bool], caps: &[Option<i64>], gaps: &[i64]) -> Vec<i64> {
    let count = prefer.len();
    let gap = |above: usize| gaps.get(above).copied().unwrap_or_else(style::slot);
    // What has no preference goes after the one before it, or before the one after: the nearest known on each side,
    // found in one pass each way.
    let mut before: Vec<Option<(usize, i64)>> = vec![None; count];
    let mut last = None;
    for (index, slot) in before.iter_mut().enumerate() {
        *slot = last;
        if let Some(y) = prefer.get(index).copied().flatten() {
            last = Some((index, y));
        }
    }
    let mut after: Vec<Option<(usize, i64)>> = vec![None; count];
    let mut next = None;
    for (index, slot) in after.iter_mut().enumerate().rev() {
        *slot = next;
        if let Some(y) = prefer.get(index).copied().flatten() {
            next = Some((index, y));
        }
    }
    let mut wanted: Vec<i64> = vec![0; count];
    for (index, slot) in wanted.iter_mut().enumerate() {
        if pinned.get(index).copied().unwrap_or(false) {
            *slot = 0;
            continue;
        }
        *slot = match prefer.get(index).copied().flatten() {
            Some(y) => y,
            None => match (before.get(index).copied().flatten(), after.get(index).copied().flatten()) {
                (Some((at, y)), _) => y + (index - at) as i64 * style::slot(),
                (None, Some((at, y))) => y - (at - index) as i64 * style::slot(),
                (None, None) => -((count - 1 - index) as i64) * style::slot(),
            },
        };
    }
    // Down, then up: a pinned one never moves, and pushes those above it.
    let mut heights = wanted;
    for index in 1..count {
        let before = heights.get(index - 1).copied().unwrap_or(0);
        if let Some(y) = heights.get_mut(index)
            && !pinned.get(index).copied().unwrap_or(false)
        {
            *y = (*y).max(before + gap(index - 1));
        }
    }
    // None lower than its cap: those above it go up with it.
    for (y, cap) in heights.iter_mut().zip(caps) {
        if let Some(cap) = cap {
            *y = (*y).min(*cap);
        }
    }
    for index in (0..count.saturating_sub(1)).rev() {
        let after = heights.get(index + 1).copied().unwrap_or(0);
        if let Some(y) = heights.get_mut(index) {
            *y = (*y).min(after - gap(index));
        }
    }
    heights
}

/// The nodes that the `layout` section places keep their place. A node of the chain that one off the chain covers slides
/// right with its column and those after it (`slide_chain`), then each node that the section does not place goes right of
/// what feeds it (`right_of_sources`). A node off the chain that would cover another node then moves up above that node,
/// and the nodes stacked above it move up as far as needed (`move_up`, notation 2.1): first the nodes that did not go
/// right, out of the way of the placed nodes and of the chain; then the nodes that went right, out of the way of all the
/// others. What the frame of a structure grows upward (`Sized::over`) counts as part of that structure: the stacking counts
/// it already (#315), and `move_up` keeps the nodes of a column above it when a placed node moves the column. The frame
/// that holds the nodes grows upward to hold them (spec 11).
fn keep_placed(
    body: &Body<'_>,
    placed: &mut [(usize, NodeAt)],
    members: &[Vec<usize>],
    chain_of: &[Option<(usize, i64)>],
    columns: &[usize],
    (wires, incoming): (&[crate::graph::Wire], &[Vec<usize>]),
    plan: &route::Plan,
) {
    let entry = |local: usize| body.nodes.get(local).and_then(|&node| body.graph.nodes.get(node)).and_then(|node| node.at);
    let is_fixed: Vec<bool> = (0..placed.len()).map(|local| entry(local).is_some()).collect();
    let fixed: Vec<usize> = (0..placed.len()).filter(|&local| entry(local).is_some()).collect();
    let risen = body.sized.iter().any(|sized| sized.over > 0);
    if fixed.is_empty() && !risen {
        return;
    }
    for &local in &fixed {
        if let (Some((_, slot)), Some((x, y))) = (placed.get_mut(local), entry(local)) {
            // Its corner; what its frame grows to the left stands before it (`Sized::back`).
            slot.x = x - body.sized.get(local).map_or(0, |sized| sized.back);
            slot.y = y;
        }
    }
    slide_chain(body, placed, &is_fixed, &fixed, chain_of, columns);
    let went_right = right_of_sources(body, placed, &is_fixed, chain_of, columns, (wires, incoming), plan);
    let is = |flags: &[bool], local: usize| flags.get(local).copied().unwrap_or(false);
    let stayed: Vec<Vec<usize>> =
        members.iter().map(|list| list.iter().copied().filter(|&local| !is(&is_fixed, local) && !is(&went_right, local)).collect()).collect();
    let chain = chain_of.iter().flatten().map(|&(local, _)| local).filter(|&local| !is(&is_fixed, local));
    let standing: Vec<usize> = fixed.iter().copied().chain(chain).collect();
    move_up(body, placed, &stayed, &standing);
    // Those that went right to one place across make one stack, whatever their columns, the lowest first.
    let mut right: Vec<usize> = members.iter().flatten().copied().filter(|&local| is(&went_right, local)).collect();
    right.sort_by_key(|&local| placed.get(local).map(|(_, at)| (at.x, Reverse(at.y + body.reach_down(local)))));
    let across = |local: usize| placed.get(local).map(|(_, at)| at.x);
    let stacks: Vec<Vec<usize>> = right.chunk_by(|&one, &other| across(one) == across(other)).map(<[usize]>::to_vec).collect();
    let standing: Vec<usize> = (0..placed.len()).filter(|&local| !is(&went_right, local)).collect();
    move_up(body, placed, &stacks, &standing);
}

/// Moves right each free node, one that the file does not place, that has too little room after the nodes that feed it,
/// until the channel of the automatic placement before its column fits between them, on the grid of 8 of its frame; a free
/// node with that room stays (notation 2.1, "A partial `layout` section", #881). Column by column, so that the readers of a
/// node that went right go right in turn. A free node of the chain goes on past the placed nodes that cover it there, by
/// the narrowest channel, but stops the narrowest channel before the next node of the chain that the file places, with room
/// for the free nodes of the chain between the two, so that the chain never runs backward. Says which nodes off the chain
/// went right.
fn right_of_sources(
    body: &Body<'_>,
    placed: &mut [(usize, NodeAt)],
    is_fixed: &[bool],
    chain_of: &[Option<(usize, i64)>],
    columns: &[usize],
    (wires, incoming): (&[crate::graph::Wire], &[Vec<usize>]),
    plan: &route::Plan,
) -> Vec<bool> {
    let fixed = |local: usize| is_fixed.get(local).copied().unwrap_or(true);
    let channel = |column: usize| plan.channel(column + 1);
    // `furthest`: how far right each free node of the chain may stand, worked out from the last node of the chain back to
    // the first. `wall`: how far right the node of the chain that comes next in that walk may reach. `highest` and `lowest`:
    // what the free nodes of the chain reach, up and down.
    let mut furthest: Vec<Option<i64>> = vec![None; placed.len()];
    let mut wall: Option<i64> = None;
    let (mut highest, mut lowest) = (i64::MAX, i64::MIN);
    for (column, on_chain) in chain_of.iter().enumerate().rev() {
        let Some((local, _)) = *on_chain else { continue };
        let (Some((left, right, top, bottom)), Some((_, at))) = (reach_of(body, local, placed), placed.get(local)) else { continue };
        if fixed(local) {
            wall = Some(left - style::min_channel());
            continue;
        }
        let last = wall.map(|wall| wall - (right - at.x)).map(|last| last - last.rem_euclid(style::grid()));
        wall = last.map(|last| last - (at.x - left) - channel(column));
        if let Some(slot) = furthest.get_mut(local) {
            *slot = Some(last.unwrap_or(i64::MAX));
        }
        (highest, lowest) = (highest.min(top), lowest.max(bottom));
    }
    // The placed nodes that can cover a free node of the chain, by their left; `reached` holds, for each, the furthest right
    // that it and the placed nodes before it reach. A search in `reached` finds the first placed node that can cover a node
    // of the chain, and the walk from there ends at the right of that node of the chain. The filter by height (`highest`,
    // `lowest`) only saves work: `end_of_cover` compares the heights again, with those of the node of the chain itself.
    let mut by_left: Vec<(i64, i64, i64, i64)> = (0..placed.len())
        .filter(|&local| fixed(local))
        .filter_map(|local| reach_of(body, local, placed))
        .filter(|&(_, _, top, bottom)| top < lowest && highest < bottom)
        .collect();
    by_left.sort_unstable();
    let mut most = i64::MIN;
    let mut reached: Vec<i64> = Vec::with_capacity(by_left.len());
    for &(_, right, _, _) in &by_left {
        most = most.max(right);
        reached.push(most);
    }
    // Where the placed nodes that cover this reach end on the right.
    let end_of_cover = |(x0, x1, y0, y1): (i64, i64, i64, i64)| {
        let first = reached.partition_point(|&right| right <= x0);
        let near = by_left.iter().skip(first).take_while(|&&(left, ..)| left < x1);
        near.filter(|&&(_, right, top, bottom)| right > x0 && top < y1 && y0 < bottom).map(|&(_, right, _, _)| right).max()
    };
    let mut order: Vec<usize> = (0..placed.len()).filter(|&local| !fixed(local)).collect();
    order.sort_by_key(|&local| columns.get(local).copied());
    let mut went_right = vec![false; placed.len()];
    for local in order {
        let (Some(&column), Some((left, right, top, bottom))) = (columns.get(local), reach_of(body, local, placed)) else { continue };
        // Only what stands in a column before: a body that cannot be ordered goes one way too.
        let feeding = incoming
            .get(local)
            .into_iter()
            .flatten()
            .filter_map(|&wire| body.local_of(&wires.get(wire)?.from))
            .filter(|&source| columns.get(source).is_some_and(|&before| before < column))
            .filter_map(|source| reach_of(body, source, placed))
            .map(|(_, end, _, _)| end)
            .max();
        let (Some(end), Some((_, at))) = (feeding, placed.get_mut(local)) else { continue };
        let (before, after) = (at.x - left, right - at.x);
        let mut x = size::up(end + channel(column) + before);
        if x <= at.x {
            continue;
        }
        if let Some(last) = furthest.get(local).copied().flatten() {
            while x < last
                && let Some(end) = end_of_cover((x - before, x + after, top, bottom))
            {
                x = size::up(end + style::min_channel() + before);
            }
            // Never back.
            at.x = at.x.max(x.min(last));
        } else {
            at.x = x;
            if let Some(flag) = went_right.get_mut(local) {
                *flag = true;
            }
        }
    }
    went_right
}

/// Moves the nodes of each stack of `stacks`, given from the lowest, up out of the way of the nodes of `standing`, and of
/// the stacks further left, as far as needed: a node that covers one of them goes `place.stack` above it, and those above
/// it in its stack give way in turn. Across, from the left: the nodes that reach into each stack, found in one sweep, so
/// that the work follows the overlaps rather than the stacks times the nodes.
fn move_up(body: &Body<'_>, placed: &mut [(usize, NodeAt)], stacks: &[Vec<usize>], standing: &[usize]) {
    let mut spans: Vec<(i64, i64, usize)> = stacks
        .iter()
        .enumerate()
        .filter_map(|(stack, list)| {
            let reach = list.iter().filter_map(|&local| reach_of(body, local, placed));
            let (left, right) = reach.fold((i64::MAX, i64::MIN), |(left, right), (x0, x1, _, _)| (left.min(x0), right.max(x1)));
            (left < right).then_some((left, right, stack))
        })
        .collect();
    spans.sort_unstable();
    let mut by_left: Vec<(i64, i64, i64, i64)> = standing.iter().filter_map(|&local| reach_of(body, local, placed)).collect();
    by_left.sort_unstable();
    // `after`: the nodes of `standing` that start right of the left of the stack. `reaching`: the nodes of `standing` that
    // start before the stack and reach past its left, and the nodes of the stacks already moved.
    let mut after = by_left.as_slice();
    let mut reaching: BinaryHeap<Reverse<(i64, i64, i64, i64)>> = BinaryHeap::new();
    for (left, right, stack) in spans {
        let Some(list) = stacks.get(stack) else { continue };
        while let Some((&(x0, x1, y0, y1), rest)) = after.split_first() {
            if x0 > left {
                break;
            }
            reaching.push(Reverse((x1, x0, y0, y1)));
            after = rest;
        }
        while reaching.peek().is_some_and(|Reverse((x1, ..))| *x1 <= left) {
            reaching.pop();
        }
        // The nodes in the way of this stack, the lowest first.
        let before = reaching.iter().map(|&Reverse((_, x0, y0, y1))| (x0, y0, y1)).filter(|&(x0, _, _)| x0 < right);
        let inside = after.iter().map(|&(x0, _, y0, y1)| (x0, y0, y1)).take_while(|&(x0, _, _)| x0 < right);
        let mut obstacles: Vec<(i64, i64)> = before.chain(inside).map(|(_, y0, y1)| (y0 - style::stack(), y1 + style::stack())).collect();
        obstacles.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.cmp(&a.0)));
        let mut next = 0;
        let mut limit = i64::MAX;
        for &local in list {
            let (Some(sized), Some(at)) = (body.sized.get(local), placed.get(local).map(|slot| slot.1)) else { continue };
            // Its label below it counts, as its label above does (notation 3.2).
            let mut bottom = (at.y + sized.height + sized.below).min(limit);
            while let Some(&(top_of, bottom_of)) = obstacles.get(next) {
                let top = bottom - sized.below - sized.height - sized.reach_up();
                if top_of >= bottom {
                    // Below: never in the way again, since what follows is higher.
                    next += 1;
                } else if bottom_of > top {
                    bottom = top_of;
                    next += 1;
                } else {
                    break;
                }
            }
            let y = bottom - sized.below - sized.height;
            if let Some(slot) = placed.get_mut(local) {
                slot.1.y = y;
            }
            limit = y - sized.reach_up() - style::stack();
            if let Some((x0, x1, y0, y1)) = reach_of(body, local, placed) {
                reaching.push(Reverse((x1, x0, y0, y1)));
            }
        }
    }
}

/// What a node reaches where it stands: left, right, top and bottom, its pills, its label and what the frame of a
/// structure grows upward included.
fn reach_of(body: &Body<'_>, local: usize, placed: &[(usize, NodeAt)]) -> Option<(i64, i64, i64, i64)> {
    let sized = body.sized.get(local)?;
    let at = placed.get(local)?.1;
    Some((at.x - sized.left, at.x + sized.width + sized.right, at.y - sized.reach_up(), at.y + sized.height + sized.below))
}

/// A node of the chain that the file does not place, and that a node it places off the chain covers, slides right along
/// the axis, and every column after its own by as much, until its left reach is the narrowest channel past what the
/// placed node reaches on the right, on the grid of 8 of its frame: the chain stays straight, and the placed node does
/// not move (notation 2.1, "A partial `layout` section", #316). It stops the narrowest channel before the next node of
/// the chain that the file places, on the grid, so that the chain never runs backward, even if the placed node still
/// covers it then (`LC7006`). The columns from the left, each placed node looked at while it reaches across the node of
/// the chain, so that the work follows the overlaps.
fn slide_chain(
    body: &Body<'_>,
    placed: &mut [(usize, NodeAt)],
    is_fixed: &[bool],
    fixed: &[usize],
    chain_of: &[Option<(usize, i64)>],
    columns: &[usize],
) {
    // A node of the chain that the file places pushes nothing: it is the wall the nodes before it stop at.
    let mut on_axis = vec![false; placed.len()];
    for &(local, _) in chain_of.iter().flatten() {
        if let Some(flag) = on_axis.get_mut(local) {
            *flag = true;
        }
    }
    // For each column, the left reach of the next node of the chain that the file places, in a column after it.
    let mut walls = vec![i64::MAX; chain_of.len()];
    let mut wall = i64::MAX;
    for (column, on_chain) in chain_of.iter().enumerate().rev() {
        if let Some(slot) = walls.get_mut(column) {
            *slot = wall;
        }
        if let Some((local, _)) = *on_chain
            && columns.get(local) == Some(&column)
            && is_fixed.get(local).copied().unwrap_or(false)
            && let Some((left, ..)) = reach_of(body, local, placed)
        {
            wall = left;
        }
    }
    // For each column, the right reach of the last free node of the chain between it and the wall: that node stops the
    // narrowest channel before the wall, and every free node before it slides by the same amount (notation 2.1, "A
    // partial `layout` section"). With no free node between, the node itself is the last one.
    let mut last_free_right = vec![None; chain_of.len()];
    let mut last_free = None;
    for (column, on_chain) in chain_of.iter().enumerate().rev() {
        if let Some(slot) = last_free_right.get_mut(column) {
            *slot = last_free;
        }
        if let Some((local, _)) = *on_chain
            && columns.get(local) == Some(&column)
        {
            if is_fixed.get(local).copied().unwrap_or(false) {
                last_free = None;
            } else if last_free.is_none()
                && let Some((_, right, ..)) = reach_of(body, local, placed)
            {
                last_free = Some(right);
            }
        }
    }
    let mut by_left: Vec<(i64, i64, i64, i64)> =
        fixed.iter().filter(|&&local| !on_axis.get(local).copied().unwrap_or(false)).filter_map(|&local| reach_of(body, local, placed)).collect();
    by_left.sort_unstable();
    let mut waiting = by_left.into_iter().peekable();
    let mut reaching: BinaryHeap<Reverse<(i64, i64, i64)>> = BinaryHeap::new();
    // How far each column slides: what the nodes of the chain up to it and in it slid.
    let mut slides = vec![0i64; chain_of.len()];
    let mut offset = 0i64;
    for (column, on_chain) in chain_of.iter().enumerate() {
        if let Some((local, _)) = *on_chain
            && columns.get(local) == Some(&column)
            && !is_fixed.get(local).copied().unwrap_or(true)
        {
            while let Some((x0, x1, y0, y1)) = reach_of(body, local, placed) {
                let (x0, x1) = (x0 + offset, x1 + offset);
                while let Some(&(left, right, top, bottom)) = waiting.peek() {
                    if left >= x1 {
                        break;
                    }
                    reaching.push(Reverse((right, top, bottom)));
                    waiting.next();
                }
                while reaching.peek().is_some_and(|Reverse((right, _, _))| *right <= x0) {
                    reaching.pop();
                }
                let need = reaching
                    .iter()
                    .filter(|Reverse((_, top, bottom))| *top < y1 && y0 < *bottom)
                    .map(|Reverse((right, _, _))| right + style::min_channel() - x0)
                    .max();
                let Some(need) = need else { break };
                // As far as the wall lets it, down to the grid, and never back.
                let last_right = last_free_right.get(column).copied().flatten().map(|right| right.saturating_add(offset)).unwrap_or(x1);
                let room = walls.get(column).copied().unwrap_or(i64::MAX).saturating_sub(style::min_channel()).saturating_sub(last_right);
                let step = size::up(need).min(room - room.rem_euclid(style::grid()));
                if step <= 0 {
                    break;
                }
                offset += step;
                if step < size::up(need) {
                    break;
                }
            }
        }
        if let Some(slide) = slides.get_mut(column) {
            *slide = offset;
        }
    }
    if offset == 0 {
        return;
    }
    for (local, (_, at)) in placed.iter_mut().enumerate() {
        if !is_fixed.get(local).copied().unwrap_or(true)
            && let Some(slide) = columns.get(local).and_then(|&column| slides.get(column))
        {
            at.x += slide;
        }
    }
}

/// How many nodes placed by the file a node is compared with, the nearest above it first, when it looks for one that it
/// covers *(proposed)*: the work stays linear when thousands of placed nodes share a column.
const OVERLAP_LOOKS: usize = 64;

/// The nodes that the `layout` section places and whose blocks overlap, in one body (`LC7005`, notation 2.1): each node
/// that overlaps one before it in the sweep, from the left then from the top, once, with the nearest above it of those
/// it overlaps, as the pair (that one, the node). Touching edges are not an overlap.
pub fn overlaps(graph: &Graph<'_>, sized: &[Sized], placement: &Placement) -> Vec<(usize, usize)> {
    covering(graph, sized, placement, false)
}

/// The nodes that the file does not place and that a node it places still covers, block over block, in one body
/// (`LC7006`, notation 2.1): a node of the chain that a node of the chain placed by the file stops before it can slide
/// out of the way. Each such node once, with the first placed node over it in the sweep from the left, as the pair (that
/// one, the node). Touching edges are not an overlap.
pub fn held_under(graph: &Graph<'_>, sized: &[Sized], placement: &Placement) -> Vec<(usize, usize)> {
    covering(graph, sized, placement, true)
}

/// The sweep of [`overlaps`] and [`held_under`]: with `free`, every node enters it, and only a node that the file places
/// over one that it does not place is found; without, only the nodes that the file places enter.
fn covering(graph: &Graph<'_>, sized: &[Sized], placement: &Placement, free: bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for body in &graph.bodies {
        let mut blocks: Vec<(i64, i64, i64, i64, usize, bool)> = body
            .nodes
            .iter()
            .filter_map(|&node| {
                let fixed = graph.nodes.get(node)?.at.is_some();
                if !fixed && !free {
                    return None;
                }
                let at = placement.nodes.get(node).copied().flatten()?;
                let block = sized.get(node)?;
                // What the frame of a structure grows upward is part of its box (`Sized::over`).
                (block.width > 0 && block.height > 0).then_some((at.x, at.y - block.over, at.x + block.width, at.y + block.height, node, fixed))
            })
            .collect();
        if blocks.len() < 2 {
            continue;
        }
        blocks.sort_unstable();
        // Those that reach past the left edge of the next one, by their top, and when they end on the right.
        let mut active: BTreeMap<(i64, usize), (i64, bool)> = BTreeMap::new();
        let mut ending: BinaryHeap<Reverse<(i64, i64, usize)>> = BinaryHeap::new();
        for (x0, y0, x1, y1, node, fixed) in blocks {
            while let Some(&Reverse((end, top, other))) = ending.peek() {
                if end > x0 {
                    break;
                }
                active.remove(&(top, other));
                ending.pop();
            }
            let mut covered = active
                .range(..(y1, 0))
                .rev()
                .take(OVERLAP_LOOKS)
                .filter(|&(_, &(bottom, other_fixed))| bottom > y0 && (!free || other_fixed != fixed))
                .map(|(&(_, other), _)| if fixed && free { (node, other) } else { (other, node) });
            if free && fixed {
                // A node that the file places, met after the free nodes under it: each of them.
                found.extend(covered);
            } else if let Some(pair) = covered.next() {
                found.push(pair);
            }
            active.insert((y0, node), (y1, fixed));
            ending.push(Reverse((x1, y0, node)));
        }
    }
    if free {
        // Each free node once, with the first placed node found over it.
        let mut seen = std::collections::HashSet::new();
        found.retain(|&(_, node)| seen.insert(node));
    }
    found
}
