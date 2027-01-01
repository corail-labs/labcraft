//! What the routes of a body need once its nodes are placed, kept in the drawing by body (architecture 12.4): where each
//! node stands and what it reaches, where each wire leaves and reaches its terminals, a node's from the corner of that
//! node, and the frame. The drawing routes it once its nodes are placed; the preview of a drag routes it again with the
//! nodes dragged moved, through the same function, so that the wires of the preview are those of the drawing after the
//! drop when nothing else moves there.

use crate::detour::{self, Extent, Obstacle, Scene};
use crate::graph::End;
use crate::route::{self, At, Channels, Ends, Here, Plan, Room, Routed};
use crate::shape::{Area, WireStyle};
use crate::{size, style};

/// An open wire (spec 11): what it starts at and where, then its waypoints and its end.
pub(crate) type OpenFrom = (Anchor, At, Vec<(i64, i64)>);

/// The routes of one body, before they are routed (see the module). Its lengths are in hundredths, from the corner of its
/// frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Routing {
    /// By node of the body, in its order.
    pub(crate) nodes: Vec<Standing>,
    /// By wire of the body: where it leaves its start and reaches its end; none for a wire whose ends are not drawn.
    pub(crate) ends: Vec<Option<(Anchor, At, Anchor, At)>>,
    /// By wire: how far its terminals are from the edge where it starts and from the one where it ends, for the squares of
    /// notation 5: inside the edge of the frame, or outside that of a structure.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) across: Vec<(i64, i64)>,
    /// How far inside its left edge the squares of the frame keep its verticals.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) inset: i64,
    /// By wire: the source that groups it in a net, and whether it carries an error.
    pub(crate) sources: Vec<(End, bool)>,
    /// By wire: the waypoints that the file gives it (spec 11).
    pub(crate) vias: Vec<Waypoints>,
    /// The open wires (spec 11): where each starts, then its waypoints and its end.
    pub(crate) opens: Vec<OpenFrom>,
    pub(crate) axis: Option<i64>,
    pub(crate) origin: i64,
    /// Where the first channel starts, after the names of the terminals on the left of the frame.
    pub(crate) left_zone: i64,
    /// How far the left edge of the frame stands left of its origin, to hold what the file places there (spec 11).
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) lean: i64,
    /// The width of the frame that the routes reach, where its terminals on the right stand: the frame may be drawn
    /// wider, and the branches that end on its right edge then go on to it.
    pub(crate) width: i64,
    /// How many bodies the function has, which share the budget of the ways round the nodes ([`detour::around_nodes`]).
    pub(crate) bodies: usize,
    /// By wire: how the drawing draws it, once it does.
    pub(crate) drawn: Vec<Option<WireDrawn>>,
    /// Of a body whose nodes the file does not place: the columns that its routes were made in, for what leaves them there, a notch that
    /// slides.
    #[cfg_attr(feature = "serde", serde(default))]
    pub(crate) columns: Option<Columns>,
}

/// The columns of the nodes of a body that the file does not place, in their order, how many there are, and where each channel starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Columns {
    pub of: Vec<usize>,
    pub count: usize,
    pub channel_at: Vec<i64>,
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
    /// The top and the bottom of its block from its corner: above it when the frame of a structure grows upward.
    pub block: (i64, i64),
    /// Its index in [`crate::Drawing::placed`].
    pub placed: Option<usize>,
    /// The box of its label, from its corner: across, down, and its size (`Sized::label`).
    #[cfg_attr(feature = "serde", serde(default))]
    pub label: Option<crate::shape::Area>,
    /// The box of the name of the element under it, likewise (`Sized::caption`).
    #[cfg_attr(feature = "serde", serde(default))]
    pub caption: Option<crate::shape::Area>,
    /// Whether the file places it (spec 11).
    #[cfg_attr(feature = "serde", serde(default))]
    pub fixed: bool,
}

impl Standing {
    /// What the wires go round where it stands.
    fn obstacle(&self) -> Obstacle {
        let on_node =
            |(x, y, width, height): crate::shape::Area| Extent { x: (self.x + x, self.x + x + width), y: (self.y + y, self.y + y + height) };
        Obstacle {
            block: Extent { x: (self.x, self.x + self.width), y: (self.y + self.block.0, self.y + self.block.1) },
            reach: Extent { x: (self.x - self.left, self.x + self.width + self.right), y: (self.y - self.up, self.y + self.down) },
            label: self.label.map(on_node),
            caption: self.caption.map(on_node),
        }
    }
}

/// The waypoints that the file gives a wire (spec 11); none for a wire that it routes nowhere.
pub(crate) type Waypoints = Option<Vec<(i64, i64)>>;

/// What an end of a wire is at: a node of the body, by its place in it, whose corner its point is measured from; a
/// terminal on the left of the frame, measured across from its left edge; one on the right, from its right edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum Anchor {
    Node(usize),
    Left,
    Right,
}

