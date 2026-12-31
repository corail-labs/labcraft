//! The forms of #300: a wire out of a loop beside the reader, an output bound by the node of its name, the reads of an
//! input of the name of an output (R-2).

use super::{FILE, Table, connect, disconnect, gives, into, refused, text};
use crate::{Files, Judge, Op, Passage, Renamed, Through, apply};
use labcraft_types::Limits;

fn replace(from: &str, to: &str) -> Op {
    Op::WireConnect {
        file: FILE.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: None,
    }
}

/// Spec 11 and commands.md 6.7: a route without an input names the connection from the value to the node.
#[test]
fn replacing_the_last_read_removes_its_wire_route() {
    let body = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    p = core.abs(x)\n    y = p\n}\n";
    let before = format!("{body}\nlayout {{\n    wire x -> p via (10, 10)\n}}\n");
    gives(&before, replace("z", "p.x"), &body.replace("abs(x)", "abs(z)"));
    gives(&before, replace_with_constant("p.x"), &body.replace("abs(x)", "abs(1.0)"));
}

#[test]
fn replacing_one_of_two_reads_keeps_the_wire_route() {
    let before =
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    p = core.add(x, x)\n    y = p\n}\n\nlayout {\n    wire x -> p via (10, 10)\n}\n";
    gives(before, replace("z", "p.a"), &before.replace("add(x, x)", "add(z, x)"));
    gives(before, replace_with_constant("p.a"), &before.replace("add(x, x)", "add(1.0, x)"));
}

/// The parameter of kind unit is text, even when the value going into the node has the same name.
#[test]
fn replacing_a_value_named_like_the_written_unit_drops_its_route() {
    let body = "use core\n\nfn f(V: f64[V], other: f64[V]) -> (y: f64) {\n    p = core.unitless(V, [V])\n    y = p\n}\n";
    let before = format!("{body}\nlayout {{\n    wire V -> p via (10, 10)\n}}\n");
    gives(&before, replace("other", "p.x"), &body.replace("unitless(V,", "unitless(other,"));
}

/// A line `b = a` gives the wire another name (spec 5.1, 11), so its route can name either end of the chain.
#[test]
fn a_route_follows_the_reads_under_all_names_of_the_value() {
    let body = "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    a = x\n    b = a\n    p = core.add(x, b)\n    y = p\n}\n";
    let routed = |body: &str| format!("{body}\nlayout {{\n    wire a -> p via (10, 10)\n}}\n");
    let one = body.replace("add(x, b)", "add(z, b)");
    gives(&routed(body), replace("z", "p.a"), &routed(&one));
    gives(&routed(&one), replace_with_constant("p.b"), &one.replace("add(z, b)", "add(z, 1.0)"));
}

/// The same name in two arms can name one wire in layout if only one of the nodes reads its source.
#[test]
fn a_route_goes_with_the_last_read_among_same_named_nodes() {
    let body = "use core\n\nfn f(x: f64, z: f64, go: bool) -> (y: f64) {\n    y = match go {\n        true => {\n            p = core.abs(x)\n            yield p\n        }\n        false => {\n            p = core.abs(z)\n            yield p\n        }\n    }\n}\n";
    let routed = |body: &str| format!("{body}\nlayout {{\n    wire x -> p via (10, 10)\n}}\n");
    let set_first = || replace_with_constant("@8.x");
    gives(&routed(body), set_first(), &body.replace("abs(x)", "abs(1.0)"));
    let shared = body.replace("abs(z)", "abs(x)");
    gives(&routed(&shared), set_first(), &routed(&shared.replacen("abs(x)", "abs(1.0)", 1)));
}

#[test]
fn replacing_an_array_drops_the_routes_of_each_value_it_read() {
    let body = "fn f(x: f64, z: f64, row: [f64]) -> (y: [[f64]]) {\n    p = [[x, z]]\n    y = p\n}\n";
    let before = format!("{body}\nlayout {{\n    wire x -> p via (10, 10)\n    wire z -> p via (20, 20)\n}}\n");
    gives(&before, replace("row", "p.0"), &body.replace("[[x, z]]", "[row]"));
}

