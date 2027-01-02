//! The preview of a drag (architecture 12.4): while nodes are dragged, nothing is written; the canvas moves their shapes,
//! and the wires that touch them are routed again here, from the drawing as it is, so that a frame never waits for the
//! placement. The router routes them, around the drawing as it is, as the drawing after the drop routes them when no node
//! placed automatically moves; in a body too large for the budget of a frame, they go on a square route through the
//! middle. The other wires of a body routed again whose route that gives differs from the drawing take it too, though
//! their nodes stay, so that nothing changes at the drop (#707); past the budget, they stay. At the drop, the command
//! writes the file, and the new drawing replaces the preview.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::graph::End;
use crate::route::{self, Routed};
use crate::routing::{Anchor, Routing, WireDrawn};
use crate::shape::{BodyDrawn, Drawing, Group, Port, Shape, WireStyle};
use crate::{crossing, extent, moved, place, size, stubbed_net_shapes, style, to_frame_terminals};

/// What a drag moves, and the wires it routes again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    /// The nodes that move, by their index in [`Drawing::placed`]: those dragged, and every node inside a structure
    /// dragged.
    pub carried: BTreeSet<usize>,
    /// The bodies inside a structure dragged, by their index in the graph: their wires move with it.
    pub bodies: BTreeSet<usize>,
    /// The wires that reach a node dragged from outside, by their group, with the shapes that stand for them meanwhile.
    pub wires: Vec<(usize, Vec<Shape>)>,
    /// The other wires of a body routed again whose route the drop changes, though their nodes stay (#707), by their
    /// group, in the same way: their new routes, then their pills and their names as the drawing draws them, which stand
    /// where their ends do. They hold only for a drop in the frame where the nodes stand.
    pub others: Vec<(usize, Vec<Shape>)>,
}

/// How far around the box of a node the end of a wire is still at the node, in hundredths: its terminals stand on the
/// edge of the box, or beside a square on it.
const AT_THE_NODE: i64 = 1_600;
/// A wire leaves a terminal and enters one straight for this far, in hundredths, before it turns back.
const STRAIGHT: i64 = 1_200;
/// The most that one preview routes again with the router, in nodes and wires of the bodies it routes ([`Routing::work`]):
/// it stays within the budget of a frame, 4 ms *(proposed)* (architecture 12.4), but for the ways round the nodes, which
/// have a budget of their own. Past it, the square route.
pub const PREVIEW_WORK: usize = 400;

