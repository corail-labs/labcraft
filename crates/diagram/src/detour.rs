//! The second try of a wire that crosses a node, in a body where the file places one (notation 2.2, "Where the file places
//! a node", #795). The columns and the channels of `route.rs` leave such a wire no way; here one is searched for it alone,
//! around the blocks of the body, once every other wire has its route. A wire that crosses no node keeps its own, but one
//! that goes back a little to the left: a short way is searched for it between the heights of its two ends (#880).
//!
//! The search runs on lines, as Wybrow, Marriott and Stuckey describe ("Orthogonal Connector Routing", Graph Drawing
//! 2009): the heights and the places across where a wire may run, 8 from what it passes or in the middle of a gap too
//! narrow for that, and the shortest path along them (A*). It starts from the source, or from any point of the routes that
//! the other wires of its value keep: its trunk. It reads only a window around the two ends, widened while it holds no
//! way, and a line reads the blocks and the wires when the search first comes to it. Once each wire has had its search, the
//! steps left look in wider windows for the ways that one out of their window could better. The short ways come last, on steps
//! of their own, so that they take none from the wires that cross a node.
//! All that is read counts against a budget for the body ([`WORK`]), in steps and not in time, so that the same file has
//! the same routes everywhere.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use crate::graph::End;
use crate::route::{self, At, Ends, Routed, Side};
use crate::style;

/// A pair of ends, the lower first.
type Span = (i64, i64);

/// What a body has to go round.
pub(crate) struct Scene<'a> {
    /// By node of the body.
    pub obstacles: &'a [Obstacle],
    /// By wire: its ends.
    pub ends: &'a [Option<Ends>],
    /// By wire: the node it leaves and the one it reaches, none for a terminal of the frame.
    pub nodes: &'a [(Option<usize>, Option<usize>)],
    /// By wire: the source that groups it in a net, and whether it carries an error.
    pub sources: &'a [(End, bool)],
    /// By wire: the waypoints that the file gives it.
    pub vias: &'a [Option<Vec<(i64, i64)>>],
    /// The height of the main error chain.
    pub axis: Option<i64>,
    /// The width of the frame.
    pub width: i64,
    /// How many bodies the function has, which share [`SHARED`].
    pub bodies: usize,
}

/// A node to go round: its block, which a wire never crosses, its edges included; and what it reaches, its names and its
/// pills included. Its label, which the way of a wire never crosses either (notation 3.2, #685), is in what it reaches above
/// it, and across too but for a structure, whose label can pass the right edge of its frame. The name of the element under a
/// node of `ui`, its caption, is no more crossed, and is in what it reaches below it and across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Obstacle {
    pub block: Extent,
    pub reach: Extent,
    pub label: Option<Extent>,
    pub caption: Option<Extent>,
}

impl Scene<'_> {
    /// Whether a wire goes back a little to the left (notation 2.2): the block that it reaches starts left of the right edge
    /// of the one that it leaves, by less than [`route::SHORTER_BY`] and by less than half the width of that one.
    fn goes_back_a_little(&self, wire: usize) -> bool {
        let across = |node: Option<usize>| self.obstacles.get(node?).map(|obstacle| obstacle.block.x);
        let ends = self.nodes.get(wire).and_then(|&(from, to)| across(from).zip(across(to)));
        ends.is_some_and(|(from, to)| (1..route::SHORTER_BY.min(to.0 - from.0)).contains(&(from.1 - to.0)))
    }
}

impl Obstacle {
    /// Its block, then its label and its caption, which a wire crosses no more than its block.
    pub fn walls(self) -> impl Iterator<Item = Extent> {
        std::iter::once(self.block).chain(self.label).chain(self.caption)
    }
}

/// A box, across and down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Extent {
    pub x: Span,
    pub y: Span,
}

impl Extent {
    /// Whether the two meet, their edges included.
    pub fn meets(&self, other: &Extent) -> bool {
        self.x.0 <= other.x.1 && other.x.0 <= self.x.1 && self.y.0 <= other.y.1 && other.y.0 <= self.y.1
    }

    fn join(self, other: Extent) -> Extent {
        let join = |one: Span, other: Span| (one.0.min(other.0), one.1.max(other.1));
        Extent { x: join(self.x, other.x), y: join(self.y, other.y) }
    }

    pub fn of_segment(a: (i64, i64), b: (i64, i64)) -> Extent {
        Extent { x: (a.0.min(b.0), a.0.max(b.0)), y: (a.1.min(b.1), a.1.max(b.1)) }
    }
}

/// What the second tries of one body may read, in steps: a block, a wire or a place of a line. So much, and so much more
/// for each node and wire of the body, so that routing stays linear; past it, the first route stays, or the way found when a
/// better one is looked for. The searches for the wires that go back a little to the left have as much again.
const WORK: (usize, usize) = (1 << 18, 1 << 9);

/// The most that the first part of [`WORK`] comes to over all the bodies of a function: past 16 bodies, each has its share
/// of it.
const SHARED: usize = 1 << 22;

/// The states that a search comes to before it looks from the reader too, and the places that it looks at there: blocks
/// that close in on the reader are found so before the search has come to all that it can reach.
const FROM_THE_READER: usize = 512;

/// The steps that a state of the search counts for.
const STATE: usize = 8;

/// The states that one window holds at the most, which bounds its memory; past it, the first route stays.
const STATES: usize = 1 << 21;

/// How far the first window reaches around the two ends of a wire, in gaps between wires.
const WINDOW: i64 = 16;

/// The routes of a body, `routes` those of `route::automatic`, with another for each wire that crosses a node, when there is
/// a way round, and for each that goes back a little to the left, when there is a short way: the highest horizontal and the
/// lowest of the ways found come with them, for the frame to hold.
///
/// `finish` is `route::finish`, which comes last: a wire with waypoints that starts on a wire of its value (notation 2.4)
/// starts on the way found, or from its source when that way leaves its first point.
pub(crate) fn around_nodes(scene: &Scene<'_>, mut routes: Vec<Routed>, finish: impl Fn(Vec<Routed>) -> Vec<Routed>) -> (Vec<Routed>, Option<Span>) {
    let steps = WORK.0.min(SHARED / scene.bodies.max(1)) + WORK.1.saturating_mul(scene.obstacles.len() + scene.ends.len());
    let mut left = steps;
    let index =
        Index::of(scene.obstacles.iter().enumerate().flat_map(|(node, obstacle)| obstacle.walls().map(move |wall| (wall, node))).collect(), left);
    // Each wire that crosses a node or a label, with its place in the routes, in the order of the wires of the body; and
    // those that cross a block, whose ways are searched first: a block is never crossed, a label only when that is all
    // that the steps allow (notation 2.2, 3.2).
    let blocks = Index::new(scene.obstacles.iter().map(|obstacle| obstacle.block), left);
    let mut crossing: Vec<(usize, usize, usize)> = Vec::new();
    let mut through_blocks: BTreeSet<usize> = BTreeSet::new();
    let mut going_back: Vec<(usize, usize, usize)> = Vec::new();
    for (net, routed) in routes.iter().enumerate() {
        for (branch, (&wire, points)) in routed.wires.iter().zip(&routed.branches).enumerate() {
            if index.crossed(points) {
                crossing.push((wire, net, branch));
                if blocks.crossed(points) {
                    through_blocks.insert(wire);
                }
            } else if scene.goes_back_a_little(wire) {
                going_back.push((wire, net, branch));
            }
        }
    }
    if crossing.is_empty() && going_back.is_empty() {
        return (finish(routes), None);
    }
    crossing.sort_unstable();
    going_back.sort_unstable();
    // The wires that cross a node still.
    let mut pending: BTreeSet<usize> = crossing.iter().map(|&(wire, _, _)| wire).collect();
    // A block over one of the ends of a wire shuts it in: it keeps its route, which the ways of the others read.
    let shut = |at: &At, own: Option<usize>| index.any(&Extent::of_segment((at.x, at.y), (at.x, at.y)), |node, _| Some(node) != own);
    crossing.retain(|&(wire, _, _)| {
        let ends = scene.ends.get(wire).copied().flatten().zip(scene.nodes.get(wire));
        ends.is_some_and(|(ends, nodes)| !shut(&ends.from, nodes.0) && !shut(&ends.to, nodes.1))
    });
    // The wires as they are drawn, those with waypoints and the ways round a block of `route::finish` included, but for
    // those that cross a node and have a search.
    let mut body = Body::new(scene);
    for routed in &finish(routes.clone()) {
        for (&wire, points) in routed.wires.iter().zip(&routed.branches) {
            if crossing.binary_search_by_key(&wire, |&(wire, _, _)| wire).is_err() {
                body.drawn.extend(drawn(scene, wire, points));
            }
        }
    }
    body.merge();
    // The wires that have a way, when a better one may stand out of the window read: what it costs, and how far that went.
    let mut better: Vec<((usize, usize, usize), Reach)> = Vec::new();
    let mut order = crossing.clone();
    order.sort_by_key(|&(wire, _, _)| (!through_blocks.contains(&wire), wire));
    let mut waiting = order.as_slice();
    while let Some((&(wire, net, branch), others)) = waiting.split_first() {
        // No search takes less, and the next ones take no less.
        if left < scene.obstacles.len() + body.segments.len() {
            break;
        }
        waiting = others;
        let Some(routed) = routes.get_mut(net) else { continue };
        let found = trunk(routed, &pending, wire, &mut left).and_then(|trunk| Search::new(scene, &body, wire, &trunk)?.run(&mut left));
        if let (Some((way, wider)), Some(slot)) = (found, routed.branches.get_mut(branch)) {
            better.extend(wider.map(|reach| ((wire, net, branch), reach)));
            *slot = way.points;
            pending.remove(&wire);
        }
        // Its way, or the first route that it keeps.
        if let Some(points) = routed.branches.get(branch) {
            body.draw(scene, wire, points);
        }
    }
    // Then, with the steps left, a better way for those that may have one, the others where they are now.
    for ((wire, net, branch), reach) in better {
        let Some(after) = left.checked_sub(2 * (scene.obstacles.len() + body.drawn.len())) else { break };
        left = after;
        let Some(routed) = routes.get_mut(net) else { continue };
        body.drawn.retain(|segment| segment.wire != wire);
        body.merge();
        let found = trunk(routed, &pending, wire, &mut left).and_then(|trunk| Search::new(scene, &body, wire, &trunk)?.wider(reach, &mut left));
        if let Some(slot) = routed.branches.get_mut(branch) {
            if let Some(way) = found {
                *slot = way;
            }
            body.draw(scene, wire, slot);
        }
    }
    // The wires that found no steps left keep their first route, which the short ways keep clear of.
    for &(wire, net, branch) in waiting {
        if let Some(points) = routes.get(net).and_then(|routed| routed.branches.get(branch)) {
            body.lay(scene, wire, points);
        }
    }
    // Last, a short way for those that go back a little to the left, on as many steps again: the wires above have theirs.
    let mut left = steps;
    for (wire, net, branch) in going_back {
        let Some(after) = left.checked_sub(2 * (scene.obstacles.len() + body.drawn.len())) else { break };
        left = after;
        let Some(routed) = routes.get_mut(net) else { continue };
        body.drawn.retain(|segment| segment.wire != wire);
        // The wires of its value with waypoints do not move it: one that starts on the short way (notation 2.4) is drawn from the
        // source as long as that way is not laid.
        let source = scene.sources.get(wire).map(|&(source, _)| source);
        let has_via = |other: usize| scene.vias.get(other).is_some_and(Option::is_some);
        let aside: Vec<Drawn> = body.drawn.extract_if(.., |segment| segment.source == source && has_via(segment.wire)).collect();
        body.merge();
        let found = trunk(routed, &pending, wire, &mut left)
            .and_then(|trunk| Search::new(scene, &body, wire, &trunk)?.between_its_ends(routed.branches.get(branch)?, &mut left));
        body.drawn.extend(aside);
        if let Some(slot) = routed.branches.get_mut(branch) {
            // One of them that starts on the first route alone, as a file can say, would lose its start: the wire keeps that route.
            let loses = |way: &[(i64, i64)], at| route::prefix_to(slot.as_slice(), at).is_some() && route::prefix_to(way, at).is_none();
            let mut starts = scene.vias.iter().zip(scene.sources).filter(|(_, other)| Some(other.0) == source);
            if let Some(way) = found
                && !starts.any(|(via, _)| via.as_ref().and_then(|via| via.first()).is_some_and(|&at| loses(&way, at)))
            {
                *slot = way;
                // Its new route counts below with the ways found.
                crossing.push((wire, net, branch));
            }
            body.lay(scene, wire, slot);
        }
    }
    let mut reached: Option<Span> = None;
    let mut changed: BTreeSet<usize> = BTreeSet::new();
    for &(wire, net, branch) in crossing.iter().filter(|(wire, _, _)| !pending.contains(wire)) {
        changed.insert(net);
        let ends = scene.ends.get(wire).copied().flatten().map(|ends| [ends.from.y, ends.to.y]);
        let way = routes.get(net).and_then(|routed| routed.branches.get(branch));
        for &(_, y) in way.into_iter().flatten().filter(|(_, y)| !ends.is_some_and(|ends| ends.contains(y))) {
            reached = Some(reached.map_or((y, y), |(high, low)| (high.min(y), low.max(y))));
        }
    }
    for net in changed {
        if let Some(routed) = routes.get_mut(net) {
            routed.junctions = route::junctions(&routed.branches);
        }
    }
    (finish(routes), reached)
}

