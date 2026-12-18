//! What the routes of a body need once its nodes are placed, kept in the drawing by body (architecture 12.4): where each
//! node stands and what it reaches, where each wire leaves and reaches its terminals, a node's from the corner of that
//! node, and the frame. The drawing routes it once its nodes are placed; the preview of a drag routes it again with the
//! nodes dragged moved, through the same function, so that the wires of the preview are those of the drawing after the
//! drop when nothing else moves there.

use crate::graph::End;
use crate::route::{self, At, Ends, Plan, Room, Routed};
use crate::shape::WireStyle;
use crate::{size, style};

/// The routes of one body, before they are routed (see the module). Its lengths are in hundredths, from the corner of its
/// frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Routing {
    /// By node of the body, in its order.
    pub(crate) nodes: Vec<Standing>,
    /// By wire of the body: where it leaves its start and reaches its end; none for a wire whose ends are not drawn.
    pub(crate) ends: Vec<Option<(Anchor, At, Anchor, At)>>,
    /// By wire: the source that groups it in a net, and whether it carries an error.
    pub(crate) sources: Vec<(End, bool)>,
    /// By wire: the waypoints that the file gives it (spec 11).
    pub(crate) vias: Vec<Option<Vec<(i64, i64)>>>,
    /// The open wires (spec 11): where each starts, then its waypoints and its end.
    pub(crate) opens: Vec<(Anchor, Vec<(i64, i64)>)>,
    pub(crate) axis: Option<i64>,
    pub(crate) origin: i64,
    /// Where the first channel starts, after the names of the terminals on the left of the frame.
    pub(crate) left_zone: i64,
    /// The width of the frame that the routes reach, where its terminals on the right stand: the frame may be drawn
    /// wider, and the branches that end on its right edge then go on to it.
    pub(crate) width: i64,
    /// By wire: how the drawing draws it, once it does.
    pub(crate) drawn: Vec<Option<WireDrawn>>,
}

/// Where a node of a body stands, from the corner of the frame, and what it reaches across and up and down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Standing {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    /// What its names reach left of its block, and right of it.
    pub left: i64,
    pub right: i64,
    /// What it reaches above the corner of its block and below it.
    pub up: i64,
    pub down: i64,
    /// Its index in [`crate::Drawing::placed`].
    pub placed: Option<usize>,
}

/// What an end of a wire is at: a node of the body, by its place in it, whose corner its point is measured from; a
/// terminal on the left of the frame; one on the right, measured across from the width of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum Anchor {
    Node(usize),
    Left,
    Right,
}

/// How the drawing draws a wire: its style, whether it is an order, the group that draws it, and the stub of the field it
/// reads, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct WireDrawn {
    pub style: WireStyle,
    pub order: bool,
    pub group: usize,
    pub stub: Option<FieldStub>,
}

/// The pill of a field that a wire reads, where the family of the field is not that of the wire: the wire stops at the
/// pill, and a stub in the style of the field goes on to the terminal (notation 2.7, "A field of a struct"). The pill
/// stands where the end of the wire puts it, so a wire routed again keeps it at the same place from its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct FieldStub {
    /// The corner of the pill from the end of the wire, and its size.
    pub from_end: (i64, i64),
    pub size: (i64, i64),
    pub style: WireStyle,
}

impl FieldStub {
    /// Its pill, for a route that ends at `end`, before it goes on to a terminal of the frame, and the style of the stub.
    pub fn at(&self, (x, y): (i64, i64)) -> ((i64, i64, i64, i64), WireStyle) {
        ((x + self.from_end.0, y + self.from_end.1, self.size.0, self.size.1), self.style)
    }
}

impl Routing {
    /// The ends of each wire, its nodes standing at `nodes`, in the columns `columns`, `count` of them, the frame `width`
    /// wide.
    fn wire_ends(&self, nodes: &[Standing], columns: &[usize], count: usize, width: i64) -> Vec<Option<Ends>> {
        ends_in(&self.ends, columns, count, width, |local| nodes.get(local).map(|node| (node.x, node.y)))
    }