/// The preview of the nodes `moved` (indices in [`Drawing::placed`]) moved by `by`, in hundredths. A wire to a node that
/// moves is routed by the router, its body routed again with the nodes moved, as the drop routes it; past
/// [`PREVIEW_WORK`], a wire between two nodes that both move moves whole, and one to a node that moves goes from its start
/// to the end moved, square, through the middle. In a body routed again, that of each node dragged, one that no wire
/// reaches too, the other wires whose route the router changes are drawn on their new route. A move by nothing routes
/// nothing again: the wires keep their routes.
pub fn preview(drawing: &Drawing, moved: &[usize], by: (i64, i64)) -> Preview {
    let mut preview = Preview::default();
    let mut pending: Vec<usize> = moved.iter().copied().filter(|&at| at < drawing.placed.len()).collect();
    while let Some(at) = pending.pop() {
        if !preview.carried.insert(at) {
            continue;
        }
        let Some(placed) = drawing.placed.get(at) else { continue };
        for &body in &placed.holds {
            if preview.bodies.insert(body) {
                pending.extend(drawing.placed.iter().enumerate().filter(|(_, inner)| inner.body == body).map(|(inner, _)| inner));
            }
        }
    }
    if by == (0, 0) {
        return preview;
    }
    let mut routed: HashMap<usize, Option<Rerouted>> = HashMap::new();
    // What the bodies routed again so far read: a drag that reaches several bodies shares one budget.
    let mut spent = 0;
    let keys: HashSet<&str> = preview.carried.iter().filter_map(|&at| drawing.placed.get(at)).map(|placed| placed.key.as_str()).collect();
    // The box of a range grows outside of its loop with its text, and its terminal goes with it (notation 5.1).
    let mut left: HashMap<usize, i64> = HashMap::new();
    for port in drawing.ports.iter().filter(|port| !port.frame) {
        if let Some(placed) = port.placed {
            left.entry(placed).and_modify(|x| *x = port.x.min(*x)).or_insert(port.x);
        }
    }
    let left_of = |at: &usize, placed: &crate::Placed| left.get(at).map_or(placed.x, |x| placed.x.min(*x));
    let boxes: Vec<(i64, i64, i64, i64)> = moved
        .iter()
        .filter_map(|at| Some((at, drawing.placed.get(*at)?)))
        .map(|(at, placed)| {
            (left_of(at, placed) - AT_THE_NODE, placed.y - AT_THE_NODE, placed.x + placed.width + AT_THE_NODE, placed.y + placed.height + AT_THE_NODE)
        })
        .collect();
    let at_a_moved_node = |(x, y): (i64, i64)| boxes.iter().any(|&(left, top, right, bottom)| left <= x && x <= right && top <= y && y <= bottom);
    for (index, group) in drawing.groups.iter().enumerate() {
        let Some(wire) = &group.wire else { continue };
        if preview.bodies.contains(&wire.body) {
            continue;
        }
        let from_moves = wire.from_node.as_deref().is_some_and(|key| keys.contains(key));
        if !from_moves && !wire.to_nodes.iter().any(|key| keys.contains(key.as_str())) {
            continue;
        }
        let rerouted = routed.entry(wire.body).or_insert_with(|| Rerouted::with_nodes_moved(drawing, wire.body, &preview.carried, by, &mut spent));
        if let Some(shapes) = rerouted.as_ref().and_then(|rerouted| rerouted.shapes(index)) {
            preview.wires.push((index, shapes));
            continue;
        }
        let shift = |moves: bool| if moves { by } else { (0, 0) };
        let shapes = squared(group, |points| (shift(from_moves), shift(points.last().is_some_and(|&end| at_a_moved_node(end)))));
        preview.wires.extend(shapes.map(|shapes| (index, shapes)));
    }
    // The bodies where a node dragged stands are routed again even when no wire reaches it: the drop routes the other
    // wires of the body around it. After those of the wires, which keep the budget they had.
    for placed in moved.iter().filter_map(|&at| drawing.placed.get(at)) {
        if !preview.bodies.contains(&placed.body) {
            routed.entry(placed.body).or_insert_with(|| Rerouted::with_nodes_moved(drawing, placed.body, &preview.carried, by, &mut spent));
        }
    }
    // The other wires of those bodies, drawn on the route the drop gives them when it is not the one the drawing draws:
    // a wire drawn as it is stays out, or the canvas would paint it again on each frame.
    let touched: HashSet<usize> = preview.wires.iter().map(|(index, _)| *index).collect();
    for (index, group) in drawing.groups.iter().enumerate() {
        let Some(wire) = &group.wire else { continue };
        let Some(Some(rerouted)) = routed.get(&wire.body) else { continue };
        if touched.contains(&index) {
            continue;
        }
        preview.others.extend(rerouted.differs(index, group).map(|shapes| (index, shapes)));
    }
    preview
}

