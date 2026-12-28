//! The preview of a drag against the drawing after the drop (architecture 12.4; #363, #707): the wires of a body where a
//! node is dragged are routed by the router, around the drawing as it is, so that when the drop moves no node placed
//! automatically and grows no frame across, the drop draws each of them as the preview did, those that touch no node
//! dragged too. The canvas follows a shift of the whole drawing (#266), so the routes are compared past it.
//!
//! The drop is written by hand, as `node.move` writes it (notation 2.4, spec 11): the node at its place in its frame plus
//! the move, on the grid of 8, in the `layout` section. The moves are those after which, by the rules of placement, no
//! other node moves (checked too). Nothing here is a value read from the program: each check is that two drawings agree,
//! or which wires a drag routes, worked out from the program by hand.

use super::{drawing_of, drawing_with};
use crate::{Drawing, Group, PREVIEW_WORK, Shape, moved, preview, shift_between};

/// A node read by two others, which read it on: `p` is fed by `s` and feeds `y`; `z` and `w` touch neither.
const CHAIN: &str = "labcraft 1

use core

fn main(a: f64, b: f64) -> (y: f64, w: f64) {
    s = core.add(a, b)
    p = core.mul(s, 2.0)
    q = core.sub(s, a)
    y = core.add(p, q)
    z = core.mul(b, 3.0)
    w = core.add(z, 1.0)
}
";

/// The same, with a node that the file already places, and a loop whose body holds a chain of its own.
const PLACED_AND_LOOP: &str = "labcraft 1

use core

fn main(a: f64, b: f64, xs: [f64]) -> (y: f64, t: [f64]) {
    s = core.add(a, b)
    p = core.mul(s, 2.0)
    y = core.add(p, s)
    t = for x in xs {
        u = core.mul(x, a)
        v = core.add(u, x)
        collect v
    }
}

layout {
    node s at (200, 80)
}
";

/// A match whose arm holds a chain: `s` reads `x` and `o`, `r` reads `s` and `x`.
const ARM: &str = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64) {
    o = core.mul(x, 2.0)
    y = match on {
        true => {
            s = core.add(x, o)
            r = core.mul(s, x)
            yield r
        }
        false => yield x
    }
}
";

/// The struct `Step` of `examples/Step.lct`, and a function that reads a field of it: `under` reads `step.high`, a number
/// out of a struct, so past the pill of `.high` its wire goes on as a stub of a number (notation 2.7, "A field of a
/// struct"); `twice` reads `volts`.
const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";
const FIELD: &str = "labcraft 1

use core

fn main(step: Step, volts: f64[V]) -> (under: bool, twice: f64[V]) {
    under = core.lt(volts, step.high)
    twice = core.add(volts, volts)
}
";

/// [`PLACED_AND_LOOP`] with a node that no wire reaches, `k`, whose constants stand on its inputs. `s` stands 24 further
/// left, at 176: `p`, which reads `s`, then keeps its automatic place. With `s` at 200, `p` goes right, into the room that
/// `k` is dragged into, and gives way to `k` at the drop.
fn with_a_lone_node() -> String {
    PLACED_AND_LOOP
        .replace("    p = core.mul(s, 2.0)\n", "    p = core.mul(s, 2.0)\n    k = core.mul(2.0, 3.0)\n")
        .replace("node s at (200, 80)", "node s at (176, 80)")
}

pub(super) fn node(drawing: &Drawing, name: &str) -> usize {
    drawing.placed.iter().position(|placed| placed.name == name).unwrap_or_else(|| panic!("no node {name}"))
}

/// The text after the drop of `name` moved by `by`, in units: its entry of `layout`, written or replaced.
fn dropped(text: &str, drawing: &Drawing, name: &str, by: (i64, i64)) -> String {
    let (x, y) = drawing.in_frame(node(drawing, name)).unwrap();
    let near = |hundredths: i64, by: i64| ((hundredths + 50).div_euclid(100) + by + 4).div_euclid(8) * 8;
    let entry = format!("    node {name} at ({}, {})", near(x, by.0), near(y, by.1));
    let kept: Vec<&str> = text.lines().filter(|line| !line.starts_with(&format!("    node {name} at "))).collect();
    let mut text = kept.join("\n") + "\n";
    match text.find("layout {\n") {
        Some(at) => text.insert_str(at + "layout {\n".len(), &format!("{entry}\n")),
        None => text.push_str(&format!("\nlayout {{\n{entry}\n}}\n")),
    }
    text
}

/// The text with `names` placed where it draws them: a free node goes right of what it reads (notation 2.1), so a drag to
/// the right moves no other node only when what reads the node dragged is fixed.
fn fixing(text: &str, names: &[&str]) -> String {
    names.iter().fold(text.to_owned(), |text, name| dropped(&text, &drawing_of(&text), name, (0, 0)))
}