/// The routes of the value of `wire` that cross no node, but its own; none when reading them takes more than `left`.
fn trunk<'a>(routed: &'a Routed, pending: &BTreeSet<usize>, wire: usize, left: &mut usize) -> Option<Vec<&'a [(i64, i64)]>> {
    *left = left.checked_sub(routed.wires.len())?;
    let kept = routed.wires.iter().zip(&routed.branches).filter(|&(other, _)| *other != wire && !pending.contains(other));
    Some(kept.map(|(_, points)| points.as_slice()).collect())
}

/// What every search of a body reads.
struct Body {
    /// As [`passes`] gives them.
    passes: (Vec<i64>, Vec<i64>),
    /// As [`names`] gives them.
    names: Span,
    /// The wires as they are drawn.
    drawn: Vec<Drawn>,
    /// The same, what several of one value share once: a trunk is crossed once, however many read it.
    segments: Vec<Drawn>,
    /// The box of all that the body draws: what the nodes reach, and the wires.
    all: Option<Extent>,
}

impl Body {
    /// Without its wires.
    fn new(scene: &Scene<'_>) -> Body {
        let all = scene.obstacles.iter().map(|obstacle| obstacle.reach).reduce(Extent::join);
        Body { passes: passes(scene.obstacles), names: names(scene), drawn: Vec::new(), segments: Vec::new(), all }
    }

    /// Adds a wire, routed by `points`, as `route::finish` draws it.
    fn draw(&mut self, scene: &Scene<'_>, wire: usize, points: &[(i64, i64)]) {
        let from = self.drawn.len();
        self.lay(scene, wire, points);
        self.add(from);
    }

    /// Adds a wire to `drawn` alone: [`Body::merge`] makes its segments.
    fn lay(&mut self, scene: &Scene<'_>, wire: usize, points: &[(i64, i64)]) {
        let Some(Some(ends)) = scene.ends.get(wire) else { return };
        self.drawn.extend(drawn(scene, wire, &route::round_its_block(ends, points.to_vec())));
    }

    /// Its segments, from all that it draws.
    fn merge(&mut self) {
        self.segments.clear();
        self.add(0);
    }

    /// Adds to its segments those drawn from the place `from` on.
    fn add(&mut self, from: usize) {
        let new = self.drawn.get(from..).unwrap_or_default();
        self.all = new.iter().map(Drawn::area).chain(self.all).reduce(Extent::join);
        self.segments.extend(new);
        self.segments.sort();
        self.segments.dedup_by(|next, last| {
            let one = (next.source, next.horizontal, next.at) == (last.source, last.horizontal, last.at) && next.along.0 <= last.along.1;
            if one {
                last.along.1 = last.along.1.max(next.along.1);
            }
            one
        });
    }
}

/// Where the names of the terminals on the left of the frame end, and where those on the right start.
fn names(scene: &Scene<'_>) -> Span {
    let ends = || scene.ends.iter().zip(scene.nodes).filter_map(|(ends, nodes)| Some((ends.as_ref()?, nodes)));
    let left = ends().filter(|(_, nodes)| nodes.0.is_none()).map(|(ends, _)| ends.from.x).max();
    let right = ends().filter(|(_, nodes)| nodes.1.is_none()).map(|(ends, _)| ends.to.x).min();
    (left.unwrap_or(i64::MIN), right.unwrap_or(i64::MAX))
}

/// A segment of a wire as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Drawn {
    source: Option<End>,
    /// What it runs along, across for a horizontal and down for a vertical, and where.
    horizontal: bool,
    at: i64,
    along: Span,
    wire: usize,
}

impl Drawn {
    fn area(&self) -> Extent {
        let at = (self.at, self.at);
        if self.horizontal { Extent { x: self.along, y: at } } else { Extent { x: at, y: self.along } }
    }
}

fn drawn<'a>(scene: &Scene<'_>, wire: usize, points: &'a [(i64, i64)]) -> impl Iterator<Item = Drawn> + 'a {
    let source = scene.sources.get(wire).map(|&(source, _)| source);
    points.windows(2).filter_map(move |pair| {
        let &[a, b] = pair else { return None };
        let area = Extent::of_segment(a, b);
        let horizontal = a.1 == b.1;
        Some(Drawn { horizontal, along: if horizontal { area.x } else { area.y }, at: if horizontal { a.1 } else { a.0 }, source, wire })
    })
}

/// The blocks of a body in a tree of boxes, so that a segment finds those it meets without reading them all. In the order
/// of a walk: each box with where the walk goes on past what it holds, and the node whose block it is.
struct Index {
    boxes: Vec<(Extent, usize, Option<usize>)>,
    /// The boxes that it may read still; past them, it finds nothing.
    left: Cell<usize>,
}

impl Index {
    fn new(areas: impl Iterator<Item = Extent>, left: usize) -> Index {
        Index::of(areas.enumerate().map(|(node, area)| (area, node)).collect(), left)
    }

    /// The same, each box with the node it belongs to: a node may have several.
    fn of(mut order: Vec<(Extent, usize)>, left: usize) -> Index {
        let mut index = Index { boxes: Vec::with_capacity(2 * order.len()), left: Cell::new(left) };
        index.add(&mut order, true);
        index
    }

    /// Adds the boxes of `order`, cut in halves across then down in turn, and gives the box that holds them all.
    fn add(&mut self, order: &mut [(Extent, usize)], across: bool) -> Option<Extent> {
        if let &mut [(area, node)] = order {
            self.boxes.push((area, self.boxes.len() + 1, Some(node)));
            return Some(area);
        }
        let middle = order.len() / 2;
        if middle == 0 {
            return None;
        }
        order.select_nth_unstable_by_key(middle, |&(area, node)| (if across { area.x } else { area.y }, node));
        let (low, high) = order.split_at_mut(middle);
        let at = self.boxes.len();
        // Its box and its end come once what it holds is added.
        self.boxes.push((Extent { x: (0, 0), y: (0, 0) }, 0, None));
        let area = self.add(low, !across)?.join(self.add(high, !across)?);
        let end = self.boxes.len();
        if let Some(slot) = self.boxes.get_mut(at) {
            *slot = (area, end, None);
        }
        Some(area)
    }

    /// Whether `is` holds of a node whose block meets `area`, given the node and its block.
    fn any(&self, area: &Extent, mut is: impl FnMut(usize, &Extent) -> bool) -> bool {
        let mut at = 0;
        while let Some((held, end, node)) = self.boxes.get(at) {
            let Some(left) = self.left.get().checked_sub(1) else { return false };
            self.left.set(left);
            if !held.meets(area) {
                at = *end;
                continue;
            }
            if node.is_some_and(|node| is(node, held)) {
                return true;
            }
            at += 1;
        }
        false
    }

