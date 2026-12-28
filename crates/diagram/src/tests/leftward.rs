//! A frame that grows to the left to hold what the file places there (spec 11, "the frame spans from the origin to
//! `(w, h)`, and further wherever its content needs, negative coordinates included"; notation 2.2, 2.4; #887).
//!
//! The lengths are worked out by hand from the notation: a character of 10 is 1233/2048 of 10 wide, 6.02 (2.3); the names
//! of the terminals take 12 before them and 8 after (2.1, "The numbers"); a channel is 8 around each of its verticals, and
//! 16 at least (2.2); a terminal on the edge of a node reaches 3 out of it, half of its 6 (4.1); what the frame grows is
//! up to the grid of 8.

use super::open::open_of;
use super::preview::{holds, node};
use super::{covered, drawing_of, drawing_that_says, drawing_with_layout, placed_named, wire_of};
use crate::{BodyDrawn, Drawing, ViewState, shift_between};

/// The function of #887, under the name of its file here.
const SCALED: &str = "labcraft 1

use core

fn main() -> (o: f64) {
    o = core.mul(5, 2)
}

layout {
    frame size (368, 216)
    node o at (-72, 168)
    wire o -> o via (200, 56)
}
";

/// `a` reads the two inputs, whose names are 7 and 4 characters, and `o` reads `a`.
const INPUTS: &str = "labcraft 1

use core

fn main(voltage: f64, gain: f64) -> (o: f64) {
    a = core.mul(voltage, gain)
    o = core.add(a, 2)
}
";

const LOOP: &str = "labcraft 1

use core

fn main(n: i64, gain: f64) -> (o: f64) {
    o = for i in 0..n, carry s = 0.0 {
        a = core.mul(s, gain)
        next s = core.add(a, 2)
    }
}
";

const MATCH: &str = "labcraft 1

use core

fn main(x: f64, c: i32) -> (v: f64) {
    v = match c {
        1 => {
            u = core.abs(x)
            yield u
        }
        _ => {
            w = core.neg(x)
            yield w
        }
    }
}
";

fn in_frame(drawing: &Drawing, name: &str) -> (i64, i64) {
    drawing.in_frame(node(drawing, name)).unwrap()
}

/// How far left of its origin the left edge of a frame stands.
fn grown(body: &BodyDrawn) -> i64 {
    body.origin.0 - body.frame.0
}

/// The boxes of the constants on the inputs of `name`.
fn pills(drawing: &Drawing, name: &str) -> Vec<(i64, i64, i64, i64)> {
    let of = |port: &&crate::Port| port.placed.is_some_and(|at| drawing.placed[at].name == name);
    drawing.ports.iter().filter(of).filter_map(|port| port.constant).collect()
}

/// That the terminals of body `body` on the left stand on its left edge, `count` of them.
fn its_left_terminals_are_on_its_edge(drawing: &Drawing, body: usize, count: usize) {
    let of_function = |port: &&crate::Port| port.frame && port.placed.is_none() && port.body == body && !port.input;
    let found: Vec<i64> = drawing.ports.iter().filter(of_function).map(|port| port.x).collect();
    assert_eq!(found, vec![drawing.bodies[body].frame.0; count]);
}

/// The file of the issue: the frame holds the node and its two constants, and what its `frame size` says it is from its
/// origin stays. No input, so no name on the left: a channel of 16 before the constants, then up to the grid of 8.
#[test]
fn the_frame_of_the_function_holds_a_node_left_of_its_origin() {
    let drawing = drawing_of(SCALED);
    let body = &drawing.bodies[0];
    assert_eq!(in_frame(&drawing, "o"), (-7200, 16800), "the entry as written");
    assert_eq!(body.frame.0 + body.frame.2, body.origin.0 + 36800, "the right edge, from the origin");
    let pills = pills(&drawing, "o");
    assert_eq!(pills.len(), 2);
    let room = pills.iter().map(|pill| pill.0).min().unwrap() - body.frame.0;
    assert!((1600..2400).contains(&room), "{room}");
    assert_eq!(grown(body) % 800, 0);
}