/// The wires of a group and its junctions: what the preview draws of it.
fn routes(shapes: &[Shape]) -> Vec<Shape> {
    shapes.iter().filter(|shape| matches!(shape, Shape::Wire { .. } | Shape::Circle { radius: 300, .. })).cloned().collect()
}

/// The group of the same wire in another drawing: the same value, from the same node, in the same frame.
fn same<'a>(group: &Group, other: &'a Drawing) -> &'a Group {
    let wire = group.wire.as_ref().unwrap();
    other
        .groups
        .iter()
        .find(|found| {
            found.wire.as_ref().is_some_and(|found| found.value == wire.value && found.from_node == wire.from_node && found.body == wire.body)
        })
        .unwrap_or_else(|| panic!("no wire {}", wire.value))
}

/// Whether a node that the drag does not carry, or a terminal of a frame that it does not carry, moved between the two
/// drawings past the shift `(dx, dy)` of the whole drawing, or a frame changed across. The placement puts the terminals of
/// a frame at the height of what they read or feed (notation 2.1).
fn others_moved(before: &Drawing, after: &Drawing, carried: &std::collections::BTreeSet<usize>, (dx, dy): (i64, i64)) -> bool {
    let moved = before.placed.iter().enumerate().any(|(at, was)| {
        !carried.contains(&at) && after.placed.iter().find(|now| now.key == was.key).is_none_or(|now| (now.x, now.y) != (was.x + dx, was.y + dy))
    });
    let terminals =
        before.ports.len() != after.ports.len()
            || before.ports.iter().zip(&after.ports).any(|(was, now)| {
                was.frame && !was.placed.is_some_and(|placed| carried.contains(&placed)) && (now.x, now.y) != (was.x + dx, was.y + dy)
            });
    let frames = before.bodies.iter().zip(&after.bodies).any(|(was, now)| (was.frame.0 + dx, was.frame.2) != (now.frame.0, now.frame.2));
    moved || terminals || frames
}

/// Drags `name` by `by` in `text`: the preview, and the drawings before and after the drop.
fn drag(text: &str, name: &str, by: (i64, i64)) -> (Drawing, crate::Preview, Drawing) {
    let before = drawing_with(&[("main.lcf", text), ("Step.lct", STEP)]);
    let preview = preview(&before, &[node(&before, name)], (by.0 * 100, by.1 * 100));
    let after = drawing_with(&[("main.lcf", &dropped(text, &before, name, by)), ("Step.lct", STEP)]);
    (before, preview, after)
}

/// Every wire of the preview is drawn so after the drop, and every other wire, outside a structure dragged, as it was
/// before: nothing changes at the drop. The preview routes a wire again; `wires` holds those that touch the node dragged,
/// `others` the others, only when their route changes, with their pills and their names as they were. The values of
/// `others`.
pub(super) fn holds(text: &str, name: &str, by: (i64, i64)) -> Vec<String> {
    let (before, preview, after) = drag(text, name, by);
    let (dx, dy) = shift_between(&before, &after);
    assert!(!others_moved(&before, &after, &preview.carried, (dx, dy)), "{name} by {by:?}: the drop moved another node, or a frame");
    assert!(!preview.wires.is_empty() || !preview.others.is_empty(), "{name} by {by:?}: no wire routed again");
    let key = &before.placed[node(&before, name)].key;
    let touches = |wire: &crate::WireOf| wire.from_node.as_ref() == Some(key) || wire.to_nodes.contains(key);
    let mut others = Vec::new();
    for (index, group) in before.groups.iter().enumerate() {
        let Some(wire) = &group.wire else { continue };
        if preview.bodies.contains(&wire.body) {
            continue;
        }
        let find = |list: &'_ [(usize, Vec<Shape>)]| list.iter().find(|(at, _)| *at == index).map(|(_, shapes)| shapes.clone());
        let (touching, other) = (find(&preview.wires), find(&preview.others));
        assert!(touching.is_none() || touches(wire), "{name} by {by:?}: {} touches no node dragged", wire.value);
        if let Some(shapes) = &other {
            assert!(!touches(wire), "{name} by {by:?}: {} touches the node dragged", wire.value);
            assert_ne!(routes(shapes), routes(&group.shapes), "{name} by {by:?}: the wire {} is drawn again as it is", wire.value);
            // Its pills and its names, which are not of its routes, stay.
            let rest = |shapes: &[Shape]| -> Vec<Shape> {
                shapes.iter().filter(|shape| !matches!(shape, Shape::Wire { .. } | Shape::Circle { .. })).cloned().collect()
            };
            assert_eq!(rest(shapes), rest(&group.shapes), "{name} by {by:?}: the pills and the names of {}", wire.value);
            others.push(wire.value.clone());
        }
        let previewed = touching.or(other);
        let shown: Vec<Shape> = routes(previewed.as_ref().unwrap_or(&group.shapes)).into_iter().map(|shape| moved(shape, dx, dy)).collect();
        assert_eq!(shown, routes(&same(group, &after).shapes), "{name} by {by:?}: the wire {}", wire.value);
    }
    others
}

