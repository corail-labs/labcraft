//! Step 4 (`docs/architecture.md`, 11.3): routing (notation 2.2), body by body, in two passes.
//!
//! - **The plan**, which needs the heights only, so that placement can make each channel as wide as it needs before
//!   anything is placed across: the wires are grouped by the value they carry, one net per source. A reader in the
//!   column after the source is reached by a vertical of the net in the channel between them; a reader further on by a
//!   horizontal track between or above the nodes of the columns that the net passes over, which may change its height from
//!   one to the next, and a vertical in the channel before its column. An error that leaves the main chain runs below it instead. The verticals of a channel each get a slot, 8
//!   apart, so that no two share a segment; the tracks stack 8 apart, above what they pass over.
//! - **The geometry**, once the columns are placed: each wire as a polyline from its source to its reader, the trunk
//!   of a net shared by its branches, and a junction point where a branch leaves it.
//!
//! Columns are counted from the left edge of the frame (0) to its right edge (`n + 1`), the nodes in `1..=n`; channel
//! `k` lies between columns `k - 1` and `k`. Every step is linear in the wires but for sorts, the trees of the slots
//! and the tracks, and the constraints between the verticals of a channel, which grow with the wires that enter and
//! leave within 8 of one height.

use std::collections::BTreeMap;

use crate::detour::Extent;
use crate::graph::End;
use crate::routing::Anchor;
use crate::style;

/// The side of a terminal, which the wire leaves or reaches in that direction (notation 2.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Side {
    Left,
    Right,
    /// The `after:` terminal on the top edge of a compact block, or a terminal of that edge: reached from above.
    Top,
    /// A terminal on the bottom edge of a compact block (spec 11.2, #254): reached from below.
    Bottom,
}

/// Where a wire leaves or reaches a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct At {
    pub x: i64,
    pub y: i64,
    pub side: Side,
    /// The height of the horizontal that reaches it: its own height, above its node for the top edge, below it for the
    /// bottom one.
    pub approach: i64,
    /// A terminal off its default side (spec 11.2): the wire leaves an output on the left or the top edge of its block by
    /// these points, around the block, to where the routing takes it, `(x, y)` on the right edge.
    pub head: Option<[(i64, i64); 3]>,
    /// An input on the right edge of its block: the routing brings the wire down beside that edge, then into it here. Or a terminal on the
    /// right edge of the frame that the wire reaches past the pill of another one (notation 2.2): it comes to its height between the two.
    pub foot: Option<(i64, i64)>,
    /// An input on the left, with the pills of its wires before it (notation 3.3).
    #[cfg_attr(feature = "serde", serde(default))]
    pub pills: Option<PillsBefore>,
}

/// What a wire meets on the last horizontal of its route, before an input with pills (notation 3.3): in an [`At`], how far left of it each is; for
/// [`outside_pills`], where each is across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PillsBefore {
    /// Where the outermost pill starts.
    pub starts: i64,
    /// Where a wire comes to the height of the pills to enter them from outside.
    pub clear: i64,
    /// Where the wire stops: at the terminal outside a structure, before the edge that its route goes to (notation 5).
    pub stops: i64,
}

impl PillsBefore {
    /// Where each is, for an input at `end` across.
    fn left_of(self, end: i64) -> PillsBefore {
        PillsBefore { starts: end - self.starts, clear: end - self.clear, stops: end - self.stops }
    }
}

impl At {
    pub fn side(x: i64, y: i64, side: Side) -> At {
        At { x, y, side, approach: y, head: None, foot: None, pills: None }
    }

    /// Moved by `dx` and `dy`, with every point it holds.
    pub fn moved(self, dx: i64, dy: i64) -> At {
        let shift = |(x, y): (i64, i64)| (x + dx, y + dy);
        At {
            x: self.x + dx,
            y: self.y + dy,
            approach: self.approach + dy,
            head: self.head.map(|head| head.map(shift)),
            foot: self.foot.map(shift),
            ..self
        }
    }
}

/// The two ends of a wire, with their columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    pub from_column: usize,
    pub from: At,
    pub to_column: usize,
    pub to: At,
}

/// What the plan needs of a body.
pub struct BodyIn<'a> {
    /// By wire of the body; `None` for a wire whose ends are not drawn.
    pub ends: &'a [Option<Ends>],
    /// By wire: the source that groups it in a net, and whether it carries an error.
    pub sources: &'a [(End, bool)],
    /// The columns of nodes, `n`.
    pub columns: usize,
    /// By column `0..=n + 1`: the top and the bottom of each node it holds, a band or a label included.
    pub blocks: &'a [Vec<(i64, i64)>],
    /// The nodes that stand over several columns of `blocks` (#781), each once and not in `blocks`: the first column, the
    /// last, its top and its bottom; by first column.
    pub over: &'a [(usize, usize, (i64, i64))],
    /// By channel, whether the nodes on its two sides leave no room for a vertical 8 from each, where the file places them: no
    /// track changes its height there. None is when it is empty.
    pub tight: &'a [bool],
    /// The height of the main error chain.
    pub axis: Option<i64>,
    /// Whether the file places a node of the body: the axis then bounds the wires only over the columns where a node
    /// stands on it (notation 2.2, decision of the owner, 2026-12-21).
    pub placed: bool,
    /// By wire: the waypoints that the file gives it (spec 11).
    pub vias: &'a [Option<Vec<(i64, i64)>>],
    /// The height that the grid of 8 of the lanes and the jogs counts from: where the main chain runs, or would. The
    /// plan of a body moved by `d`, with its origin, is the same plan moved by `d`, so that each channel needs as many
    /// slots once the nodes are placed as when its width was set.
    pub origin: i64,
}

impl BodyIn<'_> {
    /// The top and the bottom of each node that stands in one of the columns `first..=last`.
    fn nodes_over(&self, (first, last): (usize, usize)) -> impl Iterator<Item = (i64, i64)> + '_ {
        let over = self.over.iter().take_while(move |&&(from, _, _)| from <= last).filter(move |&&(_, to, _)| to >= first);
        self.blocks.get(first..=last).unwrap_or_default().iter().flatten().chain(over.map(|(_, _, band)| band)).copied()
    }
}

/// A vertical of a net in a channel: from `y0` to `y1`, entered from the left at `entry`, left to the right at `outs`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Vertical {
    /// The net it belongs to.
    net: usize,
    channel: usize,
    y0: i64,
    y1: i64,
    entry: i64,
    outs: Vec<i64>,
    slot: u32,
    /// The part that leads into it when it jogs: the wire enters there, goes down that part to `entry`, then across.
    lead: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NetPlan {
    /// The wires of the net, by index in the body.
    wires: Vec<usize>,
    source: At,
    source_column: usize,
    /// The vertical in the channel after the source.
    first: Option<usize>,
    /// The height of the track, above the nodes, or below the chain: the first one when it changes.
    track: Option<i64>,
    /// Where the track changes its height ([`stepped`]): each channel, in order, with the height from there on.
    steps: Vec<(usize, i64)>,
    /// By column reached beyond the next one, or before which the track changes its height: its vertical, if the readers
    /// there are not at the height of the track.
    drops: BTreeMap<usize, Option<usize>>,
}

impl NetPlan {
    /// The height at which its track enters channel `channel`.
    fn enters(&self, channel: usize) -> Option<i64> {
        let before = self.steps.get(..self.steps.partition_point(|&(at, _)| at < channel))?;
        before.last().map(|&(_, height)| height).or(self.track)
    }

    /// Its track, from its first channel to the one where each height ends, with the heights.
    fn runs(&self, last: usize) -> impl Iterator<Item = (usize, usize, i64)> + '_ {
        let from = self.track.map(|track| (self.source_column + 1, track));
        let ends = self.steps.iter().map(|&(at, _)| at).chain([last]);
        from.into_iter().chain(self.steps.iter().copied()).zip(ends).map(|((start, height), end)| (start, end, height))
    }
}

/// A wire that goes back: the wire, its track, its vertical up and down, the net it joins.
type Back = (usize, i64, Option<usize>, Option<usize>, Option<usize>);

/// The plan of a body: how many slots each channel holds, how far the tracks go, and each net.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// By channel `0..=n + 1` (channel 0 is never used).
    pub slots: Vec<u32>,
    /// The highest track and the lowest, above the nodes or between them, and below the chain; or the highest and the lowest
    /// horizontal of the ways round the nodes ([`Plan::hold`]), when they go further: what the frame holds.
    pub highest: Option<i64>,
    pub lowest: Option<i64>,
    verticals: Vec<Vertical>,
    nets: Vec<NetPlan>,
    /// Wires that go back to the left (a body that cannot be ordered, a position of the file): each up a vertical in the
    /// channel after its source, along a track over the columns from its reader to its source, and down a vertical in
    /// the channel before its reader. By wire: the track, the two verticals, and its net: that of its value when its
    /// value reads on to the right, or one with the others of its value that go back.
    back: Vec<Back>,
    /// The wires that go back, before they have their track.
    back_wires: Vec<usize>,
    /// The channels over which the track of each wire that goes back runs, by wire.
    back_ends: std::collections::HashMap<usize, (usize, usize)>,
    /// Wires with waypoints, each routed through them on its own.
    through: Vec<(usize, Vec<(i64, i64)>)>,
    /// By wire: an error that stays on the axis, straight, past columns that hold nothing on it (notation 2.1).
    straight: Vec<bool>,
}

impl Plan {
    /// The frame holds the heights from `high` to `low` too.
    pub(crate) fn hold(&mut self, (high, low): (i64, i64)) {
        self.highest = Some(self.highest.map_or(high, |highest| highest.min(high)));
        self.lowest = Some(self.lowest.map_or(low, |lowest| lowest.max(low)));
    }

    /// The width that channel `k` needs: its slots 8 apart, a margin of 8 on each side.
    pub fn channel(&self, k: usize) -> i64 {
        channel_width(self.slots.get(k).copied().unwrap_or(0))
    }
}

/// How wide a channel of `slots` verticals is, 8 around them (notation 2.2).
pub fn channel_width(slots: u32) -> i64 {
    (style::wire_gap() * (i64::from(slots) + 1)).max(style::min_channel())
}

/// One unit of the drawing, in the hundredths that its lengths count: the grid of the slots of a channel too narrow for
/// their gap.
const UNIT: i64 = 100;

/// How wide a channel is between two columns whose nodes the file places: from the names on the right of the column
/// before it to those on the left of the column after it, and from the right of the blocks before it (`blocks_start`) to the
/// left of the blocks after it. Channel 1 may reach further left, over the names of the terminals of the frame, as far as
/// `at_least`, the edge of the frame; the others start at `blocks_start`, which is their `at_least`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub names: i64,
    pub blocks_start: i64,
    pub blocks: i64,
    pub at_least: i64,
}

/// A net routed: a polyline per wire, from its source to its reader, and the junction points of the net.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Routed {
    pub wires: Vec<usize>,
    pub branches: Vec<Vec<(i64, i64)>>,
    pub junctions: Vec<(i64, i64)>,
    /// By branch: how many of its last points go with the right edge of the frame: the end of one that ends there, and the turn before it of
    /// one that comes to its height past a pill ([`At::foot`]).
    pub right: Vec<usize>,
    /// Whether it goes through the waypoints of the file.
    pub via: bool,
}

impl Routed {
    /// The branches that end on the right edge reach it `dx` further right.
    pub fn stretched(mut self, dx: i64) -> Routed {
        if dx == 0 {
            return self;
        }
        let mut turned = false;
        for (branch, &right) in self.branches.iter_mut().zip(&self.right) {
            let from = branch.len().saturating_sub(right);
            branch.iter_mut().skip(from).for_each(|point| point.0 += dx);
            // The turn past a pill goes with the pill: the wire goes on beside it to there.
            if right > 1
                && let Some(&(_, beside)) = from.checked_sub(1).and_then(|before| branch.get(before))
                && let Some(&(turn, _)) = branch.get(from)
            {
                let kept = turns(branch);
                branch.insert(from, (turn, beside));
                *branch = simplify_keeping(std::mem::take(branch), &kept);
                turned = true;
            }
        }
        if turned {
            self.junctions = junctions(&self.branches);
        }
        self
    }

    pub fn moved(mut self, dx: i64, dy: i64) -> Routed {
        for branch in &mut self.branches {
            for point in branch.iter_mut() {
                *point = (point.0 + dx, point.1 + dy);
            }
        }
        for point in &mut self.junctions {
            *point = (point.0 + dx, point.1 + dy);
        }
        self
    }
}