    /// Whether a wire crosses a block (notation 2.2), the edges of the block included, but within a terminal of the ends of
    /// the wire, and for a vertical on the edge where two blocks touch, where a channel without room brings it.
    fn crossed(&self, points: &[(i64, i64)]) -> bool {
        let last = points.len().saturating_sub(2);
        points.windows(2).enumerate().any(|(index, pair)| {
            let &[a, b] = pair else { return false };
            let area = Extent::of_segment(if index == 0 { toward(a, b) } else { a }, if index == last { toward(b, a) } else { b });
            let x = a.0;
            self.any(&area, |_, block| {
                // Down its edge, but where blocks that touch it there stand beside all that it passes of it.
                let mut beside: Vec<Span> = Vec::new();
                let passed = (area.y.0.max(block.y.0), area.y.1.min(block.y.1));
                if a.0 == b.0 {
                    self.any(&Extent { x: area.x, y: passed }, |_, other| {
                        if (x == block.x.0 && other.x.1 == x) || (x == block.x.1 && other.x.0 == x) {
                            beside.push(other.y);
                        }
                        false
                    });
                }
                beside.sort_unstable();
                let covered = beside.iter().fold(passed.0, |down, other| if other.0 <= down { down.max(other.1) } else { down });
                beside.is_empty() || covered < passed.1
            })
        })
    }
}

/// `from` moved by a terminal toward `to`, no further than `to`.
fn toward(from: (i64, i64), to: (i64, i64)) -> (i64, i64) {
    let by = |from: i64, to: i64| from + (to - from).clamp(-style::terminal(), style::terminal());
    (by(from.0, to.0), by(from.1, to.1))
}

/// How much longer a way may go not to run within 8 of another wire, or below the main chain: by so many times the length
/// it runs there.
const APART: i64 = 32;
/// The same, within 8 of a node or over a name.
const CLEAR: i64 = 4;
/// How much longer a way may go not to cross a wire, in gaps between wires.
const CROSSING: i64 = 20;

/// What a way costs: its length, with what it may be longer for, then its bends. In one number, the bends in its low bits:
/// the search compares costs more than it does anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cost(i64);

impl Cost {
    const NONE: Cost = Cost(0);
    const ONE_BEND: Cost = Cost(1);
    /// More bends than a way over the lines of a window has.
    const BENDS: i64 = 1 << 20;

    /// Longer by `length`.
    fn along(self, length: i64) -> Cost {
        Cost(self.0.saturating_add(length.saturating_mul(Cost::BENDS)))
    }

    fn and(self, other: Cost) -> Cost {
        Cost(self.0.saturating_add(other.0))
    }
}

/// A state of the search, by its index: a place of the lines, and whether the way runs across there or down.
type State = u32;

/// Where the way to a state comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Before {
    /// Nowhere: no way is known.
    Nothing,
    /// The source of the wire.
    Source,
    /// A route of the trunk, by its index.
    Trunk(u32),
    State(State),
}

/// What the lines of one direction read.
struct Along {
    /// The places on each line.
    places: Vec<i64>,
    /// The blocks and what the nodes reach, each along the lines, then across them.
    blocks: Vec<(Span, Span)>,
    reaches: Vec<(Span, Span)>,
    /// The wires that run along the lines, then those that run across them: each with what it runs along, where, and
    /// whether it is of the value of the wire.
    beside: Vec<(Span, i64, bool)>,
    over: Vec<(Span, i64, bool)>,
}

/// Where a wire may pass the nodes, across and down, each in order: 8 left and right of what each reaches; above and below it, 16 as a
/// track does, or 8 where another node leaves less than twice that.
fn passes(obstacles: &[Obstacle]) -> (Vec<i64>, Vec<i64>) {
    let index = Index::new(obstacles.iter().map(|obstacle| obstacle.reach), WORK.1.saturating_mul(obstacles.len()));
    let (gap, clear) = (style::wire_gap(), style::clear());
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for (node, Obstacle { reach, .. }) in obstacles.iter().enumerate() {
        xs.extend([reach.x.0 - gap, reach.x.1 + gap]);
        let far = |y: Span| if index.any(&Extent { x: reach.x, y }, |other, _| other != node) { gap } else { clear };
        ys.push(reach.y.0 - far((reach.y.0 - 2 * clear + 1, reach.y.0)));
        ys.push(reach.y.1 + far((reach.y.1, reach.y.1 + 2 * clear - 1)));
    }
    for places in [&mut xs, &mut ys] {
        places.sort_unstable();
        places.dedup();
    }
    (xs, ys)
}

/// The search of a way for one wire.
struct Search<'a> {
    scene: &'a Scene<'a>,
    body: &'a Body,
    trunk: &'a [&'a [(i64, i64)]],
    from: At,
    to: At,
    source: End,
    /// The node it leaves and the one it reaches.
    nodes: (Option<usize>, Option<usize>),
    /// The height below which the wire stays out: the main chain, but for an error.
    floor: Option<i64>,
    /// Whether it looks for the short way of a wire that goes back a little: no stretch of its own within 8 of a wire of
    /// another value, at any length, and from the short ways of its value all along.
    back: bool,
}

