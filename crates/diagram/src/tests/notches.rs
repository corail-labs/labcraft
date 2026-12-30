//! The notches that `layout` places, `input total.k at 48` (spec 11, notation 5): each at the height written, from the top of its structure,
//! the others around it, and the terminal inside hollow when nothing reads the value there. Each expected height is that of the entry, or a
//! place (24) from another one, by the rule of notation 5.

use super::drawing_seen;
use crate::{Drawing, Port, Shape, ViewState, beside_a_notch, entrances, preview_notch};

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

/// A loop beside a chain of nodes, one placed by the file: `gain` enters it to two readers, and `lift` goes past it.
const BESIDE: &str = "labcraft 1

use core

fn main(xs: [f64], x: f64) -> (all: [f64], low: f64) {
    gain = core.abs(x)
    lift = core.neg(gain)
    all = for v in xs {
        a = core.mul(v, gain)
        b = core.add(a, gain)
        c = core.sub(b, lift)
        collect c
    }
    low = core.add(gain, lift)
}
";

/// Slides the notch of `value` by `by`: what the preview draws is what the drawing after the drop draws, the entry written by hand, when the
/// drop moves nothing else (checked). Of a wire its routes, and of the structure every shape, in any order. The groups drawn otherwise.
fn holds_after_the_drop(program: &str, value: &str, by: i64) -> usize {
    let before = drawn(program, "", true);
    let at = structure(&before);
    let notch = before.ports.iter().position(|port| std::ptr::eq(port, entries(&before, value)[0])).unwrap();
    let name = &before.placed[at].name;
    let to = height(&before, value) / 100 + by;
    let entry = format!("input {name}.{value} at {to}");
    let (head, layout) = program.split_once("\nlayout {\n    ").map_or((program, String::new()), |(head, rest)| {
        let rest = rest.trim_end().trim_end_matches('}').trim_end();
        (head, format!("\n    {rest}"))
    });
    let after = drawn(head, &format!("{entry}{layout}"), true);
    let places = |drawing: &Drawing| drawing.placed.iter().map(|placed| (placed.x, placed.y, placed.width, placed.height)).collect::<Vec<_>>();
    assert_eq!(places(&before), places(&after), "{value} by {by}: the drop moved a node");
    let square = before.ports[notch].square;
    let stays = |(was, now): (&Port, &Port)| was.square == square || (was.x, was.y) == (now.x, now.y);
    assert!(before.ports.iter().zip(&after.ports).all(stays), "{value} by {by}: the drop moved another square");
    let preview = preview_notch(&before, notch, by * 100);
    assert_eq!(before.groups.len(), after.groups.len());
    for (index, (was, now)) in before.groups.iter().zip(&after.groups).enumerate() {
        let previewed = preview.iter().find(|(group, _)| *group == index).map_or(&was.shapes, |(_, shapes)| shapes);
        let compared = |shapes: &[Shape]| {
            let route = |shape: &&Shape| was.wire.is_none() || matches!(shape, Shape::Wire { .. } | Shape::Circle { radius: 300, .. });
            let mut shapes: Vec<String> = shapes.iter().filter(route).map(|shape| format!("{shape:?}")).collect();
            shapes.sort();
            shapes
        };
        let what = was.wire.as_ref().map_or("the structure", |wire| wire.value.as_str());
        assert_eq!(compared(previewed), compared(&now.shapes), "{value} by {by}: {what}, group {index}");
    }
    preview.len()
}

/// The routes, the square, its name and in tabs its wires to the arms: nothing changes shape at the drop. A body that the file places a node in
/// routes otherwise than one that it does not. The terminals of the function, which go to the height of what they feed, are placed.
#[test]
fn a_notch_that_slides_is_drawn_as_after_the_drop() {
    let with = |program: &str, layout: &str| format!("{program}\nlayout {{\n    {layout}\n}}\n");
    let ramp = with(RAMP, "input limit at 120\n    input step at 200");
    let choose = with(CHOOSE, "input high at 40\n    input level at 120\n    input gain at 200");
    let around = with(BESIDE, "node low at (400, 320)");
    let inside = with(BESIDE, "node a at (120, 96)\n    node low at (400, 320)");
    for (program, value, moves) in [
        (ramp.as_str(), "limit", vec![8, 16, 24]),
        (BESIDE, "gain", vec![-24, -16, -8]),
        (BESIDE, "lift", vec![-48]),
        (around.as_str(), "gain", vec![-24, -16, -8]),
        (inside.as_str(), "gain", vec![-24, -16, -8]),
        (choose.as_str(), "level", vec![-24, -8, 8, 16]),
    ] {
        for by in moves {
            // At least the wire outside, the square, and the wire inside or the margins of an arm.
            assert!(holds_after_the_drop(program, value, by) >= 3, "{value} by {by}");
        }
    }
    let drawing = drawn(BESIDE, "", true);
    let notch = drawing.ports.iter().position(|port| std::ptr::eq(port, entries(&drawing, "gain")[0])).unwrap();
    assert!(preview_notch(&drawing, notch, 0).is_empty(), "a move by nothing draws nothing otherwise");
}