/// The plan of a body (see the module).
pub fn plan(body: &BodyIn<'_>) -> Plan {
    let channels = body.columns + 2;
    let mut plan = Plan { slots: vec![0; channels], ..Plan::default() };
    // The nets, by source, in the order of their first wire.
    let mut by_source: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut first_of: std::collections::HashMap<(End, bool), usize> = std::collections::HashMap::new();
    for (index, ends) in body.ends.iter().enumerate() {
        let (Some(ends), Some(&(source, _))) = (ends, body.sources.get(index)) else { continue };
        if let Some(Some(points)) = body.vias.get(index) {
            plan.through.push((index, points.clone()));
            continue;
        }
        if ends.to_column <= ends.from_column {
            plan.back_wires.push(index);
            continue;
        }
        let first = *first_of.entry((source, false)).or_insert(index);
        by_source.entry(first).or_default().push(index);
    }
    // By column, the top of what it holds and its bottom.
    let join = |(top, bottom): (i64, i64), (other_top, other_bottom): (i64, i64)| (top.min(other_top), bottom.max(other_bottom));
    let mut extents: Vec<Option<(i64, i64)>> = body.blocks.iter().map(|blocks| blocks.iter().copied().reduce(join)).collect();
    // The nodes that stand over several columns, in each of them: a sweep across, which holds those that stand over the
    // column it is at, so that each counts once.
    let mut leaving: Vec<(usize, (i64, i64))> = body.over.iter().map(|&(_, last, band)| (last, band)).collect();
    leaving.sort_unstable();
    let (mut entered, mut left) = (body.over.iter().peekable(), leaving.iter().peekable());
    let (mut held_tops, mut held_bottoms): (BTreeMap<i64, usize>, BTreeMap<i64, usize>) = (BTreeMap::new(), BTreeMap::new());
    for (column, extent) in extents.iter_mut().enumerate() {
        while let Some(&(_, _, (top, bottom))) = entered.next_if(|&&(first, _, _)| first <= column) {
            *held_tops.entry(top).or_default() += 1;
            *held_bottoms.entry(bottom).or_default() += 1;
        }
        while let Some(&(_, (top, bottom))) = left.next_if(|&&(last, _)| last < column) {
            for (held, at) in [(&mut held_tops, top), (&mut held_bottoms, bottom)] {
                if let Some(count) = held.get_mut(&at) {
                    *count -= 1;
                    if *count == 0 {
                        held.remove(&at);
                    }
                }
            }
        }
        if let (Some((&top, _)), Some((&bottom, _))) = (held_tops.first_key_value(), held_bottoms.last_key_value()) {
            *extent = Some(extent.map_or((top, bottom), |extent| join(extent, (top, bottom))));
        }
    }
    let tops = Tree::new(extents.iter().map(|extent| extent.map_or(i64::MAX, |(top, _)| top)).collect(), i64::MAX, i64::min);
    let bottoms = Tree::new(extents.iter().map(|extent| extent.map_or(i64::MIN, |(_, bottom)| bottom)).collect(), i64::MIN, i64::max);
    // An error from the axis to the axis runs straight along it when no column on its way holds a node there: the main
    // chain past a structure off the chain, or to the `err` of the frame.
    let mut on_axis = vec![0usize; channels + 1];
    for (column, extent) in extents.iter().enumerate() {
        let held = body.axis.is_some_and(|axis| extent.is_some_and(|(top, bottom)| top <= axis && bottom > axis));
        if let Some(slot) = on_axis.get_mut(column + 1) {
            *slot = usize::from(held);
        }
    }
    for column in 1..on_axis.len() {
        let before = on_axis.get(column - 1).copied().unwrap_or(0);
        if let Some(slot) = on_axis.get_mut(column) {
            *slot += before;
        }
    }
    // The columns, counted as those, whose nodes do not all stand clear of the axis: a wire that runs along it keeps that
    // distance, as from any node it passes.
    let mut near_axis = vec![0usize; channels + 1];
    let near = |&(top, bottom): &(i64, i64)| body.axis.is_some_and(|axis| top < axis + style::clear() && bottom > axis - style::clear());
    let mut count = 0;
    for (slot, extent) in near_axis.iter_mut().skip(1).zip(&extents) {
        count += usize::from(extent.as_ref().is_some_and(near));
        *slot = count;
    }
    // In a body where the file places a node, the columns, counted as those, where a node stands on the axis, from above
    // it to below it, as a node of the chain does: the axis bounds the wires over those alone (notation 2.2). Each node
    // on its own, not the extent of its column as for `on_axis`: a column whose nodes stand above and below the axis,
    // none on it, leaves a way below it.
    let mut on_chain = vec![0usize; channels + 1];
    if body.placed
        && let Some(axis) = body.axis
    {
        let across = |&(top, bottom): &(i64, i64)| top <= axis && bottom > axis;
        // The nodes that stand over several columns: by a difference, plus one where they start and minus one past them.
        let mut spans_over = vec![0i64; channels + 1];
        for &(first, last, _) in body.over.iter().filter(|(_, _, band)| across(band)) {
            for (at, by) in [(first, 1), (last + 1, -1)] {
                if let Some(slot) = spans_over.get_mut(at) {
                    *slot += by;
                }
            }
        }
        let (mut count, mut over) = (0, 0);
        for (column, slot) in on_chain.iter_mut().skip(1).enumerate() {
            over += spans_over.get(column).copied().unwrap_or(0);
            count += usize::from(over > 0 || body.blocks.get(column).is_some_and(|blocks| blocks.iter().any(across)));
            *slot = count;
        }
    }
    // Whether a node of the body stands on the axis: always, for the rules, in a body that the file does not place.
    let stands_on_axis = !body.placed || on_chain.last().is_some_and(|&count| count > 0);
    plan.straight = body
        .ends
        .iter()
        .zip(body.sources)
        .map(|(ends, &(_, error))| {
            let Some(ends) = ends else { return false };
            let (from, to) = (ends.from_column + 1, ends.to_column);
            error
                && body.axis == Some(ends.from.y)
                && ends.to.approach == ends.from.y
                && to > from
                && on_axis.get(to).copied().unwrap_or(0) == on_axis.get(from).copied().unwrap_or(0)
        })
        .collect();
    let straight = |wire: usize| plan.straight.get(wire).copied().unwrap_or(false);
    let reach = |wire: usize| if straight(wire) { None } else { body.ends.get(wire).copied().flatten().map(|ends| ends.to_column) };
    // The tracks: the shortest spans first, nearest the nodes; of two of one span, the one that starts further right
    // (#419: in `wiring.select_then_for`, the other order made a move inside the `for` change the slots before it).
    let mut nets: Vec<NetPlan> = Vec::new();
    let mut spans: Vec<(usize, std::cmp::Reverse<usize>, usize)> = Vec::new();
    for wires in by_source.into_values() {
        let Some(first) = wires.first().and_then(|&wire| body.ends.get(wire).copied().flatten()) else { continue };
        let farthest = wires.iter().filter_map(|&wire| reach(wire)).max().unwrap_or(0);
        let index = nets.len();
        if farthest > first.from_column + 1 {
            spans.push((farthest - first.from_column, std::cmp::Reverse(first.from_column), index));
        }
        nets.push(NetPlan {
            wires,
            source: first.from,
            source_column: first.from_column,
            first: None,
            track: None,
            steps: Vec::new(),
            drops: BTreeMap::new(),
        });
    }
    spans.sort_unstable();
    // The heights where a wire leaves or reaches each channel, with its net: a track that starts at the height of its
    // source crosses the whole channel after it, which must hold no other end within 8.
    let mut ends_in: Vec<Vec<(i64, usize)>> = vec![Vec::new(); channels];
    for (net, plan_of) in nets.iter().enumerate() {
        if let Some(list) = ends_in.get_mut(plan_of.source_column + 1) {
            list.push((plan_of.source.y, net));
        }
        for &wire in &plan_of.wires {
            if let Some(ends) = body.ends.get(wire).copied().flatten()
                && let Some(list) = ends_in.get_mut(ends.to_column)
            {
                list.push((ends.to.approach, net));
            }
        }
    }
    for list in &mut ends_in {
        list.sort_unstable();
    }
    let ends_at = |channels: [usize; 2]| channels.map(|channel| ends_in.get(channel).map_or(&[][..], Vec::as_slice));
    let alone = |channel: usize, y: i64, net: usize| {
        let Some(list) = ends_in.get(channel) else { return true };
        let low = list.partition_point(|&(other, _)| other <= y - style::wire_gap());
        list.iter().skip(low).take_while(|&&(other, _)| other < y + style::wire_gap()).all(|&(_, other)| other == net)
    };
    // Positions of the skylines: channel `k` at `2k`, column `c` at `2c + 1`.
    let positions = 2 * channels;
    let mut above = Tree::new(vec![i64::MAX; positions], i64::MAX, i64::min);
    let mut below = Tree::new(vec![i64::MIN; positions], i64::MIN, i64::max);
    // The lanes: the nodes held before each column, to count what a search reads, and the tracks laid, by positions.
    let held_before: Vec<usize> = std::iter::once(0)
        .chain(body.blocks.iter().scan(0, |held, blocks| {
            *held += blocks.len();
            Some(*held)
        }))
        .collect();
    // A search reads too the nodes that stand over several columns and start at the last column it crosses or before.
    let held = |from: usize, to: usize| {
        let over = body.over.partition_point(|&(first, _, _)| first <= to);
        held_before.get(to + 1).copied().unwrap_or(0).saturating_sub(held_before.get(from).copied().unwrap_or(0)) + over
    };
    // Those that lead by waypoints or back into a top or a bottom edge, which are in no net, count there as a track.
    let into_an_edge = plan.through.iter().map(|(wire, _)| wire).chain(&plan.back_wires).filter_map(|&wire| {
        let ends = body.ends.get(wire).copied().flatten()?;
        let at = 2 * ends.to_column + 1;
        matches!(ends.to.side, Side::Top | Side::Bottom).then_some((at, at, ends.to.approach))
    });
    let mut laid: Vec<(usize, usize, i64)> = into_an_edge.collect();
    // Whether the axis bounds a track over these columns: in every body that the file does not place; in one that it does,
    // when a node stands on the axis in one of them, where a value that starts below the axis may not run.
    let walled = |first: usize, last: usize| !body.placed || on_chain.get(last + 1) != on_chain.get(first);
    let (mut work, mut stepping) = (0usize, 0usize);
    let budget = LANE_WORK.0.saturating_add(LANE_WORK.1.saturating_mul(held(0, channels.saturating_sub(1)).saturating_add(body.ends.len())));
    for &(_, std::cmp::Reverse(from_column), index) in &spans {
        let Some(net) = nets.get_mut(index) else { continue };
        let farthest = net.wires.iter().filter_map(|&wire| reach(wire)).max().unwrap_or(0);
        let error = net.wires.iter().any(|&wire| body.sources.get(wire).is_some_and(|&(_, error)| error));
        let leaves_chain = error && body.axis == Some(net.source.y);
        let (start, end) = (2 * (from_column + 1), 2 * farthest);
        let columns = (from_column + 1, farthest.saturating_sub(1));
        // Along the axis to the last channel when no node of the chain stands on the way: to the header of the next `handle`
        // of the chain, past columns that the chain skips (notation 2.1, "Through structures").
        let free = near_axis.get(farthest) == near_axis.get(from_column + 1)
            && alone(from_column + 1, net.source.y, index)
            && alone(farthest, net.source.y, index);
        let track = if leaves_chain && free {
            net.source.y
        } else if leaves_chain && stands_on_axis {
            // Below the chain while a node stands on it; when none does, the error goes to its reader as a value does
            // (#684).
            let lowest = bottoms.query(columns.0, columns.1).max(body.axis.unwrap_or(i64::MIN));
            let track = lowest.saturating_add(style::clear()).max(below.query(start, end).saturating_add(style::wire_gap()));
            below.update(start, end, track);
            track
        } else {
            // Over the nodes and the tracks there, at the height of its source when it is free: no search. Otherwise a
            // lane, while the searches of the body read less than its budget: the nodes of the columns crossed, the
            // tracks laid, the ends of its two channels; past it, over the nodes, as the skyline stacks them.
            let limit =
                tops.query(columns.0, columns.1).saturating_sub(style::clear()).min(above.query(start, end).saturating_sub(style::wire_gap()));
            let source = net.source.y;
            let ends = ends_at([from_column + 1, farthest]);
            let cost = held(columns.0, columns.1) + laid.len() + ends.iter().map(|list| list.len()).sum::<usize>();
            // The readers past the next column: the column of each, and the height where it is reached.
            let readers: Vec<(usize, i64)> = net
                .wires
                .iter()
                .filter(|&&wire| reach(wire).is_some_and(|column| column > from_column + 1))
                .filter_map(|&wire| body.ends.get(wire).copied().flatten())
                .map(|ends| (ends.to_column, ends.to.approach))
                .collect();
            let further = || readers.iter().map(|&(_, height)| height);
            // Above the axis by 8, unless the axis does not bound the track and the wire starts below it or reaches all
            // those readers below it: then 8 from it, where the chain may run.
            let above_it = body.axis.is_none_or(|axis| source <= axis && (further().next().is_none() || further().any(|height| height <= axis)));
            let floored = walled(columns.0, columns.1) || above_it;
            let clear_of_axis =
                body.axis.is_none_or(|axis| if floored { source <= axis - style::wire_gap() } else { (source - axis).abs() >= style::wire_gap() });
            let mut track = if source <= limit && alone(from_column + 1, source, index) && alone(farthest, source, index) && clear_of_axis {
                source
            } else if work.saturating_add(cost) <= budget {
                work += cost;
                // The height where those readers are reached, when they all are at one.
                let mut heights = further();
                let reader = heights.next().filter(|&first| heights.all(|other| other == first));
                lane(body, columns, &laid, ends, (index, floored), source, reader)
            } else if source <= limit && alone(from_column + 1, source, index) {
                source
            } else {
                limit
            };
            // One that goes far out of the way changes its height on the way instead, when that is much shorter.
            let length = (source - track).abs() + further().map(|height| (height - track).abs()).sum::<i64>();
            let far = Far { net: index, source, columns, readers: &readers, length, above_it };
            let (heights, read) = far.stepped(body, &laid, ends_at, walled, budget.saturating_sub(stepping));
            stepping += read;
            if let Some(&first) = heights.first() {
                track = first;
                let changes = (columns.0 + 1..).zip(heights.windows(2)).filter_map(|(channel, pair)| match pair {
                    &[before, after] if before != after => Some((channel, after)),
                    _ => None,
                });
                net.steps = changes.collect();
            }
            net.track = Some(track);
            for (from, to, track) in net.runs(farthest) {
                // A track below the axis is one that the errors which leave the chain there pass under.
                if body.placed && body.axis.is_some_and(|axis| track > axis) {
                    below.update(2 * from, 2 * to, track);
                }
                above.update(2 * from, 2 * to, track);
                plan.highest = Some(plan.highest.map_or(track, |highest| highest.min(track)));
            }
            track
        };
        net.track = Some(track);
        for (from, to, track) in net.runs(farthest) {
            laid.push((2 * from, 2 * to, track));
            plan.lowest = Some(plan.lowest.map_or(track, |lowest| lowest.max(track)));
        }
    }
    // A wire that goes back: a track over every column from its reader to its source, as the others stack, and 8 above
    // where another wire ends in the two channels at its ends (the others are those of the nodes it passes over). It
    // rises past each end in its way; past the budget of the body, over them all.
    for &wire in &plan.back_wires.clone() {
        let Some(ends) = body.ends.get(wire).copied().flatten() else { continue };
        let (low, high) = (ends.to_column.max(1), ends.from_column.max(ends.to_column));
        let (start, end) = (2 * low, 2 * (high + 1));
        let limit = tops.query(low, high).saturating_sub(style::clear()).min(above.query(start, end).saturating_sub(style::wire_gap()));
        let mut track = limit.min(ends.from.y - style::clear()).min(ends.to.approach - style::clear());
        let lists = ends_at([low, high + 1]);
        let gap = style::wire_gap();
        while let Some(near) = lists
            .iter()
            .filter_map(|list| list.get(list.partition_point(|&(other, _)| other <= track - gap)).filter(|&&(other, _)| other < track + gap))
            .map(|&(other, _)| other)
            .min()
        {
            work += 1;
            if work > budget {
                track = lists.iter().filter_map(|list| list.first()).map(|&(other, _)| other - gap).fold(track, i64::min);
                break;
            }
            track = near - gap;
        }
        above.update(start, end, track);
        plan.highest = Some(plan.highest.map_or(track, |highest| highest.min(track)));
        plan.back.push((wire, track, None, None, None));
        plan.back_ends.insert(wire, (low, high + 1));
    }
    // The verticals of each net.
    for (index, net) in nets.iter_mut().enumerate() {
        let mut first: Vec<i64> = vec![net.source.y];
        let mut drops: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
        for &wire in &net.wires {
            let Some(ends) = body.ends.get(wire).copied().flatten() else { continue };
            if straight(wire) {
                continue;
            }
            if ends.to_column == net.source_column + 1 {
                first.push(ends.to.approach);
            } else if net.track.is_some() {
                drops.entry(ends.to_column).or_default().push(ends.to.approach);
            }
        }
        for &(channel, height) in &net.steps {
            drops.entry(channel).or_default().push(height);
        }
        if let Some(track) = net.track {
            first.push(track);
        }
        net.first = vertical(&mut plan.verticals, index, net.source_column + 1, net.source.y, first.get(1..).unwrap_or_default());
        for (column, heights) in drops {
            let made = vertical(&mut plan.verticals, index, column, net.enters(column).unwrap_or(0), &heights);
            net.drops.insert(column, made);
        }
    }
    // The verticals of the wires that go back: of the net of their value when it reads on to the right, so that the two
    // share their start; otherwise of one net with the others of their value, which go back too.
    let net_of: std::collections::HashMap<End, usize> =
        nets.iter().enumerate().filter_map(|(index, net)| Some((body.sources.get(*net.wires.first()?)?.0, index))).collect();
    let first_back = nets.len();
    let mut back_of: std::collections::HashMap<End, usize> = std::collections::HashMap::new();
    for (index, entry) in plan.back.iter_mut().enumerate() {
        let Some(ends) = body.ends.get(entry.0).copied().flatten() else { continue };
        let source = body.sources.get(entry.0).map(|(source, _)| *source);
        let net = match source.and_then(|source| net_of.get(&source)) {
            Some(&net) => net,
            None => source.map_or(first_back + index, |source| *back_of.entry(source).or_insert(first_back + index)),
        };
        entry.4 = Some(net);
        entry.2 = vertical(&mut plan.verticals, net, ends.from_column + 1, ends.from.y, &[entry.1]);
        entry.3 = vertical(&mut plan.verticals, net, ends.to_column, entry.1, &[ends.to.approach]);
    }
    plan.nets = nets;
    jogs(&mut plan, channels, body.axis, body.placed, body.origin);
    slots(&mut plan, channels);
    plan
}

/// What the searches for lanes may read in one body, in nodes, tracks and ends: so much for each node and wire of the
/// body, and a little more, so that routing stays linear; past it, a track goes over the nodes. The searches for the tracks
/// that change their height have as much again; past it, a track keeps one.
const LANE_WORK: (usize, usize) = (4096, 64);

/// The height of the track of net `net` over columns `columns.0..=columns.1`: the height of its source, `source`, when it
/// is free; else that of its readers further on, `reader`, when they all have one and it is free; else the free height
/// nearest its source. Free is 16 from every node of those columns, 8 from every track laid over them and from the end of
/// another net in the channel where the track starts or the one where it ends, and above the main chain by 8 when
/// `floored`, otherwise 8 from it: a lane between the nodes when there is one across them all, otherwise over them. A
/// track that is not `floored` runs below the chain because the wire starts or ends there: the nearest free height is
/// sought from 8 below it at least, so that it does not rise over the chain to come back down.
fn lane(
    body: &BodyIn<'_>,
    columns: (usize, usize),
    laid: &[(usize, usize, i64)],
    ends: [&[(i64, usize)]; 2],
    (net, floored): (usize, bool),
    source: i64,
    reader: Option<i64>,
) -> i64 {
    let clear = style::clear();
    let mut blocked: BTreeMap<i64, i64> = BTreeMap::new();
    for (top, bottom) in body.nodes_over(columns) {
        block(&mut blocked, top - clear + 1, bottom + clear - 1);
    }
    bounds(body, columns, laid, ends, (net, floored), |start, end| block(&mut blocked, start, end));
    let held = |y: i64| blocked.range(..=y).next_back().is_some_and(|(_, &end)| end >= y);
    // The readers' height is as long as the nearest free one, with one bend fewer: the track reaches them straight.
    let from = match body.axis {
        Some(axis) if !floored => source.max(axis + style::wire_gap()),
        _ => source,
    };
    [Some(source), reader].into_iter().flatten().find(|&y| !held(y)).unwrap_or_else(|| nearest_free(&blocked, from, body.origin))
}

/// The heights where a track may not run, each from its start to its end, in order, those that meet in one.
type Bounds = Vec<(i64, i64)>;

/// The heights that the nodes of column `column` keep from a track that changes its height: 16 around each, as in [`lane`],
/// or 8 where another one leaves less than twice that, so that two nodes stacked 24 apart leave two lanes between them.
fn around_each(body: &BodyIn<'_>, column: usize) -> Bounds {
    let bands = merge(body.nodes_over((column, column)).collect());
    let (gap, clear) = (style::wire_gap(), style::clear());
    let far = |between: Option<i64>| if between.is_some_and(|between| between < 2 * clear) { gap } else { clear };
    let mut blocked = Bounds::with_capacity(bands.len());
    for (at, &(top, bottom)) in bands.iter().enumerate() {
        let above = at.checked_sub(1).and_then(|at| bands.get(at)).map(|&(_, bottom)| top - bottom);
        let below = bands.get(at + 1).map(|&(top, _)| top - bottom);
        blocked.push((top - far(above) + 1, bottom + far(below) - 1));
    }
    blocked
}

/// What bounds a track of net `net` over columns `columns.0..=columns.1` but for their nodes, as [`lane`] says: `block` takes
/// each stretch of heights, from its start to its end.
fn bounds(
    body: &BodyIn<'_>,
    columns: (usize, usize),
    laid: &[(usize, usize, i64)],
    ends: [&[(i64, usize)]; 2],
    (net, floored): (usize, bool),
    mut block: impl FnMut(i64, i64),
) {
    // Read once: this runs for each track and each end.
    let gap = style::wire_gap();
    let mut block_near = |height: i64| block(height - gap + 1, height + gap - 1);
    // The positions of the skylines that the track runs over: from the channel after the source to the last one.
    let (start, end) = (2 * columns.0, 2 * (columns.1 + 1));
    for &(from, to, height) in laid {
        if from <= end && start <= to {
            block_near(height);
        }
    }
    for &(height, other) in ends.into_iter().flatten() {
        if other != net {
            block_near(height);
        }
    }
    match body.axis {
        Some(axis) if floored => block(axis - gap + 1, i64::MAX / 4),
        Some(axis) => block_near(axis),
        None => {}
    }
}

