//! A wire goes no long way round for nothing (notation 2.2, #840). Every function of `examples/`, `libs/` and `docs/rfc/` is
//! drawn as its file gives it, in both views, and the route of each wire without waypoints is held against its shortest
//! free path: the shortest way across and down between its two ends, in its frame, that keeps 8 from the blocks of its
//! body and, for a wire that is not an error, stays above the main chain when its ends do. That path is worked out here on the
//! lines that the blocks give, without the router, and knows nothing of the other wires nor of the names: it is a lower
//! bound of what a route can do.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use labcraft_diagram::{Drawing, ViewState};

use crate::drags::Set;

/// How much longer than its shortest free path a route may be: by this length, in hundredths, or by half of it.
const LONGER: i64 = 50_000;
/// What the free path keeps from a block.
const GAP: i64 = 800;

/// A box: its left, its top, its right and its bottom.
type Box = (i64, i64, i64, i64);
type Point = (i64, i64);

fn within(area: &Box, (x, y): Point) -> bool {
    area.0 < x && x < area.2 && area.1 < y && y < area.3
}

fn length(points: &[Point]) -> i64 {
    points.windows(2).map(|pair| (pair[0].0 - pair[1].0).abs() + (pair[0].1 - pair[1].1).abs()).sum()
}

/// The shortest free path from `from` to `to`, when there is one shorter than `most`: Dijkstra on the lines of the blocks,
/// each grown by 8 unless that would hold an end.
fn shortest(blocks: &[Box], frame: Box, (from, to): (Point, Point), floor: Option<i64>, most: i64) -> Option<i64> {
    let blocks: Vec<Box> = blocks
        .iter()
        .map(|block| {
            let grown = (block.0 - GAP, block.1 - GAP, block.2 + GAP, block.3 + GAP);
            if within(&grown, from) || within(&grown, to) { *block } else { grown }
        })
        .collect();
    let floor = floor.filter(|&floor| from.1 <= floor && to.1 <= floor);
    let (mut xs, mut ys) = (vec![from.0, to.0], vec![from.1, to.1]);
    for block in &blocks {
        xs.extend([block.0, block.2]);
        ys.extend([block.1, block.3]);
    }
    xs.retain(|&x| frame.0 <= x && x <= frame.2);
    ys.retain(|&y| frame.1 <= y && y <= frame.3 && floor.is_none_or(|floor| y <= floor));
    for places in [&mut xs, &mut ys] {
        places.sort_unstable();
        places.dedup();
    }
    let at = |point: Point| Some((xs.binary_search(&point.0).ok()?, ys.binary_search(&point.1).ok()?));
    let (start, goal) = (at(from).expect("an end in the frame"), at(to).expect("an end in the frame"));
    let mut best: HashMap<(usize, usize), i64> = HashMap::from([(start, 0)]);
    let mut open = BinaryHeap::from([Reverse((0, start))]);
    while let Some(Reverse((far, place))) = open.pop() {
        if far >= most {
            return None;
        }
        if place == goal {
            return Some(far);
        }
        if best.get(&place).is_some_and(|&known| known < far) {
            continue;
        }
        let (across, down) = place;
        for next in [(across.wrapping_sub(1), down), (across + 1, down), (across, down.wrapping_sub(1)), (across, down + 1)] {
            let (Some(&x), Some(&y)) = (xs.get(next.0), ys.get(next.1)) else { continue };
            let middle = ((xs[across] + x) / 2, (ys[down] + y) / 2);
            if blocks.iter().any(|block| within(block, middle)) {
                continue;
            }
            let far = far + (xs[across] - x).abs() + (ys[down] - y).abs();
            if best.get(&next).is_none_or(|&known| far < known) {
                best.insert(next, far);
                open.push(Reverse((far, next)));
            }
        }
    }
    None
}