/// The preview of a square that slides, moved by `by` along its edge, in hundredths, as `terminal.move` moves it: every group that the drop
/// draws otherwise, by its index, with its shapes. `port`, by its index in [`Drawing::ports`], is the terminal outside of a square of a structure,
/// a notch or an output, or the terminal of an input or an output of the function. They are the wires that reach the square and those that
/// leave it, the other wires of the bodies on its two sides whose route the router changes, and what its frame draws of it: the square, its name,
/// what stands outside of the function for an input, and in tabs its wire to the arms. The nodes stay, so a body that the file does not place
/// keeps its columns. Past [`PREVIEW_WORK`], the wires of the square go square, through the middle, and the others stay.
pub fn preview_slide(drawing: &Drawing, port: usize, by: i64) -> Vec<(usize, Vec<Shape>)> {
    let mut drawn = Vec::new();
    let Some(port) = drawing.ports.get(port).filter(|_| by != 0) else { return drawn };
    let Some(edge) = EdgeOf::of(drawing, port) else { return drawn };
    let is_output = edge.is_output;
    let inside = match edge.structure {
        Some(_) if is_output => (port.x - 2 * crossing::terminal_at(), port.y),
        Some(_) => (port.x + 2 * crossing::terminal_at(), port.y),
        None => (port.x, port.y),
    };
    // The arms keep their heights: only the wires in the margin of each follow the square.
    let mut spent = 0;
    for (body, outside) in edge.bodies.into_iter().flatten() {
        let rerouted = Rerouted::of(drawing, body, &mut spent, |routing, body| {
            routing.square_moved(outside, is_output, port.y - body.origin.1, by).routes_again()
        });
        let at = if outside.is_some() { (port.x, port.y) } else { inside };
        // The wires outside end at a notch and start at an output; those inside do the opposite.
        let starts_there = outside.is_some() == is_output;
        for (index, group) in drawing.groups.iter().enumerate() {
            let Some(wire) = group.wire.as_ref().filter(|wire| wire.body == body) else { continue };
            let is_there = |point: Option<&(i64, i64)>| point.is_some_and(|&(x, y)| y == at.1 && (x - at.0).abs() <= AT_THE_NODE);
            if starts_there && wire.open.is_some() {
                drawn.extend(open_from(group, is_there, by).map(|shapes| (index, shapes)));
                continue;
            }
            // How far the start of a branch goes, and its end: the square is at the one or the other.
            let shift = |point: Option<&(i64, i64)>, is_its_end: bool| if is_its_end && is_there(point) { (0, by) } else { (0, 0) };
            let shifts = |points: &[(i64, i64)]| (shift(points.first(), starts_there), shift(points.last(), !starts_there));
            let follows = wire.readers.iter().any(|(_, points)| shifts(points) != ((0, 0), (0, 0)));
            let routed = rerouted.as_ref().and_then(|rerouted| if follows { rerouted.shapes(index) } else { rerouted.differs(index, group) });
            let shapes = routed.or_else(|| if follows { squared(group, shifts) } else { None });
            drawn.extend(shapes.map(|shapes| (index, shapes)));
        }
    }
    for (index, group) in drawing.groups.iter().enumerate().filter(|(_, group)| group.placed == edge.structure && group.wire.is_none()) {
        let of_an_arm = group.arm.is_some() || group.terminals.as_ref().is_some_and(|of| of.arm.is_some());
        let shapes = match (of_an_arm, is_output) {
            (true, true) => from_the_arm(group, inside, by),
            (true, false) => to_the_arm(group, inside, by),
            (false, _) => with_its_square(group, port, &edge, by),
        };
        drawn.extend(shapes.map(|shapes| (index, shapes)));
    }
    drawn
}

/// The edge where a square slides.
struct EdgeOf {
    /// The structure whose edge it is, by its index in [`Drawing::placed`]; none for the frame of the function.
    structure: Option<usize>,
    /// Whether it is the right edge, that of the outputs.
    is_output: bool,
    /// The left and the right of the box it is the edge of.
    across: (i64, i64),
    /// The bodies whose wires reach the square: the one around the structure, with that structure, and the one inside, of a loop or of the
    /// function.
    bodies: [Option<(usize, Option<usize>)>; 2],
}

impl EdgeOf {
    /// That of the square of `port`; none for a terminal that has none, an element parameter.
    fn of(drawing: &Drawing, port: &Port) -> Option<EdgeOf> {
        if let Some(at) = port.placed {
            let node = drawing.placed.get(at)?;
            let looping = |body: &usize| drawing.bodies.get(*body).is_some_and(|body| body.looping);
            return Some(EdgeOf {
                structure: Some(at),
                is_output: !port.input,
                across: (node.x, node.x + node.width),
                bodies: [Some((node.body, Some(at))), node.holds.first().copied().filter(looping).map(|body| (body, None))],
            });
        }
        port.square.filter(|_| port.frame)?;
        // An output of the function takes a wire.
        let (x, _, width, _) = drawing.bodies.first()?.frame;
        Some(EdgeOf { structure: None, is_output: port.input, across: (x, x + width), bodies: [None, Some((0, None))] })
    }
}

