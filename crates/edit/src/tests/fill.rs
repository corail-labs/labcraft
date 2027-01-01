//! A wire to a hole on a line of its own, `b = ?` (commands.md 6.7 and 9.1): its readers read the value of the wire, and the line goes. Every
//! expected text is written by hand, from those sections and the canonical order of spec 5.2.

use super::{FILE, connect, constant, delete, gives, refused, text};
use crate::{EditError, Op, Within};

/// A loop that reads the hole `b`, and what `layout` says of it.
fn scale(hole: &str, name: &str, layout: &str) -> String {
    format!(
        "use core\n\nfn f(readings: [f64], x: f64, s: Signal) -> (scaled: [f64]) {{\n{hole}    scaled = for r in readings {{\n        y = core.mul(r, {name})\n        collect y\n    }}\n}}\n{layout}"
    )
}

const HOLE: &str = "    b = ?\n";

#[test]
fn the_readers_of_the_hole_read_the_value_and_the_line_goes() {
    gives(&scale(HOLE, "b", ""), connect("x", "b"), &scale("", "x", ""));
    // By its place, as any node (9.2): the header takes six lines.
    gives(&scale(HOLE, "b", ""), connect("x", "@6"), &scale("", "x", ""));
    gives(&scale("    #h: b = ?\n", "b", ""), connect("x", "#h"), &scale("", "x", ""));
}

#[test]
fn the_wires_keep_their_routes_and_the_notch_its_height() {
    let layout =
        |name: &str, node: &str| format!("\nlayout {{\n    input scaled.{name} at 88\n{node}    wire {name} -> scaled.{name} via (120, 80)\n}}\n");
    gives(&scale(HOLE, "b", &layout("b", "    node b at (40, 80)\n")), connect("x", "b"), &scale("", "x", &layout("x", "")));
}