/// `voltage` takes 12 + 42.14 + 8, 62.14; the wires of the two inputs go down by a vertical each, a channel of 24; the
/// terminals of the node, 3; the node is 72 left of the origin: 161.14, up to 168. The right edge stays.
#[test]
fn it_leaves_room_for_the_names_of_the_terminals_and_their_wires() {
    let (without, after) = (drawing_of(INPUTS), drawing_with_layout(INPUTS, "node a at (-72, 120)"));
    let (was, body) = (&without.bodies[0], &after.bodies[0]);
    assert_eq!(grown(body), 16800);
    assert_eq!(body.frame.2, was.frame.2 + 16800);
    assert_eq!(body.least.unwrap().0, was.least.unwrap().0, "its size is measured from its origin");
    its_left_terminals_are_on_its_edge(&after, 0, 2);
    // Each wire of an input goes to the right alone, from its terminal to the node.
    for input in ["voltage", "gain"] {
        for branch in super::branches(wire_of(&after, input)) {
            assert!(branch.windows(2).all(|pair| pair[0].0 <= pair[1].0), "{input}: {branch:?}");
        }
    }
}

/// Within 24 of the edge (notation 2.4): at 16, it grows by 62.14 + 24 + 3 - 16, 73.14, up to 80; at 24, it does not.
#[test]
fn it_grows_for_a_node_nearer_than_24_to_its_edge() {
    assert_eq!(grown(&drawing_with_layout(INPUTS, "node a at (16, 120)").bodies[0]), 8000);
    assert_eq!(grown(&drawing_with_layout(INPUTS, "node a at (24, 120)").bodies[0]), 0);
}

/// In a loop: `gain`, 16 past its square + 24.08 + 8, 48.08; `s` and `gain`, a place of 24 apart, reach inputs 16 apart, so one of
/// them alone goes by a vertical, a channel of 16; 3 for its terminals; the node 72 left: 139.08, up to 144. The loop, that the
/// file does not place, keeps its box; its body and its size are measured from its origin, and it covers nothing: the names
/// of the function are left of it.
#[test]
fn the_frame_of_a_loop_grows_to_the_left_too() {
    let (without, after) = (drawing_of(LOOP), drawing_with_layout(LOOP, "node a at (-72, 80)"));
    let (was, now) = (placed_named(&without, "o"), placed_named(&after, "o"));
    let body = &after.bodies[now.holds[0]];
    assert_eq!(in_frame(&after, "a"), (-7200, 8000));
    assert_eq!(grown(body), 14400);
    assert_eq!((body.frame.0, body.frame.2), (now.x, now.width), "the box of the loop is the frame of its body");
    assert_eq!(now.width, was.width + 14400);
    assert_eq!(now.least.0, was.least.0, "its size is measured from its origin");
    assert_eq!(grown(&after.bodies[0]), 0);
    assert_eq!(now.x, was.x, "placed automatically, its box stands where it did");
    assert_eq!(covered(&after), []);
}

/// A loop that the file places keeps the corner that its entry gives; what its frame grows to the left stands before it, and
/// the frame of the function holds it in turn.
#[test]
fn a_loop_placed_keeps_its_corner_when_its_frame_grows_to_the_left() {
    let after = drawing_with_layout(LOOP, "node a at (-72, 80)\n    node o at (80, 40)");
    let (now, function) = (placed_named(&after, "o"), &after.bodies[0]);
    assert_eq!(in_frame(&after, "o").0, 8000);
    assert_eq!(now.x, function.origin.0 + 8000 - 14400);
    assert!(function.frame.0 + 6000 < now.x, "past the name of `gain`: {:?} {}", function.frame, now.x);
}

/// The arms of a `match`, unfolded or in tabs, share their left edge: that of the arm that grows. `x`, 4 + 6.02 + 8, 18.02, and a
/// channel of 16; 3 for its terminals; the node 40 left: 77.02, up to 80.
#[test]
fn the_arms_of_a_match_share_the_left_edge_that_one_grows() {
    let text = format!("{MATCH}\nlayout {{\n    node w at (-40, 40)\n}}\n");
    for tabs in [false, true] {
        let drawing = super::constants::drawing_of(&text, &ViewState { tabs, ..ViewState::default() });
        assert_eq!(in_frame(&drawing, "w").0, -4000, "tabs: {tabs}");
        let of = placed_named(&drawing, "v");
        for &arm in &of.holds {
            let body = &drawing.bodies[arm];
            assert_eq!(grown(body), 8000, "tabs: {tabs}");
            assert!(of.x < body.frame.0 && body.frame.0 + body.frame.2 < of.x + of.width, "tabs: {tabs}");
        }
        // `x` enters each arm on its edge: its wire starts there, in the arm that grew as in the other.
        for name in ["u", "w"] {
            let body = placed_named(&drawing, name).body;
            let inside = |group: &&crate::Group| group.wire.as_ref().is_some_and(|wire| wire.value == "x" && wire.body == body);
            let group = drawing.groups.iter().find(inside).unwrap();
            assert_eq!(super::branches(group)[0][0].0, drawing.bodies[body].frame.0, "tabs: {tabs}, {name}");
        }
    }
}

