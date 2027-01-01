//! The outputs that `layout` places on the right edge of a structure, `output scaled.latest at 152` (spec 11, notation 5): each at the height
//! written, from the top of its structure, the others around it in their order, and the error on the axis the lowest. Each expected height is
//! that of the entry, or a place (24) from another one, by the rule of notation 5.

use super::drawing_seen;
use crate::{Drawing, Port, Shape, Verdict, ViewState, exits, preview_slide, wiring};

const FOR: &str = "for v in xs {
        collect v
        last v
    }";
const LOOP: &str = "loop {
        collect x
        last x
        until true
    }";
const MATCH: &str = "match on {
        true => yield ([x], 1.0)
        false => yield (xs, x)
    }";
const HANDLE: &str = "handle e {
        ok => yield (xs, 1.0)
        _ => yield (xs, x)
    }";
const EVENTS: &str = "events {
        stop => yield (xs, 1.0)
        timeout 1 s => yield (xs, x)
    }";

/// A function whose two outputs `structure` gives, in this order.
fn drawn(structure: &str, entries: &str, tabs: bool) -> Drawing {
    let layout = if entries.is_empty() { String::new() } else { format!("\nlayout {{\n    {entries}\n}}\n") };
    let program = format!(
        "labcraft 1\n\nfn main(xs: [f64], x: f64, on: bool, e: error, stop: notifier<bool>) -> (all: [f64], low: f64) {{\n    all, low = {structure}\n}}\n{layout}"
    );
    seen(&program, tabs)
}

fn seen(program: &str, tabs: bool) -> Drawing {
    drawing_seen(&[("main.lcf", program)], &[], &ViewState { tabs, ..ViewState::default() })
}

/// The one structure of the function, by its place among the nodes drawn.
fn structure(drawing: &Drawing) -> usize {
    drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap()
}

fn output<'d>(drawing: &'d Drawing, name: &str) -> &'d Port {
    let at = structure(drawing);
    let mut found = drawing.ports.iter().filter(|port| port.placed == Some(at) && !port.input && !port.frame && port.name == name);
    found.next().unwrap_or_else(|| panic!("no output {name}"))
}

/// How far below the origin of the structure `name` leaves.
fn height(drawing: &Drawing, name: &str) -> i64 {
    let placed = &drawing.placed[structure(drawing)];
    output(drawing, name).y - placed.y - placed.over
}

#[test]
fn an_output_stands_at_the_height_written_on_each_structure() {
    for body in [FOR, LOOP, MATCH, HANDLE, EVENTS] {
        let free = drawn(body, "", true);
        assert!(!output(&free, "low").fixed, "{body}");
        for at in [152, 157, 400] {
            let drawing = drawn(body, &format!("output all.low at {at}"), true);
            assert_eq!(height(&drawing, "low"), at * 100, "{body}");
            assert!(output(&drawing, "low").fixed && !output(&drawing, "all").fixed, "{body}");
            // Far from it, the other stays where it was.
            assert_eq!(height(&drawing, "all"), height(&free, "all"), "{body}");
            // The frame holds it, with a margin of half a place and 16.
            let placed = &drawing.placed[structure(&drawing)];
            assert!(placed.height - placed.over >= at * 100 + 1_600, "{body}: {}", placed.height);
        }
    }
}

/// The wire outside starts at the square, where the entry puts it.
#[test]
fn the_wire_leaves_the_output_where_it_stands() {
    for body in [FOR, MATCH] {
        let drawing = drawn(body, "output all.low at 200", true);
        let port = output(&drawing, "low");
        let starts = drawing.groups.iter().filter(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "low"));
        let points = starts.flat_map(super::branches).flatten();
        assert!(points.into_iter().any(|point| *point == (port.x, port.y)), "{body}");
    }
}

#[test]
fn the_other_outputs_make_room_for_one_that_is_placed() {
    for body in [FOR, LOOP, MATCH, HANDLE, EVENTS] {
        let at = height(&drawn(body, "", true), "all") / 100;
        let drawing = drawn(body, &format!("output all.low at {at}"), true);
        assert_eq!(height(&drawing, "low"), at * 100, "{body}");
        assert_eq!(height(&drawing, "all"), (at + 24) * 100, "{body}");
    }
}

#[test]
fn two_outputs_closer_than_a_place_are_drawn_as_written() {
    for body in [FOR, MATCH] {
        for tight in ["output all.all at 96\n    output all.low at 104", "output all.low at 104\n    output all.all at 96"] {
            let drawing = drawn(body, tight, true);
            assert_eq!((height(&drawing, "all"), height(&drawing, "low")), (9_600, 10_400), "{body}");
        }
    }
}