/// Spec 11: a structure has one notch for a value, so the height that the value has there already is the one that stays.
#[test]
fn a_value_that_enters_the_structure_already_keeps_its_own_height() {
    let program = |hole: &str, name: &str, entries: &str| {
        format!(
            "use core\n\nfn f(readings: [f64], x: f64) -> (scaled: [f64]) {{\n{hole}    scaled = for r in readings {{\n        y = core.mul(r, {name})\n        z = core.add(y, x)\n        collect z\n    }}\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    gives(
        &program(HOLE, "b", "    input scaled.b at 88\n    input scaled.x at 48\n"),
        connect("x", "b"),
        &program("", "x", "    input scaled.x at 48\n"),
    );
}

#[test]
fn a_hole_read_in_several_places_gives_its_value_to_each() {
    let program = |hole: &str, name: &str| {
        format!(
            "use core\n\nfn f(readings: [f64], x: f64) -> (scaled: [f64], low: f64, k: [f64]) {{\n{hole}    low = core.add({name}, {name})\n    scaled = for r in readings {{\n        y = core.mul(r, {name})\n        collect y\n    }}\n    k = [1.0, {name}]\n}}\n\nlayout {{\n    input scaled.{name} at 88\n}}\n"
        )
    };
    gives(&program(HOLE, "b"), connect("x", "b"), &program("", "x"));
}

#[test]
fn a_hole_read_two_structures_deep_keeps_both_heights_and_routes() {
    let program = |hole: &str, name: &str| {
        format!(
            "use core\n\nfn f(rows: [[f64]], x: f64) -> (all: [[f64]]) {{\n{hole}    all = for row in rows {{\n        one = for r in row {{\n            y = core.mul(r, {name})\n            collect y\n        }}\n        collect one\n    }}\n}}\n\nlayout {{\n    input all.{name} at 88\n    input one.{name} at 56\n    wire {name} -> all.{name} via (8, 88)\n    wire {name} -> one.{name} via (16, 56)\n}}\n"
        )
    };
    gives(&program(HOLE, "b"), connect("x", "b"), &program("", "x"));
}

#[test]
fn a_field_goes_to_what_takes_one() {
    gives(&scale(HOLE, "b", ""), connect("s.volts", "b"), &scale("", "s.volts", ""));
    let collected = "fn f(readings: [f64], s: Signal) -> (all: [f64]) {\n    b = ?\n    all = for r in readings {\n        collect b\n    }\n}\n";
    assert_eq!(refused(collected, connect("s.volts", "b"), "params.invalid").parameter, Some("from"));
}

/// Spec 5.2: a line with its comments; those of a line that goes are kept, before the line that read it.
#[test]
fn the_comments_of_the_hole_go_to_its_reader() {
    let before = scale("    // The gain of the bench\n    b = ? // to wire\n", "b", "");
    let after = scale("    // The gain of the bench\n    // to wire\n", "x", "");
    gives(&before, connect("x", "b"), &after);
}

#[test]
fn a_hole_in_an_arm_is_filled_there() {
    let program = |hole: &str, name: &str| {
        format!(
            "use core\n\nfn f(c: bool, x: f64) -> (y: f64) {{\n    y = match c {{\n        true => {{\n{hole}            a = core.abs({name})\n            yield a\n        }}\n        false => yield 1.0\n    }}\n}}\n"
        )
    };
    gives(&program("            b = ?\n", "b"), connect("x", "b"), &program("", "x"));
}

/// R-3: the arm binds a value of the same name, which its nodes would read in place of the one of the wire.
#[test]
fn a_value_that_an_arm_hides_is_refused() {
    let before = "use core\n\nfn f(c: bool, x: f64) -> (y: f64) {\n    b = ?\n    y = match c {\n        true => {\n            x = core.abs(1.0)\n            a = core.add(x, b)\n            yield a\n        }\n        false => yield 1.0\n    }\n}\n";
    assert_eq!(refused(before, connect("x", "b"), "wire.out_of_scope").parameter, Some("from"));
}

#[test]
fn a_value_made_from_the_hole_closes_a_cycle() {
    let before = "use core\n\nfn f() -> (y: f64) {\n    b = ?\n    a = core.abs(b)\n    y = core.abs(a)\n}\n";
    for from in ["a", "b"] {
        assert_eq!(refused(before, connect(from, "b"), "wire.cycle").parameter, Some("to"), "{from}");
    }
}

#[test]
fn a_hole_that_nothing_reads_takes_no_wire() {
    let before = "fn f(x: f64) -> () {\n    b = ?\n}\n";
    assert_eq!(refused(before, connect("x", "b"), "params.invalid").parameter, Some("to"));
}

/// 9.2, "Names that fail": the output of a loop names its `collect` as `b` names the hole, so each goes by its line.
#[test]
fn a_hole_and_the_collect_of_one_name_go_by_their_lines() {
    let program = |hole: &str, name: &str| {
        format!(
            "use array\nuse core\n\nfn f(c: bool, xs: [f64], x: f64) -> (y: f64) {{\n    y = match c {{\n        true => {{\n{hole}            a = core.abs({name})\n            yield a\n        }}\n        false => {{\n            b = for v in xs {{\n                collect v\n            }}\n            a = array.sum(b)\n            yield a\n        }}\n    }}\n}}\n"
        )
    };
    let before = program("            b = ?\n", "b");
    // From `use array`: the hole is the 7th line, the `collect` the 13th.
    let first = text(&before).lines().position(|line| line == "use array").expect("a first line") + 1;
    let error = refused(&before, connect("x", "b"), "edit.ambiguous");
    assert_eq!(error.expected, [format!("@{}", first + 6), format!("@{}", first + 12)]);
    gives(&before, connect("x", &format!("@{}", first + 6)), &program("", "x"));
}

/// A constant with a value is no end of a wire: `constant.set` and `constant.inline` write it.
#[test]
fn a_constant_that_is_no_hole_takes_no_wire() {
    refused(&scale("    b = 2.0\n", "b", ""), connect("x", "b"), "edit.unknown");
    refused(&scale("    b = x\n", "b", ""), connect("x", "b"), "edit.unknown");
}

/// 6.7, "Out of an arm": the arm yields the value, as `d2` since the structure is its own line (N-14), the other arm a hole, and the hole reads it.
#[test]
fn a_value_of_an_arm_comes_out_to_the_hole() {
    let program = |hole: &str, outputs: &str, yields: [&str; 2], read: &str| {
        let [first, second] = yields;
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64, z: f64) {{\n{hole}    m{outputs} = match c {{\n        true => {{\n            d = core.add(x, 1)\n            yield {first}\n        }}\n        false => yield {second}\n    }}\n    y = core.abs({read})\n    z = core.abs(m)\n}}\n"
        )
    };
    gives(&program(HOLE, "", ["d", "x"], "b"), connect("d", "b"), &program("", ", d2", ["(d, d)", "(x, ?)"], "d2"));
}

/// 6.7: the line of a second name reads the value itself, and the arm goes on reading that line: its own `x` hides nothing from it (R-3).
#[test]
fn a_second_name_reads_the_value_where_its_line_is() {
    let program = |hole: &str, name: &str| {
        format!(
            "use core\n\nfn f(c: bool, x: f64) -> (y: f64) {{\n{hole}    k = {name}\n    y = match c {{\n        true => {{\n            x = core.abs(1.0)\n            a = core.add(x, k)\n            yield a\n        }}\n        false => yield 1.0\n    }}\n}}\n"
        )
    };
    gives(&program(HOLE, "b"), connect("x", "b"), &program("", "x"));
}

/// Spec 11: an entry brings the hole into a loop where nothing reads it. It takes a whole value, which does not come from that loop (spec 6.2).
#[test]
fn a_notch_that_nothing_reads_takes_a_whole_value_from_elsewhere() {
    let program = |hole: &str, name: &str| {
        format!(
            "use core\n\nfn f(xs: [f64], x: f64, s: Signal) -> (y: f64) {{\n{hole}    k = for v in xs {{\n        last v\n    }}\n    y = core.abs(k)\n}}\n\nlayout {{\n    input k.{name} at 88\n}}\n"
        )
    };
    let before = program(HOLE, "b");
    gives(&before, connect("x", "b"), &program("", "x"));
    let routed = |name: &str, hole: &str| program(hole, name).replace(" at 88\n", &format!(" at 88\n    wire {name} -> k.{name} via (120, 80)\n"));
    gives(&routed("b", HOLE), connect("x", "b"), &routed("x", ""));
    assert_eq!(refused(&before, connect("k", "b"), "wire.cycle").parameter, Some("to"));
    assert_eq!(refused(&before, connect("s.volts", "b"), "params.invalid").parameter, Some("from"));
}