impl<'a> Search<'a> {
    fn new(scene: &'a Scene<'a>, body: &'a Body, wire: usize, trunk: &'a [&'a [(i64, i64)]]) -> Option<Search<'a>> {
        let Ends { from, to, .. } = scene.ends.get(wire).copied().flatten()?;
        let &(source, error) = scene.sources.get(wire)?;
        Some(Search { scene, body, trunk, from, to, source, nodes: *scene.nodes.get(wire)?, floor: scene.axis.filter(|_| !error), back: false })
    }

    /// The way of least cost in a window around the two ends, fourfold as wide each time that it holds none, up to all that
    /// the body holds; none when there is none, or when `left` steps are not enough. With it, when a way that leaves that
    /// window could cost less, where `wider` goes on from.
    fn run(&self, left: &mut usize) -> Option<(Way, Option<Reach>)> {
        let widest = self.widest();
        let mut around = WINDOW * style::wire_gap();
        loop {
            if let Some(way) = self.within(around, left, Cost(i64::MAX)).ok()? {
                let reach = Reach { cost: way.cost, around };
                return Some((way, self.may_be_better(reach).then_some(reach)));
            }
            if around >= widest {
                return None;
            }
            around = around.saturating_mul(4).min(widest);
        }
    }

    /// The best way that costs less than that of `reach`, in windows twice as wide each time, as long as a way that leaves
    /// them could cost less and `left` steps are enough.
    fn wider(&self, mut reach: Reach, left: &mut usize) -> Option<Vec<(i64, i64)>> {
        let mut found = None;
        while self.may_be_better(reach) {
            reach.around = reach.around.saturating_mul(2).min(self.widest());
            let Ok(way) = self.within(reach.around, left, reach.cost) else { break };
            if let Some(way) = way {
                reach.cost = way.cost;
                found = Some(way.points);
            }
        }
        found
    }

    /// Whether a way that leaves the window of `reach` could cost less than the one found: it goes as far out, and back.
    fn may_be_better(&self, reach: Reach) -> bool {
        let ends = self.ends();
        let outside = Cost::NONE.along((ends.x.1 - ends.x.0) + (ends.y.1 - ends.y.0) + 2 * reach.around);
        reach.around < self.widest() && outside < reach.cost
    }

    /// The way of least cost between the heights of the two ends, of those that keep 8 from the wires of other values, when it
    /// is shorter than `first`, the route of the wire, by more than [`route::SHORTER_BY`]. It crosses the main chain only
    /// where the ends stand on its two sides, so the chain bounds it no further.
    fn between_its_ends(&self, first: &[(i64, i64)], left: &mut usize) -> Option<Vec<(i64, i64)>> {
        let ends = self.ends();
        let around = WINDOW * style::wire_gap();
        let window = Extent { x: (ends.x.0 - around, ends.x.1 + around), y: ends.y };
        let way = Search { floor: None, back: true, ..*self }.inside(&window, left, Cost(i64::MAX)).ok()??.points;
        // The wires of other values that either may cross.
        let near = first.iter().chain(&way).map(|&at| Extent::of_segment(at, at)).reduce(Extent::join)?;
        let segments = self.body.segments.iter();
        let others: Vec<&Drawn> = segments.filter(|other| other.source != Some(self.source) && other.area().meets(&near)).collect();
        *left = left.checked_sub(self.body.segments.len() + (first.len() + way.len()) * others.len())?;
        (held_against(first, &others) - held_against(&way, &others) > route::SHORTER_BY).then_some(way)
    }

    fn ends(&self) -> Extent {
        Extent::of_segment((self.from.x, self.from.y), (self.to.x, self.to.approach))
    }

    /// How far a window reaches that holds all that the body draws, with room around it for a wire that goes over it.
    fn widest(&self) -> i64 {
        let ends = self.ends();
        let all = self.body.all.map_or(ends, |all| all.join(ends));
        [ends.x.0, self.scene.width - ends.x.1, ends.y.0 - all.y.0, all.y.1 - ends.y.1].into_iter().fold(0, i64::max) + 2 * style::clear()
    }

    /// The way of least cost in the window that reaches `around` the two ends, when there is one that costs less than `least`.
    fn within(&self, around: i64, left: &mut usize, least: Cost) -> Result<Option<Way>, Stop> {
        let ends = self.ends();
        let window = Extent { x: (ends.x.0 - around, ends.x.1 + around), y: (ends.y.0 - around, ends.y.1 + around) };
        self.inside(&window, left, least)
    }

    /// The way of least cost in `window`, when there is one that costs less than `least`.
    fn inside(&self, window: &Extent, left: &mut usize, least: Cost) -> Result<Option<Way>, Stop> {
        let trunk: usize = self.trunk.iter().map(|points| points.len()).sum();
        *left = left.checked_sub(self.scene.obstacles.len() + self.body.segments.len() + trunk).ok_or(Stop::OutOfSteps)?;
        Window::new(self, window).map_or(Ok(None), |window| window.run(left, least))
    }

    /// Whether no block but that of `own` meets `area`.
    fn free(&self, area: &Extent, own: Option<usize>) -> bool {
        self.scene.obstacles.iter().enumerate().all(|(node, obstacle)| Some(node) == own || !obstacle.walls().any(|wall| wall.meets(area)))
    }
}

/// The length of a route, with what a search adds to it for each of the wires `others` that it crosses.
fn held_against(points: &[(i64, i64)], others: &[&Drawn]) -> i64 {
    let mut length = 0;
    for pair in points.windows(2) {
        let &[a, b] = pair else { continue };
        let area = Extent::of_segment(a, b);
        length += (area.x.1 - area.x.0) + (area.y.1 - area.y.0);
        for other in others {
            if other.horizontal != (a.1 == b.1) && other.area().meets(&area) {
                length += CROSSING * style::wire_gap();
            }
        }
    }
    length
}

/// A way found, and what it costs up to the last place before its reader.
struct Way {
    cost: Cost,
    points: Vec<(i64, i64)>,
}

/// What a way found costs, and how far around the two ends the window reached that holds it.
#[derive(Clone, Copy, Debug)]
struct Reach {
    cost: Cost,
    around: i64,
}

/// Why a search stops before it has read its window.
enum Stop {
    /// It went past its budget.
    OutOfSteps,
    /// Blocks close in on one of the ends of the wire, so that no window holds a way.
    Closed,
}

/// The search in a window: what it holds, and the lines there.
struct Window<'a> {
    search: &'a Search<'a>,
    /// Where it stands.
    area: Extent,
    /// The horizontals, whose places are the verticals, then the verticals, whose places are the horizontals.
    horizontals: Along,
    verticals: Along,
    start: (usize, usize),
    /// Whether a way may leave the source there, or only the trunk.
    from_source: bool,
    goal: (usize, usize),
    /// Whether the way runs across into its reader, or down or up.
    across: bool,
    /// The bits that the place of a state across takes in its index.
    row: u32,
}

impl<'a> Window<'a> {
    /// None when a block shuts in one of the ends of the wire.
    fn new(search: &'a Search<'a>, window: &Extent) -> Option<Window<'a>> {
        let Search { scene, from, to, .. } = *search;
        let gap = style::wire_gap();
        let block_of = |node: Option<usize>| node.and_then(|node| scene.obstacles.get(node)).map(|obstacle| obstacle.block);
        // What stands within 8 of the window counts in it.
        let near = Extent { x: (window.x.0 - gap, window.x.1 + gap), y: (window.y.0 - gap, window.y.1 + gap) };
        // A label is in what its node reaches, but for that of a structure, which can pass the right edge of its frame.
        let obstacles: Vec<&Obstacle> =
            scene.obstacles.iter().filter(|obstacle| obstacle.walls().fold(obstacle.reach, Extent::join).meets(&near)).collect();
        let segments: Vec<&Drawn> = search.body.segments.iter().filter(|segment| segment.area().meets(&near)).collect();
        let across = matches!(to.side, Side::Left | Side::Right);
        let within = |places: &[i64], span: Span| -> Vec<i64> {
            let (low, high) = (places.partition_point(|&place| place < span.0), places.partition_point(|&place| place <= span.1));
            places.get(low..high).unwrap_or_default().to_vec()
        };
        let (mut xs, mut ys) = (within(&search.body.passes.0, window.x), within(&search.body.passes.1, window.y));
        ys.extend([from.y, to.approach]);
        if !across {
            xs.push(to.x);
        }
        xs.extend([search.body.names.0.saturating_add(gap), search.body.names.1.saturating_sub(gap)]);
        for segment in &segments {
            if segment.horizontal { &mut ys } else { &mut xs }.extend([segment.at - gap, segment.at + gap]);
        }
        for pair in search.trunk.iter().flat_map(|points| points.windows(2)) {
            let &[a, b] = pair else { continue };
            if a.1 == b.1 { ys.push(a.1) } else { xs.push(a.0) }
        }
        // The ends and the frame leave a way beside a block too; a label is a block for this.
        let walls = || obstacles.iter().flat_map(|obstacle| obstacle.walls());
        let edges_across = walls().flat_map(|wall| [wall.x.0, wall.x.1]).chain([from.x, to.x, 0, scene.width]);
        let edges_down = walls().flat_map(|wall| [wall.y.0, wall.y.1]);
        through_each_gap(&mut xs, edges_across.collect());
        through_each_gap(&mut ys, edges_down.collect());
        xs.retain(|&x| 0 < x && x < scene.width && window.x.0 <= x && x <= window.x.1);
        ys.retain(|&y| window.y.0 <= y && y <= window.y.1);
        // It leaves its source to the right, up to the first place past its block, and reaches its reader from the last
        // place before the block, or from above or below: no other block stands there.
        // An order starts at a label, above the block or beside it.
        let beside = |block: &Extent, y: i64| block.y.0 <= y && y <= block.y.1;
        let past = block_of(search.nodes.0).filter(|block| beside(block, from.y)).map_or(from.x, |block| block.x.1.max(from.x));
        let first = xs.partition_point(|&x| x <= past);
        if !search.free(&Extent::of_segment((from.x, from.y), (*xs.get(first)?, from.y)), search.nodes.0) {
            return None;
        }
        let (last, into) = if across {
            let before = block_of(search.nodes.1).map_or(to.x, |block| block.x.0.min(to.x));
            let last = xs.partition_point(|&x| x < before).checked_sub(1)?;
            (last, Extent::of_segment((*xs.get(last)?, to.y), (to.x, to.y)))
        } else {
            (xs.binary_search(&to.x).ok()?, Extent::of_segment((to.x, to.approach), (to.x, to.y)))
        };
        // Whether a stretch across at `y` runs beside a wire of another value: such a short way neither leaves its source nor
        // comes to its reader so. One that goes back comes to it across.
        let beside = |y: i64, x: Span| {
            let mut others = segments.iter().filter(|other| other.horizontal && other.source != Some(search.source));
            others.any(|other| (other.at - y).abs() < gap && other.along.0 < x.1 && x.0 < other.along.1)
        };
        if !search.free(&into, search.nodes.1) || (search.back && beside(to.y, into.x)) {
            return None;
        }
        let from_source = !(search.back && beside(from.y, (from.x, *xs.get(first)?)));
        let start = (first, ys.binary_search(&from.y).ok()?);
        let goal = (last, ys.binary_search(&to.approach).ok()?);
        let runs = |horizontal: bool| -> Vec<(Span, i64, bool)> {
            let runs = segments.iter().filter(|segment| segment.horizontal == horizontal);
            runs.map(|segment| (segment.along, segment.at, segment.source == Some(search.source))).collect()
        };
        let turned = |area: Extent, across: bool| if across { (area.x, area.y) } else { (area.y, area.x) };
        let along = |places: Vec<i64>, across: bool| Along {
            places,
            blocks: obstacles.iter().flat_map(|obstacle| obstacle.walls()).map(|wall| turned(wall, across)).collect(),
            reaches: obstacles.iter().map(|obstacle| turned(obstacle.reach, across)).collect(),
            beside: runs(across),
            over: runs(!across),
        };
        let row = xs.len().next_power_of_two().trailing_zeros();
        let (horizontals, verticals) = (along(xs, true), along(ys, false));
        Some(Window { search, area: *window, horizontals, verticals, start, from_source, goal, across, row })
    }

    fn state(&self, across: usize, down: usize, horizontal: bool) -> usize {
        (((down << self.row) | across) << 1) | usize::from(!horizontal)
    }

    /// The place of a state by its indices, and its direction.
    fn place(&self, state: usize) -> (usize, usize, bool) {
        let at = state >> 1;
        (at & ((1 << self.row) - 1), at >> self.row, state & 1 == 0)
    }

    fn at(&self, state: usize) -> Option<(i64, i64)> {
        let (across, down, _) = self.place(state);
        Some((*self.horizontals.places.get(across)?, *self.verticals.places.get(down)?))
    }

    /// The way of least cost in the window, when there is one that costs less than `least`.
    fn run(&self, left: &mut usize, least: Cost) -> Result<Option<Way>, Stop> {
        let (columns, rows) = (self.horizontals.places.len(), self.verticals.places.len());
        let count = rows.saturating_mul(2 << self.row);
        if count > STATES {
            return Err(Stop::OutOfSteps);
        }
        *left = left.checked_sub(count / 8).ok_or(Stop::OutOfSteps)?;
        let goal = self.state(self.goal.0, self.goal.1, self.across);
        let mut known = Known { least, costs: vec![(Cost(i64::MAX), Before::Nothing); count], open: BinaryHeap::new() };
        self.starts(&mut known, left)?;
        let mut lines: Lines = vec![None; rows + columns];
        let (mut come_to, mut open) = (0usize, false);
        while let Some(Reverse((estimate, index))) = known.open.pop() {
            let state = index as usize;
            let (Some(&(cost, _)), Some(&(least, _))) = (known.costs.get(state), known.costs.get(goal)) else { continue };
            // Every way as good is come to before the search ends, so that the tie between them is that of `reach`.
            if estimate > least {
                break;
            }
            // Come to since at a lower cost, or there.
            if state == goal || self.estimate(cost, state) != Some(estimate) {
                continue;
            }
            *left = left.checked_sub(STATE).ok_or(Stop::OutOfSteps)?;
            come_to += 1;
            if come_to == FROM_THE_READER && self.closed(&known, &mut lines, left)? {
                return Err(Stop::Closed);
            }
            let (across, down, horizontal) = self.place(state);
            open |= self.leads_out(across, down);
            let before = Before::State(index);
            self.reach(&mut known, self.state(across, down, !horizontal), cost.and(Cost::ONE_BEND), before);
            let along = if horizontal { across } else { down };
            let line = self.line_of(&mut lines, state, left)?;
            for (between, next) in [(along.wrapping_sub(1), along.wrapping_sub(1)), (along, along + 1)] {
                if let Some(&step) = line.get(between).filter(|&&step| step != i64::MAX) {
                    let next = if horizontal { self.state(next, down, true) } else { self.state(across, next, false) };
                    self.reach(&mut known, next, cost.along(step), before);
                }
            }
        }
        let cost = known.costs.get(goal).map_or(Cost(i64::MAX), |&(cost, _)| cost);
        match self.path(&known, goal) {
            // It came to all that it can reach.
            None if !open && known.least == Cost(i64::MAX) => Err(Stop::Closed),
            points => Ok(points.map(|points| Way { cost, points })),
        }
    }