/// The arms of a `handle` and of an `events` share their left edge too, unfolded and in tabs, and so does an arm in an arm.
#[test]
fn the_arms_of_every_structure_share_their_left_edge() {
    let handle = "labcraft 1

use core

fn main(x: f64, err: error) -> (v: f64) {
    v = handle err {
        ok => {
            u = core.abs(x)
            yield u
        }
        _ => {
            w = core.neg(x)
            yield w
        }
    }
}
";
    let events = "labcraft 1

use core

fn main(x: f64, quit: notifier<bool>) -> (v: f64) {
    v = events {
        quit => {
            u = core.abs(x)
            yield u
        }
        timeout 1 s => {
            w = core.neg(x)
            yield w
        }
    }
}
";
    for text in [handle, events] {
        let text = format!("{text}\nlayout {{\n    node w at (-40, 40)\n}}\n");
        for tabs in [false, true] {
            let drawing = super::constants::drawing_of(&text, &ViewState { tabs, ..ViewState::default() });
            let of = placed_named(&drawing, "v");
            assert_eq!(of.holds.len(), 2);
            assert_eq!(in_frame(&drawing, "w").0, -4000);
            for &arm in &of.holds {
                assert_eq!(grown(&drawing.bodies[arm]), 8000, "tabs: {tabs}, {text}");
            }
        }
    }
}

/// An arm that the file does not place keeps its drawing when another grows to the left (notation 2.2: "a body that the file
/// does not place keeps the rules above, so that its drawing does not move"): its nodes and its wires are where they were
/// from its origin, and those of the terminals on its left edge come from that edge. Here `p`, below `a`, goes over two columns
/// to `t`, and no node stands on the axis: in a placed body, its wire would take another way.
#[test]
fn an_arm_keeps_its_drawing_when_another_grows_to_the_left() {
    let text = "labcraft 1

use core

fn main(x: f64, c: i32, e: error) -> (v: f64, err: error) {
    v, err = match c {
        1 => {
            a = core.abs(x)
            p = core.neg(x)
            q = core.neg(a)
            r = core.neg(q)
            t = core.add(r, p)
            yield (t, e)
        }
        _ => {
            w = core.neg(x)
            yield (w, e)
        }
    }
}
";
    for tabs in [false, true] {
        let drawn = |text: &str| super::constants::drawing_of(text, &ViewState { tabs, ..ViewState::default() });
        let (before, after) = (drawn(text), drawn(&format!("{text}\nlayout {{\n    node w at (-40, 40)\n}}\n")));
        // Each wire of the arm of `p`, from its origin, and how far left of it that of a terminal starts.
        let wires = |drawing: &Drawing| {
            let body = placed_named(drawing, "p").body;
            let (x, y) = drawing.bodies[body].origin;
            let of = |group: &&crate::Group| group.wire.as_ref().is_some_and(|wire| wire.body == body);
            let branches = drawing.groups.iter().filter(of).flat_map(super::branches);
            branches.map(|branch| branch.iter().map(|point| (point.0 - x, point.1 - y)).collect()).collect::<Vec<Vec<_>>>()
        };
        let by = grown(&after.bodies[placed_named(&after, "p").body]);
        assert!(by > 0, "tabs: {tabs}");
        let expected: Vec<Vec<(i64, i64)>> = wires(&before)
            .into_iter()
            .map(|mut branch| {
                if branch[0].0 == 0 {
                    branch[0].0 = -by;
                }
                branch
            })
            .collect();
        assert!(expected.iter().any(|branch| branch.len() > 2));
        assert_eq!(wires(&after), expected, "tabs: {tabs}");
        for name in ["a", "p", "q", "r", "t"] {
            assert_eq!(in_frame(&after, name), in_frame(&before, name), "tabs: {tabs}, {name}");
        }
    }
}

/// `frame o size` is measured from the corner of the loop (spec 11), whatever its frame grows to the left.
#[test]
fn the_size_of_a_loop_that_grew_to_the_left_is_from_its_corner() {
    let after = drawing_with_layout(LOOP, "node a at (-72, 80)\n    node o at (160, 40)\n    frame o size (480, 320)");
    let now = placed_named(&after, "o");
    assert_eq!((now.back, now.size_from_corner()), (14400, (48000, 32000)));
    assert_eq!(now.width, 48000 + 14400);
}

