//! The rules of routing (`docs/visual-notation.md`, 2.2), checked on a drawing by a checker of their own, not by
//! comparing with an output (`docs/architecture.md`, 11.6). It reads only the shapes of the drawing:
//!
//! - no wire crosses a node, a label, a pill, a band or a wire name of its body, but its own pill and its own name, the
//!   pill and the name of another value on the way they share into one terminal, and the name of the terminal of a frame that it
//!   leaves or reaches, which lies over it on a ground (notation 5);
//! - parallel wires of two values keep 8 units apart: no two share a segment, but the last one of two values that reach
//!   the same terminal;
//! - nothing but error wires below the main chain of a body, which no other wire crosses, but the way of a wire into a
//!   terminal of the bottom side of a block: down before the block, along its lane under it, up into the terminal.
//!
//! A body whose file places a node is checked only for the rules that still hold there, by `crossings`: no wire crosses
//! a node (notation 2.2) or its label (3.2); the other rules hold only as far as they can (2.1), and `faults` leaves the
//! body out. A wire
//! that the file gives waypoints is not checked. The titles and the names of the terminals of the frames count as labels.

use labcraft_diagram::{Drawing, Group, Shape};
use labcraft_types::text::{ASCENT, CAP_HEIGHT, DESCENT, scale};

/// Between parallel wires (notation 2.2).
const PARALLEL: i64 = 800;
/// How far a wire may run into the box of the node it reaches: a terminal is on the edge of its node (notation 3.2), and
/// a terminal is 10 across.
const TERMINAL: i64 = 600;
/// How far above or below its terminal a wire goes past the pill of another one there (notation 2.2).
const PAST_A_PILL: i64 = 1600;

#[derive(Clone, Copy, Debug)]
struct Segment {
    a: (i64, i64),
    b: (i64, i64),
    net: usize,
    /// The terminal it reaches, for the last segment of a wire.
    reaches: Option<(i64, i64)>,
    /// Whether it is the first or the last segment of its wire: the one that may run under the name of a terminal of a
    /// frame.
    end: bool,
    /// Whether it is on the way into a terminal of the bottom side of a block, which is reached from below: the last
    /// three segments of such a wire.
    under: bool,
}

/// A box, its edges excluded.
#[derive(Clone, Copy, Debug)]
struct Box {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    /// The net it belongs to: a pill or a name of a wire.
    net: Option<usize>,
    what: &'static str,
    /// A text of the label of a terminal of a frame: the span of the ground of that label, which the wire of that
    /// terminal, and no other, runs along from the terminal, under the label.
    grounded: Option<(i64, i64)>,
    /// Whether a wire on its edge crosses it too: the block of a node.
    edges: bool,
}

impl Segment {
    fn horizontal(&self) -> bool {
        self.a.1 == self.b.1
    }

    fn crosses(&self, area: &Box) -> bool {
        let (x0, x1) = (self.a.0.min(self.b.0), self.a.0.max(self.b.0));
        let (y0, y1) = (self.a.1.min(self.b.1), self.a.1.max(self.b.1));
        if area.edges {
            return x0 <= area.x1 && x1 >= area.x0 && y0 <= area.y1 && y1 >= area.y0;
        }
        x0 < area.x1 && x1 > area.x0 && y0 < area.y1 && y1 > area.y0
    }
}