/// A body past the budget of the preview keeps no routing: the wires of the notch go square to where it is, and the square follows.
#[test]
fn past_the_budget_the_wires_of_the_notch_go_square() {
    let mut drawing = drawn(BESIDE, "", true);
    drawing.routing.iter_mut().for_each(|routing| *routing = Default::default());
    let port = entries(&drawing, "gain")[0].clone();
    let notch = drawing.ports.iter().position(|found| *found == port).unwrap();
    let preview = preview_notch(&drawing, notch, 2_400);
    let ends = |at: (i64, i64)| {
        let shapes = preview.iter().flat_map(|(_, shapes)| shapes);
        shapes.filter(|shape| matches!(shape, Shape::Wire { points, .. } if points.first() == Some(&at) || points.last() == Some(&at))).count()
    };
    assert_eq!((ends((port.x, port.y + 2_400)), ends((port.x + 1_600, port.y + 2_400))), (1, 2));
    assert_eq!((ends((port.x, port.y)), ends((port.x + 1_600, port.y))), (0, 0));
}

/// The terminal outside of a notch says whether an entry gives its height, and where the others of its edge are: here the clause and `lift`.
#[test]
fn a_notch_knows_its_entry_and_its_neighbours() {
    let fixed = |drawing: &Drawing| drawing.ports.iter().filter(|port| port.fixed).map(|port| port.caption.clone()).collect::<Vec<_>>();
    assert!(fixed(&drawn(BESIDE, "", true)).is_empty());
    let drawing = drawn(BESIDE, "input all.gain at 200", true);
    assert_eq!(fixed(&drawing), ["gain"]);
    let notch = drawing.ports.iter().position(|port| port.fixed).unwrap();
    let node = &drawing.placed[structure(&drawing)];
    let (edge, mut others) = beside_a_notch(&drawing, notch).unwrap();
    others.sort_unstable();
    others.dedup();
    let mut expected = vec![entries(&drawing, "lift")[0].y, entries(&drawing, "v")[0].y];
    expected.sort_unstable();
    assert_eq!((edge.0, edge.2, others), (node.x, node.y + node.height, expected));
    // Unfolded, the entry gives no height (notation 5.2).
    assert!(fixed(&drawn(CHOOSE, "input volts.level at 120", false)).is_empty());
    assert_eq!(fixed(&drawn(CHOOSE, "input volts.level at 120", true)), ["level"]);
}

/// Two squares that the file writes at one height are two: each is beside the other.
#[test]
fn two_notches_at_one_height_are_beside_each_other() {
    let drawing = drawn(BESIDE, "input all.gain at 200\n    input all.lift at 200", true);
    for value in ["gain", "lift"] {
        let port = entries(&drawing, value)[0];
        let notch = drawing.ports.iter().position(|found| std::ptr::eq(found, port)).unwrap();
        assert!(beside_a_notch(&drawing, notch).unwrap().1.contains(&port.y), "{value}");
    }
}

/// The terminals of an `events` go down from the middle of its header, a place apart (notation 5.3): the third, 60 from the top, is under the
/// tabs, whose edge starts at 48, and takes its height there, for a notch that slides as for a value brought in.
#[test]
fn a_source_under_the_tabs_takes_its_height() {
    let program = "labcraft 1

use core

fn main(a: notifier<bool>, b: notifier<bool>, c: notifier<bool>, x: f64) -> (y: f64) {
    gain = core.abs(x)
    y = events {
        a => yield 1.0
        b => yield 2.0
        c => yield gain
    }
}
";
    let drawing = drawn(program, "", true);
    let node = &drawing.placed[structure(&drawing)];
    let third = entries(&drawing, "c")[0].y;
    assert_eq!(third - node.y, 6_000);
    let notch = drawing.ports.iter().position(|port| std::ptr::eq(port, entries(&drawing, "gain")[0])).unwrap();
    assert!(beside_a_notch(&drawing, notch).unwrap().1.contains(&third));
    let source = drawing.ports.iter().position(|port| !port.input && port.name == "x" && port.frame).unwrap();
    let found = entrances(&drawing, source).into_iter().next().expect("the structure");
    assert!(found.taken.contains(&third), "{:?}", found.taken);
}

/// The file can write two squares 8 apart: the one that slides leaves the other, its square and its name, where it is.
#[test]
fn a_square_near_another_slides_alone() {
    let drawing = drawn(BESIDE, "input all.gain at 200\n    input all.lift at 208", true);
    let of = |value: &str| entries(&drawing, value)[0];
    let notch = drawing.ports.iter().position(|port| std::ptr::eq(port, of("gain"))).unwrap();
    let preview = preview_notch(&drawing, notch, -4_800);
    let name = |shapes: &[Shape], value: &str| {
        let mut texts = shapes.iter().filter_map(|shape| match shape {
            Shape::Text { y, runs, .. } if format!("{runs:?}").contains(&format!("\"{value}\"")) => Some(*y),
            _ => None,
        });
        texts.next()
    };
    let (index, shapes) = preview.iter().find(|(_, shapes)| name(shapes, "gain").is_some() && name(shapes, "lift").is_some()).expect("the squares");
    let before = &drawing.groups[*index].shapes;
    assert_eq!(name(shapes, "gain"), name(before, "gain").map(|y| y - 4_800));
    assert_eq!(name(shapes, "lift"), name(before, "lift"));
}