/// A track that keeps one height, for [`Far::stepped`] to do better.
struct Far<'a> {
    net: usize,
    /// The height of its source, and the columns that it runs over.
    source: i64,
    columns: (usize, usize),
    /// The readers past the next column: the column of each, and the height where it is reached.
    readers: &'a [(usize, i64)],
    /// Its length down, from its source and to each of those readers.
    length: i64,
    /// Whether it starts above the axis and reaches one of them above it: the axis bounds it over every column.
    above_it: bool,
}

impl Far<'_> {
    /// The height in each of its columns of a track that changes it on the way, when one is shorter by more than
    /// [`SHORTER_BY`], none otherwise; and what was read, never more than `left`: nothing is searched when that could take
    /// more. `ends_at` gives the ends of two channels, and `walled` whether the axis bounds a track over these columns.
    fn stepped<'e>(
        &self,
        body: &BodyIn<'_>,
        laid: &[(usize, usize, i64)],
        ends_at: impl Fn([usize; 2]) -> [&'e [(i64, usize)]; 2],
        walled: impl Fn(usize, usize) -> bool,
        left: usize,
    ) -> (Vec<i64>, usize) {
        let Far { net, source, columns, readers, length, above_it } = *self;
        let further = || readers.iter().map(|&(_, height)| height);
        // The least that any way there has.
        let least = further().map(|height| (height - source).abs()).max().unwrap_or(0);
        let count = columns.1.saturating_sub(columns.0) + 1;
        if length - least <= SHORTER_BY || count.saturating_mul(laid.len() + body.over.len() + 1) > left {
            return (Vec::new(), 0);
        }
        let each = || columns.0..=columns.1;
        let nodes = |column: usize| body.blocks.get(column).map_or(0, Vec::len) + body.over.partition_point(|&(first, _, _)| first <= column);
        let ends = |column: usize| ends_at([column, column + 1]);
        let cost: usize = each().map(|column| nodes(column) + laid.len() + ends(column).iter().map(|list| list.len()).sum::<usize>()).sum();
        let last = readers.iter().filter(|&&(column, _)| column == columns.1 + 1).map(|&(_, height)| height);
        let last = last.max_by_key(|height| (height - source).abs()).unwrap_or(source);
        // In a body that the file places, a wire whose ends are all below the axis may pass under a node of the chain, rather
        // than go so far.
        let under = body.placed && body.axis.is_some_and(|axis| source > axis && further().all(|height| height > axis));
        // What no change of height passes, by channel: the nodes that stand over it, from the column before it to the one after.
        let walls = |channel: usize| {
            let over = body.over.iter().take_while(|&&(first, _, _)| first < channel).filter(|&&(_, last, _)| channel <= last);
            Barred { tight: body.tight.get(channel).copied().unwrap_or(false), over: merge(over.map(|&(_, _, band)| band).collect()) }
        };
        // The best of the ways that are no longer than `most`, and what was read. Such a way goes from the source to the last
        // reader, so it passes no height too far from the two: no track nor end beyond is read, and none goes past a column
        // held over all those heights.
        let search = |most: i64, left: usize| -> (Option<Way>, usize) {
            if cost > left {
                return (None, 0);
            }
            let beyond = (most - (last - source).abs()) / 2;
            let window = (source.min(last) - beyond, source.max(last) + beyond);
            let margin = 2 * style::wire_gap();
            let near = (window.0 - margin, window.1 + margin);
            let laid: Vec<(usize, usize, i64)> = laid.iter().filter(|&&(_, _, height)| near.0 <= height && height <= near.1).copied().collect();
            let bound = |column: usize| {
                let ends = ends(column).map(|list| {
                    let from = list.partition_point(|&(height, _)| height < near.0);
                    list.get(from..list.partition_point(|&(height, _)| height <= near.1)).unwrap_or_default()
                });
                let mut blocked = around_each(body, column);
                let floored = above_it || (walled(column, column) && !under);
                bounds(body, (column, column), &laid, ends, (net, floored), |start, end| blocked.push((start, end)));
                let blocked = merge(blocked);
                let shut = blocked.iter().any(|&(start, end)| start <= window.0 && window.1 <= end);
                (!shut).then_some(blocked)
            };
            let Some(passed) = each().map(bound).collect::<Option<Vec<Bounds>>>() else { return (None, cost) };
            let walls: Vec<Barred> = (columns.0..=columns.1 + 1).map(walls).collect();
            let (found, read) = stepped((&passed, &walls), (columns.0, source), readers, window, body.origin, left - cost);
            (found, cost + read)
        };
        let enough = |way: Option<Way>| way.filter(|way| length - way.length > SHORTER_BY);
        let (found, read) = search(length - SHORTER_BY, left);
        let Some(way) = enough(found) else { return (Vec::new(), read) };
        let counted = way.length + way.changes * STEP;
        if counted <= length - SHORTER_BY {
            return (way.heights, read);
        }
        // With its changes it counts for more than the heights read allow for: a longer way beyond them, with fewer changes, may
        // count for less. It is then the best one, and the track keeps its height unless that one is short enough too.
        let (found, again) = search(counted, left - read);
        (enough(found).map(|way| way.heights).unwrap_or_default(), read + again)
    }
}

/// How much shorter another way must be to be laid instead, in hundredths (notation 2.2): a track that changes its height on
/// the way, and the short way of a wire that goes back a little to the left. Such a wire goes back by less than this too.
pub(crate) const SHORTER_BY: i64 = 25_000;

/// What a change of height counts for beside its length.
const STEP: i64 = 16_000;

/// A track found by [`stepped`]: its length down, without what its changes count for, how many there are, and its height
/// in each column.
#[derive(Debug, PartialEq, Eq)]
struct Way {
    length: i64,
    changes: i64,
    heights: Vec<i64>,
}

/// What a vertical may not pass in a channel: the nodes that stand over it, and whether a track may change its height there.
#[derive(Default)]
struct Barred {
    tight: bool,
    /// Merged.
    over: Bounds,
}

impl Barred {
    fn between(&self, a: i64, b: i64) -> bool {
        // The first that ends past the upper height: the others end above it.
        let first = self.over.partition_point(|&(_, bottom)| bottom <= a.min(b));
        self.over.get(first).is_some_and(|&(top, _)| top < a.max(b))
    }
}

/// The heights of a track over the columns that `columns` bound, one each: those of the least length down, from `source` to
/// the first and from one to the next, and from there to each of `readers` (its column and its height), with [`STEP`] for each
/// change on the way; and what the search read: none when it would read more than `most`. `first` is the channel before the
/// first column, that of the first of `walls`; no vertical passes a wall. The heights looked at are those of the ends and
/// the nearest to each bound on the grid of 8, within `window`: the shortest way bends at one of those.
fn stepped(
    (columns, walls): (&[Bounds], &[Barred]),
    (first, source): (usize, i64),
    readers: &[(usize, i64)],
    window: (i64, i64),
    origin: i64,
    most: usize,
) -> (Option<Way>, usize) {
    let grid = (origin, style::wire_gap());
    let mut heights: Vec<i64> = readers.iter().map(|&(_, height)| height).chain([source]).collect();
    for blocked in columns {
        for &(start, end) in blocked {
            // Off the grid where a gap holds no height of it.
            for (on_grid, bound) in [
                (grid_above(start.saturating_sub(1), grid), start.saturating_sub(1)),
                (grid_below(end.saturating_add(1), grid), end.saturating_add(1)),
            ] {
                heights.push(if holding(blocked, on_grid).is_some() { bound } else { on_grid });
            }
        }
    }
    heights.retain(|height| (window.0..=window.1).contains(height));
    heights.sort_unstable();
    heights.dedup();
    let read = heights.len().saturating_mul(columns.len() + readers.len());
    if read > most {
        return (None, 0);
    }
    const NONE: i64 = i64::MAX / 4;
    let mut by_channel: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
    for &(column, reader) in readers {
        by_channel.entry(column).or_default().push(reader);
    }
    // The length of a vertical there, when no wall stands in its way.
    let down = |walls: &Barred, from: i64, to: i64| if walls.between(from, to) { NONE } else { (from - to).abs() };
    let to_readers = |channel: usize, walls: &Barred, height: i64| {
        by_channel.get(&channel).into_iter().flatten().fold(0i64, |sum, &reader| sum.saturating_add(down(walls, reader, height)))
    };
    // By column, then by height: the least cost of a way to there, and the height before it.
    let open = Barred::default();
    let mut costs: Vec<i64> = heights.iter().map(|&height| down(walls.first().unwrap_or(&open), source, height)).collect();
    let mut came: Vec<Vec<usize>> = Vec::with_capacity(columns.len());
    for ((channel, blocked), walls) in (first..).zip(columns).zip(walls) {
        let mut from: Vec<usize> = (0..heights.len()).collect();
        if channel > first {
            for (cost, &height) in costs.iter_mut().zip(&heights) {
                *cost = cost.saturating_add(to_readers(channel, walls, height)).min(NONE);
            }
            // The best height before each, on either side: a sweep down, then one up.
            let before = costs.clone();
            let mut sweep = |order: &mut dyn Iterator<Item = usize>| {
                let mut best: Option<(i64, usize, i64)> = None;
                for at in order {
                    let (Some(&own), Some(&height)) = (before.get(at), heights.get(at)) else { continue };
                    best = best.filter(|&(_, _, other)| !walls.between(other, height));
                    if let Some((cost, index, other)) = best {
                        let over = cost.saturating_add((height - other).abs()).min(NONE);
                        if let (Some(slot), Some(from)) = (costs.get_mut(at), from.get_mut(at))
                            && over.saturating_add(STEP) < *slot
                        {
                            (*slot, *from) = (over + STEP, index);
                        }
                        if own < over {
                            best = Some((own, at, height));
                        }
                    } else if own < NONE {
                        best = Some((own, at, height));
                    }
                }
            };
            if !walls.tight {
                sweep(&mut (0..heights.len()));
                sweep(&mut (0..heights.len()).rev());
            }
        }
        for (cost, &height) in costs.iter_mut().zip(&heights) {
            if holding(blocked, height).is_some() {
                *cost = NONE;
            }
        }
        came.push(from);
    }
    let last = first + columns.len();
    let ends = walls.last().unwrap_or(&open);
    // Of two ways as long, one that does not end by a bend less than 8 high beside its reader; then the upper one.
    let found = costs.iter().zip(&heights).map(|(&cost, &height)| (cost, to_readers(last, ends, height)));
    let found = found.enumerate().map(|(at, (cost, after))| (cost.saturating_add(after), 0 < after && after < grid.1, at));
    let Some((cost, _, mut at)) = found.filter(|&(cost, ..)| cost < NONE).min() else {
        return (None, read);
    };
    let mut way: Vec<i64> = Vec::with_capacity(columns.len());
    let mut changes = 0;
    for from in came.iter().rev() {
        way.extend(heights.get(at));
        let before = from.get(at).copied().unwrap_or(at);
        changes += i64::from(before != at);
        at = before;
    }
    way.reverse();
    (Some(Way { length: cost - changes * STEP, changes, heights: way }), read)
}

/// Wires that cross in a channel so that each must stand left of the next, round a cycle (an entry of each within 8 of
/// an exit of the next): in whichever order their verticals stand, two of their horizontals run closer than 8. In each
/// cycle, every wire but the one with the smallest key jogs: it enters by a vertical of its own, goes across at a free
/// height of the grid, and goes on by its vertical; the part it enters by has no exit that another must stand left of,
/// the part it goes on by no entry that must stand left of another, so the cycles are gone. The cycles are the strongly
/// connected parts of the constraints, found in one pass. `axis` is the main chain; when the file places a node of the
/// body (`placed`), a vertical that stands below it jogs below it too.
fn jogs(plan: &mut Plan, channels: usize, axis: Option<i64>, placed: bool, origin: i64) {
    let mut by_channel: Vec<Vec<usize>> = vec![Vec::new(); channels];
    for (index, vertical) in plan.verticals.iter().enumerate() {
        if let Some(list) = by_channel.get_mut(vertical.channel) {
            list.push(index);
        }
    }
    let mut entering: Vec<Vec<i64>> = vec![Vec::new(); channels];
    for net in &plan.nets {
        if let Some(list) = entering.get_mut(net.source_column + 1) {
            list.push(net.source.y);
        }
    }
    // The tracks over each channel, found by a sweep across the channels: each from the channel where it starts to the
    // one where it ends, with its height.
    let mut tracks: Vec<(usize, usize, i64)> = Vec::new();
    for net in &plan.nets {
        tracks.extend(net.runs(net.drops.keys().copied().max().unwrap_or(net.source_column + 1)));
    }
    for &(wire, track, ..) in &plan.back {
        if let Some(found) = plan.back_ends.get(&wire) {
            tracks.push((found.0, found.1, track));
        }
    }
    tracks.sort_unstable();
    let mut ending: std::collections::BinaryHeap<std::cmp::Reverse<(usize, i64)>> = std::collections::BinaryHeap::new();
    let mut next_track = 0;
    let mut over: BTreeMap<i64, usize> = BTreeMap::new();
    for (channel, list) in by_channel.into_iter().enumerate() {
        while let Some(&(start, end, height)) = tracks.get(next_track)
            && start <= channel
        {
            *over.entry(height).or_insert(0) += 1;
            ending.push(std::cmp::Reverse((end, height)));
            next_track += 1;
        }
        while let Some(&std::cmp::Reverse((end, height))) = ending.peek()
            && end < channel
        {
            ending.pop();
            if let Some(count) = over.get_mut(&height) {
                *count -= 1;
                if *count == 0 {
                    over.remove(&height);
                }
            }
        }
        if list.len() < 2 {
            continue;
        }
        let verticals: Vec<&Vertical> = list.iter().filter_map(|&index| plan.verticals.get(index)).collect();
        let right_of = constraints(&verticals);
        let mut split = Vec::new();
        for part in strongly_connected(&right_of) {
            if part.len() < 2 {
                continue;
            }
            let kept = part.iter().copied().min_by_key(|&local| (verticals.get(local).map(|vertical| key(vertical)), local));
            split.extend(part.into_iter().filter(|&local| Some(local) != kept).filter_map(|local| list.get(local).copied()));
        }
        split.sort_unstable();
        if split.is_empty() {
            continue;
        }
        // What a jog must keep 8 from: every height where a wire enters or leaves the channel, a value whose source stands
        // just before it (with a vertical or straight through), the main chain, and below it all that only an error crosses;
        // in a body where the file places a node, a vertical that stands below the chain, by 8, may jog there (notation
        // 2.2): for those, when there are some, the same heights with the chain alone.
        let under_axis = |vertical: &Vertical| placed && axis.is_some_and(|axis| vertical.y0 >= axis + style::wire_gap());
        let mut blocked: BTreeMap<i64, i64> = BTreeMap::new();
        let heights = verticals.iter().flat_map(|vertical| vertical.outs.iter().copied().chain([vertical.entry]));
        for height in heights.chain(entering.get(channel).into_iter().flatten().copied()) {
            block_near(&mut blocked, height);
        }
        let mut beside = split.iter().filter_map(|&index| plan.verticals.get(index)).any(under_axis).then(|| blocked.clone());
        if let Some(axis) = axis {
            block(&mut blocked, axis - style::wire_gap() + 1, i64::MAX / 4);
            if let Some(beside) = beside.as_mut() {
                block_near(beside, axis);
            }
        }
        fn block_both(blocked: &mut BTreeMap<i64, i64>, beside: &mut Option<BTreeMap<i64, i64>>, height: i64) {
            block_near(blocked, height);
            if let Some(beside) = beside.as_mut() {
                block_near(beside, height);
            }
        }
        for index in split {
            let Some(vertical) = plan.verticals.get(index).cloned() else { continue };
            let under = under_axis(&vertical);
            // The free height nearest the middle of the vertical, inside it or not; a track over the channel that it would
            // meet is blocked in its turn, so this ends after as many steps as tracks it meets.
            let middle = vertical.y0 + (vertical.y1 - vertical.y0) / 2;
            let across = loop {
                let candidate = nearest_free(beside.as_ref().filter(|_| under).unwrap_or(&blocked), middle, origin);
                match over.range(candidate - style::wire_gap() + 1..=candidate + style::wire_gap() - 1).next() {
                    Some((&track, _)) => block_both(&mut blocked, &mut beside, track),
                    None => break candidate,
                }
            };
            let lead = Vertical {
                net: vertical.net,
                channel: vertical.channel,
                y0: vertical.entry.min(across),
                y1: vertical.entry.max(across),
                entry: vertical.entry,
                outs: vec![across],
                slot: 0,
                lead: None,
            };
            plan.verticals.push(lead);
            let lead_index = plan.verticals.len() - 1;
            if let Some(main) = plan.verticals.get_mut(index) {
                main.entry = across;
                main.y0 = main.outs.iter().copied().chain([across]).min().unwrap_or(across);
                main.y1 = main.outs.iter().copied().chain([across]).max().unwrap_or(across);
                main.lead = Some(lead_index);
            }
            block_both(&mut blocked, &mut beside, across);
        }
    }
}

/// Blocks the heights closer than 8 to `height`, where a wire runs.
fn block_near(list: &mut BTreeMap<i64, i64>, height: i64) {
    block(list, height - style::wire_gap() + 1, height + style::wire_gap() - 1);
}