#[test]
fn the_wires_of_a_node_dragged_are_those_of_the_drop() {
    // In a frame where the file places no node: the first one it places.
    for by in [(0, -40), (-16, 0)] {
        holds(CHAIN, "s", by);
    }
    holds(CHAIN, "p", (0, -40));
    holds(CHAIN, "z", (0, 96));
    // A node dragged to the right, the nodes that read it fixed.
    for by in [(16, 0), (24, 64)] {
        holds(&fixing(CHAIN, &["p", "q"]), "s", by);
    }
    holds(&fixing(CHAIN, &["y"]), "q", (16, 0));
    // In a frame where the file places a node already, in the body of a loop, and a loop dragged with its body.
    for by in [(0, 40), (0, -40), (0, -96)] {
        holds(PLACED_AND_LOOP, "p", by);
    }
    for by in [(16, 0), (24, 64)] {
        holds(&fixing(PLACED_AND_LOOP, &["y"]), "p", by);
    }
    holds(PLACED_AND_LOOP, "u", (0, 40));
    holds(PLACED_AND_LOOP, "u", (-16, 0));
    holds(PLACED_AND_LOOP, "t", (0, 40));
    // In an arm of a match.
    holds(&fixing(ARM, &["r"]), "s", (16, 0));
    // Its arm starts 24 from the edge of the `match`, and `s` 48 further, after the name of `x` and a channel: no further than that
    // start, or its frame grows to the left.
    for by in [(0, -16), (-40, 16)] {
        holds(ARM, "s", by);
    }
    holds(ARM, "r", (0, -16));
}

/// The same in an arm whose frame grew to the left to hold `s`, out of it on that side (spec 11, #887).
#[test]
fn the_wires_of_a_node_dragged_in_an_arm_that_grew_to_the_left_are_those_of_the_drop() {
    let text = dropped(ARM, &drawing_of(ARM), "s", (-96, 0));
    let drawing = drawing_of(&text);
    assert!(drawing.in_frame(node(&drawing, "s")).unwrap().0 < 0);
    holds(&text, "r", (0, -16));
    holds(&text, "s", (0, 16));
}

/// A wire that touches no node dragged takes during the drag the route that the drop gives it, when the drop changes it
/// (#707), and only then: on these drags, the drop routes another wire of the body otherwise (which `holds` checks
/// against the drawings before and after it). The figure of the drop counts the others that still change at the drop
/// (`cargo xtask figures`).
#[test]
fn a_wire_that_touches_no_node_dragged_takes_the_route_of_the_drop() {
    let fixed = fixing(CHAIN, &["y"]);
    for (text, name, by) in [(fixed.as_str(), "p", (16, 0)), (CHAIN, "z", (-16, 0)), (PLACED_AND_LOOP, "t", (0, 96))] {
        assert!(!holds(text, name, by).is_empty(), "{name} by {by:?}: the drop changes no other wire");
    }
}

/// The case of #795: the file places every node, and `k` dragged 40 down covers the channel of the wire from `a` to `c`,
/// which goes round it during the drag as after the drop (architecture 11.3).
#[test]
fn a_wire_goes_round_a_node_dragged_as_after_the_drop() {
    let text = "labcraft 1

use core

fn main(x: f64) -> (y: f64, z: f64) {
    a = core.add(x, 1.0)
    b = core.mul(a, 2.0)
    c = core.neg(a)
    k = \"SYST:REM:STATE ON\"
    y = core.abs(b)
    z = c
}

layout {
    node a at (80, 72)
    node b at (160, 72)
    node c at (208, 8)
    node k at (72, 0)
    node y at (240, 72)
}
";
    assert_eq!(holds(text, "k", (0, 40)), ["a"]);
    // It crosses no block of `k`, its edges included.
    let (_, _, after) = drag(text, "k", (0, 40));
    let k = &after.placed[node(&after, "k")];
    let wires = after.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| &wire.readers);
    for pair in wires.flat_map(|(_, points)| points.windows(2)) {
        let (across, down) = ((pair[0].0.min(pair[1].0), pair[0].0.max(pair[1].0)), (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1)));
        assert!(across.1 < k.x || k.x + k.width < across.0 || down.1 < k.y || k.y + k.height < down.0, "{pair:?}");
    }
}