    /// The line that a state runs along, read when a search first comes to it.
    fn line_of<'l>(&self, lines: &'l mut Lines, state: usize, left: &mut usize) -> Result<&'l [i64], Stop> {
        let (across, down, horizontal) = self.place(state);
        let (on, line) = if horizontal { (&self.horizontals, down) } else { (&self.verticals, self.verticals.places.len() + across) };
        let (Some(line), Some(at)) = (lines.get_mut(line), self.at(state)) else { return Ok(&[]) };
        if line.is_none() {
            *left =
                left.checked_sub(on.places.len() + on.blocks.len() + on.reaches.len() + on.beside.len() + on.over.len()).ok_or(Stop::OutOfSteps)?;
        }
        Ok(line.get_or_insert_with(|| self.line(horizontal, if horizontal { at.1 } else { at.0 })))
    }

    /// Whether a way through a place of the window may go on out of it, the frame aside.
    fn leads_out(&self, across: usize, down: usize) -> bool {
        (across == 0 && self.area.x.0 > 0)
            || (across + 1 == self.horizontals.places.len() && self.area.x.1 < self.search.scene.width)
            || down == 0
            || down + 1 == self.verticals.places.len()
    }

    /// Whether blocks close in on the reader: from there, back, every place is come to, [`FROM_THE_READER`] of them at the
    /// most, and none leads out of the window or is one that the search knows a way to.
    fn closed(&self, known: &Known, lines: &mut Lines, left: &mut usize) -> Result<bool, Stop> {
        let mut come_to = BTreeSet::from([self.goal]);
        let mut pending = vec![self.goal];
        while let Some((across, down)) = pending.pop() {
            let known = |horizontal| known.costs.get(self.state(across, down, horizontal)).is_some_and(|&(cost, _)| cost < Cost(i64::MAX));
            if come_to.len() > FROM_THE_READER || self.leads_out(across, down) || known(true) || known(false) {
                return Ok(false);
            }
            *left = left.checked_sub(STATE).ok_or(Stop::OutOfSteps)?;
            for horizontal in [true, false] {
                let along = if horizontal { across } else { down };
                let line = self.line_of(lines, self.state(across, down, horizontal), left)?;
                for (between, next) in [(along.wrapping_sub(1), along.wrapping_sub(1)), (along, along + 1)] {
                    let next = if horizontal { (next, down) } else { (across, next) };
                    if line.get(between).is_some_and(|&step| step != i64::MAX) && come_to.insert(next) {
                        pending.push(next);
                    }
                }
            }
        }
        Ok(true)
    }

    /// Where a way starts: past the source, and at each place of the trunk of its value past there. One that goes back starts
    /// left of there too, on what never left the heights of its two ends: a short way, not a route over the nodes.
    fn starts(&self, known: &mut Known, left: &mut usize) -> Result<(), Stop> {
        let (xs, ys) = (&self.horizontals.places, &self.verticals.places);
        for (index, points) in (0u32..).zip(self.search.trunk) {
            let mut cost = Cost::NONE;
            let mut between = self.search.back;
            for pair in points.windows(2) {
                let &[a, b] = pair else { continue };
                let horizontal = a.1 == b.1;
                between &= self.area.y.0 <= a.1 && a.1 <= self.area.y.1;
                let (places, line, from, to) =
                    if horizontal { (xs, ys.binary_search(&a.1), a.0, b.0) } else { (ys, xs.binary_search(&a.0), a.1, b.1) };
                if let Ok(line) = line {
                    let (low, high) = (places.partition_point(|&place| place < from.min(to)), places.partition_point(|&place| place <= from.max(to)));
                    *left = left.checked_sub(high.saturating_sub(low)).ok_or(Stop::OutOfSteps)?;
                    for (at, &place) in places.iter().enumerate().take(high).skip(low) {
                        let (across, down) = if horizontal { (at, line) } else { (line, at) };
                        if between || across >= self.start.0 {
                            self.reach(known, self.state(across, down, horizontal), cost.along((place - from).abs()), Before::Trunk(index));
                        }
                    }
                }
                cost = cost.along((to - from).abs()).and(Cost::ONE_BEND);
            }
        }
        let start = self.state(self.start.0, self.start.1, true);
        if let Some((x, _)) = self.at(start).filter(|_| self.from_source) {
            self.reach(known, start, Cost::NONE.along(x - self.search.from.x), Before::Source);
        }
        Ok(())
    }

    /// What a way through a state costs at the least: straight on to the goal, or with the bends that it needs.
    fn estimate(&self, cost: Cost, state: usize) -> Option<Cost> {
        let (at, end) = (self.at(state)?, self.at(self.state(self.goal.0, self.goal.1, self.across))?);
        let (across, down) = ((end.0 - at.0).abs(), (end.1 - at.1).abs());
        let off = if self.across { down } else { across };
        let bends = match self.place(state).2 == self.across {
            true if off == 0 => 0,
            true => 2,
            false => 1,
        };
        Some(cost.along(across + down).and(Cost(bends)))
    }

    /// Keeps a way to a state when it is better than the one known, or as good and straight on where the other bends: so
    /// the last bends come as early as they can.
    fn reach(&self, known: &mut Known, state: usize, cost: Cost, before: Before) {
        let (Some(estimate), Some(slot), Ok(index)) = (self.estimate(cost, state), known.costs.get_mut(state), State::try_from(state)) else {
            return;
        };
        let bends = |before: Before| matches!(before, Before::State(other) if self.place(other as usize).2 != self.place(state).2);
        if cost < slot.0 && estimate < known.least {
            *slot = (cost, before);
            known.open.push(Reverse((estimate, index)));
        } else if cost == slot.0 && bends(slot.1) && !bends(before) {
            slot.1 = before;
        }
    }

    /// What the line at `at` costs between each two places next to each other on it; `i64::MAX` where a block stands, and
    /// where no way goes: back over where it leaves its source, and into its reader but by its side.
    fn line(&self, horizontal: bool, at: i64) -> Vec<i64> {
        let on = if horizontal { &self.horizontals } else { &self.verticals };
        let gap = style::wire_gap();
        let count = on.places.len().saturating_sub(1);
        // The stretches between two places that `span` meets, its ends included.
        let between = |span: Span| {
            let low = on.places.partition_point(|&place| place < span.0).saturating_sub(1);
            low..on.places.partition_point(|&place| place <= span.1).min(count).max(low)
        };
        let mut steps: Vec<i64> = on.places.windows(2).map(|pair| if let &[low, high] = pair { high - low } else { i64::MAX }).collect();
        // What each stretch costs more for each of its units, as it changes from one stretch to the next: `span` covers the
        // stretches between its first and its last, and those two in part.
        let mut changes = vec![0i64; count + 1];
        let mut add = |span: Span, times: i64| {
            let range = between(span);
            let Some(last) = range.end.checked_sub(1).filter(|&last| last >= range.start) else { return };
            for at in [range.start, last].into_iter().take(range.len()) {
                if let (Some(step), Some(&[low, high])) = (steps.get_mut(at), on.places.get(at..at + 2)) {
                    *step += times * (high.min(span.1) - low.max(span.0)).max(0);
                }
            }
            if last > range.start + 1 {
                for (at, by) in [(range.start + 1, times), (last, -times)] {
                    if let Some(change) = changes.get_mut(at) {
                        *change += by;
                    }
                }
            }
        };
        const ALL: Span = (i64::MIN, i64::MAX);
        if !horizontal && (at < self.search.body.names.0 || at > self.search.body.names.1) {
            add(ALL, CLEAR);
        }
        match self.search.floor {
            Some(floor) if !horizontal => add((floor, i64::MAX), APART),
            Some(floor) if at > floor => add(ALL, APART),
            _ => {}
        }
        for &(along, across) in &on.reaches {
            if (across.0 - at).max(at - across.1) < gap {
                add(along, CLEAR);
            }
        }
        for &(along, other, _) in &on.beside {
            if (other - at).abs() < gap {
                add(along, APART);
            }
        }
        for &(along, other, own) in &on.over {
            // A wire of its value that ends here is its trunk, not one that it crosses.
            if if own { along.0 < at && at < along.1 } else { along.0 <= at && at <= along.1 } {
                let between = on.places.partition_point(|&place| place <= other).checked_sub(1);
                let on_a_place = between.and_then(|at| on.places.get(at)) == Some(&other);
                if let Some(step) = between.and_then(|between| steps.get_mut(between))
                    && !(own && on_a_place)
                {
                    *step += CROSSING * gap;
                }
            }
        }
        let mut times = 0;
        for ((step, pair), change) in steps.iter_mut().zip(on.places.windows(2)).zip(&changes) {
            times += change;
            if let &[low, high] = pair {
                *step += times * (high - low);
            }
        }
        // The blocks on it, in order, those that overlap in one. For a wire that goes back, a wire of another value is one to
        // what runs beside it, its ends aside.
        let beside = on.beside.iter().filter(|&&(_, other, own)| self.search.back && !own && (other - at).abs() < gap);
        let beside = beside.map(|&(along, ..)| (along.0 + 1, along.1 - 1));
        let on_it = on.blocks.iter().filter(|(_, across)| across.0 <= at && at <= across.1).map(|&(along, _)| along);
        let mut blocks: Vec<Span> = on_it.chain(beside).collect();
        blocks.sort_unstable();
        let mut from = 0;
        for along in blocks {
            let range = between(along);
            steps.get_mut(range.start.max(from)..range.end).unwrap_or_default().fill(i64::MAX);
            from = from.max(range.end);
        }
        let Search { from, to, .. } = self.search;
        let back = (horizontal && at == from.y).then(|| self.start.0.checked_sub(1)).flatten();
        let into = (horizontal == self.across && at == if self.across { to.approach } else { to.x }).then(|| {
            let goal = if self.across { self.goal.0 } else { self.goal.1 };
            if to.side == Side::Bottom { goal.checked_sub(1) } else { Some(goal) }
        });
        for shut in [back, into.flatten()].into_iter().flatten() {
            if let Some(step) = steps.get_mut(shut) {
                *step = i64::MAX;
            }
        }
        steps
    }

    /// The route that ends at the goal, from its source to its reader.
    fn path(&self, known: &Known, goal: usize) -> Option<Vec<(i64, i64)>> {
        let Search { trunk, from, to, .. } = self.search;
        let mut back = vec![(to.x, to.y)];
        let mut state = goal;
        let mut points = loop {
            let at = self.at(state)?;
            back.push(at);
            match known.costs.get(state)?.1 {
                Before::Nothing => return None,
                Before::Source => break vec![(from.x, from.y)],
                Before::Trunk(index) => break route::prefix_to(trunk.get(index as usize)?, at)?,
                Before::State(before) => state = before as usize,
            }
        };
        points.extend(back.into_iter().rev());
        Some(route::simplify(points))
    }
}

