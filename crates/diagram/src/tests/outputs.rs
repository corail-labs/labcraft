//! The outputs that `layout` places on the right edge of a structure, `output scaled.latest at 152` (spec 11, notation 5): each at the height
//! written, from the top of its structure, the others around it in their order, and the error on the axis the lowest. Each expected height is
//! that of the entry, or a place (24) from another one, by the rule of notation 5.

use super::drawing_seen;
use crate::{Drawing, Port, ViewState};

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