/// The wire of a struct that reads a field stops at its pill, and its stub goes on to the terminal: the preview draws it
/// so, where the drop does, the pill where the end of the route puts it.
#[test]
fn the_stub_of_a_field_is_drawn_as_the_drop_draws_it() {
    let before = drawing_with(&[("main.lcf", FIELD), ("Step.lct", STEP)]);
    let step = before.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "step")).unwrap();
    // One reader: its wire up to the pill, then the stub.
    assert_eq!(step.shapes.iter().filter(|shape| matches!(shape, Shape::Wire { .. })).count(), 2, "{:?}", step.shapes);
    for by in [(-16, 0), (0, -40), (-32, 64)] {
        holds(FIELD, "under", by);
    }
    for by in [(-16, 32), (-48, 0)] {
        holds(FIELD, "twice", by);
    }
}

/// A node that no wire reaches, dragged, routes its body again: the drop routes the other wires around it where it
/// stands at their heights, and the preview draws them so. Below them, it takes none of the room of their channel
/// (notation 2.2): no wire is routed again.
#[test]
fn a_node_with_no_wire_dragged_routes_the_others_around_it() {
    let text = with_a_lone_node();
    let before = drawing_of(&text);
    let key = &before.placed[node(&before, "k")].key;
    assert!(
        !before.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| wire.from_node.as_ref() == Some(key) || wire.to_nodes.contains(key)),
        "a wire reaches k"
    );
    for by in [(-16, 0), (-32, -48)] {
        assert!(!holds(&text, "k", by).is_empty(), "k by {by:?}: the drop changes no other wire");
    }
    let (_, below, _) = drag(&text, "k", (-32, 64));
    assert!(below.wires.is_empty() && below.others.is_empty(), "k by (-32, 64): a wire routed again");
}

/// A move by nothing routes nothing again, so a drag back where it started draws every wire as the drawing does, the
/// node that no wire reaches too, whose move routes its body again.
#[test]
fn a_move_by_nothing_keeps_every_route() {
    let before = drawing_of(CHAIN);
    let found = preview(&before, &[node(&before, "p")], (0, 0));
    assert!(found.wires.is_empty() && found.others.is_empty());
    let text = with_a_lone_node();
    let before = drawing_of(&text);
    let lone = node(&before, "k");
    assert!(!preview(&before, &[lone], (-1_600, 0)).others.is_empty());
    let back = preview(&before, &[lone], (0, 0));
    assert!(back.wires.is_empty() && back.others.is_empty());
}

/// Past [`PREVIEW_WORK`], in a body that routing again would take more than a frame, a wire to a node dragged goes on a
/// square route from its start to its end moved, through the middle (notation 2.5).
#[test]
fn a_large_body_falls_back_to_the_square_route() {
    // Each node adds the two before it: 2 wires a node, past the work of the budget.
    let count = PREVIEW_WORK / 3 + 10;
    let lines: String = (2..count).map(|k| format!("    v{k} = core.add(v{}, v{})\n", k - 1, k - 2)).collect();
    let text = format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> () {{\n    v0 = core.neg(x)\n    v1 = core.add(v0, x)\n{lines}}}\n");
    let before = drawing_of(&text);
    let dragged = node(&before, "v1");
    let found = preview(&before, &[dragged], (0, 4_000));
    // The other wires keep their routes.
    assert!(found.others.is_empty(), "{:?}", found.others);
    // `v1` reads `v0`: that wire goes from the output of `v0` to the input of `v1` moved, square.
    let (index, shapes) = found.wires.iter().find(|(index, _)| before.groups[*index].wire.as_ref().unwrap().value == "v0").unwrap();
    let reader = before.groups[*index].wire.as_ref().unwrap().readers.iter().find(|(_, points)| {
        let end = *points.last().unwrap();
        let box_of = &before.placed[dragged];
        box_of.x - 1_600 <= end.0
            && end.0 <= box_of.x + box_of.width + 1_600
            && box_of.y - 1_600 <= end.1
            && end.1 <= box_of.y + box_of.height + 1_600
    });
    let points = &reader.unwrap().1;
    let ((x0, y0), (x1, y1)) = (points[0], *points.last().unwrap());
    // Out of the output to the middle across, down to the input moved 40 down, into it (notation 2.5); the two columns
    // stand far enough apart for a middle.
    let y1 = y1 + 4_000;
    let middle = x0 + (x1 - x0) / 2;
    assert!(x1 - x0 >= 2_400, "the columns are too near for a middle: {x0} {x1}");
    let expected = vec![(x0, y0), (middle, y0), (middle, y1), (x1, y1)];
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Wire { points, .. } if *points == expected)), "{shapes:?}");
}