/// By line, the horizontals then the verticals, what it costs between two places next to each other on it, once read.
type Lines = Vec<Option<Vec<i64>>>;

/// What the search knows: by state, the least cost of a way to it and where that comes from; and the states to go on from.
struct Known {
    /// What a way must cost less than.
    least: Cost,
    costs: Vec<(Cost, Before)>,
    open: BinaryHeap<Reverse<(Cost, State)>>,
}

/// Puts `places` in order, each once, with the middle of each gap between two of `edges` that none of them is in: where blocks leave a
/// way between them, however narrow, a line runs through it.
fn through_each_gap(places: &mut Vec<i64>, mut edges: Vec<i64>) {
    for list in [&mut *places, &mut edges] {
        list.sort_unstable();
        list.dedup();
    }
    let middles = edges.windows(2).filter_map(|pair| {
        let &[low, high] = pair else { return None };
        let held = places.get(places.partition_point(|&place| place <= low)).is_some_and(|&place| place < high);
        (!held && high - low >= 2).then_some(low + (high - low) / 2)
    });
    let middles: Vec<i64> = middles.collect();
    places.extend(middles);
    places.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block, its names and its reach no larger, from `x` to `x1` across and `y` to `y1` down, in units.
    fn block(x: Span, y: Span) -> Obstacle {
        let area = Extent { x: (100 * x.0, 100 * x.1), y: (100 * y.0, 100 * y.1) };
        Obstacle { block: area, reach: area, label: None, caption: None }
    }

    /// Wires from one point to another, in units, each of a source of its own, from node 0 to node 1 of `obstacles`.
    struct Case {
        obstacles: Vec<Obstacle>,
        ends: Vec<Option<Ends>>,
        nodes: Vec<(Option<usize>, Option<usize>)>,
        sources: Vec<(End, bool)>,
    }

    impl Case {
        fn new(obstacles: Vec<Obstacle>, wires: &[[(i64, i64); 2]]) -> Case {
            let at = |(x, y): (i64, i64), side: Side| At::side(100 * x, 100 * y, side);
            let ends = wires
                .iter()
                .map(|&[from, to]| Some(Ends { from_column: 1, from: at(from, Side::Right), to_column: 2, to: at(to, Side::Left) }))
                .collect();
            let nodes = vec![(Some(0), Some(1)); wires.len()];
            Case { obstacles, ends, nodes, sources: (0..wires.len()).map(|wire| (End::Left(wire), false)).collect() }
        }

        fn scene(&self) -> Scene<'_> {
            Scene {
                obstacles: &self.obstacles,
                ends: &self.ends,
                nodes: &self.nodes,
                sources: &self.sources,
                vias: &[],
                axis: None,
                width: 40_000,
                bodies: 1,
            }
        }

        /// A second wire, of another value, which goes to a terminal on the right of the frame.
        fn add_beside(&mut self, wire: [(i64, i64); 2]) {
            self.ends.extend(Case::new(Vec::new(), &[wire]).ends);
            self.nodes.push((Some(0), None));
            self.sources.push((End::Left(1), false));
        }

        /// The routes after the second try of those of `routes`, one by wire, in units.
        fn around(&self, routes: &[&[(i64, i64)]]) -> Vec<Vec<(i64, i64)>> {
            self.around_in(&self.scene(), routes)
        }

        fn around_in(&self, scene: &Scene<'_>, routes: &[&[(i64, i64)]]) -> Vec<Vec<(i64, i64)>> {
            let routed = |(wire, points): (usize, &&[(i64, i64)])| Routed {
                wires: vec![wire],
                branches: vec![points.iter().map(|&(x, y)| (100 * x, 100 * y)).collect()],
                junctions: Vec::new(),
                right: vec![0],
                via: false,
            };
            let (found, _) = around_nodes(scene, routes.iter().enumerate().map(routed).collect(), |routes| routes);
            found.iter().flat_map(|routed| &routed.branches).map(|points| points.iter().map(|&(x, y)| (x / 100, y / 100)).collect()).collect()
        }
    }

    /// A source at (116, 172), a reader at (196, 172), and between them a wall from 140 to 156 across, from `head` to `foot`.
    fn behind_a_wall(head: i64, foot: i64) -> Vec<Obstacle> {
        vec![block((100, 116), (164, 180)), block((196, 212), (164, 180)), block((140, 156), (head, foot))]
    }

    const STRAIGHT: &[(i64, i64)] = &[(116, 172), (196, 172)];
    /// Over the wall, 16 above it at 84, up 8 after the source at 124 and down 8 after the wall at 164: of two ways as long
    /// and with as many bends, the one that turns first.
    const OVER: &[(i64, i64)] = &[(116, 172), (124, 172), (124, 84), (164, 84), (164, 172), (196, 172)];

    #[test]
    fn a_wire_goes_round_the_shorter_side_of_a_node() {
        // 2 × 88 more over a wall down to 300, against 2 × 144 under it; 2 × 60 under one down to 216.
        assert_eq!(Case::new(behind_a_wall(100, 300), &[[(116, 172), (196, 172)]]).around(&[STRAIGHT]), [OVER]);
        let under = [(116, 172), (124, 172), (124, 232), (164, 232), (164, 172), (196, 172)];
        assert_eq!(Case::new(behind_a_wall(100, 216), &[[(116, 172), (196, 172)]]).around(&[STRAIGHT]), [under]);
        // Nothing in the way: the route stays, whatever it is.
        let loops: &[(i64, i64)] = &[(116, 172), (130, 172), (130, 50), (180, 50), (180, 172), (196, 172)];
        assert_eq!(Case::new(behind_a_wall(100, 300), &[[(116, 172), (196, 172)]]).around(&[loops]), [loops]);
    }

    /// A wire that stands over the wall, from 20 down to 110 or more, crosses the way over it: it is worth 160 more of length, no more.
    #[test]
    fn a_crossing_is_worth_a_detour_but_not_any() {
        let wires = |foot: i64| [[(116, 172), (196, 172)], [(148, 20), (148, foot)]];
        // Under the wall, at 296: 2 × 124 more. Over one from 120, at 104, 2 × 68 more and the crossing: 48 more than under it.
        let under: &[(i64, i64)] = &[(116, 172), (124, 172), (124, 296), (164, 296), (164, 172), (196, 172)];
        let hanging: &[(i64, i64)] = &[(148, 20), (148, 115)];
        assert_eq!(Case::new(behind_a_wall(120, 280), &wires(115)).around(&[STRAIGHT, hanging]), [under, hanging]);
        // Over one from 148, at 132, 2 × 40 more and the crossing: 8 less than under it.
        let over: &[(i64, i64)] = &[(116, 172), (124, 172), (124, 132), (164, 132), (164, 172), (196, 172)];
        let hanging: &[(i64, i64)] = &[(148, 20), (148, 143)];
        assert_eq!(Case::new(behind_a_wall(148, 280), &wires(143)).around(&[STRAIGHT, hanging]), [over, hanging]);
    }

    /// Three wires of one value run down together over the wall, and the way over it crosses their trunk once, for 160, not
    /// three times.
    #[test]
    fn a_trunk_is_crossed_once() {
        let mut case = Case::new(
            behind_a_wall(148, 280),
            &[[(116, 172), (196, 172)], [(148, 20), (148, 143)], [(148, 20), (148, 140)], [(148, 20), (148, 139)]],
        );
        for source in case.sources.iter_mut().skip(1) {
            source.0 = End::Left(1);
        }
        // As in `a_crossing_is_worth_a_detour_but_not_any`: 2 × 40 more and the crossing, against 2 × 124 under the wall.
        let over: &[(i64, i64)] = &[(116, 172), (124, 172), (124, 132), (164, 132), (164, 172), (196, 172)];
        let trunk = [143, 140, 139].map(|foot| [(148, 20), (148, foot)]);
        assert_eq!(case.around(&[STRAIGHT, &trunk[0], &trunk[1], &trunk[2]])[0], over);
    }

    /// The way over a wall whose top is past the first window, 128 around the two ends, against one just under it, below the
    /// main chain at 188, for 88 at 32 times its length: the way over, 2 × 168 more, wins. 60 blocks lower and to the right, scattered
    /// by 37 and 53, make the search of a wider window as long as in a body at work.
    #[test]
    fn a_better_way_past_the_first_window_is_found() {
        let mut blocks = behind_a_wall(20, 190);
        blocks.extend((0..60).map(|k| block((240 + 37 * k % 397, 248 + 37 * k % 397), (200 + 53 * k % 331, 208 + 53 * k % 331))));
        let case = Case::new(blocks, &[[(116, 172), (196, 172)]]);
        let over = [(116, 172), (124, 172), (124, 4), (164, 4), (164, 172), (196, 172)];
        assert_eq!(case.around_in(&Scene { axis: Some(18_800), ..case.scene() }, &[STRAIGHT]), [over]);
    }

    /// The second wire runs at 84, where the way over the wall would, through a block, and another over its reader shuts it
    /// in, so that it stays there. The first goes over the wall at 92, 8 from each.
    #[test]
    fn a_way_keeps_from_a_wire_that_has_none() {
        let mut blocks = behind_a_wall(100, 300);
        blocks.extend([block((176, 180), (80, 88)), block((186, 194), (80, 88))]);
        let shut: &[(i64, i64)] = &[(130, 84), (190, 84)];
        let between = [(116, 172), (124, 172), (124, 92), (164, 92), (164, 172), (196, 172)];
        assert_eq!(Case::new(blocks, &[[(116, 172), (196, 172)], [(130, 84), (190, 84)]]).around(&[STRAIGHT, shut]), [&between[..], shut]);
    }

    /// The first wire has its reader in a pocket, and the blocks of the body leave so many places to look for a way in that
    /// it could take all the steps: the second has its way still.
    #[test]
    fn a_wire_with_no_way_leaves_steps_for_the_others() {
        // Its reader, node 3.
        let mut blocks = behind_a_wall(100, 300);
        blocks.push(block((530, 534), (170, 174)));
        let pocket = [(500, 560, 160, 164), (500, 560, 180, 184), (500, 504, 160, 184), (556, 560, 160, 184)];
        blocks.extend(pocket.map(|(x0, x1, y0, y1)| block((x0, x1), (y0, y1))));
        // 7 and 11 scatter them, 12 apart across and down at the least, so that each has its own places.
        blocks
            .extend((0..60).map(|k| block((600 + 13 * (7 * k % 60), 604 + 13 * (7 * k % 60)), (400 + 13 * (11 * k % 60), 404 + 13 * (11 * k % 60)))));
        let into: &[(i64, i64)] = &[(116, 172), (530, 172)];
        let mut case = Case::new(blocks, &[[(116, 172), (530, 172)], [(116, 172), (196, 172)]]);
        case.nodes[0].1 = Some(3);
        let found = case.around_in(&Scene { width: 200_000, ..case.scene() }, &[into, STRAIGHT]);
        assert_eq!(found[0], into);
        assert_ne!(found[1], STRAIGHT);
    }

    /// A source block from 100 across to `right`, from 100 down to 200, whose wire leaves at 150, and a reader 32 under it, its
    /// left edge at `left`, reached at 252. With them, the way over the source: 16 above it at 84, 8 after it, 8 before it.
    fn back_under(right: i64, left: i64) -> (Case, Vec<(i64, i64)>) {
        let blocks = vec![block((100, right), (100, 200)), block((left, left + 40), (232, 272))];
        let over = vec![(right, 150), (right + 8, 150), (right + 8, 84), (92, 84), (92, 252), (left, 252)];
        (Case::new(blocks, &[[(right, 150), (left, 252)]]), over)
    }

    /// The way under the source of [`back_under`]: at 216, 16 from both blocks, 8 after the one and 8 before the other.
    fn under(right: i64, left: i64) -> Vec<(i64, i64)> {
        vec![(right, 150), (right + 8, 150), (right + 8, 216), (left - 8, 216), (left - 8, 252), (left, 252)]
    }

    /// Back by 8 under a source `w` wide, the way over it is 258 + 2 * w long (8, 66, w + 16, 168 and w), the way under it 142
    /// (8, 66, 24, 36 and 8): 250 shorter at 67, which is not enough, 252 at 68 (notation 2.2).
    #[test]
    fn a_wire_goes_back_under_its_source_when_that_is_more_than_250_shorter() {
        for (right, short) in [(167, false), (168, true), (300, true)] {
            let (case, over) = back_under(right, right - 8);
            assert_eq!(case.around(&[&over]), [if short { under(right, right - 8) } else { over.clone() }], "to {right}");
        }
    }

    /// A wire at 180, from 4 right of the source on, crosses the way under it and not the way over it: that counts for 160,
    /// so the source is 80 wider before the wire goes under it, 148 and not 68.
    #[test]
    fn a_crossing_counts_for_a_wire_that_goes_back() {
        for (right, short) in [(247, false), (248, true)] {
            let (mut case, over) = back_under(right, right - 8);
            let crossed = [(right + 4, 180), (right + 100, 180)];
            case.add_beside(crossed);
            assert_eq!(case.around(&[&over, &crossed])[0], if short { under(right, right - 8) } else { over.clone() }, "to {right}");
        }
    }

    /// The reader stands 16 under the source, so that only the height 208 is 8 from both: the wire that goes back takes it when no
    /// other wire runs there.
    #[test]
    fn a_wire_that_goes_back_does_not_run_on_another_wire() {
        let (mut case, over) = back_under(300, 292);
        case.obstacles[1] = block((292, 332), (216, 272));
        let short = [(300, 150), (308, 150), (308, 208), (284, 208), (284, 252), (292, 252)];
        assert_eq!(case.around(&[&over])[0], short);
        let there = [(250, 208), (390, 208)];
        case.add_beside(there);
        assert_eq!(case.around(&[&over, &there])[0], over);
    }

    /// A wire of another value stands at 284, where the way under the source comes down to the reader, from 4 above the height of
    /// the reader on. The way comes down 8 left of it, at 276, and crosses it: 158 long and the crossing, against 658 and the
    /// crossing for the way over.
    #[test]
    fn a_wire_that_goes_back_takes_the_next_way_when_the_cheapest_runs_beside_another_wire() {
        let (mut case, over) = back_under(300, 292);
        let there = [(284, 248), (284, 340)];
        case.add_beside(there);
        let next = [(300, 150), (308, 150), (308, 216), (276, 216), (276, 252), (292, 252)];
        assert_eq!(case.around(&[&over, &there])[0], next);
    }

    /// The value goes to a reader on the right too, down at 308, where the wire of another value stands 4 right of it. The short way
    /// leaves that trunk under the source, at 216, and adds nothing beside the other wire: 142 long, against 658.
    #[test]
    fn a_wire_that_goes_back_leaves_a_trunk_that_runs_beside_another_wire() {
        let (_, over) = back_under(300, 292);
        let blocks = [((100, 300), (100, 200)), ((292, 332), (232, 272)), ((400, 440), (196, 236))].map(|(x, y)| block(x, y));
        let mut case = Case::new(blocks.to_vec(), &[[(300, 150), (292, 252)], [(300, 150), (400, 216)], [(312, 100), (312, 200)]]);
        case.nodes = vec![(Some(0), Some(1)), (Some(0), Some(2)), (None, None)];
        case.sources[1] = case.sources[0];
        let hundredths = |points: &[(i64, i64)]| -> Vec<(i64, i64)> { points.iter().map(|&(x, y)| (100 * x, 100 * y)).collect() };
        let routed = |wires: &[usize], ways: &[&[(i64, i64)]], junctions: &[(i64, i64)]| Routed {
            wires: wires.to_vec(),
            branches: ways.iter().map(|way| hundredths(way)).collect(),
            junctions: hundredths(junctions),
            right: vec![0; wires.len()],
            via: false,
        };
        let right = [(300, 150), (308, 150), (308, 216), (400, 216)];
        let other = routed(&[2], &[&[(312, 100), (312, 200)]], &[]);
        let short = [(300, 150), (308, 150), (308, 216), (284, 216), (284, 252), (292, 252)];
        let (found, _) = around_nodes(&case.scene(), vec![routed(&[0, 1], &[&over, &right], &[(308, 150)]), other.clone()], |routes| routes);
        assert_eq!(found, [routed(&[0, 1], &[&short, &right], &[(308, 216)]), other]);
    }

    /// One value goes back to two readers, 32 under its source and 16 under the first, or as far above it. They share the way
    /// of the nearer one down to its height, whichever of the two wires comes first, with one junction there.
    #[test]
    fn two_readers_under_their_source_share_one_way_back() {
        for (lower_first, above) in [(false, false), (true, false), (false, true), (true, true)] {
            let turned = |y: i64| if above { 400 - y } else { y };
            let hundredths = |points: &[(i64, i64)]| -> Vec<(i64, i64)> { points.iter().map(|&(x, y)| (100 * x, 100 * turned(y))).collect() };
            let down = |y: Span| if above { (turned(y.1), turned(y.0)) } else { y };
            let blocks = [((100, 300), (100, 200)), ((292, 332), (232, 272)), ((292, 332), (288, 328))].map(|(x, y)| block(x, down(y)));
            let heights = if lower_first { [308, 252] } else { [252, 308] };
            let mut case = Case::new(blocks.to_vec(), &heights.map(|y| [(300, turned(150)), (292, turned(y))]));
            case.nodes = heights.map(|y| (Some(0), Some(if y == 252 { 1 } else { 2 }))).to_vec();
            case.sources[1] = case.sources[0];
            let routed = |ways: [Vec<(i64, i64)>; 2], junction: (i64, i64)| Routed {
                wires: vec![0, 1],
                branches: ways.iter().map(|way| hundredths(way)).collect(),
                junctions: hundredths(&[junction]),
                right: vec![0; 2],
                via: false,
            };
            let over = heights.map(|y| vec![(300, 150), (308, 150), (308, 84), (92, 84), (92, y), (292, y)]);
            let back = heights.map(|y| vec![(300, 150), (308, 150), (308, 216), (284, 216), (284, y), (292, y)]);
            let (found, _) = around_nodes(&case.scene(), vec![routed(over, (92, 252))], |routes| routes);
            assert_eq!(found, [routed(back, (284, 252))], "the lower first: {lower_first}, above: {above}");
        }
    }

    /// A wire that goes back takes no step from one that crosses a node, however many blocks the search of that one reads, and
    /// has steps for its own: the first wire has the same route whether the second goes back from a node of the body or
    /// not, and the second goes under its source. The first goes round a wall 170 high; 37 and 53 scatter the blocks right of it. The
    /// second is that of [`back_under`], 500 lower.
    #[test]
    fn a_wire_that_goes_back_has_steps_of_its_own() {
        let lower = |points: Vec<(i64, i64)>| -> Vec<(i64, i64)> { points.into_iter().map(|(x, y)| (x, y + 500)).collect() };
        let (over, short) = (lower(back_under(200, 192).1), lower(under(200, 192)));
        // With the fewest blocks the first search has steps left, with the most it has none.
        for count in (0..=480).step_by(12) {
            let mut blocks = behind_a_wall(20, 190);
            blocks.extend([block((100, 200), (600, 700)), block((192, 232), (732, 772))]);
            let at = |k: i64| (216 + 37 * k % 180, 53 * k % 580 - 400);
            blocks.extend((0..count).map(at).map(|(x, y)| block((x, x + 4), (y, y + 4))));
            let mut case = Case::new(blocks, &[[(116, 172), (196, 172)], [(200, 650), (192, 752)]]);
            let [back, not_back] = [3, usize::MAX].map(|from| {
                case.nodes[1] = (Some(from), Some(4));
                case.around_in(&Scene { axis: Some(18_800), ..case.scene() }, &[STRAIGHT, &over])
            });
            assert_eq!(back[0], not_back[0], "{count} blocks");
            assert_eq!((&back[1], &not_back[1]), (&short, &over), "{count} blocks");
        }
    }

    /// The first wire spends all the steps: as in a function of very many bodies, there are only 512 for each node and wire,
    /// and the 30 blocks left of a wall too high to pass over make its search read more. So the second wire, which crosses a
    /// block, has no search and stays at 708, the only height 8 from both the source and the reader of the third. The third
    /// wire goes back, on steps of its own, and keeps its first route rather than run on the second.
    #[test]
    fn a_wire_that_goes_back_keeps_clear_of_one_that_had_no_steps() {
        let mut blocks = behind_a_wall(-2_000, 190);
        blocks.extend([block((100, 200), (600, 700)), block((192, 232), (716, 772)), block((300, 310), (700, 716))]);
        blocks.extend((0..30).map(|k: i64| (4 + 37 * k % 87, 46 + 53 * k % 105)).map(|(x, y)| block((x, x + 4), (y, y + 4))));
        let mut case = Case::new(blocks, &[[(116, 172), (196, 172)], [(150, 708), (390, 708)], [(200, 650), (192, 752)]]);
        case.nodes[1] = (Some(0), None);
        case.nodes[2] = (Some(3), Some(4));
        let across = [(150, 708), (390, 708)];
        let over = [(200, 650), (208, 650), (208, 584), (92, 584), (92, 752), (192, 752)];
        let scene = Scene { axis: Some(18_800), bodies: usize::MAX, ..case.scene() };
        assert_eq!(case.around_in(&scene, &[STRAIGHT, &across, &over]), [STRAIGHT, &across, &over]);
    }

    /// Two wires leave a source from 100 to 300 across, at 170 and at 130; the first reader is 32 under the source, the second
    /// 16 under the first. The first wire goes under the source as in [`under`], at 216. The second would cross it there, for
    /// 160, so it goes down right of the first reader, 8 from it at 340, and back between the two readers at 280: 282 long,
    /// against 250 and the crossing.
    #[test]
    fn two_wires_that_go_back_keep_clear_of_each_other() {
        let blocks = vec![block((100, 300), (100, 200)), block((292, 332), (232, 272)), block((292, 332), (288, 328))];
        let mut case = Case::new(blocks, &[[(300, 170), (292, 252)], [(300, 130), (292, 308)]]);
        case.nodes[1].1 = Some(2);
        let first = [(300, 170), (308, 170), (308, 84), (92, 84), (92, 252), (292, 252)];
        let second = [(300, 130), (316, 130), (316, 76), (84, 76), (84, 308), (292, 308)];
        let short = [(300, 170), (308, 170), (308, 216), (284, 216), (284, 252), (292, 252)];
        let beside = [(300, 130), (340, 130), (340, 280), (284, 280), (284, 308), (292, 308)];
        assert_eq!(case.around(&[&first, &second]), [short, beside]);
    }

    /// One value goes to a node right of its source, straight at 150, and to one 32 under it. The way over the source leaves the
    /// straight wire at 316, the way under it at 308, 8 after the source: the junction moves there.
    #[test]
    fn a_value_read_ahead_and_under_its_source_has_its_junction_where_the_short_way_leaves() {
        let blocks = vec![block((100, 300), (100, 200)), block((360, 390), (134, 166)), block((292, 332), (232, 272))];
        let mut case = Case::new(blocks, &[[(300, 150), (360, 150)], [(300, 150), (292, 252)]]);
        case.nodes[1].1 = Some(2);
        case.sources[1] = case.sources[0];
        let hundredths = |points: &[(i64, i64)]| -> Vec<(i64, i64)> { points.iter().map(|&(x, y)| (100 * x, 100 * y)).collect() };
        let ahead = hundredths(&[(300, 150), (360, 150)]);
        let over = hundredths(&[(300, 150), (316, 150), (316, 84), (92, 84), (92, 252), (292, 252)]);
        let routed = |under: Vec<(i64, i64)>, leaves: (i64, i64)| Routed {
            wires: vec![0, 1],
            branches: vec![ahead.clone(), under],
            junctions: hundredths(&[leaves]),
            right: vec![0; 2],
            via: false,
        };
        let (found, _) = around_nodes(&case.scene(), vec![routed(over, (316, 150))], |routes| routes);
        assert_eq!(found, [routed(hundredths(&under(300, 292)), (308, 150))]);
    }

    /// One value goes ahead by a vertical at 312, and to a reader under its source: the way under the source leaves that vertical
    /// where the other wire turns, at 180, and goes on down to 216. It takes no vertical of its own at 308, 4 beside that one.
    #[test]
    fn a_short_way_shares_the_vertical_of_its_value() {
        let blocks = vec![block((100, 300), (100, 200)), block((360, 390), (170, 186)), block((292, 332), (232, 272))];
        let mut case = Case::new(blocks, &[[(300, 150), (360, 180)], [(300, 150), (292, 252)]]);
        case.nodes[1].1 = Some(2);
        case.sources[1] = case.sources[0];
        let ahead = [(300, 150), (312, 150), (312, 180), (360, 180)];
        let over = [(300, 150), (320, 150), (320, 84), (92, 84), (92, 252), (292, 252)];
        let short = [(300, 150), (312, 150), (312, 216), (284, 216), (284, 252), (292, 252)];
        let hundredths = |points: &[(i64, i64)]| -> Vec<(i64, i64)> { points.iter().map(|&(x, y)| (100 * x, 100 * y)).collect() };
        let routed = Routed { wires: vec![0, 1], branches: vec![hundredths(&ahead), hundredths(&over)], right: vec![0; 2], ..Routed::default() };
        let (found, _) = around_nodes(&case.scene(), vec![routed], |routes| routes);
        assert_eq!(found[0].branches, [hundredths(&ahead), hundredths(&short)]);
    }

    /// Under a source from 100 to 300, whose middle is at 200, the wire goes to a reader that starts at 201 and not to one
    /// that starts at 200; under one from 100 to 700, to a reader that starts 249 back and not to one that starts 250 back.
    /// A reader that starts at the right edge of the source, or right of it, is not one that the wire goes back to.
    #[test]
    fn only_a_wire_to_a_node_near_the_right_edge_of_its_source_goes_back_under_it() {
        let near = [(300, 108, false), (300, 200, false), (300, 201, true), (300, 299, true), (300, 300, false), (300, 310, false)];
        for (right, left, short) in near.into_iter().chain([(700, 450, false), (700, 451, true)]) {
            let (case, over) = back_under(right, left);
            let found = case.around_in(&Scene { width: 80_000, ..case.scene() }, &[&over]);
            assert_eq!(found, [if short { under(right, left) } else { over.clone() }], "from {right} to {left}");
        }
    }

    /// The way under the source of [`back_under`] is shut: the reader touches the source, or a block fills the room between the
    /// two. No way passes over the source or under the reader instead: the first route stays.
    #[test]
    fn a_wire_that_goes_back_keeps_its_route_when_the_way_under_its_source_is_shut() {
        let (mut touching, over) = back_under(300, 292);
        touching.obstacles[1] = block((292, 332), (200, 272));
        let (mut filled, _) = back_under(300, 292);
        filled.obstacles.push(block((280, 340), (200, 232)));
        for case in [touching, filled] {
            assert_eq!(case.around(&[&over])[0], over);
        }
    }

    /// Down the edge of a block that another touches: only beside that other is it not crossed.
    #[test]
    fn a_vertical_on_an_edge_crosses_the_block_where_no_other_touches_it() {
        let down = [(0, -3_000), (1_600, -3_000), (1_600, 23_000), (6_000, 23_000)];
        for (others, crossed) in [(vec![(0, 16)], true), (vec![(0, 200)], false), (vec![(100, 200), (0, 100)], false), (vec![], true)] {
            let blocks = [((0, 16), (0, 200))].into_iter().chain(others.into_iter().map(|y| ((16, 32), y)));
            let index = Index::new(blocks.map(|(x, y)| block(x, y).block), usize::MAX);
            assert_eq!(index.crossed(&down), crossed);
        }
    }

    /// A terminal that a block shuts in, and a reader with a ring of blocks around it: no way, the first route stays.
    #[test]
    fn a_wire_with_no_way_round_keeps_its_route() {
        let mut against = behind_a_wall(100, 300);
        against.push(block((116, 130), (160, 190)));
        assert_eq!(Case::new(against, &[[(116, 172), (196, 172)]]).around(&[STRAIGHT]), [STRAIGHT]);
        let mut ring = behind_a_wall(100, 300);
        ring.extend([block((170, 230), (140, 150)), block((170, 230), (190, 200)), block((170, 180), (150, 190)), block((220, 230), (150, 190))]);
        assert_eq!(Case::new(ring, &[[(116, 172), (196, 172)]]).around(&[STRAIGHT]), [STRAIGHT]);
    }

    /// The budget is in steps: a search that it does not hold gives no way, and one that it holds takes the same steps each
    /// time.
    #[test]
    fn a_search_stops_at_its_budget() {
        let case = Case::new(behind_a_wall(100, 300), &[[(116, 172), (196, 172)]]);
        let scene = case.scene();
        let body = Body::new(&scene);
        let search = Search::new(&scene, &body, 0, &[]).unwrap();
        let spent = || {
            let mut left = WORK.0;
            assert!(search.run(&mut left).is_some());
            WORK.0 - left
        };
        let steps = spent();
        assert_eq!(steps, spent());
        for (mut left, found) in [(steps, true), (steps - 1, false), (0, false)] {
            assert_eq!(search.run(&mut left).is_some(), found);
        }
    }

    /// The tree of the blocks finds what reading them all finds.
    #[test]
    fn the_index_finds_every_block_that_an_area_meets() {
        // Blocks of several sizes, on a grid that 7 and 11 scatter.
        let areas: Vec<Extent> = (0..40)
            .map(|k| {
                let (x, y) = (7 * k % 50, 11 * k % 60);
                Extent { x: (x, x + k % 9), y: (y, y + k % 5) }
            })
            .collect();
        let index = Index::new(areas.iter().copied(), usize::MAX);
        for (x, y) in (0..60).step_by(3).flat_map(|x| (0..70).step_by(7).map(move |y| (x, y))) {
            let area = Extent { x: (x, x + 4), y: (y, y + 2) };
            let mut found = Vec::new();
            index.any(&area, |node, _| {
                found.push(node);
                false
            });
            found.sort_unstable();
            let met: Vec<usize> = areas.iter().enumerate().filter(|(_, other)| other.meets(&area)).map(|(node, _)| node).collect();
            assert_eq!(found, met);
        }
        assert!(!Index::new(std::iter::empty(), usize::MAX).any(&Extent { x: (0, 9), y: (0, 9) }, |_, _| true));
    }
}