impl Anchor {
    fn node(self) -> Option<usize> {
        match self {
            Anchor::Node(local) => Some(local),
            Anchor::Left | Anchor::Right => None,
        }
    }
}

/// How the drawing draws a wire: its style, whether it is an order, the group that draws it, and what cuts it before its
/// end, if anything does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct WireDrawn {
    pub style: WireStyle,
    pub order: bool,
    pub group: usize,
    pub stub: Option<FieldStub>,
}

/// What cuts a wire before its end: the pill of a field that it reads, where the family of the field is not that of the wire,
/// which stops at the pill, and a stub in the style of the field goes on to the terminal (notation 2.7, "A field of a
/// struct"); or several pills that stand there, its own or those of other wires, or the box of the array whose element it is
/// (3.3). A pill stands where the end of the wire puts it, so a wire routed again keeps it at the same place from its end:
/// each box is measured from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct FieldStub {
    /// The pill of the wire; for a wire without a pill, the outermost one, or the box of the array.
    pub pill: Area,
    /// How the wire goes on past its pill to the terminal; none when a pill nearer the terminal stands there, before which
    /// another wire goes on.
    pub past: Option<WireStyle>,
    /// Of several pills, the outermost, before which the wire stops, and the next one outward from its own, from which the
    /// wire goes on to its own; none for a wire that has nothing to draw between two pills.
    pub row: Option<(Area, Option<Area>)>,
    /// The box of the array written at the terminal, before which what goes on past the pill stops.
    pub array: Option<Area>,
}

impl FieldStub {
    /// The same for a route that ends at `end`, before it goes on to a terminal of the frame: its boxes where they are drawn.
    pub fn at(&self, (x, y): (i64, i64)) -> FieldStub {
        let moved = |(left, top, width, height): Area| (left + x, top + y, width, height);
        FieldStub {
            pill: moved(self.pill),
            past: self.past,
            row: self.row.map(|(outermost, next)| (moved(outermost), next.map(moved))),
            array: self.array.map(moved),
        }
    }
}

impl Routing {
    /// The ends of each wire, its nodes standing at `nodes`, each in the columns `columns` (the first and the last it
    /// stands over), `count` of them, the frame `width` wide.
    fn wire_ends(&self, nodes: &[Standing], columns: &[(usize, usize)], count: usize, width: i64) -> Vec<Option<Ends>> {
        ends_in(&self.ends, count, width, |local| Some((*columns.get(local)?, nodes.get(local).map(|node| (node.x, node.y))?)))
    }

    /// The top and the bottom of each node of `nodes` that each column holds, what is above it included, by column from
    /// the left edge (0) to the right edge (`count + 1`); and apart, each once, those that stand over several columns,
    /// with the first and the last, by the first (`BodyIn::over`).
    fn blocks(nodes: &[Standing], columns: &[(usize, usize)], count: usize) -> Blocks {
        let mut blocks: Vec<Vec<(i64, i64)>> = vec![Vec::new(); count + 2];
        let mut over = Vec::new();
        for (node, &(first, last)) in nodes.iter().zip(columns) {
            let band = (node.y - node.up, node.y + node.down);
            if first == last {
                if let Some(list) = blocks.get_mut(first + 1) {
                    list.push(band);
                }
            } else {
                over.push((first + 1, last + 1, band));
            }
        }
        over.sort_by_key(|&(first, _, _)| first);
        (blocks, over)
    }

    /// The plan and the routes of its wires, the nodes in the columns `columns`, `count` of them, each channel starting at
    /// `channel_at` and as wide as `room` says.
    pub(crate) fn routes_in(&self, columns: &[usize], count: usize, channel_at: &[i64], room: &[Option<Room>]) -> (Plan, Vec<Routed>) {
        let columns: Vec<(usize, usize)> = columns.iter().map(|&column| (column, column)).collect();
        let ends = self.wire_ends(&self.nodes, &columns, count, self.width);
        let plan = self.plan((&self.nodes, &self.vias), &ends, &columns, count, None);
        let routes = route::geometry(&plan, &ends, channel_at, room, &walls(&self.nodes));
        (plan, routes)
    }

    /// The plan of its wires, its nodes and the waypoints of the file where `nodes` and `vias` say; `tight` when the file
    /// places a node of the body: by channel, whether it has no room for a vertical (`BodyIn::tight`).
    fn plan(
        &self,
        (nodes, vias): (&[Standing], &[Waypoints]),
        ends: &[Option<Ends>],
        columns: &[(usize, usize)],
        count: usize,
        tight: Option<&[bool]>,
    ) -> Plan {
        let (blocks, over) = Routing::blocks(nodes, columns, count);
        route::plan(&route::BodyIn {
            ends,
            sources: &self.sources,
            columns: count,
            blocks: &blocks,
            over: &over,
            tight: tight.unwrap_or_default(),
            axis: self.axis,
            placed: tight.is_some(),
            vias,
            origin: self.origin,
        })
    }