/// Commands.md 6.7 and spec 11 (#1388): replacing a `next` bound by a labelled node drops its `wire` entry,
/// and the `layout` section when it holds nothing else. An already-wrong entry stays, and an entry whose
/// label still reaches the loop by another `next` stays.
#[test]
fn replacing_a_bound_next_removes_its_wire_route() {
    let before = "use core\n\nfn f(x: f64, z: f64, vs: [f64]) -> (y: f64) {\n    total = for v in vs, carry sum = z {\n        #inc: next sum = core.add(sum, v)\n    }\n    y = total\n}\n\nlayout {\n    wire #inc -> total via (10, 10)\n}\n";
    let with_constant = "use core\n\nfn f(x: f64, z: f64, vs: [f64]) -> (y: f64) {\n    total = for v in vs, carry sum = z {\n        #inc: _ = core.add(sum, v)\n        next sum = 1.0\n    }\n    y = total\n}\n";
    let with_wire = "use core\n\nfn f(x: f64, z: f64, vs: [f64]) -> (y: f64) {\n    total = for v in vs, carry sum = z {\n        #inc: _ = core.add(sum, v)\n        next sum = v\n    }\n    y = total\n}\n";
    gives(before, replace_with_constant("total.next.sum"), with_constant);
    gives(before, replace("v", "total.next.sum"), with_wire);

    let named = before.replace("wire #inc -> total via (10, 10)", "wire #inc -> total.sum via (10, 10)");
    gives(&named, replace_with_constant("total.next.sum"), with_constant);
    gives(&named, replace("v", "total.next.sum"), with_wire);

    // An entry that was already wrong before the command stays as it is.
    let stale = "use core\n\nfn f(x: f64, z: f64, vs: [f64]) -> (y: f64) {\n    total = for v in vs, carry sum = z {\n        #inc: next sum = core.add(sum, v)\n        #other: _ = core.abs(v)\n    }\n    y = total\n}\n\nlayout {\n    wire #inc -> total via (10, 10)\n    wire #other -> total via (20, 20)\n}\n";
    let stale_after = "use core\n\nfn f(x: f64, z: f64, vs: [f64]) -> (y: f64) {\n    total = for v in vs, carry sum = z {\n        #inc: _ = core.add(sum, v)\n        #other: _ = core.abs(v)\n        next sum = 1.0\n    }\n    y = total\n}\n\nlayout {\n    wire #other -> total via (20, 20)\n}\n";
    gives(stale, replace_with_constant("total.next.sum"), stale_after);

    // A label that still reaches the loop by another `next` keeps its unnamed entry.
    let two_carries = "use core\n\nfn f(z: f64, vs: [f64]) -> (y: f64, q: f64) {\n    y, q = for v in vs, carry sum = z, carry other = z {\n        #step: next sum, next other = pair(sum, v)\n    }\n}\n\nlayout {\n    wire #step -> y via (10, 10)\n}\n";
    let two_after = "use core\n\nfn f(z: f64, vs: [f64]) -> (y: f64, q: f64) {\n    y, q = for v in vs, carry sum = z, carry other = z {\n        #step: _, next other = pair(sum, v)\n        next sum = 1.0\n    }\n}\n\nlayout {\n    wire #step -> y via (10, 10)\n}\n";
    gives(two_carries, replace_with_constant("y.next.sum"), two_after);
}

fn replace_with_constant(to: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: "1.0".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    }
}

/// Commands.md 6.7: a value inside a loop beside the structure of the reader is inside a loop (`through` takes it out),
/// not "of another arm"; taken out, it feeds the `match` that the loop reads, a cycle.
#[test]
fn a_value_of_a_loop_beside_the_reader_is_inside_a_loop() {
    let before = "use core\n\nfn f(c: bool, x: f64) -> (y: [f64]) {\n    n = match c {\n        true => yield x\n        false => {\n            m = core.abs(x)\n            yield m\n        }\n    }\n    y = for v in [1.0, 2.0] {\n        w = core.add(v, n)\n        collect w\n    }\n}\n";
    let error = refused(before, connect("w", "m.x"), "wire.out_of_scope");
    assert!(error.message.contains("inside a loop"), "{error:?}");
    let through = Op::WireConnect {
        file: FILE.to_owned(),
        from: "w".to_owned(),
        to: "m.x".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        through: Some(Through::All(Passage::Collect)),
    };
    refused(before, through, "wire.cycle");
}

