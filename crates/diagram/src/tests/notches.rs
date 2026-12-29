//! The notches that `layout` places, `input total.k at 48` (spec 11, notation 5): each at the height written, from the top of its structure,
//! the others around it, and the terminal inside hollow when nothing reads the value there. Each expected height is that of the entry, or a
//! place (24) from another one, by the rule of notation 5.

use super::drawing_seen;
use crate::{Drawing, Port, Shape, ViewState};

/// A loop that reads `limit` and not `step`; what follows `layout {` is of each test.
const RAMP: &str = "labcraft 1

use core

fn main(limit: f64, step: f64) -> (volts: f64) {
    volts = loop carry v = 0.0 {
        v2 = core.add(v, 0.1)
        done = core.ge(v2, limit)
        next v = v2
        until done
    }
}
";

/// A `match` whose arms read `level` and not `gain`.
const CHOOSE: &str = "labcraft 1

use core

fn main(high: bool, level: f64, gain: f64) -> (volts: f64) {
    volts = match high {
        true => {
            y = core.mul(level, 2.0)
            yield y
        }
        false => yield level
    }
}
";

fn drawn(program: &str, entries: &str, tabs: bool) -> Drawing {
    let layout = if entries.is_empty() { String::new() } else { format!("\nlayout {{\n    {entries}\n}}\n") };
    drawing_seen(&[("main.lcf", &format!("{program}{layout}"))], &["LC5026"], &ViewState { tabs, ..ViewState::default() })
}

/// The one structure of the function, by its place among the nodes drawn.
fn structure(drawing: &Drawing) -> usize {
    drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap()
}

/// The entries of `value` on the left edge of the structure, seen from outside.
fn entries<'d>(drawing: &'d Drawing, value: &str) -> Vec<&'d Port> {
    let at = structure(drawing);
    drawing.ports.iter().filter(|port| port.placed == Some(at) && port.input && !port.frame && port.caption == value).collect()
}

/// How far below the origin of the structure `value` enters.
fn height(drawing: &Drawing, value: &str) -> i64 {
    let [port] = entries(drawing, value)[..] else { panic!("one entry of {value}") };
    let placed = &drawing.placed[structure(drawing)];
    port.y - placed.y - placed.over
}

/// Whether the terminal inside of the square of `value` is hollow: the circle 16 to the right of its terminal outside.
fn hollow(drawing: &Drawing, value: &str) -> bool {
    let [port] = entries(drawing, value)[..] else { panic!("one entry of {value}") };
    let at = (port.x + 1600, port.y);
    let shapes = drawing.groups.iter().flat_map(|group| &group.shapes);
    let mut circles = shapes.filter_map(|shape| match shape {
        Shape::Circle { x, y, paint, .. } if (*x, *y) == at => Some(paint.stroke.is_some()),
        _ => None,
    });
    circles.next().unwrap_or_else(|| panic!("no terminal inside for {value}"))
}

#[test]
fn a_notch_that_nothing_reads_is_drawn_with_its_wire_and_a_hollow_terminal() {
    for (program, value, at) in [(RAMP, "step", 128), (CHOOSE, "gain", 120)] {
        assert!(entries(&drawn(program, "", true), value).is_empty(), "{value}: nothing enters without an entry");
        let drawing = drawn(program, &format!("input volts.{value} at {at}"), true);
        assert_eq!(height(&drawing, value), at * 100, "{value}");
        assert!(hollow(&drawing, value), "{value}");
        let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value);
        assert_eq!(wire.expect("its wire outside").readers.len(), 1, "{value}");
    }
    // One that something reads is full, whether or not the entry places it.
    assert!(!hollow(&drawn(RAMP, "", true), "limit"));
    assert!(!hollow(&drawn(RAMP, "input volts.limit at 128", true), "limit"));
}

/// The nodes stay where they are: the entry of a notch that a loop or a `match` has room for moves no other thing of the drawing.
#[test]
fn a_notch_moves_no_node() {
    for (program, entry) in [(RAMP, "input volts.limit at 128"), (CHOOSE, "input volts.level at 120")] {
        let places = |drawing: &Drawing| drawing.placed.iter().map(|placed| (placed.key.clone(), placed.x, placed.y)).collect::<Vec<_>>();
        assert_eq!(places(&drawn(program, entry, true)), places(&drawn(program, "", true)), "{entry}");
    }
}

/// `step` at the height of `limit`: `limit`, which has no entry, goes a place below it.
#[test]
fn the_other_notches_make_room_for_one_that_is_placed() {
    let at = height(&drawn(RAMP, "", true), "limit") / 100;
    let drawing = drawn(RAMP, &format!("input volts.step at {at}"), true);
    assert_eq!(height(&drawing, "step"), at * 100);
    assert_eq!(height(&drawing, "limit"), (at + 24) * 100);
    let at = height(&drawn(CHOOSE, "", true), "level") / 100;
    let drawing = drawn(CHOOSE, &format!("input volts.gain at {at}"), true);
    assert_eq!(height(&drawing, "gain"), at * 100);
    assert_eq!(height(&drawing, "level"), (at + 24) * 100);
}