/// Above the origin of the frame, which grows up.
#[test]
fn the_frame_grows_up_to_an_output() {
    for body in [FOR, MATCH] {
        let drawing = drawn(body, "output all.low at -80", true);
        assert_eq!(height(&drawing, "low"), -8_000, "{body}");
        let placed = &drawing.placed[structure(&drawing)];
        assert!(placed.over >= 8_000, "{body}: {}", placed.over);
    }
}

/// Unfolded, as an export draws it, the arms have other heights: the entry gives none (notation 5.2). A loop has one body.
#[test]
fn unfolded_the_height_of_an_output_of_arms_is_not_used() {
    for body in [MATCH, HANDLE, EVENTS] {
        let drawing = drawn(body, "output all.low at 400", false);
        assert_eq!(height(&drawing, "low"), height(&drawn(body, "", false), "low"), "{body}");
        assert!(!output(&drawing, "low").fixed);
    }
    assert_eq!(height(&drawn(FOR, "output all.low at 400", false), "low"), 40_000);
}

/// The two squares of a carry stay at one height, which an output placed there pushes a place down.
#[test]
fn a_carry_pushed_by_an_output_stays_at_one_height() {
    let program = |entries: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (total: f64, low: f64) {{\n    total, low = for x in xs, carry sum = 0.0 {{\n        next sum = core.add(sum, x)\n        last x\n    }}\n}}\n{entries}"
        )
    };
    let both = |drawing: &Drawing| {
        let at = structure(drawing);
        let left = drawing.ports.iter().find(|port| port.placed == Some(at) && port.input && !port.frame && port.caption == "sum").unwrap();
        (left.y, output(drawing, "total").y)
    };
    let free = seen(&program(""), true);
    let at = height(&free, "total") / 100;
    let drawing = seen(&program(&format!("\nlayout {{\n    output total.low at {at}\n}}\n")), true);
    let (left, right) = both(&drawing);
    assert_eq!(left, right);
    assert_eq!(height(&drawing, "low"), at * 100);
    assert_eq!(height(&drawing, "total"), (at + 24) * 100);
    // A notch that the file places is on the other edge: the carry clears it too.
    let entries = format!("\nlayout {{\n    input total.xs at {}\n    output total.low at {at}\n}}\n", at + 24);
    let drawing = drawing_seen(&[("main.lcf", &program(&entries))], &["LC5026"], &ViewState { tabs: true, ..ViewState::default() });
    let (left, right) = both(&drawing);
    assert_eq!((left, height(&drawing, "total")), (right, (at + 48) * 100));
}

/// The error of the arms stays on the axis, the lowest: an output pushed towards it goes up instead.
#[test]
fn the_error_on_the_axis_stays_the_lowest() {
    let program = |entries: &str| {
        format!(
            "labcraft 1\n\nfn main(x: f64, on: bool, e: error) -> (a: f64, b: f64, err: error) {{\n    a, b, err = match on {{\n        true => yield (x, 1.0, e)\n        false => yield (1.0, x, e)\n    }}\n}}\n{entries}"
        )
    };
    let free = seen(&program(""), true);
    let axis = height(&free, "err") / 100;
    for at in [axis - 24, axis - 48, height(&free, "b") / 100] {
        let drawing = seen(&program(&format!("\nlayout {{\n    output a.a at {at}\n}}\n")), true);
        let [a, b, err] = ["a", "b", "err"].map(|name| height(&drawing, name));
        assert_eq!((a, err), (at * 100, axis * 100), "{at}");
        assert!((a - b).abs() >= 2_400 && err - b >= 2_400, "{at}: {a} {b} {err}");
    }
}

/// The error of a loop is a carry on the axis: it stays there, on both edges, and the others keep above it.
#[test]
fn the_error_that_a_loop_carries_stays_on_the_axis() {
    let program = |entries: &str| {
        format!(
            "labcraft 1\n\nuse time\n\nfn main(xs: [f64], e: error) -> (err: error, all: [f64], low: f64) {{\n    err, all, low = for x in xs, carry c = e {{\n        next c = time.wait(1 s, err: c)\n        collect x\n        last x\n    }}\n}}\n{entries}"
        )
    };
    let free = seen(&program(""), true);
    let axis = height(&free, "err") / 100;
    for at in [axis - 24, axis - 48, height(&free, "all") / 100] {
        let drawing = seen(&program(&format!("\nlayout {{\n    output err.low at {at}\n}}\n")), true);
        let [err, all, low] = ["err", "all", "low"].map(|name| height(&drawing, name));
        assert_eq!((low, err), (at * 100, axis * 100), "{at}");
        assert!((low - all).abs() >= 2_400 && err - all >= 2_400, "{at}: {low} {all} {err}");
    }
}