    /// The plan and the routes of its wires, its nodes standing at `nodes` (a body where the file places a node): the
    /// columns of the routes are those the nodes make where they stand, and each channel the gap between two of them
    /// (`stood`). With `right_zone`, the room of the names on the right of the frame, the frame grows to hold its last
    /// channel, and the width it ends at is given; without, it keeps its width, as the preview of a drag sees it.
    pub(crate) fn routes_where_they_stand(&self, nodes: &[Standing], right_zone: Option<i64>) -> (Plan, Vec<Routed>, i64) {
        if self.lean == 0 {
            return self.routes_from_the_edge(nodes, &self.vias, self.width, right_zone);
        }
        // The router counts from the left edge of the frame: what stands from the origin goes there, and its routes back.
        let by = self.lean;
        let nodes: Vec<Standing> = nodes.iter().map(|&node| Standing { x: node.x + by, ..node }).collect();
        let vias: Vec<Waypoints> = self.vias.iter().map(|via| via.as_ref().map(|via| via.iter().map(|&(x, y)| (x + by, y)).collect())).collect();
        let (plan, routes, width) = self.routes_from_the_edge(&nodes, &vias, self.width + by, right_zone);
        (plan, routes.into_iter().map(|routed| routed.moved(-by, 0)).collect(), width - by)
    }

    /// The routes of a body whose nodes the file does not place, its frame grown to the left by `lean`: those of its wires
    /// that come from a terminal on the left start at its edge, and nothing else of them changes.
    pub(crate) fn drawn_to_the_left_edge(&self, mut routes: Vec<Routed>) -> Vec<Routed> {
        if self.lean == 0 {
            return routes;
        }
        let from_the_left = |wire: usize| self.ends.get(wire).is_some_and(|ends| matches!(ends, Some((Anchor::Left, ..))));
        for routed in &mut routes {
            for (branch, _) in routed.branches.iter_mut().zip(&routed.wires).filter(|&(_, &wire)| from_the_left(wire)) {
                let Some(&(x, y)) = branch.first() else { continue };
                // Straight on from the edge when it leaves its terminal across, as it does but for a vertical on that edge.
                let across = branch.get(1).is_some_and(|next| next.1 == y);
                match branch.first_mut() {
                    Some(first) if across => first.0 -= self.lean,
                    _ => branch.insert(0, (x - self.lean, y)),
                }
            }
        }
        routes
    }

    /// How wide the channel before its first column is, its nodes in the columns that they make where they stand: the plan
    /// reads only the heights of the ends, so it is as wide wherever the left edge of the frame stands.
    pub(crate) fn first_channel(&self) -> i64 {
        let stood = stood(&self.nodes, &self.ends, (self.left_zone, self.inset));
        let Stood { columns, count, .. } = &stood;
        let ends = self.wire_ends(&self.nodes, columns, *count, self.width);
        self.plan((&self.nodes, &self.vias), &ends, columns, *count, Some(&stood.tight())).channel(1)
    }

    /// [`Routing::routes_where_they_stand`], the nodes, the waypoints `vias` and the width `width` counted from the left edge
    /// of the frame, and the routes too.
    fn routes_from_the_edge(&self, nodes: &[Standing], vias: &[Waypoints], mut width: i64, right_zone: Option<i64>) -> (Plan, Vec<Routed>, i64) {
        let stood = stood(nodes, &self.ends, (self.left_zone, self.inset));
        let Stood { columns, count, channel_at, .. } = &stood;
        let (columns, count) = (columns.as_slice(), *count);
        let mut ends = self.wire_ends(nodes, columns, count, width);
        let mut plan = self.plan((nodes, vias), &ends, columns, count, Some(&stood.tight()));
        // The last channel of the routes, before the terminals on the right, as wide as its slots: the plan reads only the
        // heights of the ends, so the terminals on the right move out with the frame and the plan stays.
        if let (Some(right_zone), Some(&last)) = (right_zone, channel_at.get(count + 1)) {
            let wide = size::up(last + plan.channel(count + 1) + right_zone);
            if wide > width {
                width = wide;
                ends = self.wire_ends(nodes, columns, count, width);
            }
        }
        let routes = route::automatic(&plan, &ends, &stood);
        let walls = walls(nodes);
        let (routes, reached) = detour::around_nodes(
            &Scene {
                obstacles: &nodes.iter().map(Standing::obstacle).collect::<Vec<_>>(),
                ends: &ends,
                nodes: &self.ends.iter().map(|ends| ends.map_or((None, None), |(from, _, to, _)| (from.node(), to.node()))).collect::<Vec<_>>(),
                sources: &self.sources,
                vias,
                axis: self.axis,
                width,
                bodies: self.bodies,
            },
            routes,
            |routes| route::finish(&plan, &ends, routes, &walls),
        );
        // The frame holds the ways found as it holds a track.
        if let Some(reached) = reached {
            plan.hold(reached);
        }
        (plan, routes, width)
    }