/// The two squares of a carry stay at one height when a notch takes that of the left one.
#[test]
fn a_carry_pushed_by_a_notch_stays_at_one_height() {
    let at = height(&drawn(RAMP, "", true), "v") / 100;
    let drawing = drawn(RAMP, &format!("input volts.step at {at}"), true);
    assert_eq!(height(&drawing, "v"), (at + 24) * 100);
    let output = drawing.ports.iter().find(|port| port.placed == Some(structure(&drawing)) && !port.input && !port.frame).unwrap();
    assert_eq!(output.y, entries(&drawing, "v")[0].y);
}

/// The frame holds a notch placed below what it holds, with a margin of half a place and 16.
#[test]
fn the_frame_holds_a_notch_placed_low() {
    for (program, value) in [(RAMP, "step"), (CHOOSE, "gain")] {
        let drawing = drawn(program, &format!("input volts.{value} at 400"), true);
        let placed = &drawing.placed[structure(&drawing)];
        assert_eq!(height(&drawing, value), 40_000);
        assert!(placed.height - placed.over >= 41_600, "{value}: {}", placed.height);
    }
}

/// Unfolded, as an export draws it, the arms have other heights: the placement chooses, a place below the entry above it (Q6 of #786).
#[test]
fn unfolded_the_placement_chooses_the_height() {
    let drawing = drawn(CHOOSE, "input volts.gain at 120", false);
    assert_eq!(height(&drawing, "gain"), height(&drawing, "level") + 2400);
    let read = drawn(CHOOSE, "input volts.level at 120", false);
    assert_eq!(height(&read, "level"), height(&drawn(CHOOSE, "", false), "level"));
}

/// The value of the selector enters by the selector, but for an entry, which gives it a square of its own.
#[test]
fn an_entry_gives_the_value_of_a_selector_its_own_notch() {
    let reads = CHOOSE.replace("core.mul(level, 2.0)", "core.select(high, level, 2.0)");
    let squares = |drawing: &Drawing| {
        let at = structure(drawing);
        let into = drawing.ports.iter().filter(|port| port.placed == Some(at) && port.input && !port.frame);
        into.map(|port| port.caption.clone()).filter(|caption| caption == "high").count()
    };
    let without = squares(&drawn(&reads, "", true));
    let drawing = drawn(&reads, "input volts.high at 128", true);
    assert_eq!(squares(&drawing), without + 1);
    let lowest = entries(&drawing, "high").into_iter().map(|port| port.y).max().unwrap();
    let placed = &drawing.placed[structure(&drawing)];
    assert_eq!(lowest - placed.y - placed.over, 12_800);
}

/// The entry of a structure in a loop has the value enter the loop too, by a notch that is read: full.
#[test]
fn a_notch_inside_has_its_value_enter_the_structures_around() {
    let nested = "labcraft 1

use core

fn main(xs: [f64], k: f64) -> (total: f64) {
    total = for x in xs, carry sum = 0.0 {
        #calib: _ = for i in 0..3 {
            _ = core.add(i, 1)
        }
        next sum = core.add(sum, x)
    }
}
";
    for places in ["input #calib.k at 56", "input #calib.k at 56\n    input total.k at 200"] {
        let drawing = drawn(nested, places, true);
        let [outer] = entries(&drawing, "k")[..] else { panic!("one entry of k") };
        assert_eq!(outer.placed, Some(structure(&drawing)));
        assert!(!hollow(&drawing, "k"), "{places}");
    }
}

/// `total` stands before `zeta` in the order of the lines, which does not count the wire that the entry adds: its structure is right of it.
#[test]
fn the_wire_to_a_notch_goes_from_left_to_right() {
    let program = "labcraft 1

use core

fn main(xs: [f64], k: f64) -> (sum: f64) {
    held = core.abs(k)
    total = for x in xs {
        last x
    }
    zeta = core.neg(held)
    sum = core.add(total, zeta)
}
";
    let drawing = drawn(program, "input total.zeta at 48", true);
    let of = |name: &str| drawing.placed.iter().find(|placed| placed.key.contains(name)).unwrap();
    let (zeta, total) = (of("zeta"), of("total"));
    assert!(zeta.x + zeta.width < total.x, "{} {} {}", zeta.x, zeta.width, total.x);
}

/// The order of the lines of `layout`, which `fmt` sets, moves nothing.
#[test]
fn the_order_of_the_entries_moves_nothing() {
    let program = CHOOSE.replace("gain: f64)", "gain: f64, zero: f64)");
    for tabs in [false, true] {
        let one = drawn(&program, "input volts.gain at 200\n    input volts.zero at 240", tabs);
        let other = drawn(&program, "input volts.zero at 240\n    input volts.gain at 200", tabs);
        assert_eq!(["gain", "zero"].map(|value| height(&one, value)), ["gain", "zero"].map(|value| height(&other, value)));
    }
}