/// Adds `[start, end]` to disjoint intervals, merging those it meets or touches, so that just outside an interval is free.
fn block(list: &mut BTreeMap<i64, i64>, start: i64, end: i64) {
    let (mut start, mut end) = (start, end);
    while let Some((&other_start, &other_end)) = list.range(..=end.saturating_add(1)).next_back() {
        if other_end.saturating_add(1) < start {
            break;
        }
        list.remove(&other_start);
        start = start.min(other_start);
        end = end.max(other_end);
    }
    list.insert(start, end);
}

/// The height of the grid at `y` or the next one above it; the grid is the heights `gap` apart from `origin`.
fn grid_above(y: i64, (origin, gap): (i64, i64)) -> i64 {
    y - y.wrapping_sub(origin).rem_euclid(gap)
}

/// The height of the grid at `y` or the next one below it, as [`grid_above`].
fn grid_below(y: i64, (origin, gap): (i64, i64)) -> i64 {
    y + origin.wrapping_sub(y).rem_euclid(gap)
}

/// The height of the grid nearest `middle` outside every blocked interval: on the grid at `middle`, or past either end
/// of what holds it, each way as far as the next height of the grid that nothing blocks, the upper one on a tie. The grid
/// is 8 apart from `origin`.
fn nearest_free(blocked: &BTreeMap<i64, i64>, middle: i64, origin: i64) -> i64 {
    let holding = |y: i64| blocked.range(..=y).next_back().filter(|&(_, &end)| end >= y).map(|(&start, &end)| (start, end));
    let grid = (origin, style::wire_gap());
    let on_grid = grid_above(middle, grid);
    let Some((start, end)) = holding(on_grid) else { return on_grid };
    // Up: below the start of each interval in the way, down to the grid.
    let mut up = grid_above(start.saturating_sub(1), grid);
    while let Some((start, _)) = holding(up) {
        up = grid_above(start.saturating_sub(1), grid);
    }
    // Down: past the end of each interval in the way, up to the grid.
    let mut down = grid_below(end.saturating_add(1), grid);
    while let Some((_, end)) = holding(down) {
        down = grid_below(end.saturating_add(1), grid);
    }
    if middle - up <= down - middle { up } else { down }
}

/// The order of preference of a vertical in its channel: those that rise, then the others, then those that fall.
fn key(vertical: &Vertical) -> (u8, i64) {
    if vertical.entry == vertical.y1 {
        (0, vertical.entry)
    } else if vertical.entry == vertical.y0 {
        (2, -vertical.entry)
    } else {
        (1, vertical.entry)
    }
}

/// For each vertical of a channel, those it must stand left of: a vertical whose wire enters within 8 of the height
/// where the wire of another leaves, another value.
fn constraints(verticals: &[&Vertical]) -> Vec<Vec<usize>> {
    let mut outs: Vec<(i64, usize)> =
        verticals.iter().enumerate().flat_map(|(local, vertical)| vertical.outs.iter().map(move |&out| (out, local))).collect();
    outs.sort_unstable();
    verticals
        .iter()
        .map(|vertical| {
            let low = outs.partition_point(|&(out, _)| out <= vertical.entry - style::wire_gap());
            let high = outs.partition_point(|&(out, _)| out < vertical.entry + style::wire_gap());
            let mut found: Vec<usize> = outs
                .get(low..high)
                .unwrap_or_default()
                .iter()
                .map(|&(_, other)| other)
                .filter(|&other| verticals.get(other).is_some_and(|other| other.net != vertical.net))
                .collect();
            found.sort_unstable();
            found.dedup();
            found
        })
        .collect()
}

/// The strongly connected parts of a graph (Tarjan), without recursion, each in the order it is found.
pub(crate) fn strongly_connected(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let count = edges.len();
    let mut index = vec![usize::MAX; count];
    let mut low = vec![0usize; count];
    let mut on_stack = vec![false; count];
    let mut stack = Vec::new();
    let mut parts = Vec::new();
    let mut next = 0usize;
    for root in 0..count {
        if index.get(root) != Some(&usize::MAX) {
            continue;
        }
        // The path of the search: a node and how many of its edges it has followed.
        let mut path: Vec<(usize, usize)> = vec![(root, 0)];
        while let Some(&mut (node, ref mut followed)) = path.last_mut() {
            if *followed == 0 && index.get(node) == Some(&usize::MAX) {
                if let (Some(at), Some(least), Some(flag)) = (index.get_mut(node), low.get_mut(node), on_stack.get_mut(node)) {
                    (*at, *least, *flag) = (next, next, true);
                }
                next += 1;
                stack.push(node);
            }
            let target = edges.get(node).and_then(|list| list.get(*followed)).copied();
            *followed += 1;
            match target {
                Some(other) if index.get(other) == Some(&usize::MAX) => path.push((other, 0)),
                Some(other) => {
                    if on_stack.get(other) == Some(&true) {
                        let reached = index.get(other).copied().unwrap_or(usize::MAX);
                        if let Some(least) = low.get_mut(node) {
                            *least = (*least).min(reached);
                        }
                    }
                }
                None => {
                    path.pop();
                    let least = low.get(node).copied().unwrap_or(0);
                    if let Some(&(parent, _)) = path.last()
                        && let Some(parent_low) = low.get_mut(parent)
                    {
                        *parent_low = (*parent_low).min(least);
                    }
                    if Some(least) == index.get(node).copied() {
                        let mut part = Vec::new();
                        while let Some(member) = stack.pop() {
                            if let Some(flag) = on_stack.get_mut(member) {
                                *flag = false;
                            }
                            part.push(member);
                            if member == node {
                                break;
                            }
                        }
                        parts.push(part);
                    }
                }
            }
        }
    }
    parts
}

/// A vertical from `entry` through the heights it leaves at, unless they are all one.
fn vertical(verticals: &mut Vec<Vertical>, net: usize, channel: usize, entry: i64, outs: &[i64]) -> Option<usize> {
    let y0 = outs.iter().copied().chain([entry]).min()?;
    let y1 = outs.iter().copied().chain([entry]).max()?;
    if y0 == y1 {
        return None;
    }
    let outs = outs.iter().copied().filter(|&out| out != entry).collect();
    verticals.push(Vertical { net, channel, y0, y1, entry, outs, slot: 0, lead: None });
    Some(verticals.len() - 1)
}

/// The slots of the verticals of each channel. A vertical whose wire enters from the left at the height where another
/// leaves to the right, within 8, stands left of it, or the two would share a segment. Otherwise those that rise sit
/// left of those that fall, so that a wire leaving a channel does not cross the vertical beside it: of two that rise,
/// the one that enters higher stands further left; of two that fall, the one that enters lower. Each takes the slot
/// right of every vertical before it that comes within 8 of it, and of those it must stand right of.
fn slots(plan: &mut Plan, channels: usize) {
    let mut by_channel: Vec<Vec<usize>> = vec![Vec::new(); channels];
    for (index, vertical) in plan.verticals.iter().enumerate() {
        if let Some(list) = by_channel.get_mut(vertical.channel) {
            list.push(index);
        }
    }
    for (channel, list) in by_channel.iter().enumerate() {
        if list.is_empty() {
            continue;
        }
        let verticals: Vec<&Vertical> = list.iter().filter_map(|&index| plan.verticals.get(index)).collect();
        let count = verticals.len();
        let keys: Vec<((u8, i64), usize)> = verticals.iter().enumerate().map(|(local, vertical)| (key(vertical), local)).collect();
        // Who must stand left of whom: an entry and an exit of two wires within 8.
        let right_of = constraints(&verticals);
        let mut before = vec![0usize; count];
        for &other in right_of.iter().flatten() {
            if let Some(count) = before.get_mut(other) {
                *count += 1;
            }
        }
        // In the order of the keys, as far as the constraints allow; a cycle is broken at its smallest key.
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        let mut ready: std::collections::BinaryHeap<std::cmp::Reverse<((u8, i64), usize)>> =
            keys.iter().filter(|(_, local)| before.get(*local) == Some(&0)).map(|&entry| std::cmp::Reverse(entry)).collect();
        let mut done = vec![false; count];
        let mut next_sorted = 0;
        let mut order = Vec::with_capacity(count);
        while order.len() < count {
            let local = match ready.pop() {
                Some(std::cmp::Reverse((_, local))) => local,
                None => {
                    while sorted.get(next_sorted).is_some_and(|(_, local)| done.get(*local) == Some(&true)) {
                        next_sorted += 1;
                    }
                    let Some(&(_, local)) = sorted.get(next_sorted) else { break };
                    local
                }
            };
            if done.get(local) != Some(&false) {
                continue;
            }
            if let Some(flag) = done.get_mut(local) {
                *flag = true;
            }
            order.push(local);
            for &other in right_of.get(local).map_or(&[][..], Vec::as_slice) {
                if let Some(count) = before.get_mut(other) {
                    *count = count.saturating_sub(1);
                    if *count == 0 && done.get(other) == Some(&false) {
                        ready.push(std::cmp::Reverse((keys.get(other).map_or((0, 0), |entry| entry.0), other)));
                    }
                }
            }
        }
        // Half-open intervals `[y0, y1 + 8)`.
        let mut ys: Vec<i64> = verticals.iter().flat_map(|vertical| [vertical.y0, vertical.y1.saturating_add(style::wire_gap())]).collect();
        ys.sort_unstable();
        ys.dedup();
        let at = |y: i64| ys.partition_point(|&known| known < y);
        let mut taken = Tree::new(vec![-1i64; ys.len()], -1, i64::max);
        let mut floor = vec![0i64; count];
        let mut slots = vec![0u32; count];
        for &local in &order {
            let Some(vertical) = verticals.get(local) else { continue };
            let (start, end) = (at(vertical.y0), at(vertical.y1.saturating_add(style::wire_gap())).saturating_sub(1));
            let slot = (taken.query(start, end) + 1).max(floor.get(local).copied().unwrap_or(0));
            taken.update(start, end, slot);
            for &other in right_of.get(local).map_or(&[][..], Vec::as_slice) {
                if let Some(at_least) = floor.get_mut(other) {
                    *at_least = (*at_least).max(slot + 1);
                }
            }
            if let Some(entry) = slots.get_mut(local) {
                *entry = u32::try_from(slot).unwrap_or(0);
            }
        }
        for (&index, &slot) in list.iter().zip(&slots) {
            if let Some(vertical) = plan.verticals.get_mut(index) {
                vertical.slot = slot;
            }
        }
        if let Some(most) = plan.slots.get_mut(channel) {
            *most = slots.iter().map(|slot| slot + 1).max().unwrap_or(0);
        }
    }
}

/// The verticals of a channel that come within 8 of each other, one above the next: their slots are numbered among
/// them alone (`slots`), so a group takes the room of its channel at its own heights (`automatic`, #826).
struct Group {
    /// The top of its verticals and their bottom.
    heights: (i64, i64),
    /// How many slots its verticals take.
    slots: u32,
    verticals: Vec<usize>,
}

/// The groups of the verticals of each channel of `plan`, by channel, each top to bottom.
fn groups(plan: &Plan) -> BTreeMap<usize, Vec<Group>> {
    let mut by_channel: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, vertical) in plan.verticals.iter().enumerate() {
        by_channel.entry(vertical.channel).or_default().push(index);
    }
    by_channel
        .into_iter()
        .map(|(channel, mut list)| {
            list.sort_by_key(|&index| plan.verticals.get(index).map_or(0, |vertical| vertical.y0));
            let mut found: Vec<Group> = Vec::new();
            for index in list {
                let Some(vertical) = plan.verticals.get(index) else { continue };
                match found.last_mut() {
                    // The half-open intervals `[y0, y1 + 8)` of the slots meet.
                    Some(group) if vertical.y0 < group.heights.1.saturating_add(style::wire_gap()) => {
                        group.heights.1 = group.heights.1.max(vertical.y1);
                        group.slots = group.slots.max(vertical.slot + 1);
                        group.verticals.push(index);
                    }
                    _ => found.push(Group { heights: (vertical.y0, vertical.y1), slots: vertical.slot + 1, verticals: vec![index] }),
                }
            }
            (channel, found)
        })
        .collect()
}

/// Where each vertical of a group stands across, from where its room starts and where it ends at its heights, by
/// vertical: in the order of their slots, each 8 right of where its room starts and of every vertical of the group before
/// it that comes within 8 of it, one above the other. Where every room is as wide as the slot of one vertical, they stand
/// 8 apart, in the order of their slots. Each takes the first of its rooms where it fits, 8 before its end. None when one
/// does not fit in any, unless no room of its own could hold it alone while another vertical's could: that one stands
/// after the others in its first room, on what it crosses, which the second try goes round (#795).
fn packed(plan: &Plan, mut bounds: Vec<(usize, [(i64, i64); 2])>) -> Option<Vec<(usize, i64)>> {
    let vertical = |index: usize| plan.verticals.get(index);
    bounds.sort_by_key(|&(index, _)| vertical(index).map_or(0, |vertical| vertical.slot));
    // Half-open intervals `[y0, y1 + 8)`, as for the slots.
    let mut ys: Vec<i64> = bounds
        .iter()
        .filter_map(|&(index, _)| vertical(index))
        .flat_map(|vertical| [vertical.y0, vertical.y1.saturating_add(style::wire_gap())])
        .collect();
    ys.sort_unstable();
    ys.dedup();
    let at = |y: i64| ys.partition_point(|&known| known < y);
    let mut taken = Tree::new(vec![i64::MIN; ys.len()], i64::MIN, i64::max);
    let mut found = Vec::with_capacity(bounds.len());
    let gap = style::wire_gap();
    let hopeless = |rooms: &[(i64, i64); 2]| rooms.iter().all(|&(from, to)| from.saturating_add(gap) > to.saturating_sub(gap));
    let some_hope = bounds.iter().any(|(_, rooms)| !hopeless(rooms));
    for (index, rooms) in bounds {
        let Some(vertical) = vertical(index) else { continue };
        let (start, end) = (at(vertical.y0), at(vertical.y1.saturating_add(gap)).saturating_sub(1));
        let after = taken.query(start, end).saturating_add(gap);
        let fits = rooms.iter().map(|&(from, to)| (from.saturating_add(gap).max(after), to)).find(|&(x, to)| x <= to.saturating_sub(gap));
        let x = match fits {
            Some((x, _)) => x,
            None if some_hope && hopeless(&rooms) => rooms[0].0.saturating_add(gap).max(after),
            None => return None,
        };
        taken.update(start, end, x);
        found.push((index, x));
    }
    Some(found)
}

/// The slots of vertical intervals taken in this order: each right of every one before it that comes within 8 of it,
/// so that two verticals of one slot keep 8 between them.
pub fn assign_slots(intervals: &[(i64, i64)]) -> Vec<u32> {
    // Half-open intervals `[y0, y1 + 8)`.
    let mut ys: Vec<i64> = intervals.iter().flat_map(|&(y0, y1)| [y0, y1.saturating_add(style::wire_gap())]).collect();
    ys.sort_unstable();
    ys.dedup();
    let at = |y: i64| ys.partition_point(|&known| known < y);
    let mut taken = Tree::new(vec![-1i64; ys.len()], -1, i64::max);
    intervals
        .iter()
        .map(|&(y0, y1)| {
            let (start, end) = (at(y0), at(y1.saturating_add(style::wire_gap())).saturating_sub(1));
            let slot = taken.query(start, end) + 1;
            taken.update(start, end, slot);
            u32::try_from(slot).unwrap_or(0)
        })
        .collect()
}

/// The geometry of a body, once its channels are placed: `automatic`, then `finish`. Channel `k` starts at
/// `channels[k]`, as wide as `room[k]` says at every height.
pub fn geometry(plan: &Plan, ends: &[Option<Ends>], channels: &[i64], room: &[Option<Room>], walls: &[Extent]) -> Vec<Routed> {
    finish(plan, ends, automatic(plan, ends, &Whole { channels, room }), walls)
}

/// Where a channel starts and how wide it is at some heights (`automatic`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here {
    /// Where it starts after the names of the nodes of the column before it that stand there, and after their blocks: none
    /// where none does.
    pub names: Option<i64>,
    pub blocks: Option<i64>,
    /// Where it starts after the names of the whole column before it, and its room from there (`Room`) up to the nodes of
    /// the column after it that stand there, or up to the whole column where none does.
    pub whole: i64,
    pub room: Option<Room>,
}

/// A node of the column before a channel: the top and the bottom of what it reaches, where its names end on the right
/// and where its block does.
pub type Before = ((i64, i64), i64, i64);

/// The channels of a body, for `automatic`.
pub trait Channels {
    /// For channel `channel`, by height of `heights`, each from its top to its bottom: where it starts and how wide it is;
    /// none for a channel that the body does not have.
    fn at(&self, channel: usize, heights: &[(i64, i64)]) -> Option<Vec<Here>>;
    /// The nodes of the column before channel `channel`: the top and the bottom of what each reaches, where its names end
    /// on the right and where its block does.
    fn before(&self, channel: usize) -> Vec<Before>;
}

/// The channels of a body that the file does not place: each as wide at every height (`geometry`).
struct Whole<'a> {
    channels: &'a [i64],
    room: &'a [Option<Room>],
}

impl Channels for Whole<'_> {
    fn at(&self, channel: usize, heights: &[(i64, i64)]) -> Option<Vec<Here>> {
        let &whole = self.channels.get(channel)?;
        let room = self.room.get(channel).copied().flatten();
        Some(vec![Here { names: Some(whole), blocks: room.map(|room| room.blocks_start), whole, room }; heights.len()])
    }

    fn before(&self, _: usize) -> Vec<Before> {
        Vec::new()
    }
}