    /// Its nodes, those among `carried` (by their index in [`crate::Drawing::placed`]) moved by `by`, where the file will
    /// place them once they are dropped.
    pub(crate) fn nodes_moved(&self, carried: &std::collections::BTreeSet<usize>, by: (i64, i64)) -> Vec<Standing> {
        let moves = |node: &Standing| node.placed.is_some_and(|placed| carried.contains(&placed));
        self.nodes
            .iter()
            .map(|&node| if moves(&node) { Standing { x: node.x + by.0, y: node.y + by.1, fixed: true, ..node } } else { node })
            .collect()
    }

    /// The same, a notch moved by `by` along its edge from the height `y`: with `structure`, a node by its index in
    /// [`crate::Drawing::placed`], one of that structure, which the wires of this body reach; without, one of the frame of this body, a loop,
    /// which they leave. With `is_output`, an output on the right edge: the wires leave that of a structure, and reach that of the frame.
    pub(crate) fn square_moved(&self, structure: Option<usize>, is_output: bool, y: i64, by: i64) -> Routing {
        let mut moved = self.clone();
        let of_it = |anchor: Anchor| anchor.node().and_then(|local| self.nodes.get(local)).filter(|node| node.placed == structure);
        for (from, leaves, to, reaches) in moved.ends.iter_mut().flatten() {
            if is_output {
                let leaves_it = || of_it(*from).is_some_and(|node| leaves.x >= node.width && node.y + leaves.y == y);
                if structure.is_some() && leaves_it() {
                    *leaves = leaves.moved(0, by);
                } else if structure.is_none() && *to == Anchor::Right && reaches.y == y {
                    *reaches = reaches.moved(0, by);
                }
                continue;
            }
            match (structure, *to) {
                (None, _) if *from == Anchor::Left && leaves.y == y => *leaves = leaves.moved(0, by),
                (Some(_), Anchor::Node(_)) if reaches.x <= 0 && of_it(*to).is_some_and(|node| node.y + reaches.y == y) => {
                    *reaches = reaches.moved(0, by);
                }
                _ => {}
            }
        }
        moved
    }

    /// Its routes, its nodes where they stand, as the drawing makes them.
    pub(crate) fn routes_again(&self) -> Vec<Routed> {
        match &self.columns {
            Some(Columns { of, count, channel_at }) => self.drawn_to_the_left_edge(self.routes_in(of, *count, channel_at, &[]).1),
            None => self.routes_where_they_stand(&self.nodes, None).1,
        }
    }

    /// What routing it again reads: its nodes, its wires and the waypoints of the file. The preview of a drag routes a
    /// body again while the bodies it routes stay within [`crate::PREVIEW_WORK`] of it; a body of a drawing past it keeps
    /// an empty routing, whose work is 0. The ways round the nodes are not in it: they have a budget of their own, the same
    /// in the preview as in the drawing (`detour.rs`).
    pub fn work(&self) -> usize {
        self.nodes.len() + self.ends.len() + self.vias.iter().flatten().map(Vec::len).sum::<usize>()
    }

    /// The walls of its nodes where they stand (x, y, width, height), for [`crate::BodyDrawn::walls`].
    pub(crate) fn wall_areas(&self) -> Vec<crate::Area> {
        walls(&self.nodes).into_iter().map(|wall| (wall.x.0, wall.y.0, wall.x.1 - wall.x.0, wall.y.1 - wall.y.0)).collect()
    }

    /// The ways that its wires, open ones included, take round the block of an output off its default side (spec
    /// 11.2, [`At::head`]): each from the terminal to where the routing takes the wire on, on the right edge, each once.
    pub(crate) fn heads(&self) -> Vec<Vec<(i64, i64)>> {
        let starts = self.ends.iter().flatten().map(|&(anchor, at, ..)| (anchor, at)).chain(self.opens.iter().map(|&(anchor, at, _)| (anchor, at)));
        let mut heads: Vec<Vec<(i64, i64)>> = starts
            .filter_map(|(anchor, at)| {
                let (Anchor::Node(local), Some(head)) = (anchor, at.head) else { return None };
                let node = self.nodes.get(local)?;
                let at = (at.x + node.x, at.y + node.y);
                Some(route::simplify(head.iter().map(|&(x, y)| (x + node.x, y + node.y)).chain([at]).collect()))
            })
            .collect();
        // The wires of one output share its way: each once.
        heads.sort_unstable();
        heads.dedup();
        heads
    }
}

/// What the free segments of a wire with waypoints go round where `nodes` stand: their blocks and their labels.
pub(crate) fn walls(nodes: &[Standing]) -> Vec<Extent> {
    nodes.iter().flat_map(|node| node.obstacle().walls()).collect()
}