/// Commands.md 6.7, `wire.occupied`: the node that binds an output gives it already; only `replace` passes, and then the
/// wire is there and nothing changes.
#[test]
fn an_output_given_by_its_node_is_occupied() {
    let before = "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, err: error) {\n    s, err = visa.open(r, err: err)\n}\n";
    refused(before, connect("s.err", "output err"), "wire.occupied");
    let before = text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let again = apply(&files, &replace("s.err", "output err"), &super::Table, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(again.texts.is_empty(), "{:?}", again.texts);
}

/// Under R-2 and spec 5.1, `err = err` binds the output to the input without making a node.
#[test]
fn wiring_the_input_to_its_occupied_output_requires_replace() {
    let before = "fn f(err: error, other: error) -> (err: error) {\n    err = other\n}\n";
    let after = "fn f(err: error, other: error) -> (err: error) {\n    err = err\n}\n";
    refused(before, connect("err", "output err"), "wire.occupied");
    gives(before, replace("err", "output err"), after);

    refused(after, connect("err", "output err"), "wire.occupied");
    let after = text(after);
    let mut files = Files::new();
    files.insert(FILE, &after);
    let again = apply(&files, &replace("err", "output err"), &super::Table, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(again.texts.is_empty(), "{:?}", again.texts);
}

/// Under R-2 and commands.md 6.7, the input is assigned to its unbound output.
#[test]
fn wiring_the_input_to_its_own_output_fills_an_unbound_terminal() {
    gives("fn f(err: error) -> (err: error) {}\n", connect("err", "output err"), "fn f(err: error) -> (err: error) {\n    err = err\n}\n");
}

/// Replacing an output binding reports the old node's new name (commands.md 6.7, notation 2.4).
#[test]
fn wiring_the_input_to_its_own_output_keeps_the_previous_node() {
    let before = "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, err: error) {\n    s, err = visa.open(r, err: err)\n}\n";
    refused(before, connect("err", "output err"), "wire.occupied");
    let edited = gives(
        before,
        replace("err", "output err"),
        "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, err: error) {\n    s, err2 = visa.open(r, err: err)\n    err = err\n}\n",
    );
    assert_eq!(edited.renamed, [Renamed { file: FILE.to_owned(), from: "err".to_owned(), to: "err2".to_owned() }]);
}

/// R-2: reading `err` reads the input. Another value wired to the output `err`, which a node binds, gives that node back
/// the name that inserting it would have given; the reads of the input `err` stay as they are.
#[test]
fn a_node_that_gives_the_output_back_leaves_the_reads_of_the_input() {
    let before = "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, t: visa.Session, err: error) {\n    s, e1 = visa.open(r, err: err)\n    t, err = visa.open(r, err: e1)\n}\n";
    let edited = gives(
        before,
        replace("e1", "output err"),
        "use visa\n\nfn f(r: string, err: error = none) -> (s: visa.Session, t: visa.Session, err: error) {\n    s, e1 = visa.open(r, err: err)\n    t, err2 = visa.open(r, err: e1)\n    err = e1\n}\n",
    );
    assert!(edited.renamed.iter().any(|renamed| renamed.from == "err" && renamed.to == "err2"), "{:?}", edited.renamed);
}

// An element parameter (spec 10.1): its argument is the name of an element, which the text writes.

const ELEMENT_CALL: &str = "fn f(x: i32) -> (reads: i32) {\n    reads = wait_for(stop: halt, n: x)\n}\n\npanel {\n    control halt: button\n}\n";
const ELEMENT_UNPASSED: &str = "fn f(x: i32) -> (reads: i32) {\n    reads = wait_for(n: x)\n}\n";

#[test]
fn no_wire_and_no_constant_gives_an_element_parameter() {
    for before in [ELEMENT_CALL, ELEMENT_UNPASSED] {
        // The argument is written, or is a place still to fill.
        let error = refused(before, connect("x", "reads.stop"), "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
        assert_eq!(error.parameter, Some("to"));
        let constant = Op::InputSetConstant {
            file: FILE.to_owned(),
            to: "reads.stop".to_owned(),
            value: "true".to_owned(),
            replace: true,
            accept_mismatch: false,
            arm: None,
            comments_of: None,
        };
        let error = refused(before, constant, "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
    }
}

/// Nor the `element` of `ui.get` and `ui.set`, which the `Judge` describes as an element parameter (#549).
#[test]
fn no_wire_and_no_constant_gives_the_element_of_ui_get_and_ui_set() {
    let before = "use ui\n\nfn f(x: bool) -> (pressed: bool, shown: bool) {\n    pressed = ui.get(halt)\n    shown = ui.set(lamp, x)\n}\n\npanel {\n    control halt: button\n    indicator lamp: led\n}\n";
    for to in ["pressed.element", "shown.element"] {
        let error = refused(before, connect("x", to), "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
        assert_eq!(error.parameter, Some("to"));
        let constant = Op::InputSetConstant {
            file: FILE.to_owned(),
            to: to.to_owned(),
            value: "true".to_owned(),
            replace: true,
            accept_mismatch: false,
            arm: None,
            comments_of: None,
        };
        let error = refused(before, constant, "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
    }
    // The value of `ui.set` is a value: it takes a wire.
    let constant = before.replace("ui.set(lamp, x)", "ui.set(lamp, true)");
    gives(&constant, replace("x", "shown.value"), before);
}

/// What no wire and no constant gives, neither `wire.disconnect` nor `input.clear_constant` takes away: only
/// `input.set_element` clears the element passed.
#[test]
fn the_element_passed_is_neither_disconnected_nor_cleared() {
    let disconnect = Op::WireDisconnect { file: FILE.to_owned(), wire: "halt -> reads.stop".to_owned(), arm: None, at: None };
    let error = refused(ELEMENT_CALL, disconnect, "params.invalid");
    assert!(error.message.contains("element parameter"), "{error:?}");
    let clear = Op::InputClearConstant { file: FILE.to_owned(), to: "reads.stop".to_owned(), arm: None };
    let error = refused(ELEMENT_CALL, clear, "params.invalid");
    assert!(error.message.contains("element parameter"), "{error:?}");
    // The `element` of `ui.get` and `ui.set` neither (#549).
    let ui = "use ui\n\nfn f(x: bool) -> (pressed: bool, shown: bool) {\n    pressed = ui.get(halt)\n    shown = ui.set(lamp, x)\n}\n\npanel {\n    control halt: button\n    indicator lamp: led\n}\n";
    for (wire, to) in [("halt -> pressed.element", "pressed.element"), ("lamp -> shown.element", "shown.element")] {
        let disconnect = Op::WireDisconnect { file: FILE.to_owned(), wire: wire.to_owned(), arm: None, at: None };
        let error = refused(ui, disconnect, "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
        let clear = Op::InputClearConstant { file: FILE.to_owned(), to: to.to_owned(), arm: None };
        let error = refused(ui, clear, "params.invalid");
        assert!(error.message.contains("element parameter"), "{error:?}");
    }
}

// A unit and an error category (appendix A, R-5, R-1): text written in the call, which no value gives.

/// `e = errors.make(…)` and `v = core.with_unit(…)` with what their arguments are, in the order of spec 5.2.
fn unit_and_category(category: &str, unit: &str) -> String {
    format!(
        "use core\nuse errors\n\nfn f(raw: f64, code: i32, why: string) -> (e: error, v: f64[V]) {{\n    e = errors.make({category})\n    v = core.with_unit({unit})\n}}\n"
    )
}

/// Commands.md 6.7, `wire.connect`: refused whether the argument is written, by position or by name, is a hole or is left
/// out, and `replace` and `accept_mismatch` change nothing. The message names the parameter, and says what it takes and
/// what writes it.
#[test]
fn no_wire_gives_a_unit_or_a_category() {
    for (category, unit) in [("io.timeout", "raw, [V]"), ("category: io.timeout", "raw, unit: [V]"), ("?", "raw, ?"), ("", "raw")] {
        let before = unit_and_category(category, unit);
        for (from, to, name, takes, command) in
            [("why", "e.category", "`category`", "`io.timeout`", "`input.set_constant`"), ("raw", "v.unit", "`unit`", "`[V]`", "`node.set_unit`")]
        {
            for forced in [false, true] {
                let wire = Op::WireConnect {
                    file: FILE.to_owned(),
                    from: from.to_owned(),
                    to: to.to_owned(),
                    replace: forced,
                    accept_mismatch: forced,
                    arm: None,
                    through: None,
                };
                let error = refused(&before, wire, "params.invalid");
                assert_eq!(error.parameter, Some("to"), "{error:?}");
                assert!(error.message.starts_with(name), "{error:?}");
                assert!(error.message.contains(takes) && error.message.contains(command), "{error:?}");
            }
        }
    }
}

/// What no wire gives, a constant still does: `input.set_constant` writes the category, `input.clear_constant` takes it out
/// (commands.md 6.7).
#[test]
fn a_category_is_written_and_cleared_as_a_constant() {
    let (without, with) = (unit_and_category("", "raw, [V]"), unit_and_category("io.timeout", "raw, [V]"));
    let constant = Op::InputSetConstant {
        file: FILE.to_owned(),
        to: "e.category".to_owned(),
        value: "io.timeout".to_owned(),
        replace: false,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    };
    gives(&without, constant, &with);
    gives(&with, Op::InputClearConstant { file: FILE.to_owned(), to: "e.category".to_owned(), arm: None }, &without);
}

/// The category stays a constant beside a value of the name that it starts with (R-1).
#[test]
fn a_category_that_starts_with_the_name_of_a_value_is_cleared() {
    let program = |category: &str| {
        format!(
            "use core\nuse errors\n\nfn f(power: f64) -> (made: error, y: f64) {{\n    made = errors.make({category})\n    y = core.abs(power)\n}}\n"
        )
    };
    let clear = Op::InputClearConstant { file: FILE.to_owned(), to: "made.category".to_owned(), arm: None };
    gives(&program("power.overload"), clear, &program(""));
}

/// The other parameters of the same calls take values: a wire by position when those before it are given so, by name
/// otherwise (R-11).
#[test]
fn the_values_beside_a_unit_and_a_category_take_a_wire() {
    let before = unit_and_category("io.timeout", "?, [V]");
    gives(&before, connect("code", "e.code"), &unit_and_category("io.timeout, code", "?, [V]"));
    gives(&before, connect("why", "e.message"), &unit_and_category("io.timeout, message: why", "?, [V]"));
    gives(&before, connect("raw", "v.x"), &unit_and_category("io.timeout", "raw, [V]"));
}

/// `b = match …` in the body of the function, at line 4, and a loop in an arm of `s` whose `collect` gives a `b` too.
fn a_match_and_a_loop(selector: &str, collected: &str) -> String {
    format!(
        "fn f(off: bool, on: bool, x: f64) -> (y: f64, z: [bool]) {{\n    b = match {selector} {{\n        true => yield x\n        false => yield 0.0\n    }}\n    s = match on {{\n        true => {{\n            b = for i in 0..3 {{\n                collect {collected}\n            }}\n            yield b\n        }}\n        false => yield [on]\n    }}\n    y = b\n    z = s\n}}\n"
    )
}

/// A name of a node and of the output of a loop in another body is `edit.ambiguous` (commands.md 9.2, "Names that fail"), for a wire
/// and for a constant; the line of the node or of the `collect` settles it.
#[test]
fn the_output_of_a_loop_and_a_node_of_its_name_are_ambiguous() {
    let before = a_match_and_a_loop("on", "on");
    let constant = |to: &str| Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: "true".to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    };
    assert_eq!(Table.errors(FILE, &text(&before)), []);
    for op in [replace("off", "b"), constant("b")] {
        let error = refused(&before, op, "edit.ambiguous");
        assert_eq!((error.parameter, error.expected), (Some("to"), vec!["@4".to_owned(), "@11".to_owned()]));
    }
    gives(&before, replace("off", "@11"), &a_match_and_a_loop("on", "off"));
    gives(&before, constant("@11"), &a_match_and_a_loop("on", "true"));
    gives(&before, replace("off", "@4"), &a_match_and_a_loop("off", "on"));
    gives(&before, constant("@4"), &a_match_and_a_loop("true", "on"));
}

/// A wire that is there is found by the value that it carries: `off` goes into the selector alone, though the `collect` gives the name too.
#[test]
fn a_wire_into_a_selector_is_removed_beside_a_loop_that_gives_the_name() {
    gives(&a_match_and_a_loop("off", "on"), disconnect("off -> b"), &a_match_and_a_loop("?", "on"));
}

/// A value that goes into both is `edit.ambiguous` under their name (commands.md 9.2, "Names that fail"): the line tells its wires apart.
#[test]
fn a_wire_that_two_lines_of_a_name_read_is_named_by_the_line() {
    let before = a_match_and_a_loop("on", "on");
    let error = refused(&before, disconnect("on -> b"), "edit.ambiguous");
    assert_eq!((error.parameter, error.expected), (Some("wire"), vec!["on -> @4".to_owned(), "on -> @11".to_owned()]));
    gives(&before, disconnect("on -> @11"), &a_match_and_a_loop("on", "?"));
    gives(&before, disconnect("on -> @4"), &a_match_and_a_loop("?", "on"));
    // The line of the `collect`, which does not read `off`.
    refused(&a_match_and_a_loop("off", "on"), disconnect("off -> @11"), "edit.unknown");
}

/// A wire that is there names the `collect` still, by the value that it carries.
#[test]
fn a_wire_into_a_collect_is_removed_beside_a_node_of_the_name() {
    gives(&a_match_and_a_loop("on", "off"), disconnect("off -> b"), &a_match_and_a_loop("on", "?"));
}

/// A node with several inputs takes no wire by its name alone, so it leaves that name to the `collect`.
#[test]
fn a_node_that_its_name_alone_does_not_wire_leaves_it_to_the_collect() {
    let program = |collected: &str| {
        format!(
            "use core\n\nfn f(c: bool, x: f64, xs: [f64]) -> (y: [f64], z: f64) {{\n    b = for i in xs {{\n        collect {collected}\n    }}\n    z = match c {{\n        true => {{\n            b = core.add(x, x)\n            yield b\n        }}\n        false => yield x\n    }}\n    y = b\n}}\n"
        )
    };
    gives(&program("i"), replace("x", "b"), &program("x"));
}

/// `v` is a loop in an arm, whose `last` stands on line 9, and a node of one input in the other, on line 15.
fn a_last_and_a_node(last: &str, read: &str) -> String {
    format!(
        "use core\n\nfn f(c: bool, x: f64, k: f64, xs: [f64]) -> (y: f64) {{\n    r = match c {{\n        true => {{\n            v = loop {{\n                last {last}\n                until c\n            }}\n            yield v\n        }}\n        false => {{\n            v = core.abs({read})\n            yield v\n        }}\n    }}\n    y = r\n}}\n"
    )
}

/// A `last` is named by its own line, as a node is (commands.md 9.2): alone, the name of both is `edit.ambiguous`.
#[test]
fn a_last_is_named_by_its_line() {
    let before = a_last_and_a_node("x", "x");
    assert_eq!(Table.errors(FILE, &text(&before)), []);
    let error = refused(&before, replace("k", "v"), "edit.ambiguous");
    assert_eq!((error.parameter, error.expected), (Some("to"), vec!["@9".to_owned(), "@15".to_owned()]));
    gives(&before, replace("k", "@9"), &a_last_and_a_node("k", "x"));
    gives(&before, replace("k", "@15"), &a_last_and_a_node("x", "k"));
    // The line of an `until` names nothing.
    refused(&before, replace("c", "@10"), "edit.unknown");
}

/// A node goes into the wire of a `last` whose name another node has: the line of the `last` moves with the new node. The name is enough
/// where that node reads another value.
#[test]
fn a_node_goes_into_the_wire_of_a_last_beside_a_node_of_its_name() {
    for (read, wire) in [("k", "x -> v"), ("x", "x -> @9")] {
        let after = a_last_and_a_node("abs", read).replace("            v = loop {\n", "            v = loop {\n                abs = core.abs(x)\n");
        gives(&a_last_and_a_node("x", read), into("core.abs", wire), &after);
    }
    let error = refused(&a_last_and_a_node("x", "x"), into("core.abs", "x -> v"), "edit.ambiguous");
    assert_eq!((error.parameter, error.expected), (Some("into"), vec!["x -> @9".to_owned(), "x -> @15".to_owned()]));
}

/// Two loops that give one name: `expected` has the line of each `collect`.
#[test]
fn the_collects_of_two_loops_are_named_by_their_lines() {
    let program = |first: &str, second: &str| {
        format!(
            "fn f(c: bool, x: f64, xs: [f64]) -> (y: [f64]) {{\n    r = match c {{\n        true => {{\n            v = for i in xs {{\n                collect {first}\n            }}\n            yield v\n        }}\n        false => {{\n            v = for i in xs {{\n                collect {second}\n            }}\n            yield v\n        }}\n    }}\n    y = r\n}}\n"
        )
    };
    let error = refused(&program("i", "i"), replace("x", "v"), "edit.ambiguous");
    assert_eq!((error.parameter, error.expected), (Some("to"), vec!["@7".to_owned(), "@13".to_owned()]));
    gives(&program("i", "i"), replace("x", "@13"), &program("i", "x"));
}