/// The shapes of the open wire `group`, its start `by` lower when `is_there` says that it is at the square that slides: its first bend follows, and
/// its end and its waypoints stay. None for one that starts elsewhere, on another wire of its value too.
fn open_from(group: &Group, is_there: impl Fn(Option<&(i64, i64)>) -> bool, by: i64) -> Option<Vec<Shape>> {
    let line = group.shapes.iter().position(|shape| matches!(shape, Shape::Wire { points, .. } if is_there(points.first())))?;
    let mut shapes = group.shapes.clone();
    if let Some(Shape::Wire { points, .. }) = shapes.get_mut(line) {
        *points = match points.as_slice() {
            [start, bend, rest @ ..] if !rest.is_empty() && start.1 == bend.1 => {
                let moved = [(start.0, start.1 + by), (bend.0, bend.1 + by)];
                route::simplify(moved.into_iter().chain(rest.iter().copied()).collect())
            }
            [start, .., end] => square((start.0, start.1 + by), *end),
            _ => return None,
        };
    }
    Some(shapes)
}

/// The routes of `group` without the router: `shifts` gives how far the start and the end of a branch go. One whose two ends go as far keeps its
/// shape; another goes square.
fn squared(group: &Group, shifts: impl Fn(&[(i64, i64)]) -> ((i64, i64), (i64, i64))) -> Option<Vec<Shape>> {
    let style = group.shapes.iter().find_map(wire_style)?;
    let shifted = |(x, y): (i64, i64), by: (i64, i64)| (x + by.0, y + by.1);
    let route = |points: &Vec<(i64, i64)>| {
        let (start, end) = shifts(points);
        Some(match start == end {
            true => points.iter().map(|&point| shifted(point, start)).collect(),
            false => square(shifted(*points.first()?, start), shifted(*points.last()?, end)),
        })
    };
    let readers = &group.wire.as_ref()?.readers;
    Some(readers.iter().filter_map(|(_, points)| Some(Shape::Wire { points: route(points)?, style })).collect())
}

fn wire_style(shape: &Shape) -> Option<WireStyle> {
    match shape {
        Shape::Wire { style, .. } => Some(*style),
        _ => None,
    }
}

/// The shapes of `group`, of the frame whose `edge` has the square that `port` stands for, with that square, its terminals, its name and what
/// stands outside of it moved by `by`; none when it draws none of them.
fn with_its_square(group: &Group, port: &Port, edge: &EdgeOf, by: i64) -> Option<Vec<Shape>> {
    let slot = style::slot();
    let (start, end) = edge.across;
    let middle = start + (end - start) / 2;
    // All that is of a square is centred on its height, within 4 of it: the file can write another one near. What crosses the frame, its edge, a divider, is longer. A name on the right of the frame
    // starts after the room of those on the left, and ends as near its edge as those start near theirs.
    // The box of an array has a line along its top and one along its bottom.
    let default = port.constant.filter(|_| edge.structure.is_none());
    let is_there = |shape: &Shape| {
        let (left, top, right, bottom) = extent(shape);
        let along = |(x, y, width, height): (i64, i64, i64, i64)| left >= x && right <= x + width && (top == y || top == y + height);
        if top == bottom && default.is_some_and(along) {
            return true;
        }
        let is_text = matches!(shape, Shape::Text { .. });
        let of_its_edge = match (edge.is_output, is_text) {
            (false, true) => left < port.x + 2 * slot && left - start <= end - right,
            (false, false) => left < port.x + 2 * slot && right < middle,
            (true, true) => left - start > end - right,
            (true, false) => left > middle && right > port.x - 2 * slot,
        };
        of_its_edge && bottom - top <= slot + slot / 2 && ((top + bottom) / 2 - port.y).abs() <= slot / 6
    };
    // A name goes with its unit, wherever that one starts.
    let names = group.terminals.iter().flat_map(|of| of.over_wires.iter().copied());
    let units: Vec<(usize, usize)> = names.filter(|&(from, _)| group.shapes.get(from).is_some_and(is_there)).collect();
    let after_its_name = |at: usize| match at.checked_sub(1).and_then(|before| group.shapes.get(before)) {
        Some(name @ Shape::Text { .. }) if group.terminals.is_none() => is_there(name) && matches!(group.shapes.get(at), Some(Shape::Text { .. })),
        _ => units.iter().any(|&(from, to)| (from..to).contains(&at)),
    };
    let moves: Vec<bool> = group.shapes.iter().enumerate().map(|(at, shape)| is_there(shape) || after_its_name(at)).collect();
    let shapes = group.shapes.iter().zip(&moves).map(|(shape, moves)| if *moves { moved(shape.clone(), 0, by) } else { shape.clone() });
    moves.contains(&true).then(|| shapes.collect())
}