/// The routes of the wires that the file gives no waypoint, up to the ways round their own blocks (`finish`), once the
/// channels are placed.
///
/// The verticals of a channel that come within 8 of each other, one above the next, are a group, and each group of a
/// channel takes its own room, from where `at` says the channel starts at its heights. A room says how wide the channel
/// is when the nodes around it stand where the file puts them (#274), at the heights of the group: a node above or below
/// it, by 16 or more, takes none of it (#826). A group whose slots, 8 apart with a margin of 8 on each side, do not fit
/// between the names of the two columns takes the gap between their blocks, across the names; in channel 1 it reaches
/// back over the names of the frame too, as far as `at_least`, before the names of the node after it when they fit there,
/// otherwise before its block (#781); when they do not fit there either, its slots come closer, on the grid of one unit
/// while they are a unit apart or more, so that its verticals stay between the blocks rather than inside the next one;
/// blocks that touch have them on their edge. A group without room is as wide as its slots.
pub fn automatic(plan: &Plan, ends: &[Option<Ends>], channels: &dyn Channels) -> Vec<Routed> {
    // By vertical: where it stands across.
    let mut placed: Vec<Option<i64>> = vec![None; plan.verticals.len()];
    let mut by_channel = groups(plan);
    // What stands left of each height, channel after channel, for a vertical whose heights the column before its channel
    // leaves free: the nodes of the columns before it, 16 around them, and the verticals of the channels before it, 8
    // around them; where their names end or their blocks, and where the verticals stand.
    let befores: Vec<Vec<Before>> = (0..plan.slots.len()).map(|channel| channels.before(channel)).collect();
    let gap = style::wire_gap();
    // A node 16 away, above or below, is clear of a vertical.
    let near = style::clear().saturating_sub(1).max(0);
    let mut ys: Vec<i64> = plan
        .verticals
        .iter()
        .flat_map(|vertical| [vertical.y0, vertical.y1, vertical.y0 - gap + 1, vertical.y1 + gap - 1])
        .chain(befores.iter().flatten().flat_map(|&((top, bottom), _, _)| [top - near, bottom + near]))
        .collect();
    ys.sort_unstable();
    ys.dedup();
    let y_at = |y: i64| ys.partition_point(|&known| known < y);
    let mut left = [Tree::new(vec![i64::MIN; ys.len()], i64::MIN, i64::max), Tree::new(vec![i64::MIN; ys.len()], i64::MIN, i64::max)];
    // With nothing else left of it, a vertical stands after the names of the terminals of the frame: where channel 1
    // starts, which no node moves.
    if let Some(frame) = channels.at(1, &[(0, 0)]).and_then(|found| found.first().map(|here| here.whole)) {
        left[0].update(0, ys.len().saturating_sub(1), frame);
    }
    // What the trees do not hold yet: its heights, then its names and its block. They take it when a vertical asks, and most
    // bodies have none that does.
    let mut waiting: Vec<((i64, i64), [i64; 2])> = Vec::new();
    for (channel, before) in befores.iter().enumerate() {
        waiting.extend(before.iter().map(|&((top, bottom), names, block)| ((top - near, bottom + near), [names, block])));
        let Some(groups) = by_channel.remove(&channel) else { continue };
        // The room at the heights of each vertical, then at those of each group.
        let heights: Vec<(i64, i64)> = groups
            .iter()
            .flat_map(|group| group.verticals.iter().filter_map(|&index| plan.verticals.get(index).map(|vertical| (vertical.y0, vertical.y1))))
            .chain(groups.iter().map(|group| group.heights))
            .collect();
        let Some(found) = channels.at(channel, &heights) else { continue };
        // Channel 1, or a body that the file does not place.
        let before_is_empty = befores.get(channel).is_none_or(Vec::is_empty);
        // Where the column before holds nothing at those heights, but the column has nodes: after what stands left there.
        let found: Vec<(i64, Option<Room>)> = found
            .iter()
            .zip(&heights)
            .map(|(here, &(top, bottom))| {
                let mut from_left = |which: usize| {
                    if before_is_empty {
                        return None;
                    }
                    for ((top, bottom), values) in waiting.drain(..) {
                        for (tree, value) in left.iter_mut().zip(values) {
                            tree.update(y_at(top), y_at(bottom), value);
                        }
                    }
                    let most = left.get(which).map_or(i64::MIN, |tree| tree.query(y_at(top), y_at(bottom)));
                    (most != i64::MIN).then_some(most)
                };
                let start = here.names.or_else(|| from_left(0)).unwrap_or(here.whole);
                let room = here.room.map(|room| {
                    let names_end = here.whole + room.names;
                    let blocks_end = room.blocks_start + room.blocks;
                    match here.blocks.or_else(|| from_left(1)) {
                        Some(blocks_start) if channel >= 2 => {
                            Room { names: names_end - start, blocks_start, blocks: blocks_end - blocks_start, at_least: blocks_start }
                        }
                        _ => Room { names: names_end - start, ..room },
                    }
                });
                (start, room)
            })
            .collect();
        let (own, whole) = found.split_at(found.len().saturating_sub(groups.len()));
        let mut own = own.iter();
        for (group, &(start, room)) in groups.iter().zip(whole) {
            let rooms: Vec<(usize, (i64, Option<Room>))> = group.verticals.iter().copied().zip(own.by_ref().copied()).collect();
            // Between the names of the two columns at the heights of each vertical, else between their blocks: each 8
            // right of what is before it there and of the verticals of its group that it meets and stands right of.
            let bounds = rooms.iter().map(|&(index, (start, room))| {
                (
                    index,
                    room.map_or([(start, i64::MAX); 2], |room| [(start, start + room.names), (room.blocks_start, room.blocks_start + room.blocks)]),
                )
            });
            let found = packed(plan, bounds.collect()).unwrap_or_else(|| {
                // Neither: the group further left, as little as it needs, as far as `at_least`: before the names after
                // it, else before its blocks; then closer.
                let slots = i64::from(group.slots);
                let need = style::wire_gap() * (slots + 1);
                let (from, step) = match room {
                    Some(room) => {
                        let (names, end) = (start + room.names, room.blocks_start + room.blocks);
                        if names - room.at_least >= need {
                            (names - need, style::wire_gap())
                        } else if end - room.at_least >= need {
                            (end - need, style::wire_gap())
                        } else {
                            let step = (end - room.at_least).max(0) / (slots + 1);
                            (room.at_least, if step >= UNIT { step / UNIT * UNIT } else { step })
                        }
                    }
                    None => (start, style::wire_gap()),
                };
                let slot = |index: usize| plan.verticals.get(index).map_or(0, |vertical| i64::from(vertical.slot));
                group.verticals.iter().map(|&index| (index, from + step * (1 + slot(index)))).collect()
            });
            for (index, x) in found {
                if let Some(entry) = placed.get_mut(index) {
                    *entry = Some(x);
                }
                if let Some(vertical) = plan.verticals.get(index) {
                    waiting.push(((vertical.y0 - gap + 1, vertical.y1 + gap - 1), [x; 2]));
                }
            }
        }
    }
    let slot_x = |index: usize| -> Option<i64> { placed.get(index).copied().flatten() };
    // Into a vertical at the height `from`: by its lead first when it jogs.
    let enter = |index: usize, from: i64, points: &mut Vec<(i64, i64)>| {
        let Some(x) = slot_x(index) else { return };
        if let Some((lead, vertical)) = plan.verticals.get(index).and_then(|vertical| Some((vertical.lead?, vertical)))
            && let Some(lead_x) = slot_x(lead)
        {
            points.push((lead_x, from));
            points.push((lead_x, vertical.entry));
            points.push((x, vertical.entry));
        } else {
            points.push((x, from));
        }
    };
    let mut routed = Vec::with_capacity(plan.nets.len() + plan.back.len() + plan.through.len());
    for net in &plan.nets {
        let mut out = Routed::default();
        let source = net.source;
        for &wire in &net.wires {
            let Some(found) = ends.get(wire).copied().flatten() else { continue };
            let mut points = vec![(source.x, source.y)];
            let first = net.first.and_then(|index| Some((index, slot_x(index)?)));
            if plan.straight.get(wire).copied().unwrap_or(false) {
                // Along the axis.
            } else if found.to_column == net.source_column + 1 {
                if let Some((index, x)) = first {
                    enter(index, source.y, &mut points);
                    points.push((x, found.to.approach));
                }
            } else if let Some(track) = net.track {
                if let Some((index, x)) = first {
                    enter(index, source.y, &mut points);
                    points.push((x, track));
                }
                let turns = net.steps.iter().copied().take_while(|&(channel, _)| channel < found.to_column);
                for (channel, height) in turns.chain([(found.to_column, found.to.approach)]) {
                    if let (Some(from), Some((index, x))) =
                        (net.enters(channel), net.drops.get(&channel).copied().flatten().and_then(|index| Some((index, slot_x(index)?))))
                    {
                        enter(index, from, &mut points);
                        points.push((x, height));
                    }
                }
            }
            tail(&found.to, &mut points);
            out.wires.push(wire);
            out.branches.push(simplify(points));
            out.right.push(on_the_right_edge(&found, plan.slots.len().saturating_sub(1)));
        }
        out.junctions = junctions(&out.branches);
        routed.push(out);
    }
    // Back to the left: up in the channel after the source, over the columns, down in the channel before the reader.
    let mut groups: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut touched = std::collections::BTreeSet::new();
    for &(wire, over, up, down, joins) in &plan.back {
        let Some(found) = ends.get(wire).copied().flatten() else { continue };
        let (from, to) = (found.from, found.to);
        let mut points = vec![(from.x, from.y)];
        if let Some(index) = up
            && let Some(x) = slot_x(index)
        {
            enter(index, from.y, &mut points);
            points.push((x, over));
        }
        if let Some(index) = down
            && let Some(x) = slot_x(index)
        {
            enter(index, over, &mut points);
            points.push((x, to.approach));
        }
        tail(&to, &mut points);
        let right = on_the_right_edge(&found, plan.slots.len().saturating_sub(1));
        // Into the net of its value, or the group of those of its value that go back.
        let at = match joins {
            Some(net) if net < plan.nets.len() => Some(net),
            Some(net) => groups.get(&net).copied(),
            None => None,
        };
        match at.and_then(|at| routed.get_mut(at).map(|found| (at, found))) {
            Some((at, found)) => {
                found.wires.push(wire);
                found.branches.push(simplify(points));
                found.right.push(right);
                touched.insert(at);
            }
            None => {
                if let Some(net) = joins {
                    groups.insert(net, routed.len());
                }
                routed.push(Routed { wires: vec![wire], branches: vec![simplify(points)], junctions: Vec::new(), right: vec![right], via: false })
            }
        }
    }
    for at in touched.into_iter().chain(groups.into_values()) {
        if let Some(found) = routed.get_mut(at) {
            found.junctions = junctions(&found.branches);
        }
    }
    routed
}

/// How many of the last points of a wire go with the right edge of the frame, whose column is `last` ([`Routed::right`]).
fn on_the_right_edge(ends: &Ends, last: usize) -> usize {
    if ends.to_column == last { 1 + usize::from(ends.to.foot.is_some()) } else { 0 }
}

/// The routes of `automatic`, with the wires that the file gives waypoints, which turn clear of `walls` where they may,
/// and round their block for the terminals off their default side.
pub fn finish(plan: &Plan, ends: &[Option<Ends>], mut routed: Vec<Routed>, walls: &[Extent]) -> Vec<Routed> {
    through(plan, ends, &mut routed, walls);
    around(ends, &mut routed);
    routed
}

/// The wires of the terminals off their default side (spec 11.2): around their block, by `head` and `foot`.
fn around(ends: &[Option<Ends>], routed: &mut [Routed]) {
    for found in routed.iter_mut() {
        let mut changed = false;
        for (wire, branch) in found.wires.iter().zip(found.branches.iter_mut()) {
            let Some(Some(ends)) = ends.get(*wire) else { continue };
            if ends.from.head.is_none() && ends.to.foot.is_none() {
                continue;
            }
            *branch = round_its_block(ends, std::mem::take(branch));
            changed = true;
        }
        if changed {
            found.junctions = junctions(&found.branches);
        }
    }
}

/// A route with the ways that the terminals of its ends take round their blocks, by `head` and `foot`.
pub fn round_its_block(ends: &Ends, branch: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    if ends.from.head.is_none() && ends.to.foot.is_none() {
        return branch;
    }
    // The waypoints that the branch turns back at stay (#679).
    let kept = turns(&branch);
    let mut points: Vec<(i64, i64)> = ends.from.head.map(|head| head.to_vec()).unwrap_or_default();
    points.extend(branch);
    points.extend(ends.to.foot);
    simplify_keeping(points, &kept)
}

/// A wire with waypoints not routed yet: the wire, its ends, its points, and how many wires of its value it was held against,
/// on none of which it starts; then its place among those of the body, below [`MAX_BRANCHES`] when they look for each other.
type Pending<'a> = (usize, Ends, &'a [(i64, i64)], usize, usize);

/// At most this many wires with waypoints in a body look for the wire of their value that their first point lies on
/// *(proposed)*: past it, each runs from its source, so that the routing of many entries costs their number, not its
/// square (notation 2.2, a budget as those of architecture 11.3).
pub(crate) const MAX_BRANCHES: usize = 64;

/// What the free corners of the wires with waypoints of one body may read, in walls (blocks and labels), each corner tried
/// reading every wall for its two segments *(proposed)*: past it, each turns across then down, so that many waypoints and
/// many nodes cost no more than this (a budget, as those of architecture 11.3).
pub(crate) const CORNERS: usize = 1 << 20;

/// The wires with waypoints of the file (spec 11): across, then down to each, or down then across from one waypoint to the
/// next when only that crosses none of `walls`; down to the height of the reader from the last. Each joins the other
/// wires of its value, so that the trunk is drawn once and a junction shows where it leaves them. A wire whose first point
/// lies on a wire of its value is a branch of it (notation 2.4): it starts at that point, its junction; the others run
/// from their source. A branch may start on another wire with waypoints: those run first, whichever wire comes first here (#1199).
fn through(plan: &Plan, ends: &[Option<Ends>], routed: &mut Vec<Routed>, walls: &[Extent]) {
    let last_column = plan.slots.len().saturating_sub(1);
    // The net of each source, by the point it starts at.
    let mut hosts: std::collections::HashMap<(i64, i64), usize> = std::collections::HashMap::new();
    for (at, found) in routed.iter().enumerate() {
        if let Some(&start) = found.branches.first().and_then(|branch| branch.first()) {
            hosts.entry(start).or_insert(at);
        }
    }
    let mut pending: std::collections::VecDeque<Pending<'_>> =
        plan.through.iter().filter_map(|(wire, points)| Some((*wire, ends.get(*wire).copied().flatten()?, points.as_slice(), 0, 0))).collect();
    pending.iter_mut().enumerate().for_each(|(place, found)| found.4 = place);
    let look = pending.len() <= MAX_BRANCHES;
    let starts_on = if look { starts_on(pending.make_contiguous(), walls) } else { Vec::new() };
    let mut corners = CORNERS;
    let mut touched = std::collections::BTreeSet::new();
    let mut join = |routed: &mut Vec<Routed>, hosts: &mut std::collections::HashMap<(i64, i64), usize>, wire: usize, found: &Ends, points| {
        let source = (found.from.x, found.from.y);
        let right = on_the_right_edge(found, last_column);
        match hosts.get(&source).copied().and_then(|at| Some((at, routed.get_mut(at)?))) {
            Some((at, other)) => {
                other.wires.push(wire);
                other.branches.push(points);
                other.right.push(right);
                other.via = true;
                touched.insert(at);
            }
            None => {
                hosts.insert(source, routed.len());
                routed.push(Routed { wires: vec![wire], branches: vec![points], junctions: Vec::new(), right: vec![right], via: true });
            }
        }
    };
    while !pending.is_empty() {
        // Each that starts on a wire of its value drawn now, until none does; then one left, from its source.
        let mut attached = look;
        while attached {
            attached = false;
            let mut left = std::collections::VecDeque::with_capacity(pending.len());
            while let Some((wire, found, waypoints, mut held, place)) = pending.pop_front() {
                let source = (found.from.x, found.from.y);
                let prefix = waypoints.first().and_then(|&first| {
                    let host = routed.get(*hosts.get(&source)?)?;
                    // The wires of a value are only added to: those held already are not read again.
                    let since = host.branches.get(held..).unwrap_or_default();
                    held = host.branches.len();
                    since.iter().find_map(|branch| prefix_to(branch, first))
                });
                match prefix {
                    Some(prefix) => {
                        let points = waypoints_from(prefix, waypoints.get(1..).unwrap_or_default(), &found, walls, &mut corners);
                        join(routed, &mut hosts, wire, &found, points);
                        attached = true;
                    }
                    None => left.push_back((wire, found, waypoints, held, place)),
                }
            }
            pending = left;
        }
        let Some((wire, found, waypoints, ..)) = pending.remove(next_from_source(&pending, &starts_on)) else { break };
        let points = waypoints_from(vec![(found.from.x, found.from.y)], waypoints, &found, walls, &mut corners);
        join(routed, &mut hosts, wire, &found, points);
    }
    for at in touched {
        if let Some(found) = routed.get_mut(at) {
            found.junctions = junctions(&found.branches);
        }
    }
}