/// The ends of each wire of `ends`, `count` columns of nodes, the frame `width` wide; `node` gives, by node, the first
/// and the last column it stands over and its corner. A wire leaves a node in the channel after its last column and
/// reaches it in the channel before its first.
pub(crate) fn ends_in(
    ends: &[Option<(Anchor, At, Anchor, At)>],
    count: usize,
    width: i64,
    node: impl Fn(usize) -> Option<((usize, usize), (i64, i64))>,
) -> Vec<Option<Ends>> {
    let at = |anchor: Anchor, at: At, leaves: bool| -> Option<(usize, At)> {
        match anchor {
            Anchor::Node(local) => {
                let ((first, last), (x, y)) = node(local)?;
                Some((if leaves { last } else { first } + 1, at.moved(x, y)))
            }
            Anchor::Left => Some((0, at)),
            Anchor::Right => Some((count + 1, at.moved(width, 0))),
        }
    };
    ends.iter()
        .map(|ends| {
            let &(from_anchor, from, to_anchor, to) = ends.as_ref()?;
            let ((from_column, from), (to_column, to)) = (at(from_anchor, from, true)?, at(to_anchor, to, false)?);
            Some(Ends { from_column, from, to_column, to })
        })
        .collect()
}

/// The bands of the nodes by column, and those of the nodes that stand over several columns (`Routing::blocks`).
type Blocks = (Vec<Vec<(i64, i64)>>, Vec<(usize, usize, (i64, i64))>);

/// Across, what a node or a column of the routes reaches: its blocks, and its names on either side.
#[derive(Clone, Copy)]
struct Span {
    left: i64,
    right: i64,
    names_left: i64,
    names_right: i64,
}

impl Span {
    fn of(node: &Standing) -> Span {
        let right = node.x + node.width;
        Span { left: node.x, right, names_left: node.x - node.left, names_right: right + node.right }
    }

    fn join(&mut self, other: Span) {
        self.left = self.left.min(other.left);
        self.right = self.right.max(other.right);
        self.names_left = self.names_left.min(other.names_left);
        self.names_right = self.names_right.max(other.names_right);
    }
}

/// The nodes of `spans` that stand over the gap between two nodes that a wire of `ends` links and whose blocks do not
/// overlap across: by node, whether it does.
fn over_a_link(spans: &[Span], ends: &[Option<(Anchor, At, Anchor, At)>]) -> Vec<bool> {
    // The gaps, by their left end, each with the least right end of those that start at it or further right.
    let mut gaps: Vec<(i64, i64)> = ends
        .iter()
        .filter_map(|ends| {
            let &(Anchor::Node(from), _, Anchor::Node(to), _) = ends.as_ref()? else { return None };
            let (from, to) = (spans.get(from)?, spans.get(to)?);
            let (left, right) = (from.right.min(to.right), from.left.max(to.left));
            (left <= right).then_some((left, right))
        })
        .collect();
    gaps.sort_unstable();
    let mut least: Vec<i64> = gaps
        .iter()
        .rev()
        .scan(i64::MAX, |least, &(_, right)| {
            *least = (*least).min(right);
            Some(*least)
        })
        .collect();
    least.reverse();
    spans
        .iter()
        .map(|span| {
            let after = gaps.partition_point(|&(left, _)| left <= span.left);
            least.get(after).is_some_and(|&right| right < span.right)
        })
        .collect()
}

/// The columns of the routes of a body where the file places a node (`stood`).
#[derive(Debug, PartialEq, Eq)]
struct Stood {
    /// By node, the first column it stands in and the last.
    columns: Vec<(usize, usize)>,
    /// How many columns there are.
    count: usize,
    /// By channel, where it starts: after the names on the right of the column before it.
    channel_at: Vec<i64>,
    /// By channel, its room up to the column after it.
    room: Vec<Option<Room>>,
    /// By channel, the nodes of the column before it and those of the column after it.
    beside: Vec<(Vec<Beside>, Vec<Beside>)>,
    /// Where the wires of the terminals on the left of the frame start, and how far its squares reach (`room_between`).
    frame_wires: (i64, i64),
}

impl Stood {
    /// By channel, whether its blocks leave less than 16 from side to side: no vertical stands 8 from both.
    fn tight(&self) -> Vec<bool> {
        let least = 2 * style::wire_gap();
        self.room.iter().map(|room| room.is_some_and(|room| room.blocks < least)).collect()
    }
}

