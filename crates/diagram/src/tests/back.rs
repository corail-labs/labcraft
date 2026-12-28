//! A wire that goes back to the left where the file places its nodes (notation 2.2, #880): to a node whose left edge stands
//! just left of the right edge of the structure that the wire leaves, it takes a short way under that structure; further
//! back, it runs over the nodes.
//!
//! The lengths are worked out by hand from notation 2.2: a wire keeps 8 from the nodes and from their terminals, which reach
//! up to 8 out of a node, so a vertical stands 8 to 16 from the edge that it passes.

use super::{drawing_of, drawing_with_layout, placed_named, preview};
use crate::Drawing;
use crate::route::prefix_to;

const LOOP: &str = "loop carry v = a, carry e = err {
        w = core.neg(v)
        next e = time.wait(1 ms, err: e)
        next v = w
        until c
    }";

const MATCH: &str = "match c {
        true => {
            w = core.neg(a)
            f = time.wait(1 ms, err: err)
            yield (w, f)
        }
        false => yield (a, err)
    }";

const CLOSE: &str = "queue.close(q, err: e)";
const WAIT: &str = "time.wait(1 ms, err: e)";

/// A function whose structure gives a value `y`, which `z` reads, and an error `e`, which `err` reads as `reader` says.
fn function(structure: &str, reader: &str) -> String {
    format!(
        "labcraft 1

use core
use queue
use time

fn main(q: queue<f64>, a: f64, c: bool, err: error = none) -> (z: f64, err: error) {{
    y, e = {structure}
    z = core.neg(y)
    err = {reader}
}}
"
    )
}

/// Where the file puts the structure, in units from the origin of the frame.
const CORNER: (i64, i64) = (160, 80);

/// Where the drawing puts the nodes of a function when the file places its structure alone, in units.
struct Edges {
    /// The right edge of the structure and its bottom.
    right: i64,
    bottom: i64,
    /// The top of `err` and that of `z`, each level with the output that it reads.
    err: i64,
    z: i64,
}

fn edges(text: &str) -> Edges {
    let drawing = drawing_with_layout(text, &format!("node y at {CORNER:?}"));
    let structure = placed_named(&drawing, "y");
    let top = |name: &str| drawing.in_frame(preview::node(&drawing, name)).unwrap().1;
    let lengths = [structure.width, structure.height, top("err"), top("z")];
    assert!(structure.over == 0 && lengths.iter().all(|length| length % 100 == 0), "in whole units: {lengths:?}");
    let [width, height, err, z] = lengths.map(|length| length / 100);
    Edges { right: CORNER.0 + width, bottom: CORNER.1 + height, err, z }
}

/// The entries of `layout` for the structure and its two readers.
fn entries(err: (i64, i64), z: (i64, i64)) -> String {
    format!("node err at {err:?}\n    node y at {CORNER:?}\n    node z at {z:?}")
}

/// The route of the wire of `value` to the node `reader` in the frame of the function, in hundredths from the origin of that
/// frame.
fn route(drawing: &Drawing, value: &str, reader: &str) -> Vec<(i64, i64)> {
    let mut wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref());
    let wire = wires.find(|wire| wire.body == 0 && wire.value == value).unwrap();
    let origin = drawing.bodies[0].origin;
    let reads = |input: &Option<String>| input.as_ref().and_then(|input| input.strip_prefix(reader)).is_some_and(|rest| rest.starts_with('.'));
    let (_, points) = wire.readers.iter().find(|(input, _)| reads(input)).unwrap_or_else(|| panic!("{value} to {reader}"));
    points.iter().map(|&(x, y)| (x - origin.0, y - origin.1)).collect()
}

/// Whether a route goes out to the right of `right`, down to a height between `bottom` and `top`, back to the left of
/// `left`, down and in, in units: four bends, each vertical 8 to 16 from the edge that it passes.
fn is_the_short_way(points: &[(i64, i64)], (right, bottom): (i64, i64), (left, top): (i64, i64)) -> bool {
    let &[from, out, down, back, before, to] = points else { return false };
    let past = |distance: i64| (800..=1600).contains(&distance);
    let level = from.1 == out.1 && down.1 == back.1 && before.1 == to.1;
    let upright = out.0 == down.0 && back.0 == before.0;
    let between = 100 * bottom + 800 <= down.1 && down.1 <= 100 * top - 800;
    level && upright && between && past(out.0 - 100 * right) && past(100 * left - back.0) && from.1 < down.1 && down.1 < to.1
}