/// A loop in a loop: the one inside keeps the corner that its entry gives, and the one around grows to hold what it grew.
#[test]
fn a_loop_holds_a_loop_in_it_that_grew_to_the_left() {
    let text = "labcraft 1

use core

fn main(n: i64) -> (o: f64) {
    o = for i in 0..n, carry s = 0.0 {
        k = for j in 0..n, carry t = 0.0 {
            a = core.add(t, 1)
            next t = a
        }
        next s = core.add(s, k)
    }
}
";
    let after = drawing_with_layout(text, "node a at (-72, 80)\n    node k at (40, 40)");
    let (outer, inner) = (placed_named(&after, "o"), placed_named(&after, "k"));
    assert_eq!((in_frame(&after, "a").0, in_frame(&after, "k").0), (-7200, 4000));
    let body = &after.bodies[outer.holds[0]];
    assert!(grown(body) > 0 && grown(body) == outer.back);
    // A channel of 16 at least before the inner one.
    assert!(body.frame.0 + 1600 <= inner.x, "{:?} {}", body.frame, inner.x);
}

/// A waypoint 80 left of the origin is held as one on the right is (notation 2.2): 8 past it, then the names, `voltage`,
/// 62.14: 150.14, up to 152. So are the bend and the free end of an open wire: the end, 3 for half its terminal, 16 for a
/// channel and the names, 161.14, up to 168.
#[test]
fn the_frame_holds_a_waypoint_and_an_open_wire_left_of_its_origin() {
    assert_eq!(grown(&drawing_with_layout(INPUTS, "wire a -> o via (-80, 40)").bodies[0]), 15200);
    for (entry, by) in [("wire a -> ? via (-80, 40) at (200, 40)", 15200), ("wire a -> ? at (-80, 40)", 16800)] {
        let text = format!("{INPUTS}\nlayout {{\n    {entry}\n}}\n");
        let drawing = drawing_that_says(&[("main.lcf", &text)], &["LC5025"]);
        assert_eq!(grown(&drawing.bodies[0]), by, "{entry}");
    }
}

/// An open wire from an input starts at its terminal, on the left edge where the frame grew to.
#[test]
fn an_open_wire_starts_at_the_terminal_on_the_edge_that_grew() {
    let text = format!("{INPUTS}\nlayout {{\n    node a at (-72, 120)\n    wire gain -> ? at (200, 160)\n}}\n");
    let drawing = drawing_that_says(&[("main.lcf", &text)], &["LC5025"]);
    let open = open_of(&drawing);
    assert_eq!(open.len(), 1);
    let points = super::branches(open[0])[0];
    assert_eq!(points[0].0, drawing.bodies[0].frame.0);
    assert!(points[1].0 >= points[0].0, "{points:?}");
}

/// Nothing jumps at the drop: the canvas follows the origin of the frame, so the node is where it was dropped and the
/// others stay, whether the frame grows to the left or comes back.
#[test]
fn the_screen_stays_when_the_frame_grows_to_the_left() {
    let layout = |x: i64| format!("node a at ({x}, 120)\n    node o at (240, 40)");
    let (before, after) = (drawing_with_layout(INPUTS, &layout(120)), drawing_with_layout(INPUTS, &layout(-72)));
    for (was, now, by) in [(&before, &after, -19200), (&after, &before, 19200)] {
        let (dx, dy) = shift_between(was, now);
        let on_screen = |name: &str| (placed_named(now, name).x - dx, placed_named(now, name).y - dy);
        assert_eq!(on_screen("a"), (placed_named(was, "a").x + by, placed_named(was, "a").y));
        assert_eq!(on_screen("o"), (placed_named(was, "o").x, placed_named(was, "o").y));
    }
}

/// A waypoint dropped left of a loop that the file does not place: the loop keeps its box and its origin goes right, and the
/// canvas follows it, so that the waypoint is where it was dropped.
#[test]
fn the_screen_stays_when_a_loop_grows_to_the_left_for_a_waypoint() {
    let (before, after) = (drawing_of(LOOP), drawing_with_layout(LOOP, "wire s -> a via (-80, 40)"));
    let body = placed_named(&after, "a").body;
    let by = grown(&after.bodies[body]);
    assert!(by > 0);
    assert_eq!(after.bodies[body].origin.0 - before.bodies[body].origin.0, by);
    assert_eq!((shift_between(&before, &after).0, shift_between(&after, &before).0), (by, -by));
}

/// In a frame that grew to the left, the preview of a drag still draws the wires as the drop does.
#[test]
fn the_preview_of_a_drag_in_a_frame_that_grew_is_the_drop() {
    let text = format!("{INPUTS}\nlayout {{\n    node a at (-72, 120)\n    node o at (240, 40)\n}}\n");
    holds(&text, "a", (0, 40));
    holds(&text, "o", (0, 80));
}