impl Channels for Stood {
    /// After the names of the column before it, up to the names of the column after it, as `channel_at` and `room` say;
    /// but where some nodes of one of these columns stand at those heights, less than 16 away, after those or up to those
    /// alone: a node 16 or more above or below them takes none of its room (#826). Before it, a node that the file places
    /// counts at its heights; one that the placement puts, at every height of its column, as in a body that the file does
    /// not place.
    fn at(&self, channel: usize, heights: &[(i64, i64)]) -> Option<Vec<Here>> {
        let &whole = self.channel_at.get(channel)?;
        let room = self.room.get(channel).copied().flatten();
        let (before, after) = self.beside.get(channel)?;
        let (fixed, loose): (Vec<Beside>, Vec<Beside>) = before.iter().partition(|beside| beside.fixed);
        let loose_most = |key: fn(&Beside) -> i64| loose.iter().map(key).max();
        let with_loose = |found: Vec<Option<i64>>, most: Option<i64>| found.into_iter().map(|found| found.max(most)).collect::<Vec<_>>();
        let names_before = with_loose(most_at(&fixed, heights, |beside| beside.names), loose_most(|beside| beside.names));
        let blocks_before = with_loose(most_at(&fixed, heights, |beside| beside.block), loose_most(|beside| beside.block));
        // The least, as the most of its opposite.
        let names_after = most_at(after, heights, |beside| -beside.names);
        let blocks_after = most_at(after, heights, |beside| -beside.block);
        let found = (0..heights.len()).map(|asked| {
            let here = |list: &[Option<i64>]| list.get(asked).copied().flatten();
            // From the whole column; `automatic` takes it from where the channel starts there. Channel 1 has no column
            // before it.
            let room = room.map(|room| {
                let names_end = here(&names_after).map_or(whole + room.names, |names| -names);
                let blocks_end = here(&blocks_after).map_or(room.blocks_start + room.blocks, |block| -block);
                room_between(whole, (channel >= 2).then_some(room.blocks_start), (names_end, blocks_end), self.frame_wires)
            });
            Here { names: here(&names_before), blocks: here(&blocks_before), whole, room }
        });
        Some(found.collect())
    }

    fn before(&self, channel: usize) -> Vec<route::Before> {
        self.beside
            .get(channel)
            .map(|(before, _)| before.iter().map(|beside| (beside.band, beside.names, beside.block)).collect())
            .unwrap_or_default()
    }
}

/// The columns of the routes of a body where the file places a node: the nodes whose blocks overlap across, left to
/// right, each with the nodes it overlaps, but a node that stands over the gap between two nodes that a wire links
/// (`over_a_link`): that one joins no column and stands over those it overlaps, from the first to the last, which the
/// wires go round. Channel 0 is never used and the last one, to the right edge of the frame, has no room: it is as wide
/// as its slots.
fn stood(nodes: &[Standing], ends: &[Option<(Anchor, At, Anchor, At)>], (left_zone, inset): (i64, i64)) -> Stood {
    let spans: Vec<Span> = nodes.iter().map(Span::of).collect();
    let over = over_a_link(&spans, ends);
    // The columns of `reach`, left to right and apart, that `span` overlaps across: from the first to the last.
    let range = |reach: &[Span], span: &Span| {
        (reach.partition_point(|column| column.right <= span.left), reach.partition_point(|column| column.left < span.right))
    };
    // The columns of the nodes that stand over no link; then again with those over a link that overlap none of them.
    let sweep = |chosen: &dyn Fn(usize) -> bool| {
        let mut order: Vec<usize> = (0..spans.len()).filter(|&local| chosen(local)).collect();
        order.sort_by_key(|&local| spans.get(local).map_or(0, |span| span.left));
        let mut columns = vec![0usize; spans.len()];
        let mut reach: Vec<Span> = Vec::new();
        for local in order {
            let Some(&span) = spans.get(local) else { continue };
            match reach.last_mut() {
                Some(last) if span.left < last.right => last.join(span),
                _ => reach.push(span),
            }
            if let Some(column) = columns.get_mut(local) {
                *column = reach.len().saturating_sub(1);
            }
        }
        (columns, reach)
    };
    let over_a = |local: usize| over.get(local).copied().unwrap_or(false);
    let apart = sweep(&|local| !over_a(local));
    // By node, whether it stands in one column: it is over no link, or it overlaps no column of the others.
    let in_one: Vec<bool> = spans
        .iter()
        .enumerate()
        .map(|(local, span)| {
            let (first, end) = range(&apart.1, span);
            !over_a(local) || first >= end
        })
        .collect();
    let (in_column, mut reach) = if over.contains(&true) { sweep(&|local| in_one.get(local).copied().unwrap_or(true)) } else { apart };
    let over_nodes = || spans.iter().enumerate().filter(|&(local, _)| !in_one.get(local).copied().unwrap_or(true));
    // A node over a link stands over the columns it overlaps, from the first to the last; the first of them starts at its
    // left, the last ends at its right.
    let mut columns: Vec<(usize, usize)> = in_column.iter().map(|&column| (column, column)).collect();
    for (local, span) in over_nodes() {
        let (first, end) = range(&reach, span);
        if let Some(entry) = columns.get_mut(local) {
            *entry = (first, end.saturating_sub(1).max(first));
        }
    }
    for (local, span) in over_nodes() {
        let Some(&(first, last)) = columns.get(local) else { continue };
        if let Some(column) = reach.get_mut(first) {
            column.left = column.left.min(span.left);
            column.names_left = column.names_left.min(span.names_left);
        }
        if let Some(column) = reach.get_mut(last) {
            column.right = column.right.max(span.right);
            column.names_right = column.names_right.max(span.names_right);
        }
    }
    // Channel `k` lies between columns `k - 1` and `k` of the routes, counted from 1: `reach[k - 2]` before it,
    // `reach[k - 1]` after it; channel 1 starts where the automatic placement starts it, after the names of the frame.
    let before = |channel: usize| channel.checked_sub(2).and_then(|column| reach.get(column));
    // Where the wires of the widest terminal on the left of the frame start, past its name: `left_zone` keeps a grid after it.
    let frame_wires = (if left_zone > 0 { left_zone - style::grid() + style::padding() } else { 0 }, inset);
    let channel_at: Vec<i64> = (0..reach.len() + 2).map(|channel| before(channel).map_or(left_zone, |column| column.names_right)).collect();
    let room = (0..reach.len() + 2)
        .map(|channel| {
            let after = reach.get(channel.checked_sub(1)?)?;
            let start = channel_at.get(channel).copied().unwrap_or(left_zone);
            Some(room_between(start, before(channel).map(|column| column.right), (after.names_left, after.left), frame_wires))
        })
        .collect();
    // By channel, the nodes of the column before it, which a wire leaves there, and those of the column after it, which a
    // wire reaches there; a node over several columns, after its last one and before its first one.
    let mut beside: Vec<(Vec<Beside>, Vec<Beside>)> = vec![(Vec::new(), Vec::new()); reach.len() + 2];
    for ((node, span), &(first, last)) in nodes.iter().zip(&spans).zip(&columns) {
        let band = (node.y - node.up, node.y + node.down);
        if let Some((before, _)) = beside.get_mut(last + 2) {
            before.push(Beside { band, block: span.right, names: span.names_right, fixed: node.fixed });
        }
        if let Some((_, after)) = beside.get_mut(first + 1) {
            after.push(Beside { band, block: span.left, names: span.names_left, fixed: node.fixed });
        }
    }
    Stood { columns, count: reach.len(), channel_at, room, beside, frame_wires }
}