/// `k`, which enters under the carry, makes room for it as an output pushes it down, and stays above the error too.
#[test]
fn a_notch_pushed_by_a_carry_stays_above_the_axis() {
    let program = |entries: &str| {
        format!(
            "labcraft 1\n\nuse core\nuse time\n\nfn main(xs: [f64], k: f64, e: error) -> (total: f64, err: error, low: f64) {{\n    total, err, low = for x in xs, carry sum = 0.0, carry c = e {{\n        s = core.add(sum, k)\n        next c = time.wait(1 s, err: c)\n        next sum = core.add(s, x)\n        last x\n    }}\n}}\n{entries}"
        )
    };
    let enters = |drawing: &Drawing, value: &str| {
        let at = structure(drawing);
        let y = drawing.ports.iter().find(|port| port.placed == Some(at) && port.input && !port.frame && port.caption == value).unwrap().y;
        y - drawing.placed[at].y - drawing.placed[at].over
    };
    let free = seen(&program(""), true);
    let (at, axis) = (height(&free, "total") / 100, height(&free, "err"));
    for at in [at, at + 24, axis / 100 - 24] {
        let drawing = seen(&program(&format!("\nlayout {{\n    output total.low at {at}\n}}\n")), true);
        assert_eq!((enters(&drawing, "c"), height(&drawing, "err")), (axis, axis), "{at}");
        assert_eq!(enters(&drawing, "sum"), height(&drawing, "total"), "{at}");
        assert!(axis - enters(&drawing, "k") >= 2_400, "{at}: {} {axis}", enters(&drawing, "k"));
        assert!((enters(&drawing, "k") - enters(&drawing, "sum")).abs() >= 2_400, "{at}");
    }
}

/// A line that binds more names than its loop gives (`LC2103`) is drawn while it is repaired: the entry of the other moves nothing.
#[test]
fn an_output_that_the_loop_does_not_give_has_no_height() {
    let program = |entries: &str| {
        format!(
            "labcraft 1\n\nfn main(x: f64, on: bool) -> (all: [f64], low: f64) {{\n    all, low = loop {{\n        collect x\n        until on\n    }}\n}}\n{entries}"
        )
    };
    let view = ViewState { tabs: true, ..ViewState::default() };
    let of = |entries: &str| drawing_seen(&[("main.lcf", &program(entries))], &["LC2103"], &view);
    let (free, placed) = (of(""), of("\nlayout {\n    output all.low at 400\n}\n"));
    assert_eq!(placed.placed[structure(&placed)].height, free.placed[structure(&free)].height);
    assert!(!output(&placed, "low").fixed);
}

/// The order of the lines of `layout`, which `fmt` sets, moves nothing; of two for one output (`LC5007`), the first counts.
#[test]
fn the_first_of_two_entries_counts() {
    let program = format!(
        "labcraft 1\n\nfn main(xs: [f64]) -> (all: [f64], low: f64) {{\n    all, low = {FOR}\n}}\n\nlayout {{\n    output all.low at 200\n    output all.low at 240\n}}\n"
    );
    let drawing = drawing_seen(&[("main.lcf", &program)], &["LC5007"], &ViewState { tabs: true, ..ViewState::default() });
    assert_eq!(height(&drawing, "low"), 20_000);
}

/// A loop beside a chain of nodes: `low` leaves it to two readers, and `lift` goes past it.
const BESIDE: &str = "labcraft 1

use core

fn main(xs: [f64], x: f64) -> (all: [f64], a: f64, b: f64) {
    lift = core.neg(x)
    all, low = for v in xs {
        w = core.mul(v, 2.0)
        u = core.neg(w)
        collect w
        last u
    }
    a = core.add(low, lift)
    b = core.abs(low)
}
";

/// The terminal outside of the output `name`, by its place among the ports.
fn at_of(drawing: &Drawing, name: &str) -> usize {
    drawing.ports.iter().position(|port| std::ptr::eq(port, output(drawing, name))).unwrap()
}

