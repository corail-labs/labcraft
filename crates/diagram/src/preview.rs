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
use crate::shape::{Drawing, Shape};
use crate::{stubbed_net_shapes, to_frame_terminals};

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
        let rerouted = routed.entry(wire.body).or_insert_with(|| Rerouted::of(drawing, wire.body, &preview.carried, by, &mut spent));
        if let Some(shapes) = rerouted.as_ref().and_then(|rerouted| rerouted.shapes(index)) {
            preview.wires.push((index, shapes));
            continue;
        }
        let Some(style) = group.shapes.iter().find_map(|shape| match shape {
            Shape::Wire { style, .. } => Some(*style),
            _ => None,
        }) else {
            continue;
        };
        let shapes = wire
            .readers
            .iter()
            .filter_map(|(_, points)| {
                let (&start, &end) = (points.first()?, points.last()?);
                let shift = |(x, y): (i64, i64), moves: bool| if moves { (x + by.0, y + by.1) } else { (x, y) };
                let end_moves = at_a_moved_node(end);
                let points = if from_moves && end_moves {
                    points.iter().map(|&point| shift(point, true)).collect()
                } else if !from_moves && !end_moves {
                    // A reader that the drag does not reach keeps its route.
                    points.clone()
                } else {
                    square(shift(start, from_moves), shift(end, end_moves))
                };
                Some(Shape::Wire { points, style })
            })
            .collect();
        preview.wires.push((index, shapes));
    }
    // The bodies where a node dragged stands are routed again even when no wire reaches it: the drop routes the other
    // wires of the body around it. After those of the wires, which keep the budget they had.
    for placed in moved.iter().filter_map(|&at| drawing.placed.get(at)) {
        if !preview.bodies.contains(&placed.body) {
            routed.entry(placed.body).or_insert_with(|| Rerouted::of(drawing, placed.body, &preview.carried, by, &mut spent));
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
        let Some(mut shapes) = rerouted.shapes(index) else { continue };
        // What the drawing draws of its routes: the shapes of `stubbed_net_shapes`, which come first, before its pills and
        // its names.
        let routes = group.shapes.iter().take_while(|shape| matches!(shape, Shape::Wire { .. } | Shape::Circle { .. })).count();
        if shapes.as_slice() != group.shapes.get(..routes).unwrap_or_default() {
            shapes.extend(group.shapes.iter().skip(routes).cloned());
            preview.others.push((index, shapes));
        }
    }
    preview
}

/// A body routed again with the nodes dragged moved, its routes where the drawing draws them.
struct Rerouted<'d> {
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
    /// Body `body` of `drawing` routed again with its nodes among `carried` moved by `by`, when what the bodies routed
    /// again read, `spent` with this one, stays within [`PREVIEW_WORK`]; none otherwise.
    fn of(drawing: &'d Drawing, body: usize, carried: &BTreeSet<usize>, by: (i64, i64), spent: &mut usize) -> Option<Rerouted<'d>> {
        // A body past the budget keeps no routing in the drawing: nothing to route again.
        let routing = drawing.routing.get(body).filter(|routing| routing.work() > 0 && *spent + routing.work() <= PREVIEW_WORK)?;
        *spent += routing.work();
        let drawn = drawing.bodies.get(body)?;
        let (_, routes, _) = routing.routes_where_they_stand(&routing.nodes_moved(carried, by), None);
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