/// The wires of a drawing that run more than 1.5 times, and 500 units, beyond their shortest free path, each described with
/// its two lengths in units; and how many wires were held against theirs.
fn long_wires(drawing: &Drawing) -> (usize, Vec<String>) {
    let (mut count, mut long) = (0, Vec::new());
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| !wire.via) {
        let Some(body) = drawing.bodies.get(wire.body) else { continue };
        let blocks: Vec<Box> = drawing
            .placed
            .iter()
            .filter(|placed| placed.body == wire.body)
            .map(|placed| (placed.x, placed.y, placed.x + placed.width, placed.y + placed.height))
            .collect();
        let frame = (body.frame.0, body.frame.1, body.frame.0 + body.frame.2, body.frame.1 + body.frame.3);
        for (_, points) in &wire.readers {
            let (Some(&from), Some(&to)) = (points.first(), points.last()) else { continue };
            count += 1;
            let runs = length(points);
            // Beyond both: a free path shorter than two thirds of the route, and than the route by 500.
            let most = (runs - LONGER).min(runs * 2 / 3);
            if (from.0 - to.0).abs() + (from.1 - to.1).abs() >= most {
                continue;
            }
            let floor = if wire.error { None } else { body.axis };
            if let Some(free) = shortest(&blocks, frame, (from, to), floor, most) {
                long.push(format!("{} {}: {} to {:?}, {} for {}", drawing.function, wire.body, wire.value, wire.to_nodes, runs / 100, free / 100));
            }
        }
    }
    (count, long)
}

/// No wire of the automatic view of the corpus runs far beyond its shortest free path.
#[test]
fn no_wire_of_the_corpus_goes_a_long_way_round() {
    let (mut count, mut long) = (0, Vec::new());
    for root in ["examples/", "libs/", "docs/rfc/"] {
        for standard_everywhere in [false, true] {
            let view = ViewState { standard_everywhere, ..ViewState::default() };
            for (path, drawing) in Set::under(root).drawn(&HashMap::new(), &view, None) {
                let (held, found) = long_wires(&drawing);
                count += held;
                long.extend(found.into_iter().map(|wire| format!("{root}{path} (standard: {standard_everywhere}) {wire}")));
            }
        }
    }
    assert!(count > 2_000, "{count} wires: the corpus is reached");
    assert!(long.is_empty(), "{} wires of {count}:\n{}", long.len(), long.join("\n"));
}

/// The reduced case of a detour that goes round nothing (#840): the file puts the value `p` and its reader `r` far below the
/// main chain, whose first node, `err`, stands in the column between them. No node is on the straight way from one to the
/// other but for its bends: the wire does not climb over the chain to come back down.
const UNDER_THE_CHAIN: &str = "labcraft 1

use core
use time

fn two_benches(a: f64, err: error = none) -> (y: f64, err: error) {
    p = core.neg(a)
    r = core.neg(p)
    y = core.abs(r)
    err = time.wait(1 ms, err: err)
}

layout {
    node p at (40, 736)
    node err at (120, 400)
    node r at (240, 776)
}
";

#[test]
fn a_wire_below_the_chain_does_not_climb_over_it() {
    let replaced = HashMap::from([(String::from("two_benches.lcf"), String::from(UNDER_THE_CHAIN))]);
    let drawn = Set::under("examples/").drawn(&replaced, &ViewState::default(), Some("two_benches.lcf"));
    let drawing = drawn.get("two_benches.lcf").expect("drawn");
    let axis = drawing.bodies[0].axis.expect("a chain");
    let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == "p").expect("the wire of `p`");
    let points = &wire.readers.first().expect("its reader").1;
    // The case holds: its two ends are more than 250 below the chain, so that a way over it is 500 longer.
    let (from, to) = (points[0], points[points.len() - 1]);
    assert!(from.1.min(to.1) > axis + 25_000, "{points:?}, the axis at {axis}");
    let (_, long) = long_wires(drawing);
    assert!(long.is_empty(), "{long:?}");
    assert_eq!(length(points), (from.0 - to.0).abs() + (from.1 - to.1).abs(), "{points:?}");
}