/// The arguments of a call are not listed again for each one that reads the hole. This test guards against a timeout: with this many, a quadratic
/// cost takes minutes instead of seconds. It asserts no bound on the cost.
#[test]
fn a_hole_read_many_times_by_one_call_is_filled_in_linear_time() {
    let program = |hole: &str, name: &str| {
        let parts = vec![name; 100_000].join(", ");
        format!("use string\n\nfn f(x: string) -> (y: string) {{\n{hole}    y = string.concat({parts})\n}}\n")
    };
    gives(&program(HOLE, "b"), connect("x", "b"), &program("", "x"));
}

/// Spec 5.2: a value made by a later line goes before what reads it now.
#[test]
fn a_value_of_a_later_line_moves_before_its_reader() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    b = ?\n    y = core.abs(b)\n    w = core.mul(x, 2)\n    z = core.abs(w)\n}\n";
    let after = "use core\n\nfn f(x: f64) -> (y: f64, z: f64) {\n    w = core.mul(x, 2)\n    y = core.abs(w)\n    z = core.abs(w)\n}\n";
    gives(before, connect("w", "b"), after);
}

#[test]
fn an_open_wire_of_the_hole_starts_at_the_value() {
    let layout = |name: &str| format!("\nlayout {{\n    wire {name} -> ? via (40, 80) at (80, 80)\n}}\n");
    gives(&scale(HOLE, "b", &layout("b")), connect("x", "b"), &scale("", "x", &layout("x")));
}

/// An open wire is that of a value that one body binds (spec 11): the other `x` takes another name (N-14), and one wire is enough for one end
/// (`LC5007`). Nothing reads the hole here, and its comment stays, before the line that followed.
#[test]
fn an_open_wire_of_the_hole_becomes_the_only_one_of_its_end() {
    let program = |hole: &str, inner: &str, wires: &str| {
        format!(
            "use core\n\nfn f(c: bool, x: f64) -> (y: f64) {{\n{hole}    y = match c {{\n        true => {{\n            {inner} = core.abs(1.0)\n            yield {inner}\n        }}\n        false => yield 1.0\n    }}\n}}\n\nlayout {{\n{wires}}}\n"
        )
    };
    let hole = "    // The gain of the bench\n    b = ?\n";
    let routed = |name: &str| format!("    wire {name} -> ? via (40, 80) at (80, 80)\n");
    gives(&program(hole, "x", &routed("b")), connect("x", "b"), &program("    // The gain of the bench\n", "x2", &routed("x")));
    let both = format!("{}    wire x -> ? at (80, 80)\n", routed("b"));
    gives(&program(HOLE, "a", &both), connect("x", "b"), &program("", "a", &routed("x")));
}

/// The open wire is that of the input `b`, not of the hole of the same name in the arm, which nothing reads.
#[test]
fn an_open_wire_of_another_value_does_not_read_the_hole() {
    let before = "use core\n\nfn f(c: bool, b: f64, x: f64) -> (y: f64) {\n    y = match c {\n        true => {\n            b = ?\n            yield 1.0\n        }\n        false => yield 1.0\n    }\n}\n\nlayout {\n    wire b -> ? at (80, 80)\n}\n";
    assert_eq!(refused(before, connect("x", "@8"), "params.invalid").parameter, Some("to"));
}

#[test]
fn a_label_of_the_hole_leaves_what_waits_for_it() {
    let program = |hole: &str, name: &str, after: &str| {
        format!("use core\n\nfn f(x: f64) -> (y: f64, z: f64) {{\n{hole}    y = core.abs({name})\n    z = core.abs(x{after})\n}}\n")
    };
    gives(&program("    #h: b = ?\n", "b", ", after: #h"), connect("x", "b"), &program("", "x", ""));
}

fn named_hole(name: &str, within: Within) -> Op {
    Op::ConstantAdd { file: FILE.to_owned(), value: "?".to_owned(), at: None, name: Some(name.to_owned()), within }
}

/// Commands.md 9.1: `constant.add` writes a hole with a name, numbered like any other when it has none.
#[test]
fn constant_add_writes_a_hole() {
    let program = |hole: &str| format!("fn f(x: f64) -> (y: f64) {{\n{hole}    y = x\n}}\n");
    gives(&program(""), constant(" ? "), &program("    constant = ?\n"));
    gives(&program(""), named_hole("b", Within::default()), &program("    b = ?\n"));
    let EditError { parameter, .. } = refused(&program(""), named_hole("x", Within::default()), "name.taken");
    assert_eq!(parameter, Some("name"));
    gives(&program("    b = ?\n"), delete(&["b"]), &program(""));
}