/// The room of a channel that starts at `start`, after the blocks of the column before it, which end at `blocks_start`
/// (none for channel 1), up to the names and the block of the column after it, `after`. Channel 1 comes back over the
/// names of the terminals of the frame too, as far as the edge of the frame, or the squares on it, where the wires of its
/// terminals are drawn from (`inset`), its blocks from where they start, `frame_wires`, or before.
fn room_between(start: i64, blocks_start: Option<i64>, (names_end, blocks_end): (i64, i64), (frame_wires, inset): (i64, i64)) -> Room {
    let (blocks_start, at_least) = match blocks_start {
        Some(blocks_start) => (blocks_start, blocks_start),
        None => {
            let blocks_start = frame_wires.min(blocks_end);
            (blocks_start, blocks_start.min(inset))
        }
    };
    Room { names: names_end - start, blocks_start, blocks: blocks_end - blocks_start, at_least }
}

/// A node beside a channel, for the room of the channel at its heights: the top and the bottom of what it reaches, and
/// where its block and its names end toward the channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Beside {
    band: (i64, i64),
    block: i64,
    names: i64,
    /// Whether the file places it.
    fixed: bool,
}

/// Up to how many nodes times heights `most_at` reads them all.
const FEW: usize = 64;

/// By height of `heights`, each from its top to its bottom: the most of `key` among the nodes of `list` that stand
/// there, less than 16 away (`style::clear`); none where none does. A tree of the heights where a node or a height asked starts or
/// ends, which each node raises over its own.
fn most_at(list: &[Beside], heights: &[(i64, i64)], key: impl Fn(&Beside) -> i64) -> Vec<Option<i64>> {
    // 16 away is clear of it.
    let near = style::clear().saturating_sub(1).max(0);
    // Most channels have a node or two on each side and as many verticals: to read them all is less work than a tree.
    if list.len().saturating_mul(heights.len()) <= FEW {
        let there = |&(top, bottom): &(i64, i64)| {
            list.iter().filter(move |beside| beside.band.0 <= bottom + near && beside.band.1 >= top - near).map(&key).max()
        };
        return heights.iter().map(there).collect();
    }
    let asked: Vec<(i64, i64)> = heights.iter().map(|&(top, bottom)| (top - near, bottom + near)).collect();
    let mut ys: Vec<i64> =
        list.iter().flat_map(|beside| [beside.band.0, beside.band.1]).chain(asked.iter().flat_map(|&(top, bottom)| [top, bottom])).collect();
    ys.sort_unstable();
    ys.dedup();
    let at = |y: i64| ys.partition_point(|&known| known < y);
    let mut tree = route::Tree::new(vec![i64::MIN; ys.len()], i64::MIN, i64::max);
    for beside in list {
        tree.update(at(beside.band.0), at(beside.band.1), key(beside));
    }
    asked
        .iter()
        .map(|&(top, bottom)| {
            let most = tree.query(at(top), at(bottom));
            (most != i64::MIN).then_some(most)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::Side;

    /// A node of a row, `width` wide at `x`, names 4 on either side, at the height 72.
    fn node(x: i64, width: i64) -> Standing {
        Standing { x, y: 72, width, left: 4, right: 4, up: 0, down: 16, block: (0, 16), placed: None, label: None, caption: None, fixed: true }
    }

    /// A wire from the right edge of node `from` to the left edge of node `to`, at the height 8 in each.
    fn wire(from: usize, to: usize) -> Option<(Anchor, At, Anchor, At)> {
        Some((Anchor::Node(from), At::side(0, 8, Side::Right), Anchor::Node(to), At::side(0, 8, Side::Left)))
    }

    /// #781, the case of the issue across: `a` from 80 to 96, `b` from 160 to 176, `k` from 72 to 192, `y` from 240 to
    /// 256. `k` overlaps `a` and `b`, which do not overlap; worked out by hand from notation 2.2.
    #[test]
    fn a_node_over_two_linked_nodes_stands_over_their_columns() {
        let nodes = [node(80, 16), node(160, 16), node(72, 120), node(240, 16)];
        let left_zone = 40;
        // Unlinked, `k` joins `a` and `b` in one column, which ends at 192: `y` stands in the second.
        let Stood { columns, count, channel_at, .. } = stood(&nodes, &[], (left_zone, 0));
        assert_eq!((columns, count), (vec![(0, 0), (0, 0), (0, 0), (1, 1)], 2));
        assert_eq!(channel_at, [40, 40, 196, 260]);
        // `a` → `b`: the gap from 96 to 160 is under `k`, which stands over the columns of `a` and `b`. The first starts at
        // 72 (its names at 68), the second ends at 192 (its names at 196); channel 2 lies between `a` and `b`, from 100.
        let ends = [wire(0, 1), wire(1, 3)];
        let Stood { columns, count, channel_at, room, .. } = stood(&nodes, &ends, (left_zone, 0));
        assert_eq!((columns, count), (vec![(0, 0), (1, 1), (0, 1), (2, 2)], 3));
        assert_eq!(channel_at, [40, 40, 100, 196, 260]);
        let room = |channel: usize| room.get(channel).copied().flatten().map(|room| (room.names, room.blocks_start, room.blocks));
        // Channel 1: from 40 to the names of `k` at 68, and from its blocks start, min(40 - grid + padding, 72), to 72.
        let frame_wires = left_zone - style::grid() + style::padding();
        assert_eq!(room(1), Some((28, frame_wires, 72 - frame_wires)));
        // Channel 2: from the names of `a` at 100 to those of `b` at 156; its blocks from 96 to 160.
        assert_eq!(room(2), Some((56, 96, 64)));
        // Channel 3: from the names of `b` and `k` at 196 to those of `y` at 236; the blocks from 192 to 240.
        assert_eq!(room(3), Some((40, 192, 48)));
        // A wire between two nodes that overlap does not count, nor one between a node and itself.
        let spans = [node(80, 16), node(90, 16), node(72, 120)].map(|node| Span::of(&node));
        assert_eq!(over_a_link(&spans, &[wire(0, 1), wire(2, 2)]), [false; 3]);
        // `k` overlapping only `b` and touching `a` covers no gap: it joins the column of `b`.
        let Stood { columns, .. } = stood(&[node(80, 16), node(160, 16), node(96, 96), node(240, 16)], &ends, (left_zone, 0));
        assert_eq!(columns, [(0, 0), (1, 1), (1, 1), (2, 2)]);
    }

    /// Two nodes that the file places over one gap that a wire crosses both stand over its two columns; a wire from one of
    /// them to a node it overlaps changes nothing.
    #[test]
    fn nodes_over_one_link_both_stand_over_its_columns() {
        // `p` from 0 to 10 → `q` from 100 to 110; `k1` from 5 to 105 and `k2` from 8 to 102 both cover 10..100.
        let nodes = [node(0, 10), node(100, 10), node(5, 100), node(8, 94)];
        for ends in [vec![wire(0, 1)], vec![wire(0, 1), wire(2, 1)]] {
            let Stood { columns, count, .. } = stood(&nodes, &ends, (0, 0));
            assert_eq!((columns, count), (vec![(0, 0), (1, 1), (0, 1), (0, 1)], 2));
        }
    }
}