    /// The top and the bottom of each node of `nodes` that each column holds, what is above it included, by column from
    /// the left edge (0) to the right edge (`count + 1`).
    fn blocks(nodes: &[Standing], columns: &[usize], count: usize) -> Vec<Vec<(i64, i64)>> {
        let mut blocks: Vec<Vec<(i64, i64)>> = vec![Vec::new(); count + 2];
        for (node, &column) in nodes.iter().zip(columns) {
            if let Some(list) = blocks.get_mut(column + 1) {
                list.push((node.y - node.up, node.y + node.down));
            }
        }
        blocks
    }

    /// The plan and the routes of its wires, the nodes in the columns `columns`, `count` of them, each channel starting at
    /// `channel_at` and as wide as `room` says.
    pub(crate) fn routes_in(&self, columns: &[usize], count: usize, channel_at: &[i64], room: &[Option<Room>]) -> (Plan, Vec<Routed>) {
        let ends = self.wire_ends(&self.nodes, columns, count, self.width);
        let plan = self.plan(&self.nodes, &ends, columns, count);
        let routes = route::geometry(&plan, &ends, channel_at, room);
        (plan, routes)
    }

    fn plan(&self, nodes: &[Standing], ends: &[Option<Ends>], columns: &[usize], count: usize) -> Plan {
        let blocks = Routing::blocks(nodes, columns, count);
        route::plan(&route::BodyIn {
            ends,
            sources: &self.sources,
            columns: count,
            blocks: &blocks,
            axis: self.axis,
            vias: &self.vias,
            origin: self.origin,
        })
    }

    /// The plan and the routes of its wires, its nodes standing at `nodes` (a body where the file places a node): the
    /// columns of the routes are those the nodes make where they stand, and each channel the gap between two of them
    /// (`stood`). With `right_zone`, the room of the names on the right of the frame, the frame grows to hold its last
    /// channel, and the width it ends at is given; without, it keeps its width, as the preview of a drag sees it.
    pub(crate) fn routes_where_they_stand(&self, nodes: &[Standing], right_zone: Option<i64>) -> (Plan, Vec<Routed>, i64) {
        let (columns, count, channel_at, room) = stood(nodes, self.left_zone);
        let mut width = self.width;
        let mut ends = self.wire_ends(nodes, &columns, count, width);
        let plan = self.plan(nodes, &ends, &columns, count);
        // The last channel of the routes, before the terminals on the right, as wide as its slots: the plan reads only the
        // heights of the ends, so the terminals on the right move out with the frame and the plan stays.
        if let (Some(right_zone), Some(&last)) = (right_zone, channel_at.get(count + 1)) {
            let wide = size::up(last + plan.channel(count + 1) + right_zone);
            if wide > width {
                width = wide;
                ends = self.wire_ends(nodes, &columns, count, width);
            }
        }
        let routes = route::geometry(&plan, &ends, &channel_at, &room);
        (plan, routes, width)
    }

    /// Its nodes, those among `carried` (by their index in [`crate::Drawing::placed`]) moved by `by`.
    pub(crate) fn nodes_moved(&self, carried: &std::collections::BTreeSet<usize>, by: (i64, i64)) -> Vec<Standing> {
        let moves = |node: &Standing| node.placed.is_some_and(|placed| carried.contains(&placed));
        self.nodes.iter().map(|&node| if moves(&node) { Standing { x: node.x + by.0, y: node.y + by.1, ..node } } else { node }).collect()
    }

    /// What routing it again reads: its nodes, its wires and the waypoints of the file. The preview of a drag routes a
    /// body again while the bodies it routes stay within [`crate::PREVIEW_WORK`] of it; a body of a drawing past it keeps
    /// an empty routing, whose work is 0.
    pub fn work(&self) -> usize {
        self.nodes.len() + self.ends.len() + self.vias.iter().flatten().map(Vec::len).sum::<usize>()
    }
}