/// Slides the output `name` from the height `from` to `to`: what the preview draws is what the drawing after the drop draws, the entry written
/// by hand, when the drop moves nothing else (checked). Every shape, in any order. The groups drawn otherwise.
fn holds_after_the_drop(head: &str, layout: &str, name: &str, (from, to): (i64, i64)) -> usize {
    let of = |y: i64| {
        let program = format!("{head}\nlayout {{\n    {layout}\n    output all.{name} at {y}\n}}\n");
        // A wire left open is `LC5025`.
        let files = [("main.lcf", program.as_str()), ("Pair.lct", "labcraft 1\n\ntype Pair = struct { low: f64, high: f64 }\n")];
        drawing_seen(&files, &["LC5025"], &ViewState { tabs: true, ..ViewState::default() })
    };
    let (before, after) = (of(from), of(to));
    let at = at_of(&before, name);
    let what = format!("{name} from {from} to {to}, {layout}\n{head}");
    let places = |drawing: &Drawing| drawing.placed.iter().map(|placed| (placed.x, placed.y, placed.width, placed.height)).collect::<Vec<_>>();
    assert_eq!(places(&before), places(&after), "the drop moved a node: {what}");
    let square = before.ports[at].square;
    let another = before.ports.iter().zip(&after.ports).find(|(was, now)| was.square != square && (was.x, was.y) != (now.x, now.y));
    assert!(another.is_none(), "the drop moved another square, {another:?}: {what}");
    let preview = preview_slide(&before, at, (to - from) * 100);
    assert_eq!(before.groups.len(), after.groups.len());
    for (index, (was, now)) in before.groups.iter().zip(&after.groups).enumerate() {
        let previewed = preview.iter().find(|(group, _)| *group == index).map_or(&was.shapes, |(_, shapes)| shapes);
        // As for a node dragged, the wire that follows shows its route without its pills and its names; an open one keeps them.
        let only_routes = was.wire.as_ref().is_some_and(|wire| wire.open.is_none());
        let compared = |shapes: &[Shape]| {
            let kept = |shape: &&Shape| !only_routes || matches!(shape, Shape::Wire { .. } | Shape::Circle { radius: 300, .. });
            let mut shapes: Vec<String> = shapes.iter().filter(kept).map(|shape| format!("{shape:?}")).collect();
            shapes.sort();
            shapes
        };
        let of = was.wire.as_ref().map_or("the structure", |wire| wire.value.as_str());
        assert_eq!(compared(previewed), compared(&now.shapes), "{of}, group {index}: {what}");
    }
    preview.len()
}

/// The routes on both sides, the square, its name and in tabs its wires from the arms: nothing changes shape at the drop. The nodes of the
/// function and its terminals, which go to the height of what feeds them, are placed.
#[test]
fn an_output_that_slides_is_drawn_as_after_the_drop() {
    // The size of the loop does not follow its lowest output, nor its place what reads it.
    let ends = "frame all size (320, 240)\n    node all at (120, 40)\n    input xs at 40\n    input x at 400\n    output all at 40\n    output a at 160\n    output b at 280\n    output all.all at 80";
    let near = format!("{ends}\n    node a at (560, 120)\n    node b at (560, 240)\n    node lift at (64, 360)");
    let inside = format!("{near}\n    node u at (120, 96)");
    for layout in [&near, &inside] {
        for to in [128, 136, 152] {
            // At least the wire outside, the square, and the wire inside.
            assert!(holds_after_the_drop(BESIDE, layout, "low", (144, to)) >= 3, "{layout} to {to}");
        }
    }
    let ends = "input xs at 40\n    input x at 80\n    input on at 120\n    input e at 160\n    input stop at 200\n    output all at 40\n    output low at 240\n    frame all size (240, 320)";
    for body in [FOR, LOOP, MATCH, HANDLE, EVENTS] {
        let head = format!(
            "labcraft 1\n\nfn main(xs: [f64], x: f64, on: bool, e: error, stop: notifier<bool>) -> (all: [f64], low: f64) {{\n    all, low = {body}\n}}\n"
        );
        for to in [168, 200, 272] {
            assert!(holds_after_the_drop(&head, &format!("{ends}\n    output all.all at 96"), "low", (160, to)) >= 3, "{body} to {to}");
        }
        // Above the `until` of the `loop`, which `all` would push down.
        for to in [72, 88, 104] {
            assert!(holds_after_the_drop(&head, &format!("{ends}\n    output all.low at 240"), "all", (96, to)) >= 3, "{body} to {to}");
        }
    }
    let drawing = seen(BESIDE, true);
    assert!(preview_slide(&drawing, at_of(&drawing, "low"), 0).is_empty(), "a move by nothing draws nothing otherwise");
}