/// The shapes of `group`, those of an arm in tabs, with the wire that goes from the notch, whose terminal inside is at `from`, to its names in
/// the arm, starting `by` lower: by the vertical that it has, else by the first one that a wire of that margin takes. None when the arm does not
/// read the value.
fn to_the_arm(group: &Group, from: (i64, i64), by: i64) -> Option<Vec<Shape>> {
    let its = |shape: &Shape| matches!(shape, Shape::Wire { points, .. } if points.first() == Some(&from));
    let style = group.shapes.iter().find(|shape| its(shape)).and_then(wire_style)?;
    let of_the_margin = group.shapes.iter().filter_map(|shape| match shape {
        Shape::Wire { points, .. } if points.first().is_some_and(|&(x, _)| x == from.0) => Some(points),
        _ => None,
    });
    let vertical = |points: &Vec<(i64, i64)>| points.get(1).filter(|_| points.len() > 2).map(|&(x, _)| x);
    let old: Vec<Vec<(i64, i64)>> = of_the_margin.clone().filter(|points| points.first() == Some(&from)).cloned().collect();
    let first = || of_the_margin.filter_map(vertical).min();
    let least = || from.0 - crossing::terminal_at() + size::up(crossing::terminal_at() + style::terminal() / 2);
    let &(end, _) = old.first()?.last()?;
    let x = old.iter().find_map(vertical).or_else(first).unwrap_or_else(least).min(end);
    let junctions = route::junctions(&old);
    let is_a_junction = |shape: &Shape| matches!(shape, Shape::Circle { x, y, .. } if junctions.contains(&(*x, *y)));
    let mut shapes: Vec<Shape> = group.shapes.iter().filter(|shape| !its(shape) && !is_a_junction(shape)).cloned().collect();
    let arms_at: Vec<i64> = old.iter().filter_map(|points| points.last().map(|&(_, y)| y)).collect();
    place::left_margin_wire(style, (from.0, from.1 + by), &arms_at, x, end, &mut shapes);
    Some(shapes)
}

/// The shapes of `group`, those of an arm in tabs, with the wire that goes from what the arm yields to the output whose terminal inside is at
/// `to`, ending `by` lower: by the vertical that it has, else by the first one of that margin. None when the arm yields nothing to it.
fn from_the_arm(group: &Group, to: (i64, i64), by: i64) -> Option<Vec<Shape>> {
    let its = |shape: &Shape| matches!(shape, Shape::Wire { points, .. } if points.last() == Some(&to));
    let style = group.shapes.iter().find(|shape| its(shape)).and_then(wire_style)?;
    let old: Vec<&Vec<(i64, i64)>> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Wire { points, .. } if its(shape) => Some(points),
            _ => None,
        })
        .collect();
    let &(begin, _) = old.first()?.first()?;
    let vertical = old.iter().find_map(|points| points.get(1).filter(|_| points.len() > 2).map(|&(x, _)| x));
    let x = vertical.unwrap_or_else(|| place::right_vertical(begin, None)).min(to.0);
    let mut shapes: Vec<Shape> = group.shapes.iter().filter(|shape| !its(shape)).cloned().collect();
    let arms_at: Vec<i64> = old.iter().filter_map(|points| points.first()).map(|&(_, y)| y).collect();
    place::right_margin_wire(style, to.1 + by, &arms_at, (begin, x, to.0), &mut shapes);
    Some(shapes)
}