/// For each of `pending`, those that its first waypoint lies on past their own first, as a bit for each place: it runs along them once they are
/// drawn. Up to its own first waypoint, a wire goes as one from the source to that point does, so there is nothing to wait for there.
fn starts_on(pending: &[Pending<'_>], walls: &[Extent]) -> Vec<u64> {
    // Its own budget: what is tried here takes none of the free corners from the wires drawn.
    let mut corners = CORNERS;
    let mut found = vec![0; pending.len()];
    for (other, ends, waypoints, _, place) in pending {
        let source = (ends.from.x, ends.from.y);
        let on_its_net = |found: &Pending<'_>| found.0 != *other && (found.1.from.x, found.1.from.y) == source;
        if !pending.iter().any(on_its_net) {
            continue;
        }
        let route = waypoints_from(vec![source], waypoints, ends, walls, &mut corners);
        let mut lead = vec![source];
        through_points(&mut lead, waypoints.first());
        for (waits, wire) in found.iter_mut().zip(pending).filter(|(_, wire)| on_its_net(wire)) {
            if wire.2.first().is_some_and(|&first| prefix_to(&lead, first).is_none() && prefix_to(&route, first).is_some()) {
                *waits |= bit(*place);
            }
        }
    }
    found
}

/// The place `place` in a set of at most [`MAX_BRANCHES`].
fn bit(place: usize) -> u64 {
    u32::try_from(place).ok().and_then(|place| 1_u64.checked_shl(place)).unwrap_or_default()
}

/// Which of `pending`, none of which starts on a wire drawn, runs from its source, by its index: the first, or the first of those that it
/// starts on, through others too, that starts on none left. When wires start on each other, the first of them.
fn next_from_source(pending: &std::collections::VecDeque<Pending<'_>>, starts_on: &[u64]) -> usize {
    // Past the budget too, where many wires are left.
    if pending.front().is_none_or(|first| starts_on.get(first.4).is_none_or(|on| *on == 0)) {
        return 0;
    }
    let left = pending.iter().fold(0, |left, found| left | bit(found.4));
    // The wire at `place` and those left that it starts on, through others too.
    let reached = |place: usize| {
        let (mut seen, mut last) = (bit(place), 0);
        while seen != last {
            last = seen;
            let on = starts_on.iter().enumerate().filter(|(at, _)| last & bit(*at) != 0);
            seen = on.fold(seen, |seen, (_, on)| seen | (on & left));
        }
        seen
    };
    let among = pending.front().map_or(0, |first| reached(first.4));
    let those = pending.iter().enumerate().filter(|(_, found)| among & bit(found.4) != 0);
    // A wire reaches all that those it starts on reach, and itself, so the fewest are of one that waits for none outside its circle.
    those.min_by_key(|(_, found)| reached(found.4).count_ones()).map_or(0, |(at, _)| at)
}

/// The route from `start` (the source, or a branch up to its junction) through the waypoints to the reader. From the
/// source, across then down to the first waypoint: the wire leaves its terminal across. From a waypoint, the junction of a
/// branch included, to the next, the corner is free when the two are not in line (notation 3.2, #685).
fn waypoints_from(mut points: Vec<(i64, i64)>, waypoints: &[(i64, i64)], found: &Ends, walls: &[Extent], left: &mut usize) -> Vec<(i64, i64)> {
    // The source alone, or a branch up to its junction, which is a waypoint.
    let junction = points.last().copied().filter(|_| points.len() > 1);
    if points.len() == 1 {
        from_source(&mut points, waypoints, walls, left);
    } else {
        from_junction(&mut points, waypoints, walls, left);
    }
    if let Some(&(x, _)) = points.last() {
        points.push((x, found.to.approach));
    }
    tail(&found.to, &mut points);
    let points = simplify_keeping(points, waypoints);
    let Some(before) = found.to.pills else { return points };
    let stay: Vec<(i64, i64)> = junction.into_iter().chain(waypoints.iter().copied()).collect();
    outside_pills(points, Some(before.left_of(found.to.x)), &stay)
}

/// `points`, a route that ends at an input with pills `before` it. One that comes to their height among them or past them does so outside them
/// instead, so that each pill is on its wire (notation 3.3). It leaves from its last waypoint, and the `waypoints` stay on the route, those that
/// it turns back from too (2.2, #1078).
pub fn outside_pills(mut points: Vec<(i64, i64)>, before: Option<PillsBefore>, waypoints: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let Some(PillsBefore { starts, clear, stops }) = before else { return points };
    let &[.., last, end] = points.as_slice() else { return points };
    // One that comes down on its end has no last horizontal: it turns there.
    let at = if last.1 == end.1 { points.len() - 2 } else { points.len() - 1 };
    let (Some(&from), Some(&turn)) = (at.checked_sub(1).and_then(|from| points.get(from)), points.get(at)) else { return points };
    if from.0 != turn.0 || turn.0 <= starts {
        return points;
    }
    // A waypoint at the height of the pills is on the way through them, unless it is past the terminal.
    let leaves_at = |at: (i64, i64)| (at != turn || turn.0 > stops) && on_segment(from, turn, at);
    let leaves = waypoints.iter().rev().copied().find(|&at| leaves_at(at)).unwrap_or(from);
    let enters = (clear, end.1);
    points.truncate(at);
    points.extend([leaves, (clear, leaves.1), enters, end]);
    let kept: Vec<(i64, i64)> = waypoints.iter().copied().chain([enters]).collect();
    simplify_keeping(points, &kept)
}

/// Goes on from the last of `points` to `to`: across then down, or down then across when only that crosses none of `walls`,
/// the blocks and the labels of the nodes, their edges included (notation 3.2, #685). When both cross one, across then
/// down, as the file would have it without the rule; and so past the walls that `left` lets it read ([`CORNERS`]).
fn turn_clear(points: &mut Vec<(i64, i64)>, to: (i64, i64), walls: &[Extent], left: &mut usize) {
    let from = points.last().copied().unwrap_or(to);
    let (across, down) = ((to.0, from.1), (from.0, to.1));
    // Whether the way by `corner` crosses a wall; none past the budget.
    let mut crosses = |corner| -> Option<bool> {
        *left = left.checked_sub(2 * walls.len())?;
        Some([(from, corner), (corner, to)].into_iter().any(|(a, b)| walls.iter().any(|wall| wall.meets(&Extent::of_segment(a, b)))))
    };
    // Down then across never goes back up or down the way that came to `from`: the waypoint would be left out.
    let back = points
        .len()
        .checked_sub(2)
        .and_then(|at| points.get(at))
        .is_some_and(|&before| before.0 == from.0 && before.1 != from.1 && (from.1 - before.1).signum() != (to.1 - from.1).signum());
    let turns = !back && crosses(across) == Some(true) && crosses(down) == Some(false);
    points.push(if turns { down } else { across });
    points.push(to);
}

/// The walls of a body of a drawing ([`crate::BodyDrawn::walls`]), in the coordinates of the drawing, and what is left of
/// a budget of [`CORNERS`]: what the preview of a wire by clicks and the waypoints that a drag writes turn a wire on, as
/// the drawing turns it once it is dropped (notation 2.2, 2.7, #834). The budget is that of one wire: past the budget of
/// a body that the drawing spent on its other wires, it may turn where the drawing goes across then down.
#[derive(Clone, Debug, Default)]
pub struct Walls {
    walls: Vec<Extent>,
    left: usize,
}

impl Walls {
    /// Those of the body `body` of `drawing`; none in a body that it does not have, where a wire goes across then down.
    pub fn of(drawing: &crate::Drawing, body: usize) -> Walls {
        let walls = drawing.bodies.get(body).map_or_else(Vec::new, |found| {
            let (dx, dy) = found.origin;
            found.walls.iter().map(|&(x, y, width, height)| Extent { x: (dx + x, dx + x + width), y: (dy + y, dy + y + height) }).collect()
        });
        Walls { walls, left: CORNERS }
    }

    /// Goes on from the last of `points` to `to`, a waypoint or where the next would be, by the corner that the drawing
    /// takes there ([`turn_clear`]); `points` is the route so far, the trunk of a branch up to its junction included.
    pub fn turn(&mut self, points: &mut Vec<(i64, i64)>, to: (i64, i64)) {
        turn_clear(points, to, &self.walls, &mut self.left);
    }
}

/// The way that a wire of the body `body` of `drawing` takes round the block of the output at `from`, in the coordinates
/// of the drawing, when that output is off its default side (spec 11.2): from the terminal to where the routing
/// takes it on, on the right edge of the block, as the drawing draws it before the first waypoint (#852); empty for an
/// output that the wire leaves across.
pub fn leaving(drawing: &crate::Drawing, body: usize, from: (i64, i64)) -> Vec<(i64, i64)> {
    let Some(found) = drawing.bodies.get(body) else { return Vec::new() };
    let (dx, dy) = found.origin;
    let head = found.leaves.iter().find(|head| head.first() == Some(&(from.0 - dx, from.1 - dy)));
    head.map(|head| head.iter().map(|&(x, y)| (x + dx, y + dy)).collect()).unwrap_or_default()
}

/// Where the pills before the reader `reader` of the wire `group` of `drawing` start, and where a wire comes to their height to enter them from
/// outside ([`At::pills`]), in the coordinates of the drawing: what [`outside_pills`] takes, for the preview of a drag. None without a pill there.
pub fn pills_before(drawing: &crate::Drawing, group: usize, reader: usize) -> Option<PillsBefore> {
    let wire = drawing.groups.get(group)?.wire.as_ref()?;
    let &(x, y) = wire.readers.get(reader)?.1.last()?;
    let (dx, dy) = drawing.bodies.get(wire.body)?.origin;
    let routing = drawing.routing.get(wire.body)?;
    let of_group = routing.ends.iter().zip(&routing.drawn).filter(|(_, drawn)| drawn.is_some_and(|drawn| drawn.group == group));
    let ends = of_group.filter_map(|(ends, _)| {
        let (.., anchor, to) = (*ends)?;
        let (left, top) = match anchor {
            Anchor::Node(local) => routing.nodes.get(local).map(|node| (node.x, node.y))?,
            Anchor::Left => (0, 0),
            Anchor::Right => (routing.width, 0),
        };
        Some((dx + left + to.x, dy + top + to.y, to.pills))
    });
    // A path goes on from the end of its route to the terminal, at most the width of a square: its end is the nearest.
    let (end, _, pills) = ends.min_by_key(|&(at, height, _)| (at - x).abs() + (height - y).abs())?;
    pills.map(|before| before.left_of(end))
}

/// Goes on from the last of `points`, a wire leaving its source, through `waypoints`: across then down to the first, as
/// the wire leaves its terminal across, then to each next by the corner of [`turn_clear`]. The end of an open wire is
/// its last point (notation 2.2, 2.7).
pub(crate) fn from_source(points: &mut Vec<(i64, i64)>, waypoints: &[(i64, i64)], walls: &[Extent], left: &mut usize) {
    through_points(points, waypoints.first());
    for &waypoint in waypoints.iter().skip(1) {
        turn_clear(points, waypoint, walls, left);
    }
}

/// Goes on from the last of `points`, a branch along its trunk up to its junction, through `waypoints`, each by the corner
/// of [`turn_clear`]: from the junction as from the end of the trunk that comes there (notation 2.4, #834). The end of an
/// open wire is its last point (#853).
pub(crate) fn from_junction(points: &mut Vec<(i64, i64)>, waypoints: &[(i64, i64)], walls: &[Extent], left: &mut usize) {
    for &waypoint in waypoints {
        turn_clear(points, waypoint, walls, left);
    }
}

/// Goes on from the last of `points` through the waypoints, across then down to each.
pub fn through_points<'a>(points: &mut Vec<(i64, i64)>, waypoints: impl IntoIterator<Item = &'a (i64, i64)>) {
    for &(x, y) in waypoints {
        let height = points.last().map_or(y, |point| point.1);
        points.push((x, height));
        points.push((x, y));
    }
}

/// The part of a polyline from its start to `at`, when `at` lies on it; none otherwise.
pub fn prefix_to(branch: &[(i64, i64)], at: (i64, i64)) -> Option<Vec<(i64, i64)>> {
    let segment = branch.windows(2).position(|pair| matches!(pair, &[a, b] if on_segment(a, b, at)))?;
    let mut prefix = branch.get(..=segment)?.to_vec();
    prefix.push(at);
    Some(prefix)
}

/// Whether `at` lies on the horizontal or vertical segment from `a` to `b`, its ends included.
pub fn on_segment(a: (i64, i64), b: (i64, i64), at: (i64, i64)) -> bool {
    let within = |p: i64, q: i64, r: i64| p.min(q) <= r && r <= p.max(q);
    (a.0 == b.0 && at.0 == a.0 && within(a.1, b.1, at.1)) || (a.1 == b.1 && at.1 == a.1 && within(a.0, b.0, at.0))
}

/// The end of a polyline at its reader: from the left at its height, from above for the top edge, from below for the
/// bottom one.
fn tail(to: &At, points: &mut Vec<(i64, i64)>) {
    match to.side {
        Side::Top | Side::Bottom => {
            points.push((to.x, to.approach));
            points.push((to.x, to.y));
        }
        Side::Left | Side::Right => {
            if let Some(&(x, _)) = points.last()
                && to.approach != to.y
            {
                points.push((x, to.y));
            }
            points.push((to.x, to.y));
        }
    }
}

/// Without repeated points, and without a point in the middle of a straight run.
pub fn simplify(points: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    simplify_keeping(points, &[])
}

/// As [`simplify`], but a point of `kept` where the route turns back along its line stays: a waypoint of the file stays
/// in the route, even when the route comes back along the same line (notation 2.2, #679).
pub fn simplify_keeping(points: Vec<(i64, i64)>, kept: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(points.len());
    for point in points {
        if out.last() == Some(&point) {
            continue;
        }
        if let [.., a, b] = out.as_slice()
            && ((a.0 == b.0 && b.0 == point.0) || (a.1 == b.1 && b.1 == point.1))
            && !(kept.contains(b) && turns_back(*a, *b, point))
        {
            out.pop();
        }
        out.push(point);
    }
    out
}

/// Whether a route from `a` through `b` to `c`, on one line, turns back at `b`: `b` is not between the two others.
fn turns_back(a: (i64, i64), b: (i64, i64), c: (i64, i64)) -> bool {
    let along = |p: (i64, i64)| if a.0 == b.0 { p.1 } else { p.0 };
    (along(a) - along(b)).signum() == (along(c) - along(b)).signum()
}

/// The points of a route where it turns back along its line: after [`simplify`], only the waypoints of the file that
/// [`simplify_keeping`] kept.
pub fn turns(points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    points
        .windows(3)
        .filter_map(|three| match three {
            &[a, b, c] if ((a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1)) && turns_back(a, b, c) => Some(b),
            _ => None,
        })
        .collect()
}

/// The points where three directions of a net meet: where a branch leaves the trunk.
pub fn junctions(branches: &[Vec<(i64, i64)>]) -> Vec<(i64, i64)> {
    if branches.len() < 2 {
        return Vec::new();
    }
    // The segments of the net, merged by line.
    let mut vertical: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    let mut horizontal: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    for branch in branches {
        for pair in branch.windows(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            if a.0 == b.0 {
                vertical.entry(a.0).or_default().push((a.1.min(b.1), a.1.max(b.1)));
            } else if a.1 == b.1 {
                horizontal.entry(a.1).or_default().push((a.0.min(b.0), a.0.max(b.0)));
            }
        }
    }
    for lines in [&mut vertical, &mut horizontal] {
        for list in lines.values_mut() {
            *list = merge(std::mem::take(list));
        }
    }
    // Whether a merged interval of the line runs on each side of `at`.
    let sides = |list: Option<&Vec<(i64, i64)>>, at: i64| -> (bool, bool) {
        list.and_then(|list| holding(list, at)).map_or((false, false), |(start, end)| (start < at, end > at))
    };
    let mut found = std::collections::BTreeSet::new();
    for branch in branches {
        for &(x, y) in branch {
            let (up, down) = sides(vertical.get(&x), y);
            let (left, right) = sides(horizontal.get(&y), x);
            if u8::from(up) + u8::from(down) + u8::from(left) + u8::from(right) >= 3 {
                found.insert((x, y));
            }
        }
    }
    found.into_iter().collect()
}

/// What each branch of a net adds to those before it: the branch from where it leaves them, so that a trunk is drawn
/// once however many readers share it (an empty part for a branch they already hold).
pub fn parts(branches: &[Vec<(i64, i64)>]) -> Vec<Vec<(i64, i64)>> {
    let mut vertical: BTreeMap<i64, BTreeMap<i64, i64>> = BTreeMap::new();
    let mut horizontal: BTreeMap<i64, BTreeMap<i64, i64>> = BTreeMap::new();
    let held = |lines: &BTreeMap<i64, BTreeMap<i64, i64>>, line: i64, start: i64, end: i64| {
        lines.get(&line).and_then(|list| list.range(..=start).next_back()).is_some_and(|(_, &held_end)| held_end >= end)
    };
    branches
        .iter()
        .map(|branch| {
            let from = branch
                .windows(2)
                .position(|pair| match (pair.first(), pair.get(1)) {
                    (Some(&a), Some(&b)) if a.0 == b.0 => !held(&vertical, a.0, a.1.min(b.1), a.1.max(b.1)),
                    (Some(&a), Some(&b)) => !held(&horizontal, a.1, a.0.min(b.0), a.0.max(b.0)),
                    _ => false,
                })
                .unwrap_or(branch.len());
            let mut part: Vec<(i64, i64)> = branch.get(from..).unwrap_or_default().to_vec();
            // A segment held in part from its start (a track that goes on past the readers before) starts where what
            // is held ends, so that what is drawn is the union of the branches, once.
            if let (Some(&a), Some(&b)) = (part.first(), part.get(1)) {
                let (lines, line, along, toward) = if a.0 == b.0 { (&vertical, a.0, a.1, b.1) } else { (&horizontal, a.1, a.0, b.0) };
                let held = lines.get(&line).and_then(|list| list.range(..=along).next_back()).filter(|&(_, &end)| end >= along);
                let start = match held {
                    Some((_, &end)) if toward > along => Some(end.min(toward)),
                    Some(_) if toward < along => {
                        // Held toward lower coordinates: the start of the interval that holds `along`, as seen from it.
                        lines
                            .get(&line)
                            .and_then(|list| list.range(..=along).next_back())
                            .map(|(&start, _)| start.max(toward))
                            .filter(|&start| start < along)
                    }
                    _ => None,
                };
                if let (Some(start), Some(first)) = (start, part.first_mut()) {
                    *first = if a.0 == b.0 { (a.0, start) } else { (start, a.1) };
                }
            }
            for pair in part.windows(2) {
                let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
                if a.0 == b.0 {
                    crate::names::add(vertical.entry(a.0).or_default(), a.1.min(b.1), a.1.max(b.1));
                } else {
                    crate::names::add(horizontal.entry(a.1).or_default(), a.0.min(b.0), a.0.max(b.0));
                }
            }
            part
        })
        .collect()
}