/// The wire of a field that a `last` takes, whose stub comes before the edge, and an open wire that starts at the output: both follow.
#[test]
fn the_wire_of_a_field_and_an_open_wire_follow_the_output() {
    let head = "labcraft 1

use core

fn main(xs: [Pair], x: f64) -> (y: f64) {
    all, low = for v in xs {
        collect v
        last v.low
    }
    y = core.neg(x)
}
";
    let ends = "frame all size (320, 240)\n    input xs at 40\n    input x at 400\n    output y at 400\n    output all.all at 80";
    for wire in ["wire low -> ? at (640, 200)", "wire low -> ? via (560, 160) (560, 240) at (640, 240)"] {
        holds_after_the_drop(head, &format!("{ends}\n    {wire}"), "low", (144, 120));
    }
}

/// A body past the budget of the preview keeps no routing: the wires of the output go square to where it is, and the square follows.
#[test]
fn past_the_budget_the_wires_of_the_output_go_square() {
    let mut drawing = seen(BESIDE, true);
    drawing.routing.iter_mut().for_each(|routing| *routing = Default::default());
    let low = at_of(&drawing, "low");
    let (x, y) = (drawing.ports[low].x, drawing.ports[low].y);
    let preview = preview_slide(&drawing, low, 2_400);
    // Its two terminals stand 8 on each side of the edge: `low` starts at the one outside, and what `u` gives ends at the one inside.
    let starts = |at: (i64, i64)| wires_of(&preview).any(|points| points.first() == Some(&at));
    let ends = |at: (i64, i64)| wires_of(&preview).any(|points| points.last() == Some(&at));
    assert!(starts((x, y + 2_400)) && ends((x - 1_600, y + 2_400)));
    assert!(!starts((x, y)) && !ends((x - 1_600, y)));
}

fn wires_of(preview: &[(usize, Vec<Shape>)]) -> impl Iterator<Item = &Vec<(i64, i64)>> {
    preview.iter().flat_map(|(_, shapes)| shapes).filter_map(|shape| match shape {
        Shape::Wire { points, .. } => Some(points),
        _ => None,
    })
}

/// What each structure says of an output that an input asks of it is what `wiring` says of an output that it has: the structures in the bodies that
/// the input is in, refused where the wire closes a cycle, and no other. An `after:` and an output ask nothing.
#[test]
fn an_asked_output_is_judged_as_one_that_is_there() {
    let program = "labcraft 1

use core

fn main(xs: [f64], x: f64) -> (y: f64) {
    a = core.abs(1.0)
    first = for v in xs {
        s = core.add(v, a)
        last s
    }
    b = core.neg(first)
    second = loop {
        inner = for w in xs {
            last w
        }
        c = core.add(inner, b)
        last c
        until true
    }
    y = core.mul(second, x)
}
";
    let drawing = seen(program, true);
    let of = |name: &str| drawing.ports.iter().position(|port| port.input && port.name == name).unwrap_or_else(|| panic!("no input `{name}`"));
    let says = |name: &str| -> Vec<(String, bool)> {
        let mut found: Vec<_> =
            exits(&drawing, of(name)).iter().map(|exit| (drawing.placed[exit.structure].name.clone(), exit.refusal.is_none())).collect();
        found.sort();
        found
    };
    let expected = |found: &[(&str, bool)]| found.iter().map(|&(name, takes)| (name.to_owned(), takes)).collect::<Vec<_>>();
    // By hand: `a` feeds `first`, `b` and, through it, `second`; `s` and `c` are inside one; `inner` is seen only inside `second`.
    assert_eq!(says("a.x"), expected(&[("first", false), ("second", false)]));
    assert_eq!(says("b.x"), expected(&[("first", true), ("second", false)]));
    assert_eq!(says("y.b"), expected(&[("first", true), ("second", true)]));
    assert_eq!(says("s.b"), expected(&[("first", false), ("second", false)]));
    assert_eq!(says("c.b"), expected(&[("first", true), ("inner", true), ("second", false)]));
    assert_eq!(says("output y"), expected(&[("first", true), ("second", true)]));
    for name in ["a.x", "b.x", "y.b", "s.b", "c.b"] {
        let verdicts = wiring(&drawing, of(name));
        for exit in exits(&drawing, of(name)) {
            let there =
                drawing.ports.iter().position(|port| port.placed == Some(exit.structure) && !port.input && !port.frame && !port.name.is_empty());
            let takes = matches!(verdicts[there.unwrap()], Some(Verdict::Takes { .. }));
            assert_eq!(takes, exit.refusal.is_none(), "{name}, {}", drawing.placed[exit.structure].name);
        }
    }
    let after = drawing.ports.iter().position(|port| port.order).expect("an `after:`");
    let output = drawing.ports.iter().position(|port| !port.input && port.name == "first").unwrap();
    assert!(exits(&drawing, after).is_empty() && exits(&drawing, output).is_empty());
}