/// The ends of each wire of `ends`, in the columns `columns` of the nodes, `count` of them, each node at its `corner`, the
/// frame `width` wide.
pub(crate) fn ends_in(
    ends: &[Option<(Anchor, At, Anchor, At)>],
    columns: &[usize],
    count: usize,
    width: i64,
    corner: impl Fn(usize) -> Option<(i64, i64)>,
) -> Vec<Option<Ends>> {
    let at = |anchor: Anchor, at: At| -> Option<(usize, At)> {
        match anchor {
            Anchor::Node(local) => {
                let (x, y) = corner(local)?;
                Some((columns.get(local)? + 1, at.moved(x, y)))
            }
            Anchor::Left => Some((0, at)),
            Anchor::Right => Some((count + 1, at.moved(width, 0))),
        }
    };
    ends.iter()
        .map(|ends| {
            let &(from_anchor, from, to_anchor, to) = ends.as_ref()?;
            let ((from_column, from), (to_column, to)) = (at(from_anchor, from)?, at(to_anchor, to)?);
            Some(Ends { from_column, from, to_column, to })
        })
        .collect()
}

/// Across, what a node or a column of the routes reaches: its blocks, and its names on either side.
#[derive(Clone, Copy)]
struct Span {
    left: i64,
    right: i64,
    names_left: i64,
    names_right: i64,
}

impl Span {
    fn join(&mut self, other: Span) {
        self.left = self.left.min(other.left);
        self.right = self.right.max(other.right);
        self.names_left = self.names_left.min(other.names_left);
        self.names_right = self.names_right.max(other.names_right);
    }
}

/// The columns of the routes of a body where the file places a node: the nodes whose blocks overlap across, left to
/// right, each with the nodes it overlaps; by node its column, how many there are, where each channel starts (after the
/// names on the right of the column before it) and its [`route::Room`] up to the column after it. Channel 0 is never
/// used and the last one, to the right edge of the frame, has no room: it is as wide as its slots.
fn stood(nodes: &[Standing], left_zone: i64) -> (Vec<usize>, usize, Vec<i64>, Vec<Option<Room>>) {
    let mut spans: Vec<(usize, Span)> = nodes
        .iter()
        .enumerate()
        .map(|(local, node)| {
            let right = node.x + node.width;
            (local, Span { left: node.x, right, names_left: node.x - node.left, names_right: right + node.right })
        })
        .collect();
    spans.sort_by_key(|(_, span)| span.left);
    let mut columns = vec![0usize; nodes.len()];
    let mut reach: Vec<Span> = Vec::new();
    for (local, span) in spans {
        match reach.last_mut() {
            Some(last) if span.left < last.right => last.join(span),
            _ => reach.push(span),
        }
        if let Some(column) = columns.get_mut(local) {
            *column = reach.len().saturating_sub(1);
        }
    }
    // Channel `k` lies between columns `k - 1` and `k` of the routes, counted from 1: `reach[k - 2]` before it,
    // `reach[k - 1]` after it; channel 1 starts where the automatic placement starts it, after the names of the frame.
    let before = |channel: usize| channel.checked_sub(2).and_then(|column| reach.get(column));
    // Where the wires of the widest terminal on the left of the frame start, past its name: `left_zone` keeps a grid after it.
    let frame_wires = if left_zone > 0 { left_zone - style::grid() + style::padding() } else { 0 };
    let channel_at: Vec<i64> = (0..reach.len() + 2).map(|channel| before(channel).map_or(left_zone, |column| column.names_right)).collect();
    let room = (0..reach.len() + 2)
        .map(|channel| {
            let after = reach.get(channel.checked_sub(1)?)?;
            let start = channel_at.get(channel).copied().unwrap_or(left_zone);
            let blocks_start = before(channel).map_or(frame_wires.min(after.left), |column| column.right);
            Some(Room { names: after.names_left - start, blocks_start, blocks: after.left - blocks_start })
        })
        .collect();
    (columns, reach.len(), channel_at, room)
}