/// Intervals merged where they touch or overlap, sorted.
fn merge(mut list: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    list.sort_unstable();
    list.dedup_by(|next, last| {
        let meets = next.0 <= last.1;
        if meets {
            last.1 = last.1.max(next.1);
        }
        meets
    });
    list
}

/// The interval of a merged list that holds `at`.
fn holding(list: &[(i64, i64)], at: i64) -> Option<(i64, i64)> {
    let before = list.partition_point(|&(start, _)| start <= at).checked_sub(1)?;
    list.get(before).copied().filter(|&(_, end)| end >= at)
}

/// A segment tree that keeps, for a range, the best of its values under `pick` (min or max), and raises a whole range
/// to a value at least as good as what it holds: what the skylines of the tracks and the slots need.
pub(crate) struct Tree {
    size: usize,
    /// By part of the tree, the best of its values, without what the parts around it were raised to.
    best: Vec<i64>,
    /// By part of the tree, what the whole part was raised to: it stays there, since a value never gets worse.
    raised: Vec<i64>,
    none: i64,
    pick: fn(i64, i64) -> i64,
}

impl Tree {
    pub(crate) fn new(values: Vec<i64>, none: i64, pick: fn(i64, i64) -> i64) -> Tree {
        let size = values.len().max(1).next_power_of_two();
        let mut best = vec![none; 2 * size];
        for (index, value) in values.into_iter().enumerate() {
            if let Some(slot) = best.get_mut(size + index) {
                *slot = value;
            }
        }
        let mut tree = Tree { size, best, raised: vec![none; size], none, pick };
        for part in (1..size).rev() {
            tree.gather(part);
        }
        tree
    }

    /// The best value over `start..=end`; `none` for an empty range.
    pub(crate) fn query(&self, start: usize, end: usize) -> i64 {
        let Some((first, last)) = self.leaves(start, end) else { return self.none };
        let mut found = self.none;
        parts_of(first, last, |part| found = (self.pick)(found, self.best_of(part)));
        // Every part around one of those holds the first value of the range or its last one.
        for leaf in [first, last] {
            let mut part = leaf / 2;
            while part > 0 {
                found = (self.pick)(found, self.raised.get(part).copied().unwrap_or(self.none));
                part /= 2;
            }
        }
        found
    }

    /// Every value of `start..=end` taken to the best of itself and `value`.
    pub(crate) fn update(&mut self, start: usize, end: usize, value: i64) {
        let Some((first, last)) = self.leaves(start, end) else { return };
        let pick = self.pick;
        parts_of(first, last, |part| {
            for list in [&mut self.best, &mut self.raised] {
                if let Some(slot) = list.get_mut(part) {
                    *slot = pick(*slot, value);
                }
            }
        });
        let (mut first, mut last) = (first / 2, last / 2);
        while first > 0 {
            self.gather(first);
            if last != first {
                self.gather(last);
            }
            (first, last) = (first / 2, last / 2);
        }
    }

    /// The parts of the first value of `start..=end` and of the last one; none for an empty range.
    fn leaves(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        (start <= end && start < self.size).then(|| (self.size + start, self.size + end.min(self.size - 1)))
    }

    fn best_of(&self, part: usize) -> i64 {
        self.best.get(part).copied().unwrap_or(self.none)
    }

    /// The best of a part again, from its two halves and what it was raised to.
    fn gather(&mut self, part: usize) {
        let halves = (self.pick)(self.best_of(2 * part), self.best_of(2 * part + 1));
        let raised = self.raised.get(part).copied().unwrap_or(self.none);
        if let Some(slot) = self.best.get_mut(part) {
            *slot = (self.pick)(halves, raised);
        }
    }
}