/// A body routed again with the nodes dragged moved, its routes where the drawing draws them.
struct Rerouted<'d> {
    /// What it was routed from: a square that slides changes nothing here but where its wires leave or arrive, which the routes hold.
    routing: &'d Routing,
    routes: Vec<Routed>,
    /// By wire of the body: its route, by its net and its branch in it.
    of_wire: HashMap<usize, (usize, usize)>,
    /// By group of the drawing: its wires, in their order in the body, with how the drawing draws each.
    of_group: HashMap<usize, Vec<(usize, WireDrawn)>>,
    /// The left edge of its frame and its right edge.
    frame: (i64, i64),
}

impl<'d> Rerouted<'d> {
    /// Body `body` of `drawing` routed again with its nodes among `carried` moved by `by`, as [`Rerouted::of`] says.
    fn with_nodes_moved(drawing: &'d Drawing, body: usize, carried: &BTreeSet<usize>, by: (i64, i64), spent: &mut usize) -> Option<Rerouted<'d>> {
        Rerouted::of(drawing, body, spent, |routing, _| routing.routes_where_they_stand(&routing.nodes_moved(carried, by), None).1)
    }

    /// Body `body` of `drawing` with the routes that `route` makes of what it was routed from, when what the bodies routed again read,
    /// `spent` with this one, stays within [`PREVIEW_WORK`]; none otherwise.
    fn of(drawing: &'d Drawing, body: usize, spent: &mut usize, route: impl FnOnce(&Routing, &BodyDrawn) -> Vec<Routed>) -> Option<Rerouted<'d>> {
        // A body past the budget keeps no routing in the drawing: nothing to route again.
        let routing = drawing.routing.get(body).filter(|routing| routing.work() > 0 && *spent + routing.work() <= PREVIEW_WORK)?;
        *spent += routing.work();
        let drawn = drawing.bodies.get(body)?;
        let routes = route(routing, drawn);
        // The frame may be drawn wider than its routes reach: the branches that end on its right edge go on to it.
        let stretch = drawn.frame.0 + drawn.frame.2 - drawn.origin.0 - routing.width;
        let routes: Vec<Routed> = routes.into_iter().map(|routed| routed.stretched(stretch).moved(drawn.origin.0, drawn.origin.1)).collect();
        let of_wire = routes
            .iter()
            .enumerate()
            .flat_map(|(net, routed)| routed.wires.iter().enumerate().map(move |(branch, &wire)| (wire, (net, branch))))
            .collect();
        let mut of_group: HashMap<usize, Vec<(usize, WireDrawn)>> = HashMap::new();
        for (wire, drawn) in routing.drawn.iter().enumerate() {
            if let Some(drawn) = drawn {
                of_group.entry(drawn.group).or_default().push((wire, *drawn));
            }
        }
        Some(Rerouted { routing, routes, of_wire, of_group, frame: (drawn.frame.0, drawn.frame.0 + drawn.frame.2) })
    }

    /// The shapes of group `index` of the drawing, `group`, on its new routes, its pills and its names after them; none when it keeps its
    /// routes, or is of no wire of the body.
    fn differs(&self, index: usize, group: &Group) -> Option<Vec<Shape>> {
        let mut shapes = self.shapes(index)?;
        // What the drawing draws of its routes: the shapes of `stubbed_net_shapes`, which come first, before its pills and
        // its names.
        let routes = group.shapes.iter().take_while(|shape| matches!(shape, Shape::Wire { .. } | Shape::Circle { .. })).count();
        if shapes.as_slice() == group.shapes.get(..routes).unwrap_or_default() {
            return None;
        }
        shapes.extend(group.shapes.iter().skip(routes).cloned());
        Some(shapes)
    }

    /// The wires of group `group` of the drawing, routed again and drawn as the drawing draws them (`stubbed_net_shapes`);
    /// none for a group of no wire of the body.
    fn shapes(&self, group: usize) -> Option<Vec<Shape>> {
        // Its wires, with how the drawing draws each.
        let found: HashMap<usize, WireDrawn> = self.of_group.get(&group)?.iter().copied().collect();
        let mut wires: Vec<usize> = found.keys().copied().collect();
        wires.sort_unstable();
        // The net routed again that holds them all and nothing else, as the drawing after the drop groups it: its wires in
        // its order, its junctions. Otherwise the wires of the group in their order, and the junctions their routes make.
        let (net, _) = *self.of_wire.get(wires.first()?)?;
        let whole = self.routes.get(net).filter(|routed| {
            let mut held = routed.wires.clone();
            held.sort_unstable();
            held == wires
        });
        if let Some(routed) = whole {
            wires.clone_from(&routed.wires);
        }
        // The data of a value before its orders (notation 4.1), as the drawing ranks them.
        wires.sort_by_key(|wire| found.get(wire).is_some_and(|drawn| drawn.order));
        let mut branches = Vec::with_capacity(wires.len());
        let mut styles = Vec::with_capacity(wires.len());
        let mut stubs = Vec::with_capacity(wires.len());
        for wire in &wires {
            let &(net, branch) = self.of_wire.get(wire)?;
            let branch = self.routes.get(net)?.branches.get(branch)?;
            let drawn = found.get(wire)?;
            // The pill of its field, where the route puts it.
            stubs.push(drawn.stub.and_then(|stub| Some(stub.at(*branch.last()?))));
            branches.push(branch.clone());
            styles.push(drawn.style);
        }
        let junctions = whole.map_or_else(|| route::junctions(&branches), |routed| routed.junctions.clone());
        let from_left = wires.first().and_then(|&wire| self.routing.sources.get(wire)).is_some_and(|(source, _)| matches!(source, End::Left(_)));
        let to_right: Vec<bool> = wires
            .iter()
            .map(|&wire| self.routing.ends.get(wire).copied().flatten().is_some_and(|(_, _, anchor, _)| anchor == Anchor::Right))
            .collect();
        let across: Vec<(i64, i64)> = wires.iter().map(|&wire| self.routing.across.get(wire).copied().unwrap_or_default()).collect();
        Some(stubbed_net_shapes(&to_frame_terminals(Some(self.frame), from_left, &to_right, &across, &branches), &styles, &junctions, &stubs))
    }
}

/// A square route from `from`, which leaves to the right, to `to`, which it enters from the left: that of a wire whose
/// route the drop gives (notation 2.5), through the middle, or round when it goes back.
pub fn square(from: (i64, i64), to: (i64, i64)) -> Vec<(i64, i64)> {
    if from.1 == to.1 && to.0 >= from.0 {
        return vec![from, to];
    }
    if to.0 - from.0 >= 2 * STRAIGHT {
        let middle = from.0 + (to.0 - from.0) / 2;
        return vec![from, (middle, from.1), (middle, to.1), to];
    }
    // Back to the left: out, down to half way, across, down, in.
    let (out, into) = (from.0 + STRAIGHT, to.0 - STRAIGHT);
    let half = from.1 + (to.1 - from.1) / 2;
    vec![from, (out, from.1), (out, half), (into, half), (into, to.1), to]
}

#[cfg(test)]
mod tests {
    use super::square;

    #[test]
    fn a_square_route_turns_through_the_middle_or_goes_round() {
        assert_eq!(square((0, 0), (1_000, 0)), vec![(0, 0), (1_000, 0)]);
        assert_eq!(square((0, 0), (10_000, 4_000)), vec![(0, 0), (5_000, 0), (5_000, 4_000), (10_000, 4_000)]);
        assert_eq!(square((10_000, 0), (0, 4_000)), vec![(10_000, 0), (11_200, 0), (11_200, 2_000), (-1_200, 2_000), (-1_200, 4_000), (0, 4_000)]);
    }
}