/// What the rules find wrong in a drawing, each said once.
pub fn faults(drawing: &Drawing) -> Vec<String> {
    let mut found = Vec::new();
    let bodies = drawing.bodies.len();
    // The texts of the frames, each with the bodies whose wires must keep from it: the function's, for every body; those
    // of a structure inside its block, for the bodies it holds; those of an arm, for its body. A plain node's texts are
    // kept from the wires of its body by its boxes. A wire of another body meets a text only where the positions of the
    // file make two nodes overlap, and what the file writes wins (notation 2.1).
    let mut frames: Vec<(Box, Option<Vec<usize>>)> = Vec::new();
    // `terminals`: the names of the terminals of a frame, their units and the texts of their pills, which the wire of
    // each terminal runs under.
    let mut texts = |shapes: &[Shape], inside: Option<&labcraft_diagram::Placed>, owners: Option<Vec<usize>>, terminals: bool| {
        // The ground of each label, its span across and its height: its unit and the text of its pill go with it.
        let grounds: Vec<((i64, i64), (i64, i64))> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { ground: Some(ground), .. } => Some(((ground.y, ground.y + ground.height), (ground.x, ground.x + ground.width))),
                _ => None,
            })
            .collect();
        for shape in shapes {
            if let Shape::Text { x, y, size, width, .. } = shape {
                let mut area = text_box(*x, *y, *size, *width, None, "a label of a frame");
                // On its line, the nearest ground: an input and an output of a frame can share a line.
                let distance = |(x0, x1): (i64, i64)| (x0 - area.x1).max(area.x0 - x1).max(0);
                let middle = (area.y0 + area.y1) / 2;
                area.grounded = if terminals {
                    grounds.iter().filter(|((y0, y1), _)| (*y0..=*y1).contains(&middle)).map(|&(_, span)| span).min_by_key(|&span| distance(span))
                } else {
                    None
                };
                if inside.is_none_or(|placed| {
                    area.x0 >= placed.x && area.x1 <= placed.x + placed.width && area.y0 >= placed.y && area.y1 <= placed.y + placed.height
                }) {
                    frames.push((area, owners.clone()));
                }
            }
        }
    };
    texts(&drawing.loose, None, None, false);
    let mut nodes = drawing.placed.iter();
    // The arms that follow a structure, in the order of the bodies it holds.
    let mut arms: std::vec::IntoIter<usize> = Vec::new().into_iter();
    for group in &drawing.groups {
        match (&group.wire, &group.arm) {
            (Some(_), _) => {}
            (None, Some(_)) => {
                let owner = arms.next();
                texts(&group.shapes, None, Some(owner.into_iter().collect()), false);
            }
            // The terminals of a frame and their names, over its wires: those of the function for every body, those of
            // a structure for the bodies it holds.
            (None, None) if group.terminals.is_some() => {
                let structure = group.placed.and_then(|placed| drawing.placed.get(placed));
                texts(&group.shapes, structure, structure.map(|placed| placed.holds.clone()), true);
            }
            (None, None) => {
                if let Some(placed) = nodes.next()
                    && !placed.holds.is_empty()
                {
                    texts(&group.shapes, Some(placed), Some(placed.holds.clone()), false);
                    arms = placed.holds.clone().into_iter();
                }
            }
        }
    }
    for body in 0..bodies {
        if drawing.bodies.get(body).is_none_or(|of| of.from_file) {
            continue;
        }
        let axis = drawing.bodies.get(body).and_then(|of| of.axis);
        let mut segments = Vec::new();
        let mut boxes = Vec::new();
        let mut errors = Vec::new();
        // The groups of the nodes come in the order of `placed`.
        let mut placed = drawing.placed.iter();
        for (net, group) in drawing.groups.iter().enumerate() {
            match &group.wire {
                Some(wire) if wire.body == body && !wire.via => {
                    errors.push((net, wire.error, wire.value.clone()));
                    for shape in &group.shapes {
                        match shape {
                            Shape::Wire { points, .. } => {
                                // Its ends stop short of the terminals they reach.
                                let last = points.len().saturating_sub(1);
                                // The way into its terminal: its last segment, and the one before when the last comes
                                // down onto a top edge (an `after:` of a compact block).
                                let end = points.last().copied();
                                let from_above = match points.len().checked_sub(2).and_then(|at| points.get(at)) {
                                    Some(&(x, y)) => end.is_some_and(|end| end.0 == x && end.1 > y),
                                    None => false,
                                };
                                let from_below = match points.len().checked_sub(2).and_then(|at| points.get(at)) {
                                    Some(&(x, y)) => end.is_some_and(|end| end.0 == x && end.1 < y && on_a_bottom_edge(drawing, body, end)),
                                    None => false,
                                };
                                // And the last three of a wire that goes past the pill of another one there: beside it, then
                                // to the height of the terminal, then into it.
                                let past_a_pill = points
                                    .last_chunk::<4>()
                                    .is_some_and(|&[a, b, c, d]| a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && (b.1 - c.1).abs() == PAST_A_PILL);
                                for (index, segment) in wire_segments(points, net).into_iter().enumerate() {
                                    let into = index + 1 == last || (from_above && index + 2 == last) || (past_a_pill && index + 3 >= last);
                                    let reaches = if into { end } else { None };
                                    segments.push(Segment { reaches, under: from_below && index + 3 >= last, ..segment });
                                }
                            }
                            Shape::Rect { x, y, width, height, .. } => boxes.push(Box {
                                x0: *x,
                                y0: *y,
                                x1: x + width,
                                y1: y + height,
                                net: Some(net),
                                what: "a pill",
                                grounded: None,
                                edges: false,
                            }),
                            Shape::Text { x, y, size, width, .. } => boxes.push(text_box(*x, *y, *size, *width, Some(net), "a wire name")),
                            _ => {}
                        }
                    }
                }
                Some(_) => {}
                None if !group.is_node() => {}
                None => {
                    if let Some(node) = placed.next()
                        && node.body == body
                    {
                        boxes.extend(node_boxes(node, group));
                        // The boxes of its constants, of whichever shape (notation 2.7).
                        let constants = drawing.ports.iter().filter(|port| port.placed == group.placed && !port.frame);
                        boxes.extend(constants.filter_map(|port| port.constant).map(|(x, y, width, height)| Box {
                            x0: x,
                            y0: y,
                            x1: x + width,
                            y1: y + height,
                            net: None,
                            what: "a constant",
                            grounded: None,
                            edges: false,
                        }));
                    }
                }
            }
        }
        let value = |net: usize| errors.iter().find(|(index, ..)| *index == net).map_or("?", |(_, _, value)| value.as_str());
        for segment in &segments {
            let theirs = frames.iter().filter(|(_, owners)| owners.as_ref().is_none_or(|owners| owners.contains(&body))).map(|(area, _)| area);
            for area in boxes.iter().chain(theirs) {
                // The first or last segment of a wire, level along the name of a terminal of a frame: its own.
                // It runs along the whole ground of that line, from within a terminal of its end: the wire of that
                // terminal.
                let (left, right) = (segment.a.0.min(segment.b.0), segment.a.0.max(segment.b.0));
                let under_its_name = area.grounded.is_some_and(|(x0, x1)| left <= x0 + TERMINAL && right >= x1 - TERMINAL)
                    && segment.end
                    && segment.a.1 == segment.b.1
                    && segment.a.1 > area.y0
                    && segment.a.1 < area.y1;
                // Two values that reach one terminal share the way into it (notation 2.2): what the one crosses there, its
                // own pill and its text, the other crosses too. Asked only of a crossing, which is rare.
                let on_a_shared_way = || {
                    area.net.is_some()
                        && segment.reaches.is_some()
                        && segments.iter().any(|other| Some(other.net) == area.net && other.reaches == segment.reaches && other.crosses(area))
                };
                if area.net != Some(segment.net) && !under_its_name && segment.crosses(area) && !on_a_shared_way() {
                    found.push(format!("{}: the wire `{}` crosses {}", drawing.function, value(segment.net), area.what));
                    break;
                }
            }
        }
        for (index, one) in segments.iter().enumerate() {
            for other in segments.iter().skip(index + 1) {
                if one.net != other.net && too_close(one, other) {
                    found.push(format!(
                        "{}: the wires `{}` and `{}` run closer than 8, {:?}-{:?} and {:?}-{:?}",
                        drawing.function,
                        value(one.net),
                        value(other.net),
                        one.a,
                        one.b,
                        other.a,
                        other.b
                    ));
                }
            }
        }
        if let Some(axis) = axis {
            for segment in &segments {
                let error = errors.iter().any(|(net, error, _)| *net == segment.net && *error);
                if !error && !segment.under && segment.a.1.max(segment.b.1) > axis {
                    found.push(format!("{}: the wire `{}` goes below the main chain", drawing.function, value(segment.net)));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// What the rules that hold where the file places a node find wrong in a drawing (notation 2.2, "Where the file places a
/// node": what the file writes wins over "8 units apart", never over "never crosses a node"; notation 3.2: a wire goes
/// round the label of a node as round its block, #685): in a body whose file places a node, a wire that crosses the block
/// or the label of a node of its body, their edges included, each said once.
///
/// A body of more than `most` wires, or of more than twice as many nodes, is left out: one with many to bring round its
/// nodes may go past the budget that bounds them all, and those left keep their first route (`docs/architecture.md`, 11.3).
///
/// Not a fault, each for its reason:
/// - a wire with waypoints, which goes where the file says (spec 11);
/// - a wire that has no way round: a block shuts in one of its terminals, or blocks that touch or overlap stand all the way
///   between the two (`Free`);
/// - a vertical segment on the edge of a block where others touch it all along the segment: 2.2 brings the verticals of a channel that has no room down
///   to that edge.
pub fn crossings(drawing: &Drawing, most: usize) -> Vec<String> {
    let mut found = Vec::new();
    for (body, of) in drawing.bodies.iter().enumerate() {
        if !of.from_file {
            continue;
        }
        let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.body == body);
        let blocks: Vec<Box> = drawing.placed.iter().filter(|node| node.body == body).map(block_box).collect();
        if wires.map(|wire| wire.readers.len()).sum::<usize>() > most || blocks.len() > most.saturating_mul(2) {
            continue;
        }
        // The blocks, then the labels of the nodes.
        let mut walls = blocks.clone();
        let in_body =
            |group: &&Group| group.is_node() && group.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|node| node.body == body);
        walls.extend(drawing.groups.iter().filter(in_body).filter_map(|group| {
            group.shapes.iter().find_map(|shape| match shape {
                Shape::Text { x, y, size, width, runs, .. } if runs.first().is_some_and(|run| run.text.starts_with('#')) => {
                    Some(line_box(*x, *y, *size, *width))
                }
                _ => None,
            })
        }));
        // On an edge of `block`, with blocks that touch it there beside all that it passes of it.
        let on_a_shared_edge = |segment: &Segment, block: &Box| {
            let x = segment.a.0;
            let mut down = segment.a.1.min(segment.b.1).max(block.y0);
            let end = segment.a.1.max(segment.b.1).min(block.y1);
            let mut beside: Vec<&Box> = blocks
                .iter()
                .filter(|other| (x == block.x0 && other.x1 == x) || (x == block.x1 && other.x0 == x))
                .filter(|other| other.y0 <= end && down <= other.y1)
                .collect();
            beside.sort_by_key(|other| other.y0);
            for other in &beside {
                if other.y0 <= down {
                    down = down.max(other.y1);
                }
            }
            !segment.horizontal() && !beside.is_empty() && end <= down
        };
        let crossed = |points: &[(i64, i64)]| {
            wire_segments(points, 0)
                .iter()
                .find_map(|segment| walls.iter().find(|wall| segment.crosses(wall) && !on_a_shared_edge(segment, wall)))
                .map(|wall| wall.what)
        };
        // The terminals of the frame, with their names.
        let labels: Vec<Box> = drawing
            .groups
            .iter()
            .filter(|group| group.terminals.is_some() && group.placed == of.owner)
            .flat_map(|group| &group.shapes)
            .filter_map(|shape| match shape {
                Shape::Text { x, y, size, width, .. } => Some(text_box(*x, *y, *size, *width, None, "a name")),
                Shape::Rect { x, y, width, height, .. } => {
                    Some(Box { x0: *x, y0: *y, x1: x + width, y1: y + height, ..text_box(0, 0, 900, 0, None, "a constant") })
                }
                _ => None,
            })
            .collect();
        let mut free: Option<Free> = None;
        for group in &drawing.groups {
            let Some(wire) = group.wire.as_ref().filter(|wire| wire.body == body && !wire.via) else { continue };
            for (_, points) in &wire.readers {
                let Some(what) = crossed(points) else { continue };
                let points = on_the_edges(drawing, body, points);
                let mouth = |from_source: bool| mouth(&points, from_source, &walls, &labels, of.frame);
                let (Some(from), Some(to)) = (mouth(true), mouth(false)) else { continue };
                if free.get_or_insert_with(|| Free::new(&walls, (of.frame.0, of.frame.0 + of.frame.2))).joined(from, to) {
                    found.push(format!("{}: the wire `{}` crosses {what}", drawing.function, wire.value));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// A wire of `body` with its ends on the edges that they belong to: the terminal of a square stands beside the edge of its structure
/// (notation 5), where [`mouth`] would take the block of another node over it for its own.
fn on_the_edges(drawing: &Drawing, body: usize, points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    // The structure whose square has a terminal there, outside for a wire beside it, inside for one that it holds.
    let structure_at = |at: (i64, i64)| {
        drawing.ports.iter().filter(|port| port.square.is_some() && (port.x, port.y) == at).find_map(|port| {
            let structure = drawing.placed.get(port.placed?)?;
            let here = if port.frame { structure.holds.contains(&body) } else { structure.body == body };
            here.then_some(structure)
        })
    };
    let mut points = points.to_vec();
    let last = points.len().saturating_sub(1);
    for (index, point) in points.iter_mut().enumerate() {
        if (index == 0 || index == last)
            && let Some(structure) = structure_at(*point)
        {
            let (left, right) = (structure.x, structure.x + structure.width);
            point.0 = if (point.0 - left).abs() < (point.0 - right).abs() { left } else { right };
        }
    }
    points
}

/// Where a wire can first turn after its source, or last before its reader (`from_source` false): past its name at a
/// terminal of a frame, just off its block at a node, and at a terminal off its default side (spec 11.2) at the end of the
/// way that the notation gives it round its own block. None when a block stands before there: no way leaves the terminal.
fn mouth(points: &[(i64, i64)], from_source: bool, blocks: &[Box], labels: &[Box], frame: (i64, i64, i64, i64)) -> Option<(i64, i64)> {
    let points: Vec<(i64, i64)> = if from_source { points.to_vec() } else { points.iter().rev().copied().collect() };
    let (&at, &next) = (points.first()?, points.get(1)?);
    // Out of a source to the right, into a reader from the left.
    let out = if from_source { 1 } else { -1 };
    let on_its_edge = |block: &&Box| {
        (at.0 - block.x0).min(block.x1 - at.0).min(at.1 - block.y0).min(block.y1 - at.1) >= -TERMINAL / 2
            && ((at.0 - block.x0).abs().min((block.x1 - at.0).abs()) <= TERMINAL || (at.1 - block.y0).abs().min((block.y1 - at.1).abs()) <= TERMINAL)
    };
    let edge = if from_source { frame.0 } else { frame.0 + frame.2 };
    let (own, way) = if at.0 == edge {
        // Past the texts and the box of its line, each near the one before.
        let mut end = at.0;
        loop {
            let further = labels
                .iter()
                .filter(|label| label.y0 <= at.1 && at.1 <= label.y1)
                .map(|label| if from_source { (label.x0, label.x1) } else { (label.x1, label.x0) })
                .filter(|&(near, far)| (near - end) * out <= 2 * PARALLEL && (far - end) * out > 0)
                .map(|(_, far)| far)
                .max_by_key(|far| far * out);
            match further {
                Some(far) => end = far,
                None => break,
            }
        }
        (None, vec![at, (end + out * PARALLEL / 2, at.1)])
    } else if let Some(own) = blocks.iter().find(on_its_edge) {
        let (side, past) = if from_source { (own.x1, own.x1 + 1) } else { (own.x0, own.x0 - 1) };
        if (at.0 - side).abs() <= TERMINAL && own.y0 < at.1 && at.1 < own.y1 {
            (Some(own), vec![at, (past, at.1)])
        } else {
            // Round its block: up or down to its lane, or out and to its lane; a source then goes on over its block.
            let corners = if at.1 == next.1 { 3 } else { 2 };
            let mut way = points.get(..corners)?.to_vec();
            if from_source {
                way.push((past, way.last()?.1));
            }
            (Some(own), way)
        }
    } else {
        // From a label.
        (None, vec![at, (at.0 + out, at.1)])
    };
    let blocked = way.windows(2).any(|pair| {
        let segment = Segment { a: pair[0], b: pair[1], net: 0, reaches: None, end: true, under: false };
        blocks.iter().any(|block| own.is_none_or(|own| !std::ptr::eq(own, block)) && segment.crosses(block))
    });
    if blocked { None } else { way.last().copied() }
}

/// What the blocks of a body leave free, in parts: two places of one part have a way between them that meets no block, not
/// even an edge. Worked out on the places that the edges of the blocks cut, each edge and each gap between two, not on the
/// lines of the router.
struct Free {
    xs: Vec<i64>,
    ys: Vec<i64>,
    /// The part of each place, row by row; none where a block stands.
    parts: Vec<Option<usize>>,
}

impl Free {
    /// `frame`: its left and right edges, which no way passes.
    fn new(blocks: &[Box], frame: (i64, i64)) -> Free {
        let sorted = |mut edges: Vec<i64>| {
            edges.sort_unstable();
            edges.dedup();
            edges
        };
        let xs = sorted(blocks.iter().flat_map(|block| [block.x0, block.x1]).chain([frame.0, frame.1]).collect());
        let ys = sorted(blocks.iter().flat_map(|block| [block.y0, block.y1]).collect());
        let place = Free::place;
        let (across, down) = (2 * xs.len() + 1, 2 * ys.len() + 1);
        let mut held = vec![false; across * down];
        for y in 0..down {
            held[y * across..=y * across + place(&xs, frame.0)].fill(true);
            held[y * across + place(&xs, frame.1)..(y + 1) * across].fill(true);
        }
        for block in blocks {
            for y in place(&ys, block.y0)..=place(&ys, block.y1) {
                held[y * across + place(&xs, block.x0)..=y * across + place(&xs, block.x1)].fill(true);
            }
        }
        // A gap of one hundredth holds no line.
        let closed = |edges: &[i64], place: usize| {
            place.is_multiple_of(2) && place > 0 && place / 2 < edges.len() && edges[place / 2] - edges[place / 2 - 1] < 2
        };
        for y in 0..down {
            for x in 0..across {
                held[y * across + x] |= closed(&xs, x) || closed(&ys, y);
            }
        }
        let mut parts = vec![None; across * down];
        for first in 0..parts.len() {
            let mut pending = vec![first];
            while let Some(at) = pending.pop() {
                if held[at] || parts[at].is_some() {
                    continue;
                }
                parts[at] = Some(first);
                let (x, y) = (at % across, at / across);
                pending.extend((x > 0).then(|| at - 1));
                pending.extend((x + 1 < across).then_some(at + 1));
                pending.extend((y > 0).then(|| at - across));
                pending.extend((y + 1 < down).then_some(at + across));
            }
        }
        Free { xs, ys, parts }
    }

    /// Place `2k + 1` is edge `k`, place `2k` the gap before it.
    fn place(edges: &[i64], at: i64) -> usize {
        edges.binary_search(&at).map_or_else(|gap| 2 * gap, |edge| 2 * edge + 1)
    }

    fn joined(&self, one: (i64, i64), other: (i64, i64)) -> bool {
        let part = |(x, y): (i64, i64)| self.parts[Free::place(&self.ys, y) * (2 * self.xs.len() + 1) + Free::place(&self.xs, x)];
        part(one).is_some() && part(one) == part(other)
    }
}

/// The block of a node, its edges included.
fn block_box(placed: &labcraft_diagram::Placed) -> Box {
    Box {
        x0: placed.x,
        y0: placed.y,
        x1: placed.x + placed.width,
        y1: placed.y + placed.height,
        net: None,
        what: "a node",
        grounded: None,
        edges: true,
    }
}

/// The segments of a wire of net `net`, its ends stopped short of the terminals they reach: none when its two terminals
/// touch and nothing is left between them.
fn wire_segments(points: &[(i64, i64)], net: usize) -> Vec<Segment> {
    let last = points.len().saturating_sub(1);
    points
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let (&a, &b) = (pair.first()?, pair.get(1)?);
            let a = if index == 0 { toward(a, b, TERMINAL) } else { a };
            let b = if index + 1 == last { toward(b, a, TERMINAL) } else { b };
            (last > 1 || a != b).then_some(Segment { a, b, net, reaches: None, end: index == 0 || index + 1 == last, under: false })
        })
        .collect()
}

/// Whether a point is on the bottom edge of a node of the body, where the terminals of its bottom side are.
fn on_a_bottom_edge(drawing: &Drawing, body: usize, (x, y): (i64, i64)) -> bool {
    drawing.placed.iter().any(|node| node.body == body && y == node.y + node.height && x > node.x && x < node.x + node.width)
}

/// `from` moved `by` toward `to`, no further than `to`.
fn toward(from: (i64, i64), to: (i64, i64), by: i64) -> (i64, i64) {
    let length = (to.0 - from.0).abs() + (to.1 - from.1).abs();
    let by = by.min(length);
    (from.0 + (to.0 - from.0).signum() * by, from.1 + (to.1 - from.1).signum() * by)
}

/// The line of the label of a node, its edges included, from the baseline of its text: as tall as a line of its size, its
/// capitals in the middle (notation 2.3).
fn line_box(x: i64, y: i64, size: u32, width: i64) -> Box {
    let height = scale(u64::from(ASCENT + DESCENT), size).unwrap_or(0);
    let middle = y - (scale(u64::from(CAP_HEIGHT), size).unwrap_or(0) + 1) / 2;
    Box { edges: true, ..text_box(x, middle - height / 2 + height, size, width, None, "a label") }
}

fn text_box(x: i64, y: i64, size: u32, width: i64, net: Option<usize>, what: &'static str) -> Box {
    let height = scale(u64::from(ASCENT + DESCENT), size).unwrap_or(0);
    Box { x0: x, y0: y - height, x1: x + width, y1: y, net, what, grounded: None, edges: false }
}

/// What a node of the body shows that no wire may cross: its block, its texts outside it (a label, a band), its pills
/// and its band. The frame of a structure is its block: what it holds is in other bodies.
fn node_boxes(placed: &labcraft_diagram::Placed, group: &Group) -> Vec<Box> {
    let mut boxes = vec![block_box(placed)];
    let inside =
        |x0: i64, y0: i64, x1: i64, y1: i64| x0 >= placed.x && x1 <= placed.x + placed.width && y0 >= placed.y && y1 <= placed.y + placed.height;
    for shape in &group.shapes {
        match shape {
            Shape::Text { x, y, size, width, .. } => {
                let area = text_box(*x, *y, *size, *width, None, "a label");
                if !inside(area.x0, area.y0, area.x1, area.y1) {
                    boxes.push(area);
                }
            }
            // A tag, a band, a badge: not a terminal, such as the square of a value that crosses an edge. The constants are given by their ports.
            Shape::Rect { x, y, width, height, paint, .. }
                if !inside(*x, *y, x + width, y + height)
                    && (matches!(paint.fill_token(), Some("pill.fill" | "band.fill" | "badge.fill"))
                        || matches!(paint.fill, Some(labcraft_diagram::Colour::Written(..)))) =>
            {
                boxes.push(Box { x0: *x, y0: *y, x1: x + width, y1: y + height, net: None, what: "a pill or a band", grounded: None, edges: false })
            }
            _ => {}
        }
    }
    boxes
}

/// Two segments of two values that run along each other closer than 8, or cross on one line.
fn too_close(one: &Segment, other: &Segment) -> bool {
    if one.horizontal() != other.horizontal() {
        return false;
    }
    // Two values that reach one terminal share their way into it: a value bound twice, which `check` refuses, or an input
    // that reads several values (notation 2.2).
    if one.reaches.is_some() && one.reaches == other.reaches {
        return false;
    }
    let span = |segment: &Segment| -> ((i64, i64), i64) {
        if segment.horizontal() {
            ((segment.a.0.min(segment.b.0), segment.a.0.max(segment.b.0)), segment.a.1)
        } else {
            ((segment.a.1.min(segment.b.1), segment.a.1.max(segment.b.1)), segment.a.0)
        }
    };
    let ((a0, a1), a) = span(one);
    let ((b0, b1), b) = span(other);
    (a - b).abs() < PARALLEL && a0 < b1 && b0 < a1
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use labcraft_check::{Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
    use labcraft_diagram::{DiagramLimits, Drawing, Drawn, Group, Shape, ViewState, draw};
    use labcraft_types::{Interner, Limits};

    struct Nothing;

    impl Libraries for Nothing {
        fn find(&self, _: &str, _: Origin) -> Found {
            Found::NotFound
        }
    }

    /// A library with a file that does not read: `check` types nothing, `t` is unknown, so no wire is an error and there
    /// is no axis. Found by the fuzzing: a jog took a height 4 from a value that crosses the channel straight.
    #[test]
    fn an_untyped_library_keeps_the_rules() {
        const FILES: [(&str, &str); 2] = [
            ("swap.lcf", include_str!("../routing-cases/swap_untyped.lcf")),
            (
                "broken.lcf",
                "labcraft 1

us
",
            ),
        ];
        let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
        for (shown, text) in FILES {
            root.files.push(SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Borrowed(text.as_bytes())) });
        }
        let mut names = Interner::new();
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        let mut faults = Vec::new();
        for index in 0..checked.files.len() {
            for standard_everywhere in [false, true] {
                let view = ViewState { standard_everywhere, ..ViewState::default() };
                if let Drawn::Drawing(drawing) = draw(&checked, index, &names, &view, &DiagramLimits::default()) {
                    faults.extend(super::faults(&drawing));
                }
            }
        }
        assert!(
            faults.is_empty(),
            "{}",
            faults.join(
                "
"
            )
        );
    }

    /// A call that reads the many outputs of another in the reverse order: a crossing of every value with every other in
    /// one channel, cycles everywhere, whose jogs find their heights far from the middle (found in review, at 90 values).
    #[test]
    fn many_values_read_in_reverse_keep_the_rules() {
        let count = 120;
        let params: Vec<String> = (0..count).map(|k| format!("x{k}: f64")).collect();
        let outputs: Vec<String> = (0..count).map(|k| format!("y{k}: f64")).collect();
        let body: String = (0..count)
            .map(|k| {
                format!(
                    "    y{k} = core.neg(x{k})
"
                )
            })
            .collect();
        let r = format!(
            "labcraft 1

use core

fn r({}) -> ({}) {{
{body}}}
",
            params.join(", "),
            outputs.join(", ")
        );
        let firsts: Vec<String> = (0..count).map(|k| format!("a{k}")).collect();
        let seconds: Vec<String> = (0..count).map(|k| format!("b{k}")).collect();
        let reversed: Vec<String> = (0..count).rev().map(|k| format!("a{k}")).collect();
        let inputs: Vec<String> = (0..count).map(|_| "x".to_owned()).collect();
        let main = format!(
            "labcraft 1

fn main(x: f64) -> () {{
    {} = r({})
    {} = r({})
}}
",
            firsts.join(", "),
            inputs.join(", "),
            seconds.join(", "),
            reversed.join(", ")
        );
        let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
        for (shown, text) in [("r.lcf", r), ("main.lcf", main)] {
            root.files.push(SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) });
        }
        let mut names = Interner::new();
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        let mut faults = Vec::new();
        for index in 0..checked.files.len() {
            for standard_everywhere in [false, true] {
                let view = ViewState { standard_everywhere, ..ViewState::default() };
                let Drawn::Drawing(drawing) = draw(&checked, index, &names, &view, &DiagramLimits::default()) else { panic!() };
                faults.extend(super::faults(&drawing));
            }
        }
        assert!(
            faults.is_empty(),
            "{}",
            faults.join(
                "
"
            )
        );
    }

    /// Every case of the corpora of acceptance (`tests/acceptance/hostile`, `type-errors`), checked as a folder and each
    /// function drawn in both views: what the fuzzing of `diagram` starts from.
    #[test]
    fn the_corpora_of_acceptance_keep_the_rules() {
        let mut faults = Vec::new();
        for case in crate::HOSTILE.iter().chain(crate::TYPE_ERRORS) {
            let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
            for file in case.files {
                let shown = file.path.rsplit('/').next().unwrap_or(file.path).to_owned();
                root.files.push(SourceFile { shown, content: Content::Bytes(Cow::Borrowed(file.bytes)) });
            }
            let mut names = Interner::new();
            let checked = check(root, &Nothing, &mut names, &Limits::default());
            for index in 0..checked.files.len() {
                for standard_everywhere in [false, true] {
                    let view = ViewState { standard_everywhere, ..ViewState::default() };
                    if let Drawn::Drawing(drawing) = draw(&checked, index, &names, &view, &DiagramLimits::default()) {
                        faults.extend(super::faults(&drawing).into_iter().map(|fault| format!("{}: {fault}", case.name)));
                    }
                }
            }
        }
        assert!(
            faults.is_empty(),
            "{}",
            faults.join(
                "
"
            )
        );
    }

    /// Programs that the review of M0v step 4 built to break the rules (`tests/harness/routing-cases/`): two values
    /// swapped between two calls, a cycle of three constraints in a channel, one in a loop, an order wire from a label,
    /// an `after:` on the top edge of a labelled block; and six that the fuzzing found: a node that reads its own error,
    /// read on to the right too, an `err` input whose type is unknown, which is then no error, an output bound twice, a constant too many beside a wire on a circle, two order wires into one `after:` from above, a value read twice before it, by a cycle; one of the review: a track over a channel where a jog would go; one that the fuzzing found on `main`, a loop that the file places over a node that it places too; one of its review, two loops that the file places one over the other; a frame whose left terminals are narrower than its file supposed, with a loop placed near its right edge; and one that
    /// the fuzzing found after M0v review 5c, a primitive given two targets for its one value, whose two wires left from one
    /// point; and one that the long fuzzing found before the tag of M0, where a channel held more verticals once the body
    /// was placed lower than when its width was set, and a wire that goes back came down through the node after it; and
    /// one that it found before the tag of 0.7.0, two values bound to one output, each converted, whose pills stand on the
    /// way they share into it; and four that it found around the tag of 0.8.0, an `errors.raise_if` given arguments that take
    /// every place of its left side, an unknown name, too many, one twice, a category cut in two, where the box of the
    /// category stood on the wire of the condition (#883); and a list of values written in an argument, a `yield` and a
    /// `collect`, whose wires ran over its box (#1012); and one that the fuzzing found after 0.9.0, values bound to one output
    /// of which one alone is converted, whose wires ran on that of its pill (#1411), with a second such output under it. Each
    /// is drawn in both views and checked, whatever `check` says of it (a cycle is an error there, and still a drawing).
    #[test]
    fn the_hard_cases_keep_the_rules() {
        const CASES: [(&str, &str); 30] = [
            ("s.lcf", include_str!("../routing-cases/s.lcf")),
            ("t.lcf", include_str!("../routing-cases/t.lcf")),
            ("swap.lcf", include_str!("../routing-cases/swap.lcf")),
            ("cycle_of_three.lcf", include_str!("../routing-cases/cycle_of_three.lcf")),
            ("cycle_in_loop.lcf", include_str!("../routing-cases/cycle_in_loop.lcf")),
            ("order_from_label.lcf", include_str!("../routing-cases/order_from_label.lcf")),
            ("after_on_labelled.lcf", include_str!("../routing-cases/after_on_labelled.lcf")),
            ("self_loop.lcf", include_str!("../routing-cases/self_loop.lcf")),
            ("unknown_error.lcf", include_str!("../routing-cases/unknown_error.lcf")),
            ("one_output_twice.lcf", include_str!("../routing-cases/one_output_twice.lcf")),
            ("pill_beside_a_wire.lcf", include_str!("../routing-cases/pill_beside_a_wire.lcf")),
            ("two_orders_into_one.lcf", include_str!("../routing-cases/two_orders_into_one.lcf")),
            ("back_twice.lcf", include_str!("../routing-cases/back_twice.lcf")),
            ("track_over_a_jog.lcf", include_str!("../routing-cases/track_over_a_jog.lcf")),
            ("projectile.lcf", include_str!("../routing-cases/loop_placed_left.lcf")),
            ("two.lcf", include_str!("../routing-cases/two.lcf")),
            ("narrow_left.lcf", include_str!("../routing-cases/narrow_left.lcf")),
            ("targets_too_many.lcf", include_str!("../routing-cases/targets_too_many.lcf")),
            ("back_by_an_end.lcf", include_str!("../routing-cases/back_by_an_end.lcf")),
            ("back_by_ends.lcf", include_str!("../routing-cases/back_by_ends.lcf")),
            ("grid_of_the_body.lcf", include_str!("../routing-cases/grid_of_the_body.lcf")),
            ("set_point.lcf", include_str!("../routing-cases/set_point.lcf")),
            ("match_without_arms.lcf", include_str!("../routing-cases/match_without_arms.lcf")),
            ("two_conversions_into_one.lcf", include_str!("../routing-cases/two_conversions_into_one.lcf")),
            ("one_conversion_of_three.lcf", include_str!("../routing-cases/one_conversion_of_three.lcf")),
            ("unknown_argument.lcf", include_str!("../routing-cases/unknown_argument.lcf")),
            ("arguments_too_many.lcf", include_str!("../routing-cases/arguments_too_many.lcf")),
            ("argument_twice.lcf", include_str!("../routing-cases/argument_twice.lcf")),
            ("category_cut.lcf", include_str!("../routing-cases/category_cut.lcf")),
            ("list_in_argument.lcf", include_str!("../routing-cases/list_in_argument.lcf")),
        ];
        let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
        for (shown, text) in CASES {
            root.files.push(SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Borrowed(text.as_bytes())) });
        }
        let mut names = Interner::new();
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        let mut faults = Vec::new();
        for (index, file) in checked.files.iter().enumerate() {
            for standard_everywhere in [false, true] {
                let view = ViewState { standard_everywhere, ..ViewState::default() };
                let Drawn::Drawing(drawing) = draw(&checked, index, &names, &view, &DiagramLimits::default()) else { panic!("{}", file.shown) };
                faults.extend(super::faults(&drawing));
                // As the fuzz target `diagram` reads them, in a body of at most 12 wires.
                faults.extend(super::crossings(&drawing, 12));
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// The crossings of nodes (`crossings`) of every function of `main.lcf` texts, each drawn in both views.
    fn crossings_of(texts: &[String]) -> Vec<String> {
        let mut found = Vec::new();
        for text in texts {
            let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
            root.files.push(SourceFile { shown: "main.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.clone().into_bytes())) });
            let mut names = Interner::new();
            let checked = check(root, &Nothing, &mut names, &Limits::default());
            assert_eq!(checked.report.errors(), 0, "{text}\n{:?}", checked.report.diagnostics());
            for standard_everywhere in [false, true] {
                let view = ViewState { standard_everywhere, ..ViewState::default() };
                let Drawn::Drawing(drawing) = draw(&checked, 0, &names, &view, &DiagramLimits::default()) else { panic!("not drawn") };
                assert!(drawing.bodies.iter().any(|body| body.from_file), "{text}");
                found.extend(
                    super::crossings(&drawing, usize::MAX).into_iter().map(|fault| format!("{fault} (standard: {standard_everywhere})\n{text}")),
                );
            }
        }
        found
    }

    /// #781: a constant that the file places along the top of a row, at every place from before `a` to past `y`, over
    /// `a` and `b` which a wire links among them. No wire crosses a node (notation 2.2). Before #781, the wires `a` and
    /// `b` went round the constant; before #795, they crossed a node where it only meets the right edge of one of the two,
    /// at 96 and at 176.
    #[test]
    fn a_node_placed_over_a_link_is_not_crossed() {
        let row: Vec<String> = (0..=30)
            .map(|step| {
                format!(
                    "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {{\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    \
                     k = \"SYST:REM\"\n    y = core.abs(b)\n    z = 2.0\n}}\n\nlayout {{\n    node a at (80, 72)\n    node b at (160, 72)\n    \
                     node k at ({}, 8) size (120, 16)\n    node y at (240, 72)\n}}\n",
                    8 * step
                )
            })
            .collect();
        assert_eq!(crossings_of(&row), Vec::<String>::new());
    }

    /// #797, #826: the constant of `a_node_placed_over_a_link_is_not_crossed`, 48 above the row, over the gap between `a`
    /// and `b` (at 96 and 97) or over `b` and the gap after it (at 176), takes none of the room of their channels: in the
    /// compact view, the wires `a` and `b` are drawn as they are with the constant at 240, where nothing is in their way
    /// (notation 2.2). In the standard view, `a` and `b` overlap across, and the wire `a` goes back round the row, over the
    /// heights of the constant: there it is in the way at 240 too.
    #[test]
    fn a_node_far_above_a_row_leaves_its_wires_where_they_are() {
        let wires = |x: i64| {
            let drawing = drawn_text(&format!(
                "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {{\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    \
                 k = \"SYST:REM\"\n    y = core.abs(b)\n    z = 2.0\n}}\n\nlayout {{\n    node a at (80, 72)\n    node b at (160, 72)\n    \
                 node k at ({x}, 8) size (120, 16)\n    node y at (240, 72)\n}}\n"
            ));
            // From the corner of `a`: the frame grows by what is above the row.
            let a = drawing.placed.iter().find(|placed| placed.name == "a").expect("a node `a`");
            let from_a = |&(x, y): &(i64, i64)| (x - a.x, y - a.y);
            ["a", "b"].map(|value| {
                let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == value)).expect("a wire");
                group.wire.as_ref().map(|wire| wire.readers.iter().map(|(_, points)| points.iter().map(from_a).collect()).collect::<Vec<Vec<_>>>())
            })
        };
        let free = wires(240);
        for x in [96, 97, 176] {
            assert_eq!(wires(x), free, "k at {x}");
        }
    }

    /// #781: a small node that the file places over the names of the terminals of the frame, at several places. No wire
    /// crosses a node (notation 2.2). Before #781, the wires of the frame ran on the left edge of the node; before
    /// #795, at (8, 8) in the standard view, where `a` is placed against the right edge of the node, the wire `unit` ran
    /// on the left edge of `a`.
    #[test]
    fn a_node_placed_over_the_names_of_the_frame_is_not_crossed() {
        let names: Vec<String> = [(8, 8), (16, 40), (24, 72), (32, 104), (40, 24), (48, 56), (56, 8)]
            .iter()
            .map(|(x, y)| {
                format!(
                    "labcraft 1\n\nuse core\n\nfn main(host: f64 = 1.5, port: f64 = 502.0, unit: f64 = 1.0, supply: f64 = 3.0, path: f64 = 2.0) -> \
                     (y: f64) {{\n    t = core.add(port, 1.0)\n    a = core.add(host, unit)\n    b = core.add(supply, path)\n    \
                     c = core.add(a, b)\n    y = core.add(c, t)\n}}\n\nlayout {{\n    node t at ({x}, {y})\n}}\n"
                )
            })
            .collect();
        assert_eq!(crossings_of(&names), Vec::<String>::new());
    }

    /// #795, the case of the issue: the file places `k` over `a` and `b`, and `c` after them, so that the vertical of the
    /// wire from `a` to `c` has only the gap between `a` and `b`, under `k`.
    const NO_CHANNEL: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    \
                              c = core.neg(a)\n    k = \"SYST:REM\"\n    y = core.abs(b)\n    z = c\n}\n\nlayout {\n    node a at (80, 72)\n    node b at \
                              (160, 72)\n    node c at (208, 8)\n    node k at (72, 40) size (120, 16)\n    node y at (240, 72)\n}\n";

    /// Its way, worked out by hand from notation 2.2 in the compact view. The blocks, in units of the drawing: `a` 136 to 152
    /// across and 136 to 168 down, `b` 216 to 232 and the same heights, `k` 128 to 270.02 and 104 to 120, `c` 264 to 280 and
    /// 72 to 88. The wire leaves `a` at (152, 152) with the trunk of its value, whose vertical to `b` stands at 163. It goes
    /// on up there to 128, 8 from `k` above and 8 from `b` below, runs right past `k`, whose names end at 273.02, up 8
    /// after them, at 281.02, back left between `k` and `c`, in the middle of the 16 between the two, at 96, and up 8 before
    /// the names of `c`, which start at 261, to enter `c` at 80.
    #[test]
    fn a_wire_whose_channel_holds_a_node_goes_round_it() {
        assert_eq!(crossings_of(&[NO_CHANNEL.to_owned()]), Vec::<String>::new());
        let mut drawing = drawn_text(NO_CHANNEL);
        let to_c = |drawing: &mut Drawing| -> Vec<(i64, i64)> {
            let wire = group_of(drawing, "a").wire.clone().expect("a wire");
            wire.readers.iter().map(|(_, points)| points.clone()).find(|points| points.last() == Some(&(26_400, 8_000))).expect("a wire to `c`")
        };
        let way = [(152, 152), (163, 152), (163, 128), (281, 128), (281, 96), (253, 96), (253, 80), (264, 80)];
        let in_units = |points: Vec<(i64, i64)>| -> Vec<(i64, i64)> { points.iter().map(|&(x, y)| (x / 100, y / 100)).collect() };
        assert_eq!(in_units(to_c(&mut drawing)), way);
        // The checker says it of the route that the wire had before, straight up its channel through `k`.
        for (_, points) in &mut group_of(&mut drawing, "a").wire.as_mut().expect("a wire").readers {
            if points.last() == Some(&(26_400, 8_000)) {
                *points = vec![(15_200, 15_200), (16_300, 15_200), (16_300, 8_000), (26_400, 8_000)];
            }
        }
        assert_eq!(super::crossings(&drawing, usize::MAX), ["main: the wire `a` crosses a node"]);
        // It leaves out a body of more wires than it is asked to judge: `x`, `a` twice, `b`, `y` and `c`.
        assert_eq!(super::crossings(&drawing, 6).len(), 1);
        assert_eq!(super::crossings(&drawing, 5), Vec::<String>::new());
    }

    /// Bodies whose every node the file places at random, over each other and over the names of the frame too, drawn from a
    /// fixed seed: a wire that has a way round the nodes crosses none.
    #[test]
    fn nodes_placed_at_random_are_not_crossed() {
        assert_eq!(crossings_of(&placed_at_random(false)), Vec::<String>::new());
    }

    /// The same bodies, each node with a label (`#l0:`): a wire that has a way round the nodes and their labels crosses
    /// none (notation 3.2, #685).
    #[test]
    fn labels_placed_at_random_are_not_crossed() {
        assert_eq!(crossings_of(&placed_at_random(true)), Vec::<String>::new());
    }

    /// The same bodies with a structure among their nodes, a `for` or a `match` that some of the values enter: a wire that
    /// has a way round the nodes to the square of its structure crosses none (notation 2.2, 5).
    #[test]
    fn structures_placed_at_random_are_not_crossed() {
        let texts: Vec<String> = placed_at_random(false)
            .iter()
            .enumerate()
            .map(|(index, text)| {
                // After the first node, whose value it reads with `w`; the last output reads it.
                let structure = if index % 2 == 0 {
                    "    s = for i in 0..3, carry c = n0 {\n        next c = core.add(c, w)\n    }\n"
                } else {
                    "    p = core.gt(n0, 1.0)\n    s = match p {\n        true => yield n0\n        false => yield w\n    }\n"
                };
                let (head, body) = text.split_once("    n1 = ").expect("two nodes at least");
                let (body, tail) = body.split_once("    z = ").expect("two outputs");
                let layout = tail.split_once("layout {\n").expect("a layout").1;
                let at = format!("    node s at ({}, {})\n", 8 * (3 + index % 23), 8 * (3 + index % 11));
                format!("{head}{structure}    n1 = {body}    z = s\n}}\n\nlayout {{\n{layout}").replace("layout {\n", &format!("layout {{\n{at}"))
            })
            .collect();
        assert_eq!(crossings_of(&texts), Vec::<String>::new());
    }

    /// Functions whose every node the file places at random, from a fixed seed, each node with a label or none.
    fn placed_at_random(labels: bool) -> Vec<String> {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |most: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % most as u64) as usize
        };
        (0..120)
            .map(|_| {
                let mut values = vec!["x".to_owned(), "w".to_owned()];
                let (mut body, mut layout) = (String::new(), String::new());
                let spread = 10 + below(30);
                for node in 0..2 + below(6) {
                    let (one, other) = (&values[below(values.len())], &values[below(values.len())]);
                    let call = match below(4) {
                        0 => format!("core.neg({one})"),
                        1 => format!("core.add({one}, {node}.5)"),
                        _ => format!("core.mul({one}, {other})"),
                    };
                    // A labelled node is named by its label (spec 11).
                    let (label, named) = if labels { (format!("#l{node}: "), format!("#l{node}")) } else { (String::new(), format!("n{node}")) };
                    body.push_str(&format!("    {label}n{node} = {call}\n"));
                    layout.push_str(&format!("    node {named} at ({}, {})\n", 8 * (3 + below(spread)), 8 * (3 + below(spread / 2 + 4))));
                    values.push(format!("n{node}"));
                }
                let (last, other) = (&values[values.len() - 1], &values[below(values.len())]);
                format!("labcraft 1\n\nuse core\n\nfn main(x: f64, w: f64) -> (y: f64, z: f64) {{\n{body}    y = {last}\n    z = {other}\n}}\n\nlayout {{\n{layout}}}\n")
            })
            .collect()
    }

    /// One function, drawn in the compact view.
    fn drawn_text(text: &str) -> Drawing {
        let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
        root.files.push(SourceFile { shown: "main.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) });
        let mut names = Interner::new();
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        let Drawn::Drawing(drawing) = draw(&checked, 0, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!("not drawn") };
        drawing
    }

    /// The case of two values converted into one output, drawn in the compact view, with no fault.
    fn drawn_case() -> Drawing {
        let drawing = drawn_text(include_str!("../routing-cases/two_conversions_into_one.lcf"));
        assert_eq!(super::faults(&drawing), Vec::<String>::new());
        drawing
    }

    /// The group of the wires of `value`.
    fn group_of<'a>(drawing: &'a mut Drawing, value: &str) -> &'a mut Group {
        drawing.groups.iter_mut().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == value)).expect("a wire")
    }

    /// A wire into the bottom side of a block of the main chain goes under that chain (notation 2.2, #254). The same wire
    /// does not keep the rule when it also goes under the chain before its way into the terminal, when it ends below the
    /// block and not on its edge, nor when it stops on its lane.
    #[test]
    fn only_the_way_into_a_bottom_side_goes_below_the_main_chain() {
        const FILES: [(&str, &str); 2] = [
            ("g.lcf", "labcraft 1\n\nfn g(x: f64, err: error = none) -> (err: error) {\n    err = err\n}\n\nterminals {\n    bottom 3 x\n}\n"),
            ("main.lcf", "labcraft 1\n\nfn main(v: f64, err: error = none) -> (err: error) {\n    e1 = g(v, err: err)\n    err = e1\n}\n"),
        ];
        let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
        for (shown, text) in FILES {
            root.files.push(SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Borrowed(text.as_bytes())) });
        }
        let mut names = Interner::new();
        let checked = check(root, &Nothing, &mut names, &Limits::default());
        assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
        let main = checked.files.iter().position(|file| file.shown == "main.lcf").expect("main");
        let Drawn::Drawing(mut drawing) = draw(&checked, main, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!("not drawn") };
        let axis = drawing.bodies.first().and_then(|body| body.axis).expect("a main chain");
        assert_eq!(super::faults(&drawing), Vec::<String>::new());
        let below = ["main: the wire `v` goes below the main chain"];
        type Points = Vec<(i64, i64)>;
        let mut faults_of = |change: &dyn Fn(&mut Points)| {
            let wire = group_of(&mut drawing, "v");
            let kept = wire.shapes.clone();
            for shape in &mut wire.shapes {
                if let Shape::Wire { points, .. } = shape {
                    change(points);
                }
            }
            let faults = super::faults(&drawing);
            group_of(&mut drawing, "v").shapes = kept;
            faults
        };
        // A dip under the chain, 1 across, 1 before the wire turns down to its lane, past the name of `v`.
        let dip = |points: &mut Points| {
            let (x, y) = points[1];
            points.splice(1..1, [(x - 200, y), (x - 200, axis + 800), (x - 100, axis + 800), (x - 100, y)]);
        };
        assert_eq!(faults_of(&dip), below);
        // Its end 1 below the edge of the block.
        assert_eq!(faults_of(&|points| points.last_mut().expect("an end").1 += 100), below);
        // Its lane alone.
        let on_its_lane = |points: &mut Points| {
            points.pop();
            assert!(points.last().is_some_and(|last| last.1 > axis), "{points:?}");
        };
        assert_eq!(faults_of(&on_its_lane), below);
        assert_eq!(faults_of(&|_| ()), Vec::<String>::new());
    }

    /// Of two values into one output, the one that is not converted does not go through the pill of the other: it goes past it, above or below,
    /// and into the output between the pill and its name (notation 2.2), whichever of the two comes first in the text and in the frame.
    #[test]
    fn a_value_not_converted_goes_past_the_pill_of_another() {
        for (a, b, past) in [
            ("f32", "f32", None),
            ("f32", "f64", Some(("b", "a"))),
            ("f64", "f32", Some(("a", "b"))),
            ("f32", "Missing", Some(("b", "a"))),
            ("Missing", "f32", Some(("a", "b"))),
            ("f64", "Missing", None),
            ("Missing", "f64", None),
        ] {
            for lines in ["    y = a\n    y = b\n", "    y = b\n    y = a\n"] {
                let text = format!("labcraft 1\n\nfn two(a: {a}, b: {b}) -> (y: f64) {{\n{lines}}}\n");
                let mut drawing = drawn_text(&text);
                assert_eq!(super::faults(&drawing), Vec::<String>::new(), "{text}");
                let Some((plain, converted)) = past else { continue };
                let shapes = group_of(&mut drawing, converted).shapes.clone();
                let pill = shapes.iter().find_map(|shape| match shape {
                    Shape::Rect { x, y, width, height, .. } => Some((*x, *y, x + width, y + height)),
                    _ => None,
                });
                let (_, top, right, bottom) = pill.expect("a pill");
                let way = group_of(&mut drawing, plain).shapes.iter().find_map(|shape| match shape {
                    Shape::Wire { points, .. } => points.last_chunk::<4>().copied(),
                    _ => None,
                });
                let [from, beside, turn, end] = way.expect("a way past the pill");
                assert!(from.1 == beside.1 && beside.0 == turn.0 && turn.1 == end.1, "{way:?}\n{text}");
                assert!(beside.1 + 800 <= top || beside.1 - 800 >= bottom, "{way:?}\n{text}");
                assert!(turn.0 >= right + 800 && top < turn.1 && turn.1 < bottom, "{way:?}\n{text}");
            }
        }
    }

    /// Two values that reach one terminal share only the way into it: the pill of the one, moved off its own way onto a
    /// stretch where the other runs alone, is crossed (notation 2.2).
    #[test]
    fn a_pill_off_the_shared_way_is_crossed() {
        let mut drawing = drawn_case();
        // `a` and `b` each turn up to the height of `y` in the channel, `b` 8 right of `a`: from there to `y`, their last
        // segments are one way. Between the two turns, `a` runs alone.
        let mut turn = |value: &str| {
            group_of(&mut drawing, value)
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Wire { points, .. } => points.len().checked_sub(2).and_then(|at| points.get(at)).copied(),
                    _ => None,
                })
                .expect("a turn")
        };
        let (a, b) = (turn("a"), turn("b"));
        assert_eq!(a.1, b.1);
        assert_eq!(b.0 - a.0, 800);
        // The pill of `b`, its text left out, between the two turns: 0.5 inside each.
        let group = group_of(&mut drawing, "b");
        group.shapes.retain(|shape| !matches!(shape, Shape::Text { .. }));
        for shape in &mut group.shapes {
            if let Shape::Rect { x, width, .. } = shape {
                (*x, *width) = (a.0 + 50, b.0 - a.0 - 100);
            }
        }
        assert_eq!(super::faults(&drawing), ["two_conversions_into_one: the wire `a` crosses a pill"]);
    }

    /// Only two values that reach one terminal share a way: the wire of `b`, made to end 1 short of the terminal of `a`,
    /// reaches another point, and each crosses the pill of the other, which stays where both run (notation 2.2).
    #[test]
    fn a_pill_on_the_way_into_another_point_is_crossed() {
        let mut drawing = drawn_case();
        // Each wire whole, up to `y`: the drawing stops both at the outer pill, so that neither meets that of the other.
        for value in ["a", "b"] {
            let group = group_of(&mut drawing, value);
            let points = group.wire.as_ref().and_then(|wire| wire.readers.first()).map(|(_, points)| points.clone()).expect("a route");
            let wires = |shape: &Shape| match shape {
                Shape::Wire { style, .. } => Some(*style),
                _ => None,
            };
            let style = group.shapes.iter().find_map(wires).expect("a wire");
            group.shapes.retain(|shape| wires(shape).is_none());
            group.shapes.insert(0, Shape::Wire { points, style });
        }
        for shape in &mut group_of(&mut drawing, "b").shapes {
            if let Shape::Wire { points, .. } = shape
                && let Some(last) = points.last_mut()
            {
                last.0 -= 100;
            }
        }
        // The two also run closer than 8 on one line into two points: a fault of its own, not the one tested here.
        let crossings: Vec<String> = super::faults(&drawing).into_iter().filter(|fault| fault.contains("crosses")).collect();
        assert_eq!(crossings, ["two_conversions_into_one: the wire `a` crosses a pill", "two_conversions_into_one: the wire `b` crosses a pill"]);
    }
}