/// The reader stands 24, 48 or 120 under the structure, its left edge 8 to 16 left of the right edge of the structure, or
/// 40: its wire is out, down, back, down and in, and so never above the structure. The other reader stands to the right.
#[test]
fn a_wire_that_goes_back_a_little_passes_under_the_structure_that_it_leaves() {
    let mut wrong = Vec::new();
    for (name, structure) in [("loop", LOOP), ("match", MATCH)] {
        for (value, node, reader) in [("e", "err", CLOSE), ("y", "z", WAIT)] {
            let text = function(structure, reader);
            let Edges { right, bottom, err, z } = edges(&text);
            for (gap, offset) in [24, 48, 120].into_iter().flat_map(|gap| (8..=16).chain([40]).map(move |offset| (gap, offset))) {
                let under = (right - offset, bottom + gap);
                let layout = if value == "e" { entries(under, (right + 120, z)) } else { entries((right + 120, err), under) };
                let points = route(&drawing_with_layout(&text, &layout), value, node);
                if !is_the_short_way(&points, (right, bottom), under) {
                    wrong.push(format!("{name}, `{value}` to {under:?}, {offset} back, under ({right}, {bottom}): {points:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} routes:\n{}", wrong.len(), wrong.join("\n"));
}

/// The reader stands 16 or 32 above the loop, its left edge 8 or 16 left of the right edge of the loop: the short way is the mirror
/// image of the one to a reader under it, and exact. It starts at the terminal of `e`, 8 out of the loop, whose square takes 8 of
/// the channel (notation 5): out 16 right of the loop; up to the one height that is 8 from both blocks
/// (16 between them) or 16 from both (32); back to 8 left of the terminals of the reader, which reach 3 out of it; up to the
/// input, 32 under the top of a block 40 high; and in.
#[test]
fn a_wire_that_goes_back_a_little_passes_above_the_structure_that_it_leaves() {
    let text = function(LOOP, CLOSE);
    let Edges { right, z, .. } = edges(&text);
    let mut wrong = Vec::new();
    for (gap, clear) in [(16, 8), (32, 16)] {
        for offset in [8, 16] {
            let above = (right - offset, CORNER.1 - gap - 40);
            let points = route(&drawing_with_layout(&text, &entries(above, (right + 120, z))), "e", "err");
            let (start, out, back, from) = (right + 8, right + 16, above.0 - 11, points[0].1 / 100);
            let (across, to) = (CORNER.1 - clear, above.1 + 32);
            let short = [(start, from), (out, from), (out, across), (back, across), (back, to), (above.0, to)];
            if points != short.map(|(x, y)| (100 * x, 100 * y)) {
                wrong.push(format!("{offset} back, {gap} above ({right}, {}): {points:?}, not {short:?} in units", CORNER.1));
            }
        }
    }
    assert!(wrong.is_empty(), "{} routes:\n{}", wrong.len(), wrong.join("\n"));
}

/// To a reader under the left half of the structure, or to one that stands left of it, the wire runs over the nodes: 16 above
/// the structure at least.
#[test]
fn a_wire_that_goes_back_further_runs_over_the_nodes() {
    let text = function(LOOP, CLOSE);
    let Edges { right, bottom, z, .. } = edges(&text);
    for x in [CORNER.0 + 8, (CORNER.0 + right) / 2 - 8, 80] {
        let points = route(&drawing_with_layout(&text, &entries((x, bottom + 48), (right + 120, z))), "e", "err");
        let highest = points.iter().map(|point| point.1).min().unwrap();
        assert!(highest <= 100 * CORNER.1 - 1600, "to {x}: {points:?}");
    }
}

/// `err` dragged from the right of the loop to under it, its left edge 8 left of the right edge of the loop, then on to the
/// left half: the preview draws each wire as the drop does.
#[test]
fn the_preview_of_a_drag_takes_the_short_way_as_the_drop_does() {
    let text = function(LOOP, CLOSE);
    let Edges { right, bottom, z, .. } = edges(&text);
    let text = format!("{text}\nlayout {{\n    {}\n}}\n", entries((right + 48, bottom + 48), (right + 160, z)));
    for by in [-56, -64, -200] {
        preview::holds(&text, "err", (by, 0));
    }
}

/// [`function`] with a loop, whose error `e` goes to a second node too, `other`.
fn read_twice() -> String {
    let text = function(LOOP, CLOSE).replace("(z: f64, err", "(z: f64, other: error, err");
    text.replace("    err = queue", "    other = time.wait(1 ms, err: e)\n    err = queue")
}

/// Whether the two routes are the same up to the point `at`, which lies on both.
fn part_at(one: &[(i64, i64)], other: &[(i64, i64)], at: (i64, i64)) -> bool {
    prefix_to(one, at).is_some_and(|prefix| prefix_to(other, at) == Some(prefix))
}

/// A branch drawn from the short way of `e` to `err` (notation 2.4): its first waypoint is in the middle of the first segment of that
/// way, of its right vertical, of its horizontal or of its left vertical. The short way stays as it is without the branch, which
/// starts there. Two wires with waypoints that start on no wire of their value leave it as it is too: one of `e` that touches
/// neither way, and one of `y` whose first waypoint is on the way of `e` over the loop, 16 above it.
#[test]
fn a_branch_that_starts_on_the_short_way_does_not_move_it() {
    let text = read_twice();
    let Edges { right, bottom, z, .. } = edges(&text);
    let under = (right - 8, bottom + 48);
    let with = |other: (i64, i64), wire: &str| {
        drawing_with_layout(&text, &format!("{}\n    node other at {other:?}{wire}", entries(under, (right + 120, z))))
    };
    // Right of `err` and lower, and under it.
    let (beside, below) = ((right + 120, bottom + 160), (right - 8, bottom + 160));
    let short = route(&with(beside, ""), "e", "err");
    assert!(is_the_short_way(&short, (right, bottom), under), "{short:?}");
    let middle = |at: usize| ((short[at].0 + short[at + 1].0) / 200, (short[at].1 + short[at + 1].1) / 200);
    let height = |at: usize| short[at].1 / 100;
    let rows = [
        ("e -> other", middle(0), Some((right + 60, height(0))), beside, true),
        ("e -> other", middle(1), None, beside, true),
        ("e -> other", middle(2), Some((right - 60, height(2))), below, true),
        ("e -> other", middle(3), None, below, true),
        ("e -> other", (right + 60, bottom + 100), None, beside, false),
        ("y -> z", (CORNER.0 + 100, CORNER.1 - 16), None, beside, false),
    ];
    let mut wrong = Vec::new();
    for (name, first, second, other, starts) in rows {
        let second = second.map_or_else(String::new, |second| format!(" {second:?}"));
        let drawing = with(other, &format!("\n    wire {name} via {first:?}{second}"));
        let (way, branch) = (route(&drawing, "e", "err"), route(&drawing, "e", "other"));
        if way != short || part_at(&way, &branch, (100 * first.0, 100 * first.1)) != starts {
            wrong.push(format!("{name}, from {first:?}: {way:?}, not {short:?}, and the branch {branch:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} branches:\n{}", wrong.len(), wrong.join("\n"));
}

/// A branch that a file has from the way over the nodes, 100 right of the corner of the loop and 16 above it: the wire of `err` keeps
/// that way, and the branch its start.
#[test]
fn a_wire_keeps_the_way_over_the_nodes_where_a_branch_starts_on_it() {
    let text = read_twice();
    let Edges { right, bottom, z, .. } = edges(&text);
    let first = (CORNER.0 + 100, CORNER.1 - 16);
    let layout = format!(
        "{}\n    node other at {:?}\n    wire e -> other via {first:?} {:?} {:?}",
        entries((right - 8, bottom + 48), (right + 120, z)),
        (right + 120, bottom + 160),
        (first.0, 40),
        (right + 60, 40)
    );
    let drawing = drawing_with_layout(&text, &layout);
    let (way, branch) = (route(&drawing, "e", "err"), route(&drawing, "e", "other"));
    assert!(part_at(&way, &branch, (100 * first.0, 100 * first.1)), "{way:?}, and the branch {branch:?}");
}

/// `e` and `y` both go back under the loop, to `err` and to `z` under it, and one of the two has a branch by waypoints to a third node,
/// lower still. The branch first runs between `z` and that node, 20 from each, where the other value does not go; then along
/// the horizontal that the other value takes there. The other value then takes a route 8 from it.
#[test]
fn a_wire_that_goes_back_keeps_clear_of_the_branch_of_another_value() {
    let text =
        read_twice().replace("other: error, err", "other: error, m: f64, err").replace("    err = queue", "    m = core.neg(y)\n    err = queue");
    let Edges { right, bottom, .. } = edges(&text);
    let (from, to) = (right - 60, right + 60);
    let (below, beside) = ((right - 8, bottom + 200), (right + 120, 120));
    let mut wrong = Vec::new();
    for (branch, target, idle, value, reader) in [("e", "other", "m", "y", "z"), ("y", "m", "other", "e", "err")] {
        let routed = |height: i64| {
            let nodes = entries((right - 8, bottom + 64), (right - 8, bottom + 144));
            let branch = format!("wire {branch} -> {target} via {:?} {:?}", (to, height), (from, height));
            let layout = format!("{nodes}\n    node {target} at {below:?}\n    node {idle} at {beside:?}\n    {branch}");
            route(&drawing_with_layout(&text, &layout), value, reader)
        };
        let free = routed(bottom + 180);
        let height = free[2].1;
        let on_it = |pair: &[(i64, i64)]| {
            let across = (pair[0].0.min(pair[1].0), pair[0].0.max(pair[1].0));
            pair[0].1 == pair[1].1 && (pair[0].1 - height).abs() < 800 && across.0 < 100 * to && 100 * from < across.1
        };
        let way = routed(height / 100);
        if height < 100 * bottom || !free.windows(2).any(on_it) || way.windows(2).any(on_it) {
            wrong.push(format!("`{value}` beside the branch of `{branch}`: {free:?}, then {way:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The value of a loop goes to `count` nodes, one under the other, 40 apart, just under its right edge.
fn stacked(count: usize) -> Drawing {
    let nodes: String = (0..count).map(|k| format!("    n{k} = core.neg(l)\n")).collect();
    let places: String = (0..count).map(|k| format!("    node n{k} at (352, {})\n", 240 + 40 * k)).collect();
    drawing_of(&format!(
        "labcraft 1

use core

fn main(x: f64) -> (y: f64) {{
    l = loop carry c = x {{
        next c = core.neg(c)
        until true
    }}
{nodes}    y = n0
}}

layout {{
    node l at (200, 80)
{places}}}
"
    ))
}

/// Two readers of one value under a structure, then twelve: one trunk back under it and down (notation 2.2), which each wire but
/// the last leaves at the height of its reader, with a junction there.
#[test]
fn the_readers_of_one_value_under_a_structure_share_one_trunk() {
    for count in [2, 12] {
        let drawing = stacked(count);
        let ways: Vec<Vec<(i64, i64)>> = (0..count).map(|k| route(&drawing, "l", &format!("n{k}"))).collect();
        let last = ways.last().unwrap();
        for (k, way) in ways.iter().enumerate() {
            let &[from, .., down, corner, to] = way.as_slice() else { panic!("n{k} of {count}: {way:?}") };
            assert!(way.iter().all(|point| (from.1..=to.1).contains(&point.1)), "n{k} of {count}: {way:?}");
            assert!(down.0 == corner.0 && corner.1 == to.1 && part_at(way, last, corner), "n{k} of {count}: {way:?} and {last:?}");
        }
    }
}

/// The function of #1055: `n25` stands just above the second `match`, near its right edge, and reads its value `n13`. The
/// cheapest way between the two runs beside the wire of another value; the wire takes the next one, and not the 894 round the `match`.
const BESIDE_ANOTHER: &str = "labcraft 1

use core
use time

fn main(x: f64, u: f64, n: i64) -> (r0: f64, r1: f64) {
    n1 = core.neg(x)
    n2 = core.mul(x, 2.5)
    n3 = core.neg(n2)
    n4 = core.neg(u)
    n5 = match n {
        0 => {
            n6 = core.neg(n4)
            n7 = core.neg(n2)
            n8 = core.add(n2, n1)
            yield n8
        }
        _ => {
            n9 = core.sub(n4, n1)
            yield n9
        }
    }
    n10 = core.neg(n3)
    n11 = core.mul(n10, 2.5)
    n12 = core.neg(n5)
    n13 = match n {
        0 => {
            n14 = core.add(n10, n12)
            n15 = core.neg(n11)
            yield n15
        }
        _ => {
            n16 = core.mul(n12, 2.5)
            n17 = core.add(n11, n12)
            n18 = core.sub(n12, n12)
            yield n18
        }
    }
    n19 = core.neg(n11)
    n20 = loop carry c21 = n13 {
        n23 = core.sub(c21, n13)
        d22 = core.gt(n23, 5.0)
        next c21 = n23
        until d22
    }
    n24 = core.neg(n2)
    n25 = core.neg(n13)
    n26 = core.neg(n20)
    r0 = n26
    r1 = n13
}

layout {
    node n13 at (472, 112)
    node n20 at (712, 408)
    node n25 at (672, 72)
    node n26 at (720, 584)
}
";

#[test]
fn a_wire_takes_the_next_short_way_when_the_cheapest_runs_beside_another_value() {
    let points = route(&drawing_of(BESIDE_ANOTHER), "n13", "n25");
    let length: i64 = points.windows(2).map(|pair| (pair[0].0 - pair[1].0).abs() + (pair[0].1 - pair[1].1).abs()).sum();
    let (from, to) = (points[0].1, points[points.len() - 1].1);
    assert!(points.iter().all(|point| (to..=from).contains(&point.1)) && length < 100 * (894 - 250), "{length}: {points:?}");
}