/// The largest parts of a [`Tree`] that make up the range from the part `first` to the part `last` of its values.
fn parts_of(mut first: usize, last: usize, mut each: impl FnMut(usize)) {
    let mut after = last + 1;
    while first < after {
        if first % 2 == 1 {
            each(first);
            first += 1;
        }
        if after % 2 == 1 {
            after -= 1;
            each(after);
        }
        (first, after) = (first / 2, after / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame drawn wider than its routes reach: the wire that goes past a pill turns where the pill then stands, and no other wire
    /// moves its turn.
    #[test]
    fn a_turn_past_a_pill_goes_with_the_right_edge() {
        let past = |turn: i64| vec![(0, 40), (24, 40), (24, 16), (turn, 16), (turn, 0), (turn + 8, 0)];
        let level = |end: i64| vec![(0, 16), (end - 8, 16), (end - 8, 0), (end, 0)];
        let plain = |end: i64| vec![(0, 20), (92, 20), (92, 0), (end, 0)];
        let routed = Routed { wires: vec![0, 1, 2], branches: vec![past(92), level(100), plain(100)], right: vec![2, 2, 1], ..Routed::default() };
        assert_eq!(routed.stretched(20).branches, [past(112), level(120), plain(120)]);
    }

    #[test]
    fn a_jog_takes_the_free_height_nearest_its_middle() {
        let mut blocked = BTreeMap::new();
        block(&mut blocked, 93, 107);
        block(&mut blocked, 108, 120);
        // Touching intervals merge: just outside is free.
        assert_eq!(blocked.into_iter().collect::<Vec<_>>(), vec![(93, 120)]);
        // On the grid of 8: a free middle goes down to the grid, a blocked one out to the grid on either side.
        let mut blocked = BTreeMap::new();
        block(&mut blocked, 9300, 10700);
        assert_eq!(nearest_free(&blocked, 5000, 0), 4800);
        assert_eq!(nearest_free(&blocked, 9900, 0), 8800);
        assert_eq!(nearest_free(&blocked, 10500, 0), 11200);
        // A second interval in the way upward: past it too.
        block(&mut blocked, 8100, 8900);
        assert_eq!(nearest_free(&blocked, 9900, 0), 11200);
    }

    /// S3 (notation 2.2): a lane needs 16 from each node, so a gap of 24 between two nodes stacked holds none and one of 32
    /// holds one, in its middle; 8 from a track laid and from the end of another net; above the chain by 8. Worked out by
    /// hand from the blocked heights, on the grid of 8.
    #[test]
    fn a_track_takes_the_free_lane_nearest_its_source() {
        // In units of 1/100.
        const U: i64 = 100;
        fn at(blocks: &[Vec<(i64, i64)>], axis: Option<i64>, laid: &[(usize, usize, i64)], ends: &[(i64, usize)], source: i64) -> i64 {
            let blocks: Vec<Vec<(i64, i64)>> = blocks.iter().map(|list| list.iter().map(|&(top, bottom)| (top * U, bottom * U)).collect()).collect();
            let laid: Vec<(usize, usize, i64)> = laid.iter().map(|&(start, end, height)| (start, end, height * U)).collect();
            let ends: Vec<(i64, usize)> = ends.iter().map(|&(height, net)| (height * U, net)).collect();
            let body = BodyIn {
                ends: &[],
                sources: &[],
                columns: 2,
                blocks: &blocks,
                over: &[],
                tight: &[],
                axis: axis.map(|axis| axis * U),
                placed: false,
                vias: &[],
                origin: 0,
            };
            lane(&body, (1, 2), &laid, [ends.as_slice(), &[]], (0, true), source * U, None) / U
        }
        // Column 1: a node from -32 to 0 and one 24 above it, from -88 to -56; column 2: a node from -32 to 0. Blocked:
        // -103.99 to 15.99. From -40, up to -104 is 64, down to 16 is 56: below.
        let gap_24 = [vec![], vec![(-32, 0), (-88, -56)], vec![(-32, 0)], vec![]];
        assert_eq!(at(&gap_24, None, &[], &[], -40), 16);
        // A source that nothing blocks: the track starts at its height.
        assert_eq!(at(&gap_24, None, &[], &[], -120), -120);
        // The chain at 16 blocks from 8.01 down: up, over the nodes.
        assert_eq!(at(&gap_24, Some(16), &[], &[], -40), -104);
        // A gap of 32: the nodes block -47.99 to 15.99 and -111.99 to -48.01; -48 is free, 16 from each.
        let gap_32 = [vec![], vec![(-32, 0), (-96, -64)], vec![(-32, 0)], vec![]];
        assert_eq!(at(&gap_32, None, &[], &[], -40), -48);
        // A track laid there over those positions, or the end of another net in the first channel, takes it: down to 16.
        assert_eq!(at(&gap_32, None, &[(4, 8, -48)], &[], -40), 16);
        assert_eq!(at(&gap_32, None, &[(7, 8, -48)], &[], -40), -48);
        assert_eq!(at(&gap_32, None, &[], &[(-44, 1)], -40), 16);
        // The end of its own net does not.
        assert_eq!(at(&gap_32, None, &[], &[(-44, 0)], -40), -48);
    }

    /// #840 (notation 2.2): what the nodes of a column keep from a track that changes its height. The nodes run from 0 to
    /// 100, from 124 to 200 and from 260 to 300: the first two leave 24, less than 32, so 8 around each there; the last
    /// two leave 60, so 16 around each. Free: 108 to 116, and 216 to 244.
    #[test]
    fn a_track_that_changes_its_height_has_two_lanes_between_nodes_24_apart() {
        const U: i64 = 100;
        let blocks = [vec![], vec![(260 * U, 300 * U), (0, 100 * U), (124 * U, 200 * U)], vec![]];
        let body =
            BodyIn { ends: &[], sources: &[], columns: 1, blocks: &blocks, over: &[], tight: &[], axis: None, placed: false, vias: &[], origin: 0 };
        assert_eq!(around_each(&body, 1), [(-16 * U + 1, 108 * U - 1), (116 * U + 1, 216 * U - 1), (244 * U + 1, 316 * U - 1)]);
    }

    /// #840 (notation 2.2): a track from 0 to a reader at 0, over two columns: the first is held from -299 to 19, the
    /// second from -19 to 299, so that one height passes both only at -300 or 300, 600 long. It goes down to 24, the first
    /// height of the grid below 19, up to -24, and down to its reader: 24, 48 and 24, so 96 long. With another reader at
    /// 24 between the two columns, which the first height reaches, no more. Held in part, a gap that no height of the
    /// grid is in gives its edges.
    #[test]
    fn a_track_changes_its_height_between_two_columns() {
        const U: i64 = 100;
        let held = |bounds: &[(i64, i64)]| -> Bounds { bounds.iter().map(|&(start, end)| (start * U, end * U)).collect() };
        let columns = [held(&[(-299, 19)]), held(&[(-19, 299)])];
        let open = |columns: usize| -> Vec<Barred> { std::iter::repeat_with(Barred::default).take(columns + 1).collect() };
        let at = |columns: &[Bounds], readers: &[(usize, i64)]| {
            let readers: Vec<(usize, i64)> = readers.iter().map(|&(column, height)| (column, height * U)).collect();
            let way = stepped((columns, &open(columns.len())), (3, 0), &readers, (-1_000 * U, 1_000 * U), 0, 1_000).0?;
            Some((way.length / U, way.heights.into_iter().map(|height| height / U).collect::<Vec<_>>()))
        };
        assert_eq!(at(&columns, &[(5, 0)]), Some((96, vec![24, -24])));
        assert_eq!(at(&columns, &[(4, 24), (5, 0)]), Some((96, vec![24, -24])));
        // One column, free from 18 to 22 alone between -300 and 300: neither 16 nor 24 is, so 18, there and back.
        let narrow = [Bounds::from(vec![(-300 * U, 18 * U - 1), (22 * U + 1, 300 * U)])];
        assert_eq!(at(&narrow, &[(4, 0)]), Some((36, vec![18])));
        // A column that nothing passes, or a search past its budget: none.
        assert_eq!(at(&[held(&[(i64::MIN / 200, i64::MAX / 200)])], &[(4, 0)]), None);
        assert_eq!(stepped((&columns, &open(2)), (3, 0), &[(5, 0)], (-1_000 * U, 1_000 * U), 0, 5), (None, 0));
    }

    /// #840 (notation 2.2): where a track may change its height. In column 2, nodes from -400 to -40, from 0 to 1000 and from
    /// 1010 to 1400; in column 3, from -400 to -10, from 0 to 1000 and from 1040 to 1400. A track from -20 in column 1 to
    /// 1020 in column 4 has one height over them all at -416 (16 above -400, on the grid of 8: 396 up, then 1436 down) or at
    /// 1416 (1436 and 396): 1832 long, the upper one on the tie. By a change between the two columns it is 1040 long: the
    /// gap from -40 to 0 leaves -24 to -16, and the one from 1000 to 1040 leaves 1016 to 1024. One node over
    /// both columns, from 0 to 1000, stands in the way of that vertical, and a tight channel has no room for it. With -128 for
    /// -400, the height over them all is -144, 124 up and down again: 248 longer than the change, so it stays; with -136 it
    /// is -152, 264 longer, past 250.
    #[test]
    fn a_track_changes_its_height_only_where_a_vertical_may_stand() {
        const U: i64 = 100;
        let ends = [Some(Ends { from_column: 1, from: At::side(0, -20 * U, Side::Right), to_column: 4, to: At::side(0, 1020 * U, Side::Left) })];
        let sources = [(End::Node { node: 0, terminal: 0 }, false)];
        let node = (0, 1000 * U);
        let from = |top: i64| [vec![(top * U, -40 * U), (1010 * U, 1400 * U)], vec![(top * U, -10 * U), (1040 * U, 1400 * U)]];
        let with = |top: i64| from(top).map(|list| [&list[..], &[node]].concat());
        let track = |blocks: [Vec<(i64, i64)>; 2], over: &[(usize, usize, (i64, i64))], tight: &[bool]| {
            let [left, right] = blocks;
            let blocks = [vec![], vec![], left, right, vec![], vec![]];
            let body = BodyIn {
                ends: &ends,
                sources: &sources,
                columns: 4,
                blocks: &blocks,
                over,
                tight,
                axis: None,
                placed: true,
                vias: &[None],
                origin: 0,
            };
            let net = plan(&body).nets.remove(0);
            (net.track.map(|height| height / U), net.steps.into_iter().map(|(channel, height)| (channel, height / U)).collect::<Vec<_>>())
        };
        assert_eq!(track(with(-400), &[], &[]), (Some(-20), vec![(3, 1020)]));
        assert_eq!(track(with(-128), &[], &[]), (Some(-144), vec![]));
        assert_eq!(track(with(-136), &[], &[]), (Some(-20), vec![(3, 1020)]));
        assert_eq!(track(from(-400), &[(2, 3, node)], &[]), (Some(-416), vec![]));
        assert_eq!(track(with(-400), &[], &[false, false, false, true, false, false]), (Some(-416), vec![]));
    }

    /// #279 (notation 2.2): a source whose height is held, and readers further on all at one free height: the track runs
    /// at theirs, as long as at the free height nearest the source and with one bend fewer. Held readers, or a source that
    /// is free, change nothing. Blocked as in `a_track_takes_the_free_lane_nearest_its_source`, gap of 32: -47.99 to
    /// 15.99 and -111.99 to -48.01.
    #[test]
    fn a_track_takes_the_height_of_its_readers_when_it_is_free() {
        const U: i64 = 100;
        let blocks: Vec<Vec<(i64, i64)>> = [vec![], vec![(-32, 0), (-96, -64)], vec![(-32, 0)], vec![]]
            .iter()
            .map(|list| list.iter().map(|&(top, bottom)| (top * U, bottom * U)).collect())
            .collect();
        let body =
            BodyIn { ends: &[], sources: &[], columns: 2, blocks: &blocks, over: &[], tight: &[], axis: None, placed: false, vias: &[], origin: 0 };
        let at = |source: i64, reader: Option<i64>| lane(&body, (1, 2), &[], [&[], &[]], (0, true), source * U, reader.map(|reader| reader * U)) / U;
        // Held source, free readers below or above: theirs, not the nearest free height (-48).
        assert_eq!(at(-40, Some(24)), 24);
        assert_eq!(at(-40, Some(-120)), -120);
        // Held readers: the nearest free height.
        assert_eq!(at(-40, Some(-8)), -48);
        // A free source: its own height.
        assert_eq!(at(-120, Some(24)), -120);
    }

    /// A track that is not floored (notation 2.2, "The main chain in a placed body"): its source on the chain at 56, its
    /// readers held. Blocked as above, gap of 32, and 48.01 to 63.99 around the chain: 48 and 64, each 8 from the source,
    /// are free; sought from 64, below the chain, the track does not take the upper one, over the chain.
    #[test]
    fn a_track_that_may_run_below_the_chain_seeks_its_lane_there() {
        const U: i64 = 100;
        let blocks: Vec<Vec<(i64, i64)>> = [vec![], vec![(-32, 0), (-96, -64)], vec![(-32, 0)], vec![]]
            .iter()
            .map(|list| list.iter().map(|&(top, bottom)| (top * U, bottom * U)).collect())
            .collect();
        let body = BodyIn {
            ends: &[],
            sources: &[],
            columns: 2,
            blocks: &blocks,
            over: &[],
            tight: &[],
            axis: Some(56 * U),
            placed: true,
            vias: &[],
            origin: 0,
        };
        let at = |floored: bool| lane(&body, (1, 2), &[], [&[], &[]], (0, floored), 56 * U, Some(-8 * U)) / U;
        assert_eq!(at(false), 64);
        // Floored, above the chain.
        assert_eq!(at(true), 48);
    }

    /// #781 (notation 2.2): channel 1 before a node that the file places over the names of the terminals of the frame.
    /// Three wires leave the frame at 19 and fall to a node at 60, each across the others: three slots, which need 32
    /// (8 apart, 8 on each side). Channel 1 starts at 50; the names of the node start at 55, its block at 60, and the
    /// blocks of the channel at 44. Worked out by hand from the room, in units of 1/100.
    #[test]
    fn channel_1_comes_back_over_the_names_of_the_frame() {
        let ends = [(0, 3000), (1000, 4000), (2000, 5000)].map(|(from, to)| {
            Some(Ends { from_column: 0, from: At::side(1900, from, Side::Right), to_column: 1, to: At::side(6000, to, Side::Left) })
        });
        let sources = [0, 1, 2].map(|node| (End::Node { node, terminal: 0 }, false));
        let blocks = [vec![], vec![(2000, 6000)], vec![]];
        let body = BodyIn {
            ends: &ends,
            sources: &sources,
            columns: 1,
            blocks: &blocks,
            over: &[],
            tight: &[],
            axis: None,
            placed: false,
            vias: &[None, None, None],
            origin: 0,
        };
        let plan = plan(&body);
        assert_eq!(plan.slots.get(1), Some(&3));
        let verticals = |names: i64, blocks: i64, at_least: i64| {
            let room = [None, Some(Room { names, blocks_start: 4400, blocks, at_least }), None];
            let mut found: Vec<i64> = geometry(&plan, &ends, &[0, 5000, 9000], &room, &[])
                .iter()
                .flat_map(|routed| &routed.branches)
                .flat_map(|branch| branch.windows(2).filter(|pair| pair[0].0 == pair[1].0).map(|pair| pair[0].0).collect::<Vec<_>>())
                .collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        // Room between the names: from 50, 8 apart.
        assert_eq!(verticals(4000, 1600, 4400), [5800, 6600, 7400]);
        // Room between the blocks only: from 44.
        assert_eq!(verticals(500, 3200, 4400), [5200, 6000, 6800]);
        // Neither, but as far as 19, before the names of the node at 55: from 55 - 32 = 23.
        assert_eq!(verticals(500, 1600, 1900), [3100, 3900, 4700]);
        // From 25 only: not before its names (30 < 32), before its block at 60: from 60 - 32 = 28.
        assert_eq!(verticals(500, 1600, 2500), [3600, 4400, 5200]);
        // From 30: 30 to the block, 7.5 apart, on the grid of one unit, 7: from 30.
        assert_eq!(verticals(500, 1600, 3000), [3700, 4400, 5100]);
        // As before #781 where `at_least` is where the blocks start: closer, from 44, 16 / 4 = 4 apart.
        assert_eq!(verticals(500, 1600, 4400), [4800, 5200, 5600]);
    }

    /// A body moved down, with its origin, has the same plan moved: as many slots in each channel, the same jogs and
    /// lanes. The width of each channel is set on the plan of the body before its nodes are placed, so a plan that needs
    /// more slots once they are placed puts a vertical inside the column after its channel, over a node (a crash of the
    /// fuzz target `diagram`, M0v). Here two wires cross in channel 2, so one jogs at the free height nearest its middle,
    /// and a third goes on to column 3 by a lane between the nodes of column 2: both on the grid of 8.
    #[test]
    fn a_body_moved_down_has_the_same_plan_moved() {
        let routed = |dy: i64, origin: i64| {
            let ends = [(1, 0, 2, 10000), (1, 10000, 2, 0), (1, 2000, 3, 2000)].map(|(from_column, from, to_column, to)| {
                Some(Ends {
                    from_column,
                    from: At::side(10000 * from_column as i64, from + dy, Side::Right),
                    to_column,
                    to: At::side(10000 * to_column as i64 - 4000, to + dy, Side::Left),
                })
            });
            let sources = [0, 1, 2].map(|node| (End::Node { node, terminal: 0 }, false));
            let column = vec![(-2000 + dy, 3000 + dy), (7000 + dy, 12000 + dy)];
            let blocks = [vec![], column.clone(), column.clone(), column, vec![]];
            let body = BodyIn {
                ends: &ends,
                sources: &sources,
                columns: 3,
                blocks: &blocks,
                over: &[],
                tight: &[],
                axis: None,
                placed: false,
                vias: &[None, None, None],
                origin,
            };
            let plan = plan(&body);
            let routes = geometry(&plan, &ends, &[0, 0, 6000, 16000, 26000], &[], &[]);
            (plan.slots, plan.highest.map(|track| track - dy), routes.into_iter().map(|routed| routed.moved(0, -dy)).collect::<Vec<_>>())
        };
        let at_rest = routed(0, 0);
        let branches: Vec<&Vec<(i64, i64)>> = at_rest.2.iter().flat_map(|routed| &routed.branches).collect();
        assert_eq!(branches.iter().map(|branch| branch.len()).collect::<Vec<_>>(), [6, 4, 6], "a jog, a lane");
        for dy in [1, 300, 1999, -37, 31964] {
            assert_eq!(routed(dy, dy), at_rest, "moved by {dy}");
        }
        // Without its origin, the grid stays where it was, and the jog or the lane moves against the nodes.
        assert!([300, 1999, 31964].iter().any(|&dy| routed(dy, 0) != at_rest));
    }

    /// The body of the test before, its main chain 40 above its nodes: no node stands on the chain. Where the file places a
    /// node, the chain bounds the wires only over the columns where one does (notation 2.2), so the jog and the lane stay
    /// below it, where they are without a chain; in a body that the file does not place, both go above it.
    #[test]
    fn a_placed_body_keeps_its_jogs_and_lanes_below_a_chain_that_no_node_stands_on() {
        let routed = |axis: Option<i64>, placed: bool| {
            let ends = [(1, 0, 2, 10000), (1, 10000, 2, 0), (1, 2000, 3, 2000)].map(|(from_column, from, to_column, to)| {
                Some(Ends {
                    from_column,
                    from: At::side(10000 * from_column as i64, from, Side::Right),
                    to_column,
                    to: At::side(10000 * to_column as i64 - 4000, to, Side::Left),
                })
            });
            let sources = [0, 1, 2].map(|node| (End::Node { node, terminal: 0 }, false));
            let column = vec![(-2000, 3000), (7000, 12000)];
            let blocks = [vec![], column.clone(), column.clone(), column, vec![]];
            let body = BodyIn {
                ends: &ends,
                sources: &sources,
                columns: 3,
                blocks: &blocks,
                over: &[],
                tight: &[],
                axis,
                placed,
                vias: &[None, None, None],
                origin: 0,
            };
            geometry(&plan(&body), &ends, &[0, 0, 6000, 16000, 26000], &[], &[])
        };
        let highest = |routes: &[Routed]| -> Vec<i64> {
            routes.iter().map(|routed| routed.branches.iter().flatten().map(|&(_, y)| y).min().unwrap_or(i64::MAX)).collect()
        };
        let free = routed(None, false);
        assert_eq!(routed(Some(-6000), true), free);
        // The jog and the lane above the chain, the plain wire where it was.
        let walled = highest(&routed(Some(-6000), false));
        assert!(walled.first().is_some_and(|&y| y < -6000) && walled.get(2).is_some_and(|&y| y < -6000), "{walled:?}");
        assert_eq!(walled.get(1), highest(&free).get(1));
    }

    /// The same, on bodies drawn at random from a fixed seed: stacks of nodes, wires forward, back, to the right edge, to
    /// a top edge, errors on the main chain, in a body where the file places a node or not. Seed 15256 is one where a middle rounded toward zero, `(y0 + y1) / 2`, put a
    /// jog elsewhere once the body moved (found by the review of this fix).
    #[test]
    fn random_bodies_moved_have_the_same_plan_moved() {
        struct Draw(u64);
        impl Draw {
            fn below(&mut self, n: u64) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0 % n.max(1)
            }
            fn range(&mut self, low: i64, high: i64) -> i64 {
                low + self.below(high.abs_diff(low) + 1) as i64
            }
        }
        type Out = (Vec<u32>, Option<i64>, Option<i64>, Vec<Routed>, usize);
        fn routed(seed: u64, dy: i64, origin: i64) -> Out {
            let mut draw = Draw(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let columns = 1 + draw.below(5) as usize;
            let unit = [100, 50, 1][draw.below(3) as usize];
            let mut blocks: Vec<Vec<(i64, i64)>> = vec![Vec::new(); columns + 2];
            let mut nodes: Vec<(usize, i64, i64)> = Vec::new();
            for (column, list) in blocks.iter_mut().enumerate().take(columns + 1).skip(1) {
                let mut y = draw.range(-120, 0) * unit;
                for _ in 0..=draw.below(3) {
                    let height = draw.range(8, 60) * unit;
                    list.push((y + dy, y + height + dy));
                    nodes.push((column, y, y + height));
                    y += height + draw.range(8, 60) * unit;
                }
            }
            let node = |draw: &mut Draw| nodes[draw.below(nodes.len() as u64) as usize];
            let axis = (draw.below(2) == 0).then(|| draw.range(-40, 80) * unit);
            let wires = 1 + draw.below(10) as usize;
            let mut sources: Vec<(usize, i64, bool)> = Vec::new();
            for _ in 0..=draw.below(wires as u64) {
                let (column, top, bottom) = node(&mut draw);
                let error = draw.below(4) == 0;
                let y = match axis {
                    Some(axis) if error && draw.below(2) == 0 => axis,
                    _ => draw.range(top / unit, bottom / unit) * unit,
                };
                sources.push((column, y, error));
            }
            let (mut ends, mut families) = (Vec::new(), Vec::new());
            for _ in 0..wires {
                let source = draw.below(sources.len() as u64) as usize;
                let (from_column, from, error) = sources[source];
                let (to_column, to) = if draw.below(6) == 0 {
                    (columns + 1, draw.range(-120, 120) * unit)
                } else {
                    let (column, top, bottom) = node(&mut draw);
                    (column, draw.range(top / unit, bottom / unit) * unit)
                };
                let to = if draw.below(8) == 0 {
                    At { x: 0, y: to + dy, side: Side::Top, approach: to - draw.range(8, 30) * unit + dy, head: None, foot: None, pills: None }
                } else {
                    At::side(0, to + dy, Side::Left)
                };
                ends.push(Some(Ends { from_column, from: At::side(0, from + dy, Side::Right), to_column, to }));
                families.push((End::Node { node: source, terminal: 0 }, error));
            }
            let vias = vec![None; wires];
            let body = BodyIn {
                ends: &ends,
                sources: &families,
                columns,
                blocks: &blocks,
                over: &[],
                tight: &[],
                axis: axis.map(|axis| axis + dy),
                placed: draw.below(2) == 0,
                vias: &vias,
                origin,
            };
            let plan = plan(&body);
            let channels: Vec<i64> = (0..columns as i64 + 2).map(|channel| 100_000 * channel).collect();
            let routes = geometry(&plan, &ends, &channels, &[], &[]).into_iter().map(|routed| routed.moved(0, -dy)).collect();
            let changes = plan.nets.iter().map(|net| net.steps.len()).sum();
            (plan.slots, plan.highest.map(|track| track - dy), plan.lowest.map(|track| track - dy), routes, changes)
        }
        let (mut without_origin, mut changes) = (0, 0);
        for seed in (1..1500).chain([15256]) {
            let at_rest = routed(seed, 0, 0);
            changes += at_rest.4;
            for dy in [1, 7, 401, -1, -333, 12345, -98765] {
                assert_eq!(routed(seed, dy, dy), at_rest, "seed {seed} moved by {dy}");
                without_origin += usize::from(routed(seed, dy, 0).0 != at_rest.0);
            }
        }
        // Without its origin, some channels need other slots once moved: what the fuzzing found.
        assert!(without_origin > 0);
        // And some tracks change their height (#840).
        assert!(changes > 0);
    }

    #[test]
    fn a_trunk_is_drawn_once() {
        // Two readers further on one track: the second goes on from where the first drops.
        let branches = vec![vec![(0, 0), (10, 0), (10, -20), (30, -20), (30, 10)], vec![(0, 0), (10, 0), (10, -20), (50, -20), (50, 10)]];
        assert_eq!(parts(&branches), vec![branches[0].clone(), vec![(30, -20), (50, -20), (50, 10)]]);
        // And back toward lower coordinates.
        let branches = vec![vec![(0, 0), (0, -30), (-10, -30)], vec![(0, 0), (0, -50), (-10, -50)]];
        assert_eq!(parts(&branches)[1], vec![(0, -30), (0, -50), (-10, -50)]);
    }

    #[test]
    fn the_cycles_of_a_graph_are_its_strongly_connected_parts() {
        // 0 -> 1 -> 2 -> 0, 2 -> 3, 3 alone; 4 -> 4 is never made (one value has no constraint on itself).
        let mut parts = strongly_connected(&[vec![1], vec![2], vec![0, 3], vec![], vec![]]);
        for part in &mut parts {
            part.sort_unstable();
        }
        parts.sort();
        assert_eq!(parts, vec![vec![0, 1, 2], vec![3], vec![4]]);
    }

    #[test]
    fn a_tree_keeps_the_best_of_a_range() {
        let mut tree = Tree::new(vec![5, 3, 8, 1], i64::MAX, i64::min);
        assert_eq!(tree.query(0, 2), 3);
        tree.update(1, 2, 2);
        assert_eq!(tree.query(2, 3), 1);
        assert_eq!(tree.query(2, 2), 2);
        assert_eq!(tree.query(0, 0), 5);
        assert_eq!(tree.query(3, 1), i64::MAX);
    }

    /// Every range of 13 values, a number that is no power of two, holds the best that a list of them holds, after each of
    /// many raises over ranges of every length.
    #[test]
    fn a_tree_answers_as_a_list_does() {
        let mut list: Vec<i64> = (0..13).map(|index| index * 7 % 11).collect();
        let mut tree = Tree::new(list.clone(), i64::MIN, i64::max);
        for step in 0..60 {
            let (one, other) = (step * 5 % 13, step * 8 % 13);
            let (start, end, value) = (one.min(other), one.max(other), step as i64 * 17 % 40);
            tree.update(start, end, value);
            for held in &mut list[start..=end] {
                *held = value.max(*held);
            }
            for start in 0..list.len() {
                for end in start..list.len() {
                    assert_eq!(Some(tree.query(start, end)), list[start..=end].iter().copied().max(), "{start} to {end}, step {step}");
                }
            }
        }
    }

    #[test]
    fn straight_runs_lose_their_middle_points() {
        assert_eq!(simplify(vec![(0, 0), (5, 0), (5, 0), (9, 0), (9, 4), (9, 8)]), vec![(0, 0), (9, 0), (9, 8)]);
    }

    #[test]
    fn a_branch_that_leaves_a_trunk_has_a_junction() {
        let branches = vec![vec![(0, 0), (10, 0), (10, 20), (30, 20)], vec![(0, 0), (10, 0), (10, 40), (30, 40)]];
        assert_eq!(junctions(&branches), vec![(10, 20)]);
        // A trunk that goes on straight through the split.
        let branches = vec![vec![(0, 0), (30, 0)], vec![(0, 0), (10, 0), (10, 40), (30, 40)]];
        assert_eq!(junctions(&branches), vec![(10, 0)]);
    }

    /// From (0, 0) to (100, -100), the corner turns down then across when only across then down crosses a wall (notation
    /// 3.2, #685); it stays across then down when both cross one, when neither does, and past the budget.
    #[test]
    fn a_free_corner_turns_only_clear_of_the_walls() {
        let wall = |x: (i64, i64), y: (i64, i64)| Extent { x, y };
        // On the way across, at the height of the first point.
        let label = wall((40, 60), (-4, 4));
        // On the way up, at the across of the first point.
        let block = wall((-4, 4), (-60, -40));
        let corner = |walls: &[Extent], left: usize| {
            let (mut points, mut left) = (vec![(0, 0)], left);
            turn_clear(&mut points, (100, -100), walls, &mut left);
            points[1]
        };
        assert_eq!(corner(&[label], CORNERS), (0, -100));
        assert_eq!(corner(&[label, block], CORNERS), (100, 0));
        assert_eq!(corner(&[], CORNERS), (100, 0));
        // Room to read the way across, not the way up: it does not turn on a way it has not read.
        assert_eq!(corner(&[label], 2), (100, 0));
        // Come down to (0, 0), it does not go back up: across then down keeps the waypoint.
        let (mut points, mut left) = (vec![(-50, -60), (0, -60), (0, 0)], CORNERS);
        turn_clear(&mut points, (100, -100), &[label], &mut left);
        assert_eq!(points[3], (100, 0));
    }
}
