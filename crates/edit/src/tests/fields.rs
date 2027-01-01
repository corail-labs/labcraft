//! The fields in place of M1 step 4b (commands.md 6.7): constants on inputs, renames, labels, templates. Each expected text
//! is written by hand from commands.md 6.7 and 9.1, and spec 5.2, 5.4 and 11.

use std::cell::RefCell;

use super::FILE;
use super::{NAMESAKES, NAMESAKES_IN_ARMS, OPEN, READS_BESIDE_A_UNIT, TWO, Table, connect, delete, gives, refused};
use crate::{Files, Judge, Limits, Lookup, Op, apply};

fn set(to: &str, value: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: value.to_owned(),
        replace: false,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    }
}

fn replace(to: &str, value: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        value: value.to_owned(),
        replace: true,
        accept_mismatch: false,
        arm: None,
        comments_of: None,
    }
}

fn clear(to: &str) -> Op {
    Op::InputClearConstant { file: FILE.to_owned(), to: to.to_owned(), arm: None }
}

fn remove(to: &str) -> Op {
    Op::InputRemoveValue { file: FILE.to_owned(), to: to.to_owned() }
}

fn rename(value: &str, name: &str) -> Op {
    Op::ValueRename { file: FILE.to_owned(), value: value.to_owned(), name: name.to_owned() }
}

fn label(line: u32, label: &str) -> Op {
    Op::NodeSetLabel { file: FILE.to_owned(), line, label: label.to_owned() }
}

fn template(node: &str, template: &str) -> Op {
    Op::NodeSetTemplate { file: FILE.to_owned(), node: node.to_owned(), template: template.to_owned() }
}

// input.set_constant

#[test]
fn a_constant_goes_where_a_wire_would_go() {
    gives(OPEN, set("s.a", "1.0"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(1.0)\n    y = x\n}\n");
    // A parameter after one that nothing feeds goes by name, as a wire goes (R-11).
    gives(OPEN, set("s.b", "2.0"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(b: 2.0)\n    y = x\n}\n");
}

fn with_comments(to: &str, arm: Option<&str>, value: &str, constant: &str) -> Op {
    Op::InputSetConstant {
        file: FILE.to_owned(),
        to: to.to_owned(),
        arm: arm.map(str::to_owned),
        value: value.to_owned(),
        replace: true,
        accept_mismatch: false,
        comments_of: Some(constant.to_owned()),
    }
}

/// The comments go above the line that holds the input, under its own, the one at the end of the line of the constant last; the constant
/// stays as it is (#911).
#[test]
fn the_comments_of_a_constant_are_copied_above_the_line_of_the_input() {
    let text = |above: &str, read: &str| {
        format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    // On the bench.\n    #settling: limit = 1.5 // in volts\n    // The sum.\n{above}    y = core.add(x, {read}) // both\n}}\n"
        )
    };
    for constant in ["limit", "#settling", "@7"] {
        let copied = text("    // On the bench.\n    // in volts\n", "1.5");
        gives(&text("", "limit"), with_comments("y.b", None, "1.5", constant), &copied);
    }
    // An input that nothing feeds yet, and a constant with no comment.
    let bare = "use core\n\nfn f(x: f64) -> (y: f64) {\n    limit = 1.5\n    y = core.add(x)\n}\n";
    gives(bare, with_comments("y.b", None, "1.5", "limit"), &bare.replace("(x)", "(x, 1.5)"));
    let noted = bare.replace("limit = 1.5", "limit = 1.5 // in volts");
    gives(&noted, with_comments("y.b", None, "1.5", "limit"), &noted.replace("    y = core.add(x)", "    // in volts\n    y = core.add(x, 1.5)"));
}

/// In an arm, that line is the `yield`, or the whole arm when it holds nothing else (spec 5.2); in a loop, the `next`, written or not.
#[test]
fn the_comments_of_a_constant_go_above_a_yield_and_a_next() {
    let arms = |first: &str, second: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    low = 1.5 // in volts\n    y = match c {{\n        true => {{\n            a = core.neg(x)\n{first}        }}\n{second}    }}\n}}\n"
        )
    };
    let (yields, only) = ("            yield low\n", "        false => yield low\n");
    gives(&arms(yields, only), with_comments("y", Some("true"), "1.5", "low"), &arms("            // in volts\n            yield 1.5\n", only));
    gives(&arms(yields, only), with_comments("y", Some("false"), "1.5", "low"), &arms(yields, "        // in volts\n        false => yield 1.5\n"));
    let repeat = |next: &str| {
        format!(
            "use core\n\nfn f(x: f64) -> (y: f64) {{\n    low = 1.5 // in volts\n    y = loop carry k = x {{\n        b = core.neg(k)\n        big = core.gt(b, x)\n{next}        until big\n    }}\n}}\n"
        )
    };
    gives(&repeat("        next k = low\n"), with_comments("y.next.k", None, "1.5", "low"), &repeat("        // in volts\n        next k = 1.5\n"));
}

#[test]
fn comments_of_takes_a_named_constant_alone() {
    let text = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.neg(x) // negated\n    y = core.add(a, 1)\n}\n";
    for (constant, code) in [("nope", "edit.unknown"), ("#nope", "edit.unknown"), ("a", "params.invalid"), ("", "params.invalid")] {
        assert_eq!(refused(text, with_comments("y.b", None, "2", constant), code).parameter, Some("comments_of"), "{constant:?}");
    }
}

#[test]
fn an_input_that_holds_something_is_replaced_only_when_asked() {
    let error = refused(TWO, set("a.b", "5"), "wire.occupied");
    assert!(error.message.contains("`1`"), "{error:?}");
    gives(TWO, replace("a.b", "5"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 5)\n    b = core.mul(a, 2)\n    y = b\n}\n");
    // A wire replaced by a constant goes, with its entry of `layout`.
    let wired =
        "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(x, 1)\n    y = x\n}\n\nlayout {\n    wire x -> s.a via (10, 10)\n}\n";
    gives(wired, replace("s.a", "3"), "use core\n\nfn f(x: f64, z: f64) -> (y: f64) {\n    s = core.add(3, 1)\n    y = x\n}\n");
}

#[test]
fn a_constant_of_the_wrong_type_is_refused_unless_accepted() {
    let error = refused(TWO, replace("a.b", "\"volts\""), "wire.type_mismatch");
    assert!(error.message.contains("the constant `\"volts\"` on `a.b`"), "{error:?}");
    let op = Op::InputSetConstant {
        file: FILE.to_owned(),
        to: "a.b".to_owned(),
        value: "\"volts\"".to_owned(),
        replace: true,
        accept_mismatch: true,
        arm: None,
        comments_of: None,
    };
    gives(TWO, op, "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, \"volts\")\n    b = core.mul(a, 2)\n    y = b\n}\n");
}

#[test]
fn set_constant_refuses_what_is_no_constant_or_no_place_for_one() {
    // A hole is what clearing leaves, never a constant.
    assert_eq!(refused(OPEN, set("s.a", "?"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(OPEN, set("s.a", "z"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(OPEN, set("output y", "1.0"), "params.invalid").parameter, Some("to"));
    refused(OPEN, set("s.c", "1.0"), "edit.unknown");
    let format = "use string\n\nfn f(x: f64) -> (y: f64) {\n    text = string.format(\"\")\n    y = x\n}\n";
    let error = refused(format, replace("text.template", "\"{a}\""), "params.invalid");
    assert!(error.message.contains("node.set_template"), "{error:?}");
}

#[test]
fn a_constant_adds_a_value_to_a_variadic_parameter_at_its_end() {
    let before = "use string\n\nfn f(x: f64) -> (y: f64) {\n    t = string.concat(\"a\", \"b\")\n    y = x\n}\n";
    gives(before, set("t.parts.1", "\"c\""), "use string\n\nfn f(x: f64) -> (y: f64) {\n    t = string.concat(\"a\", \"b\", \"c\")\n    y = x\n}\n");
}

// input.clear_constant

#[test]
fn a_cleared_constant_is_left_out_or_leaves_a_hole() {
    gives(TWO, clear("a.b"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x)\n    b = core.mul(a, 2)\n    y = b\n}\n");
    let first = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(1, x)\n    y = a\n}\n";
    gives(first, clear("a.a"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(?, x)\n    y = a\n}\n");
    let array = "fn f(x: f64) -> (y: [f64]) {\n    k = [x, 3.0]\n    y = k\n}\n";
    gives(array, clear("k.1"), "fn f(x: f64) -> (y: [f64]) {\n    k = [x, ?]\n    y = k\n}\n");
}

#[test]
fn only_a_constant_is_cleared() {
    // A wire is unwired by `wire.disconnect`, and a hole or nothing holds no constant.
    refused(TWO, clear("a.a"), "params.invalid");
    refused(OPEN, clear("s.a"), "params.invalid");
    // A field of a value read is a wire too (spec 11); a variant names a type, and is a constant.
    refused("use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x.volts, 1.0)\n    y = a\n}\n", clear("a.a"), "params.invalid");
    gives(
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(Verdict.Pass, x)\n    y = a\n}\n",
        clear("a.a"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(?, x)\n    y = a\n}\n",
    );
}

#[test]
fn a_message_shows_a_long_text_cut() {
    let long = format!("\"{}\"", "v".repeat(5_000));
    let error = refused(TWO, replace("a.b", &long), "wire.type_mismatch");
    assert!(error.message.chars().count() < 400, "{}", error.message.chars().count());
    assert!(error.message.contains('…'), "{error:?}");
}

// input.remove_value

#[test]
fn a_value_removed_moves_the_ones_after_it_up() {
    let before = "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", \"b\", x)\n    y = t\n}\n";
    gives(before, remove("t.parts.0"), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x)\n    y = t\n}\n");
    // With its wire.
    gives(before, remove("t.parts.1"), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", \"b\")\n    y = t\n}\n");
    let array = "fn f(x: f64) -> (y: [f64]) {\n    k = [x, 3.0, x]\n    y = k\n}\n";
    gives(array, remove("k.0"), "fn f(x: f64) -> (y: [f64]) {\n    k = [3.0, x]\n    y = k\n}\n");
}

#[test]
fn the_wire_entries_that_name_a_place_after_the_one_removed_move_up() {
    // `k.3` names the fourth element, which becomes the third (spec 11): its entry says `k.2`; the entry of the element
    // removed goes with its wire. In the order of spec 5.2, by the text of their references.
    let array = "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [x, 3.0, z, x]\n    y = k\n}\n\n\
                 layout {\n    wire x -> k.0 via (1, 1)\n    wire x -> k.3 via (2, 2)\n    wire z -> k.2 via (3, 3)\n}\n";
    gives(
        array,
        remove("k.0"),
        "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [3.0, z, x]\n    y = k\n}\n\nlayout {\n    wire x -> k.2 via (2, 2)\n    wire z -> k.1 via (3, 3)\n}\n",
    );
    // Before them, by the place in the variadic parameter: `parts.0` is `"b"`, after `first` in the `string.concat` of these tests.
    let concat = "use string\n\nfn f(x: string, z: string) -> (y: string) {\n    t = string.concat(\"a\", \"b\", x, z)\n    y = t\n}\n\n\
                  layout {\n    wire x -> t.parts.1 via (1, 1)\n    wire z -> t.parts.2 via (2, 2)\n}\n";
    gives(
        concat,
        remove("t.parts.0"),
        "use string\n\nfn f(x: string, z: string) -> (y: string) {\n    t = string.concat(\"a\", x, z)\n    y = t\n}\n\n\
         layout {\n    wire x -> t.parts.0 via (1, 1)\n    wire z -> t.parts.1 via (2, 2)\n}\n",
    );
    // The element removed is a constant, which no wire reaches: an entry at its place goes too, or it would name the next one.
    let constant = "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [x, 3.0, z]\n    y = k\n}\n\n\
                    layout {\n    wire x -> k.1 via (1, 1)\n    wire z -> k.2 via (2, 2)\n}\n";
    gives(
        constant,
        remove("k.1"),
        "fn f(x: f64, z: f64) -> (y: [f64]) {\n    k = [x, z]\n    y = k\n}\n\nlayout {\n    wire z -> k.1 via (2, 2)\n}\n",
    );
    // A place is a number (spec 5.2): `parts.0_2` is `parts.2`, and moves up as such.
    let spelled = concat.replace("t.parts.2", "t.parts.0_2");
    gives(
        &spelled,
        remove("t.parts.0"),
        "use string\n\nfn f(x: string, z: string) -> (y: string) {\n    t = string.concat(\"a\", x, z)\n    y = t\n}\n\n\
         layout {\n    wire x -> t.parts.0 via (1, 1)\n    wire z -> t.parts.1 via (2, 2)\n}\n",
    );
    // The one removed, with its wire and its entry; the one after it moves up.
    gives(
        concat,
        remove("t.parts.1"),
        "use string\n\nfn f(x: string, z: string) -> (y: string) {\n    t = string.concat(\"a\", \"b\", z)\n    y = t\n}\n\nlayout {\n    wire z -> t.parts.1 via (2, 2)\n}\n",
    );
}

#[test]
fn remove_value_takes_only_a_value_of_a_list() {
    refused(TWO, remove("a.b"), "params.invalid");
    let array = "fn f(x: f64) -> (y: [f64]) {\n    k = [x, 3.0]\n    y = k\n}\n";
    refused(array, remove("k.2"), "edit.unknown");
}

// input.add_value

fn add(to: &str, count: usize) -> Op {
    Op::InputAddValue { file: FILE.to_owned(), to: to.to_owned(), count }
}

#[test]
fn holes_go_after_the_last_value_of_a_variadic_parameter() {
    let before = "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x)\n    y = t\n}\n";
    gives(before, add("t.parts", 1), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x, ?)\n    y = t\n}\n");
    gives(before, add("t.parts", 2), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x, ?, ?)\n    y = t\n}\n");
    // A call that gives nothing yet: the `string.concat` of these tests has a required `first` before `parts`, which
    // gets a hole too, as `wire.connect` to `t.parts.0` gives it one.
    let none = "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat()\n    y = x\n}\n";
    gives(none, add("t.parts", 1), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(?, ?)\n    y = x\n}\n");
    // Several at once: after the value that goes first, in order.
    gives(none, add("t.parts", 3), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(?, ?, ?, ?)\n    y = x\n}\n");
    gives(before, add("t.parts", 3), "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x, ?, ?, ?)\n    y = t\n}\n");
}

#[test]
fn holes_go_after_the_last_element_of_an_array() {
    let array = "fn f(x: f64) -> (y: [f64]) {\n    k = [x, 3.0]\n    y = k\n}\n";
    gives(array, add("k", 2), "fn f(x: f64) -> (y: [f64]) {\n    k = [x, 3.0, ?, ?]\n    y = k\n}\n");
}

#[test]
fn add_value_takes_only_a_variadic_parameter_or_an_array() {
    // `b` of `core.add` is no variadic parameter, and `a` is a call, no array.
    refused(TWO, add("a.b", 1), "params.invalid");
    refused(TWO, add("a", 1), "params.invalid");
    // A value is named by the parameter, not by its place.
    refused(TWO, add("a.b.0", 1), "params.invalid");
    refused(TWO, add("nope", 1), "edit.unknown");
    let concat = "use string\n\nfn f(x: string) -> (y: string) {\n    t = string.concat(\"a\", x)\n    y = t\n}\n";
    refused(concat, add("t.nope", 1), "edit.unknown");
}

// value.rename

#[test]
fn a_value_is_renamed_everywhere_in_the_function() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}\n\nlayout {\n    node a at (40, 80)\n    wire a -> b via (120, 80)\n}\n";
    let edited = gives(
        before,
        rename("a", "c"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    c = core.add(x, 1)\n    b = core.mul(c, 2)\n    y = b\n}\n\nlayout {\n    node c at (40, 80)\n    wire c -> b via (120, 80)\n}\n",
    );
    assert_eq!(edited.names.get("value").map(String::as_str), Some("c"));
}

/// Commands.md 6.7: a rename changes the readers of the value, and neither a category nor a unit reads one (R-1, R-5). The
/// lines are in the order of spec 5.2, where a name that no line binds makes no line wait.
#[test]
fn a_rename_leaves_the_category_and_the_unit_of_the_name() {
    gives(
        NAMESAKES,
        rename("power", "supply"),
        "use core
use errors

fn f(raw: f64) -> (made: error, v: f64[V], y: f64) {
    V = core.abs(raw)
    made = errors.make(power.overload)
    supply = core.abs(raw)
    v = core.with_unit(raw, [V])
    y = core.add(V, supply)
}
",
    );
    gives(
        NAMESAKES,
        rename("V", "level"),
        "use core
use errors

fn f(raw: f64) -> (made: error, v: f64[V], y: f64) {
    level = core.abs(raw)
    power = core.abs(raw)
    made = errors.make(power.overload)
    v = core.with_unit(raw, [V])
    y = core.add(level, power)
}
",
    );
}

/// R-1: `ui.get(y)` names the element `y`, not the value. A value cannot have the name of such an element (`LC2014`), and
/// this rename is what repairs the program.
#[test]
fn a_rename_leaves_the_element_of_the_name() {
    gives(
        "use core
use ui

fn f(x: f64) -> (seen: f64, z: f64) {
    y = core.abs(x)
    seen = ui.get(y)
    z = core.add(y, 1.0)
}

panel {
    control y: numeric(default: 0.5)
}
",
        rename("y", "level"),
        "use core
use ui

fn f(x: f64) -> (seen: f64, z: f64) {
    level = core.abs(x)
    seen = ui.get(y)
    z = core.add(level, 1.0)
}

panel {
    control y: numeric(default: 0.5)
}
",
    );
}

#[test]
fn a_rename_leaves_the_category_and_the_unit_of_the_name_in_an_arm() {
    gives(
        NAMESAKES_IN_ARMS,
        rename("power", "supply"),
        "use core
use errors

fn f(raw: f64, c: bool) -> (made: error, v: f64[V]) {
    V = core.abs(raw)
    supply = core.abs(raw)
    made, v = match c {
        true => {
            e = errors.make(category: power.overload)
            w = core.with_unit(x: supply, unit: [V])
            yield (e, w)
        }
        false => {
            e = errors.make(power.trip)
            w = core.with_unit(V, [V])
            yield (e, w)
        }
    }
}
",
    );
    gives(
        NAMESAKES_IN_ARMS,
        rename("V", "level"),
        "use core
use errors

fn f(raw: f64, c: bool) -> (made: error, v: f64[V]) {
    level = core.abs(raw)
    power = core.abs(raw)
    made, v = match c {
        true => {
            e = errors.make(category: power.overload)
            w = core.with_unit(x: power, unit: [V])
            yield (e, w)
        }
        false => {
            e = errors.make(power.trip)
            w = core.with_unit(level, [V])
            yield (e, w)
        }
    }
}
",
    );
}

/// A name bound in two arms is two values, renamed together: the unit of the name stays in both.
#[test]
fn a_rename_of_a_name_bound_in_two_arms_leaves_the_unit_of_the_name() {
    gives(
        "use core

fn f(raw: f64, c: bool) -> (v: f64[V]) {
    v = match c {
        true => {
            V = core.abs(raw)
            w = core.with_unit(V, [V])
            yield w
        }
        false => {
            V = core.abs(raw)
            w = core.with_unit(V, [V])
            yield w
        }
    }
}
",
        rename("V", "level"),
        "use core

fn f(raw: f64, c: bool) -> (v: f64[V]) {
    v = match c {
        true => {
            level = core.abs(raw)
            w = core.with_unit(level, [V])
            yield w
        }
        false => {
            level = core.abs(raw)
            w = core.with_unit(level, [V])
            yield w
        }
    }
}
",
    );
}

#[test]
fn a_rename_follows_an_array_and_a_field_beside_a_unit() {
    gives(
        READS_BESIDE_A_UNIT,
        rename("V", "level"),
        "use core

fn f(raw: f64) -> (y: f64) {
    level = core.abs(raw)
    power = core.abs(raw)
    r = g([level], power.low)
    s = lost([level], power.low)
    v = core.with_unit(raw, [V])
    y = raw
}
",
    );
    gives(
        READS_BESIDE_A_UNIT,
        rename("power", "supply"),
        "use core

fn f(raw: f64) -> (y: f64) {
    V = core.abs(raw)
    supply = core.abs(raw)
    r = g([V], supply.low)
    s = lost([V], supply.low)
    v = core.with_unit(raw, [V])
    y = raw
}
",
    );
}

/// A named argument fills the parameter of its name, wherever it stands (spec 4).
#[test]
fn a_rename_leaves_the_unit_and_the_category_given_by_name_in_another_order() {
    let program = |unit: &str, power: &str| {
        format!(
            "use core\nuse errors\n\nfn f(raw: f64) -> (made: error, v: f64[V]) {{\n    {unit} = core.abs(raw)\n    {power} = core.abs(raw)\n    made = errors.make(code: {power}, category: power.overload)\n    v = core.with_unit(unit: [V], x: {unit})\n}}\n"
        )
    };
    gives(&program("V", "power"), rename("V", "level"), &program("level", "power"));
    gives(&program("V", "power"), rename("power", "supply"), &program("V", "supply"));
}

/// The judge of the table, with a record of each call that `callable` is asked about.
struct Asked(RefCell<Vec<String>>);

impl Judge for Asked {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.0.borrow_mut().push(call.to_owned());
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<labcraft_types::Diagnostic> {
        Table.errors(file, text)
    }
}

/// `callable` is asked once for each callee, however many calls and arguments read the value: in `engine`, one answer can
/// take a check of the whole project.
#[test]
fn a_rename_asks_once_for_each_callee() {
    let program = |name: &str| {
        let parts = [name; 12].join(", ");
        super::text(&format!(
            "use core
use string

fn f(raw: f64) -> (y: f64) {{
    {name} = core.abs(raw)
    s = string.concat({parts})
    u0 = core.with_unit(raw, [V])
    u1 = core.with_unit(raw, [V])
    u2 = core.with_unit(raw, [V])
    y = raw
}}
"
        ))
    };
    let before = program("V");
    let mut files = Files::new();
    files.insert(FILE, &before);
    let judge = Asked(RefCell::default());
    let edited = apply(&files, &rename("V", "level"), &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&program("level")));
    let mut asked = judge.0.into_inner();
    asked.sort();
    assert_eq!(asked, ["core.with_unit", "string.concat"]);
}

/// Nor is it asked again for each value that goes: `V` and `W`, each beside the unit of its name.
#[test]
fn a_delete_of_two_values_asks_once_for_each_callee() {
    let units = "    u = core.with_unit(raw, [V])\n    w = core.with_unit(raw, [W])\n    y = raw\n}\n";
    let before = super::text(&format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n    V = core.abs(raw)\n    W = core.abs(raw)\n{units}"));
    let mut files = Files::new();
    files.insert(FILE, &before);
    let judge = Asked(RefCell::default());
    let delete = Op::NodeDelete { file: FILE.to_owned(), nodes: vec!["V".to_owned(), "W".to_owned()] };
    let edited = apply(&files, &delete, &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE), Some(&super::text(&format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n{units}"))));
    assert_eq!(judge.0.into_inner(), ["core.with_unit"]);
}

/// The `after:` that names the deleted value goes, and so does the argument that reads the value. The argument that does not
/// read the value stays (commands.md 9.1).
#[test]
fn a_delete_leaves_out_the_argument_behind_an_after_of_the_value() {
    let program = |value: &str, args: &str| format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n{value}    s = core.add({args})\n    y = s\n}}\n");
    gives(&program("    V = core.abs(raw)\n", "after: V, b: V, a: raw"), delete(&["V"]), &program("", "a: raw"));
}

/// The argument that reads the deleted value is left out, with no hole in its place, also when it is the last of the call.
#[test]
fn a_delete_leaves_out_the_last_argument_behind_an_after_of_the_value() {
    let program = |value: &str, args: &str| format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n{value}    s = g({args})\n    y = s\n}}\n");
    gives(&program("    V = core.abs(raw)\n", "1, after: V, b: V"), delete(&["V"]), &program("", "1"));
}

/// A delete asks the judge for the callee of a call as often when four of its arguments read the value as when one does.
#[test]
fn a_delete_of_a_value_read_many_times_asks_as_for_one_read() {
    let asked = |reads: &str, left: &str| {
        let program = |value: &str, parts: &str| {
            super::text(&format!("use core\nuse string\n\nfn f(raw: f64) -> (y: f64) {{\n{value}    s = string.concat({parts})\n    y = raw\n}}\n"))
        };
        let before = program("    V = core.abs(raw)\n", reads);
        let mut files = Files::new();
        files.insert(FILE, &before);
        let judge = Asked(RefCell::default());
        let edited = apply(&files, &delete(&["V"]), &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(edited.texts.get(FILE), Some(&program("", left)));
        judge.0.into_inner()
    };
    // The first question is which arguments can read a value (a unit or a category reads none), the second which of the
    // holes that the delete makes can be left out.
    assert_eq!(asked("V", ""), ["string.concat", "string.concat"]);
    assert_eq!(asked("V, V, V, V", "?, ?, ?, ?"), ["string.concat", "string.concat"]);
}

/// What a delete does to each argument that reads the value (commands.md 9.1). In `array.repeat`, the named argument and the
/// last positional one are left out, and the one before `raw` becomes a hole; both arguments of `core.add` are left out; the
/// value of the variant `Reading.Value` becomes a hole. `array.repeat` is given `err` twice here, by position and by name:
/// `check` refuses such a call, and a delete still edits it.
#[test]
fn a_delete_leaves_out_what_it_can_of_one_call() {
    gives(
        "use array\nuse core\n\nfn f(raw: f64) -> (y: f64) {\n    V = core.abs(raw)\n    both = core.add(V, V)\n    r = Reading.Value(V)\n    row, _ = array.repeat(V, raw, V, err: V)\n    y = raw\n}\n",
        delete(&["V"]),
        "use array\nuse core\n\nfn f(raw: f64) -> (y: f64) {\n    both = core.add()\n    r = Reading.Value(?)\n    row, _ = array.repeat(?, raw)\n    y = raw\n}\n",
    );
}

/// The places that keep the name are looked up in a set, not in a list. This test guards against a timeout: with this many,
/// a quadratic cost takes minutes instead of seconds. It asserts no bound on the cost.
#[test]
fn a_rename_beside_many_units_of_the_name_is_linear() {
    let many = 100_000;
    let units: String = (0..many).map(|at| format!("    u{at:06} = core.with_unit(raw, [V])\n")).collect();
    let before = format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n    V = core.abs(raw)\n{units}    y = raw\n}}\n");
    let edited = super::run(&super::text(&before), rename("V", "level")).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).unwrap();
    assert_eq!(after.matches("[V]").count(), many);
    assert_eq!(after.matches("    level = core.abs(raw)\n").count(), 1);
    assert_eq!(after.matches("[level]").count(), 0);
}

/// The arguments of a call are not counted again for each one that reads the value. This test guards against a timeout:
/// with this many, a quadratic cost takes minutes instead of seconds. It asserts no bound on the cost.
#[test]
fn a_rename_of_many_arguments_of_one_call_is_linear() {
    let many = 200_000;
    let parts = vec!["V"; many].join(", ");
    let before =
        format!("use core\nuse string\n\nfn f(raw: f64) -> (y: f64) {{\n    V = core.abs(raw)\n    s = string.concat({parts})\n    y = raw\n}}\n");
    let edited = super::run(&super::text(&before), rename("V", "level")).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).unwrap();
    // The arguments, and the line that gives the value.
    assert_eq!(after.matches("level").count(), many + 1);
    assert_eq!(after.matches('V').count(), 0);
}

/// A delete walks the arguments of a call a fixed number of times, however many of them read the value; here each of those
/// becomes a hole (commands.md 9.1). This test guards against a timeout: with 100,000 arguments, a quadratic cost takes
/// minutes instead of seconds. It asserts no bound on the cost.
#[test]
fn a_delete_of_a_value_read_many_times_by_one_call_is_linear() {
    let many = 100_000;
    let program = |value: &str, part: &str| {
        let half = vec![part; many / 2].join(", ");
        format!(
            "use core\nuse string\n\nfn f(raw: f64) -> (y: f64) {{\n{value}    s = string.concat({half}, raw, {half})\n    t = core.abs(raw)\n    y = raw\n}}\n"
        )
    };
    gives(&program("    V = core.abs(raw)\n", "V"), delete(&["V"]), &program("", "?"));
}

/// A delete leaves out the named arguments that read the deleted value (commands.md 9.1), and walks the arguments of their
/// call a fixed number of times, however many go. This test guards against a timeout: with 100,000 named arguments, a
/// quadratic cost takes minutes instead of seconds. It asserts no bound on the cost.
#[test]
fn a_delete_of_a_value_read_by_many_named_arguments_of_one_call_is_linear() {
    let many = 100_000;
    let reads = |from: usize, to: usize| -> String { (from..to).map(|at| format!(", f{at:06}: V")).collect() };
    let program = |value: &str, before: &str, after: &str| {
        format!(
            "use core\nuse string\n\nfn f(raw: f64) -> (y: f64) {{\n{value}    s = string.format(\"ok\"{before}, kept: raw{after})\n    t = core.abs(raw)\n    y = raw\n}}\n"
        )
    };
    let before = program("    V = core.abs(raw)\n", &reads(0, many / 2), &reads(many / 2, many));
    gives(&before, delete(&["V"]), &program("", "", ""));
}

#[test]
fn a_rename_refuses_a_name_taken_or_not_a_name() {
    assert_eq!(refused(TWO, rename("a", "b"), "name.taken").parameter, Some("name"));
    // The name of an output, which only a wire gives (notation 2.4).
    refused(TWO, rename("a", "y"), "name.taken");
    refused(TWO, rename("a", "fn"), "name.invalid");
    refused(TWO, rename("a", "2a"), "name.invalid");
    // An input or an output of the function is renamed by `signature.rename`.
    refused(TWO, rename("x", "z"), "params.invalid");
    refused(TWO, rename("y", "z"), "params.invalid");
    refused(TWO, rename("q", "z"), "edit.unknown");
}

/// By the names alone, `[V]` reads `V` and `power.overload` reads `power` (spec 5.2): a value that depends on such a line does
/// not take that name.
#[test]
fn a_rename_that_closes_a_cycle_by_a_unit_or_a_category_is_refused() {
    let unit = "use core\n\nfn f(raw: f64) -> (y: f64) {\n    b = core.with_unit(raw, [V])\n    a = core.abs(b)\n    y = core.unitless(a, [V])\n}\n";
    assert_eq!(refused(unit, rename("a", "V"), "wire.cycle").parameter, None);
    let category = "use core\nuse errors\n\nfn f(raw: f64) -> (y: f64, err: error) {\n    e = errors.make(power.overload)\n    a = errors.merge(e)\n    y = core.abs(raw)\n    err = a\n}\n";
    refused(category, rename("a", "power"), "wire.cycle");
}

/// A body whose lines wait for one another keeps its written order (spec 5.2). It is still edited: a rename that leaves the
/// cycle, and one that takes it away.
#[test]
fn a_body_in_a_cycle_already_is_still_edited() {
    let before =
        "use core\n\nfn f(raw: f64) -> (y: f64) {\n    V = core.abs(b)\n    b = core.with_unit(raw, [V])\n    y = core.unitless(V, [V])\n}\n";
    gives(
        before,
        rename("b", "c"),
        "use core\n\nfn f(raw: f64) -> (y: f64) {\n    V = core.abs(c)\n    c = core.with_unit(raw, [V])\n    y = core.unitless(V, [V])\n}\n",
    );
    gives(
        before,
        rename("V", "level"),
        "use core\n\nfn f(raw: f64) -> (y: f64) {\n    b = core.with_unit(raw, [V])\n    level = core.abs(b)\n    y = core.unitless(level, [V])\n}\n",
    );
}

/// A body with a name defined twice keeps its written order too (spec 5.2). Its second `c` is deleted, though the cycle of `a`
/// and `b` stays.
#[test]
fn a_name_defined_twice_is_deleted_beside_a_cycle() {
    // The second `c`, by its line: `labcraft 1`, a blank line, `use core`, a blank line, `fn f`, `a`, `b`, `c`, then it.
    gives(
        "use core

fn f(raw: f64) -> (y: f64) {
    a = core.abs(b)
    b = core.abs(a)
    c = core.abs(raw)
    c = core.abs(raw)
    y = raw
}
",
        delete(&["@9"]),
        "use core

fn f(raw: f64) -> (y: f64) {
    a = core.abs(b)
    b = core.abs(a)
    c = core.abs(raw)
    y = raw
}
",
    );
}

/// A second `c` is deleted beside a cycle in the body of a loop too, where the body of the function has an order.
#[test]
fn a_name_defined_twice_in_a_loop_is_deleted_beside_a_cycle() {
    gives(
        "use core

fn f(xs: [f64]) -> (y: f64) {
    y = for x in xs {
        a = core.abs(b)
        b = core.abs(a)
        c = core.abs(x)
        c = core.abs(x)
        last x
    }
}
",
        delete(&["@10"]),
        "use core

fn f(xs: [f64]) -> (y: f64) {
    y = for x in xs {
        a = core.abs(b)
        b = core.abs(a)
        c = core.abs(x)
        last x
    }
}
",
    );
}

/// The line that defines a label a second time (R-17) is deleted beside a cycle too.
#[test]
fn a_label_defined_twice_is_deleted_beside_a_cycle() {
    gives(
        "use core

fn f(raw: f64) -> (y: f64) {
    a = core.abs(b)
    b = core.abs(a)
    #l: c = core.abs(raw)
    #l: d = core.abs(raw)
    y = raw
}
",
        delete(&["@9"]),
        "use core

fn f(raw: f64) -> (y: f64) {
    a = core.abs(b)
    b = core.abs(a)
    #l: c = core.abs(raw)
    y = raw
}
",
    );
}

#[test]
fn a_label_is_renamed_with_the_after_that_wait_for_it() {
    let before = "use core\nuse sound\n\nfn f(x: f64) -> (y: f64) {\n    #beep: sound.beep()\n    s = core.add(x, 1, after: #beep)\n    y = s\n}\n";
    let edited = gives(
        before,
        rename("#beep", "#bell"),
        "use core\nuse sound\n\nfn f(x: f64) -> (y: f64) {\n    #bell: sound.beep()\n    s = core.add(x, 1, after: #bell)\n    y = s\n}\n",
    );
    assert_eq!(edited.names.get("node").map(String::as_str), Some("#bell"));
    refused(before, rename("#bep", "#bell"), "edit.unknown");
    // A label is unique among labels (R-17): a value may bear its name, another label may not.
    gives(
        before,
        rename("#beep", "#s"),
        "use core\nuse sound\n\nfn f(x: f64) -> (y: f64) {\n    #s: sound.beep()\n    s = core.add(x, 1, after: #s)\n    y = s\n}\n",
    );
    let two = "use sound\n\nfn f(x: f64) -> (y: f64) {\n    #beep: sound.beep()\n    #bell: sound.beep()\n    y = x\n}\n";
    refused(two, rename("#beep", "#bell"), "name.taken");
}

// node.set_label

#[test]
fn a_node_named_by_its_line_gets_a_label_or_a_new_one() {
    // Line 1 is `labcraft 1`; `b = core.mul(a, 2)` starts on line 7.
    let edited = gives(
        TWO,
        label(7, "#scale"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    #scale: b = core.mul(a, 2)\n    y = b\n}\n",
    );
    assert_eq!(edited.names.get("node").map(String::as_str), Some("#scale"));
    let labelled = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    #scale: b = core.mul(a, 2)\n    y = b\n}\n";
    gives(
        labelled,
        label(7, "gain"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    #gain: b = core.mul(a, 2)\n    y = b\n}\n",
    );
}

#[test]
fn a_new_label_names_the_node_in_layout() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}\n\nlayout {\n    node b at (200, 80)\n    wire a -> b via (120, 80)\n}\n";
    gives(
        before,
        label(7, "#scale"),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    #scale: b = core.mul(a, 2)\n    y = b\n}\n\nlayout {\n    node #scale at (200, 80)\n    wire a -> #scale via (120, 80)\n}\n",
    );
}

/// Spec 11: each arm has a node `y`, and only that of the second reads `j` and has an input `a`, so `wire j -> y.a` ends there. The label
/// of the node of the first arm leaves that entry, and the label of the other node takes it.
#[test]
fn a_new_label_takes_no_route_of_another_node_of_the_name() {
    let program = |first: &str, second: &str, entries: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n    n = match c {{\n        true => {{\n            k = m\n            \
             {first}y = core.neg(k)\n            yield y\n        }}\n        false => {{\n            j = m\n            \
             {second}y = core.add(j, x)\n            yield y\n        }}\n    }}\n    y = m\n}}\n\nlayout {{\n{entries}}}\n"
        )
    };
    let before = program("", "", "    wire j -> y.a via (8, 8)\n    wire k -> y via (16, 16)\n");
    gives(&before, label(15, "q"), &program("", "#q: ", "    wire j -> #q.a via (8, 8)\n    wire k -> y via (16, 16)\n"));
    gives(&before, label(10, "q"), &program("#q: ", "", "    wire j -> y.a via (8, 8)\n    wire k -> y via (16, 16)\n"));
}

/// Each arm of a function has a node `t` that reads its own `w`: `core.add(w, 1)` on line 9 and `second` on line 14. The entry
/// `wire w -> {end}` follows a label of the second node, and no label of the first.
#[track_caller]
fn goes_with_the_second(second: &str, end: &str) {
    let program = |labels: [&str; 2], end: &str| {
        let [a, b] = labels;
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    y = match c {{\n        true => {{\n            w = core.abs(x)\n            \
             {a}t = core.add(w, 1)\n            yield x\n        }}\n        false => {{\n            w = core.abs(1.0)\n            \
             {b}t = {second}\n            yield x\n        }}\n    }}\n}}\n\nlayout {{\n    wire w -> {end} via (8, 8)\n}}\n"
        )
    };
    let before = program(["", ""], end);
    gives(&before, label(14, "q"), &program(["", "#q: "], &end.replacen('t', "#q", 1)));
    gives(&before, label(9, "q"), &program(["#q: ", ""], end));
}

/// Spec 11: of the wires of `w` to the nodes `t`, an entry without an input designates the one that reaches an input without a name: a value
/// of a variant, an element of an array, a selector, a duration, an `until`. A value of a variant is named by its place too.
#[test]
fn an_entry_without_an_input_follows_the_label_of_the_node_whose_input_has_no_name() {
    let block = |head: &str, line: &str| format!("{head} {{\n                {line}\n            }}");
    for second in [
        "Reading.Value(w)".to_owned(),
        "[1.0, w]".to_owned(),
        block("match w", "_ => yield x"),
        block("events", "timeout w => yield x"),
        block("loop", "until w"),
    ] {
        goes_with_the_second(&second, "t");
    }
    goes_with_the_second("Reading.Value(w)", "t.0");
}

/// Spec 11: an input of a structure bears the name of the value that crosses its edge, and the order wire of a label gives it neither a name
/// nor a place. `wire #s -> t.0` designates no wire, so it follows no label of the two nodes `t`.
#[test]
fn an_order_wire_enters_a_structure_at_no_place() {
    let program = |label: &str| {
        format!(
            "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    #s: w = core.abs(x)\n    y = match c {{\n        true => {{\n            \
             {label}t = for i in 0..3 {{\n                a = core.abs(x, after: #s)\n                last a\n            }}\n            \
             yield t\n        }}\n        false => {{\n            t = core.abs(x, after: #s)\n            yield t\n        }}\n    }}\n}}\n\n\
             layout {{\n    wire #s -> t.0 via (8, 8)\n}}\n"
        )
    };
    gives(&program(""), label(9, "q"), &program("#q: "));
}

/// The judge of the table, with a record of each call that `resolved` is asked about, and of each that `callable` is.
#[derive(Default)]
struct AskedApart {
    resolved: RefCell<Vec<String>>,
    searched: RefCell<Vec<String>>,
}

impl Judge for AskedApart {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        self.searched.borrow_mut().push(call.to_owned());
        Table.callable(file, call)
    }
    fn resolved(&self, file: &str, call: &str) -> Option<crate::Callable> {
        self.resolved.borrow_mut().push(call.to_owned());
        Table.resolved(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<labcraft_types::Diagnostic> {
        Table.errors(file, text)
    }
}

/// A callee that the check does not know can cost a check of the project. When several nodes of one name read the value of an entry that
/// names an input, a label asks once for each of their callees as the check resolves it, and searches for none.
#[test]
fn a_label_searches_for_no_callee() {
    let arms: String = ["0", "1", "2", "_"]
        .iter()
        .zip(["lib.a", "core.add", "lib.b", "lib.a"])
        .map(|(pattern, call)| {
            format!("        {pattern} => {{\n            w = core.abs(x)\n            t = {call}(w)\n            yield t\n        }}\n")
        })
        .collect();
    let before = super::text(&format!(
        "use core\nuse lib\n\nfn f(x: f64, n: i32) -> (y: f64) {{\n    y = match n {{\n{arms}    }}\n}}\n\nlayout {{\n    wire w -> t.a via (8, 8)\n}}\n"
    ));
    let mut files = Files::new();
    files.insert(FILE, &before);
    let judge = AskedApart::default();
    // The node of the arm `1`: the first arm starts on line 8, and each takes five lines, the third of them that of its node.
    let edited = apply(&files, &label(15, "q"), &judge, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    let after = edited.texts.get(FILE).unwrap();
    assert!(after.contains("            #q: t = core.add(w)\n") && after.contains("    wire w -> #q.a via (8, 8)\n"), "{after}");
    assert_eq!(judge.searched.into_inner(), Vec::<String>::new());
    let mut resolved = judge.resolved.into_inner();
    resolved.sort();
    assert_eq!(resolved, ["core.add", "lib.a", "lib.b"]);
}

#[test]
fn set_label_refuses_a_line_without_a_node_or_a_label_taken() {
    assert_eq!(refused(TWO, label(1, "#a1"), "edit.unknown").parameter, Some("line"));
    refused(TWO, label(7, "#fn"), "name.invalid");
    // A value of that name is no label (R-17).
    gives(TWO, label(7, "#a"), "use core\n\nfn f(x: f64) -> (y: f64) {\n    a = core.add(x, 1)\n    #a: b = core.mul(a, 2)\n    y = b\n}\n");
    let labelled = "use core\n\nfn f(x: f64) -> (y: f64) {\n    #first: a = core.add(x, 1)\n    b = core.mul(a, 2)\n    y = b\n}\n";
    refused(labelled, label(7, "#first"), "name.taken");
}

// node.set_template

const FORMAT: &str = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{v} {w}\", v: x, w: x)\n    y = text\n}\n";

#[test]
fn a_template_keeps_the_wires_of_the_fields_that_stay() {
    gives(
        FORMAT,
        template("text", "\"{w} and {u}\""),
        "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{w} and {u}\", w: x)\n    y = text\n}\n",
    );
    // A new field is an input of its own, wired by name.
    let new = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"\")\n    y = text\n}\n";
    let written = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{u}\")\n    y = text\n}\n";
    gives(new, template("text", "\"{u}\""), written);
    gives(written, connect("x", "text.u"), "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{u}\", u: x)\n    y = text\n}\n");
    gives(written, set("text.u", "1.5"), "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{u}\", u: 1.5)\n    y = text\n}\n");
}

#[test]
fn a_format_without_its_template_gets_it_by_set_template_only() {
    let bare = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format()\n    y = text\n}\n";
    gives(bare, template("text", "\"{u}\""), "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{u}\")\n    y = text\n}\n");
    refused(bare, set("text.template", "\"{u}\""), "params.invalid");
}

#[test]
fn a_template_named_after_its_fields_is_written_in_its_place() {
    let named = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(v: x, template: \"{v}\")\n    y = text\n}\n";
    gives(
        named,
        template("text", "\"{w}\""),
        "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(template: \"{w}\")\n    y = text\n}\n",
    );
    // A field that reads a field of a value takes the entry of its wire with it.
    let read = "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{v}\", v: x.volts)\n    y = text\n}\n\nlayout {\n    wire x -> text.v via (50, 50)\n}\n";
    gives(read, template("text", "\"{w}\""), "use string\n\nfn f(x: f64) -> (y: string) {\n    text = string.format(\"{w}\")\n    y = text\n}\n");
}

#[test]
fn set_template_refuses_what_is_no_template_of_a_format() {
    let error = refused(FORMAT, template("text", "\"{v\""), "params.invalid");
    assert!(error.message.contains("nothing closes"), "the message of check: {error:?}");
    assert_eq!(refused(FORMAT, template("text", "x"), "params.invalid").parameter, Some("template"));
    assert_eq!(refused(FORMAT, template("text", "1.0"), "params.invalid").parameter, Some("template"));
    assert_eq!(refused(TWO, template("a", "\"{v}\""), "params.invalid").parameter, Some("node"));
}

// node.set_unit (#378)

fn unit(node: &str, unit: Option<&str>) -> Op {
    Op::NodeSetUnit { file: FILE.to_owned(), node: node.to_owned(), unit: unit.map(str::to_owned) }
}

/// `v = core.with_unit(…)` with what its arguments are, in `f(raw: f64) -> (y: f64)`.
fn with_unit(args: &str) -> String {
    format!("use core\n\nfn f(raw: f64) -> (y: f64) {{\n    v = core.with_unit({args})\n    y = raw\n}}\n")
}

/// Commands.md 6.7, `node.set_unit`, and acceptance-0.8.0.md, scenario 4, point 6: `with_unit` inserted, `V` chosen, then
/// `raw` wired gives `core.with_unit(raw, [V])`. The unit goes by position after its value (spec A.1 writes it so), a hole
/// where nothing gives the value yet (9.1), which the wire fills. Written by hand from that row and R-11.
#[test]
fn a_unit_goes_after_the_value_by_position() {
    gives(&with_unit(""), unit("v", Some("V")), &with_unit("?, [V]"));
    gives(&with_unit("?, [V]"), connect("raw", "v.x"), &with_unit("raw, [V]"));
    gives(&with_unit("raw"), unit("v", Some("V")), &with_unit("raw, [V]"));
    // A compound unit, as the text writes it.
    gives(&with_unit("raw"), unit("v", Some("kg/(m*s)")), &with_unit("raw, [kg/(m*s)]"));
    // `core.unitless` the same; a unit of another dimension is written, and `check` says so (`LC3005`).
    let unitless = "use core\n\nfn f(raw: f64) -> (y: f64) {\n    n = core.unitless(raw)\n    y = raw\n}\n";
    gives(unitless, unit("n", Some("mV")), "use core\n\nfn f(raw: f64) -> (y: f64) {\n    n = core.unitless(raw, [mV])\n    y = raw\n}\n");
}

/// The unit given is replaced where the call gives it, by position or by its name; `null` takes it away, and nothing is
/// left to take from a call that gives none.
#[test]
fn a_unit_is_replaced_in_its_place_or_taken_away() {
    gives(&with_unit("raw, [V]"), unit("v", Some("mV")), &with_unit("raw, [mV]"));
    gives(&with_unit("raw, unit: [V]"), unit("v", Some("A")), &with_unit("raw, unit: [A]"));
    gives(&with_unit("x: raw, unit: [V]"), unit("v", Some("A")), &with_unit("x: raw, unit: [A]"));
    gives(&with_unit("raw, [V]"), unit("v", None), &with_unit("raw"));
    gives(&with_unit("raw, unit: [V]"), unit("v", None), &with_unit("raw"));
    // The hole that held the place of the value goes with the unit (9.1): the call reads as before the unit came.
    gives(&with_unit("?, [V]"), unit("v", None), &with_unit(""));
    // Nothing to take away: no file is written.
    let unchanged = super::run(&super::text(&with_unit("raw")), unit("v", None)).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(unchanged.texts.is_empty(), "{unchanged:?}");
}

/// A text that is no unit is `params.invalid`, with the message of `check` for a name that the table does not have
/// (`LC2008`, "unknown unit"); so is a node that is not a `core.with_unit` or a `core.unitless`.
#[test]
fn set_unit_refuses_what_is_no_unit_or_no_such_node() {
    let error = refused(&with_unit("raw"), unit("v", Some("Vx")), "params.invalid");
    assert!(error.message.contains("unknown unit `Vx`"), "the message of check: {error:?}");
    assert_eq!(error.parameter, Some("unit"));
    for text in ["", "V]", "[V", "V, A", "V])\n    w = core.abs(raw", "2 V", "\"V\""] {
        assert_eq!(refused(&with_unit("raw"), unit("v", Some(text)), "params.invalid").parameter, Some("unit"), "{text:?}");
    }
    assert_eq!(refused(TWO, unit("a", Some("V")), "params.invalid").parameter, Some("node"));
    refused(&with_unit("raw"), unit("w", Some("V")), "edit.unknown");
}

// The unit of `core.unitless` from the wire on its input (#833)

/// The judge of the table, with the types of the values of [`unitless`] as the check writes them, and the one field of
/// `probe`.
struct Units;

impl Judge for Units {
    fn callable(&self, file: &str, call: &str) -> Lookup {
        Table.callable(file, call)
    }
    fn errors(&self, file: &str, text: &str) -> Vec<labcraft_types::Diagnostic> {
        Table.errors(file, text)
    }
    fn value_type(&self, _: &str, _: &str, _: u32, name: &str) -> crate::ValueType {
        let shown = match name {
            "raw" => "f64[V]",
            "bare" => "f64",
            "trace" => "[f64[V]]",
            "probe" => "Probe",
            _ => return crate::ValueType::default(),
        };
        crate::ValueType { kind: crate::TypeKind::Other, shown: shown.to_owned(), private: None }
    }
    fn fields_of(&self, _: &str, _: &str, _: u32, name: &str) -> Option<crate::FieldList> {
        let volts = crate::FieldShape { path: vec!["volts".to_owned()], ty: "f64[mV]".to_owned(), bounds: Vec::new() };
        (name == "probe").then(|| crate::FieldList { fields: vec![volts], complete: true })
    }
}

/// `n = core.unitless(…)` with what its arguments are, in a function whose inputs have a unit, none, or are an array.
fn unitless(args: &str) -> String {
    format!(
        "use core\n\nfn f(raw: f64[V], bare: f64, trace: [f64[V]], probe: Probe) -> (y: f64) {{\n    n = core.unitless({args})\n    y = bare\n}}\n"
    )
}

fn gives_units(before: &str, op: Op, after: &str) {
    let before = super::text(before);
    let mut files = Files::new();
    files.insert(FILE, &before);
    let edited = apply(&files, &op, &Units, &Limits::default()).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(edited.texts.get(FILE).map(String::as_str), Some(super::text(after).as_str()));
}

/// Issue #833, notation 2.6 and commands.md 6.7 (`wire.connect`): a wire of `f64[V]` on `x` of a `core.unitless` that has
/// no unit writes `[V]`, by position after the value as `node.set_unit` writes it (spec A.1), in the same command, so one
/// step. A field read on the way gives the unit of the field. Written by hand from those rows.
#[test]
fn a_wire_with_a_unit_writes_the_unit_of_a_unitless() {
    gives_units(&unitless(""), connect("raw", "n.x"), &unitless("raw, [V]"));
    gives_units(&unitless("?"), connect("raw", "n.x"), &unitless("raw, [V]"));
    gives_units(&unitless(""), connect("probe.volts", "n.x"), &unitless("probe.volts, [mV]"));
}

/// The same through a hole on a line of its own, which the wire fills (9.1).
#[test]
fn a_wire_to_a_hole_writes_the_unit_of_the_unitless_that_reads_it() {
    let hole = |args: &str| unitless(args).replace("    n =", "    b = ?\n    n =");
    gives_units(&hole("b"), connect("raw", "b"), &unitless("raw, [V]"));
    gives_units(&hole("b"), connect("probe.volts", "b"), &unitless("probe.volts, [mV]"));
    gives_units(&hole("b"), connect("bare", "b"), &unitless("bare"));
}

/// Issue #833: a unit already written is never changed, by its position or by its name.
#[test]
fn a_unit_already_written_stays() {
    gives_units(&unitless("?, [mV]"), connect("raw", "n.x"), &unitless("raw, [mV]"));
    gives_units(&unitless("?, unit: [mV]"), connect("raw", "n.x"), &unitless("raw, unit: [mV]"));
}

/// Issue #833: a wire whose type has no unit, or a value of a type that the check does not know, writes no unit: `check`
/// still says that it is missing (`LC2101`). Nor does an array of numbers with a unit, which `unitless` does not take
/// (spec A.1): written all the same with `accept_mismatch`, it stays without.
#[test]
fn a_wire_without_a_unit_writes_none() {
    gives_units(&unitless(""), connect("bare", "n.x"), &unitless("bare"));
    gives_units(&unitless(""), connect("probe", "n.x"), &unitless("probe"));
    let mut accepted = connect("trace", "n.x");
    if let Op::WireConnect { accept_mismatch, .. } = &mut accepted {
        *accept_mismatch = true;
    }
    gives_units(&unitless(""), accepted, &unitless("trace"));
    // `core.with_unit` takes a number without a unit: a wire of `f64[V]`, written all the same, gives it none (#833 is
    // about `core.unitless` alone).
    let mut accepted = connect("raw", "n.x");
    if let Op::WireConnect { accept_mismatch, .. } = &mut accepted {
        *accept_mismatch = true;
    }
    let with = |args: &str| unitless(args).replace("core.unitless", "core.with_unit");
    gives_units(&with(""), accepted, &with("raw"));
}

/// Issue #833 and commands.md 6.7 (`node.add` with `into`, which writes the wire as `wire.connect` writes it): a
/// `core.unitless` inserted into a wire of `f64[V]` takes `[V]`. Its value is named after its function (N-14), and its
/// line comes before the one that reads it (spec 5.2). Written by hand from those rows.
#[test]
fn a_unitless_inserted_into_a_wire_with_a_unit_takes_it() {
    let into = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "core.unitless".to_owned(),
        at: None,
        name: None,
        into: Some("raw -> y".to_owned()),
        within: Default::default(),
    };
    let before = "use core

fn f(raw: f64[V]) -> (y: f64) {
    y = core.abs(raw)
}
";
    let after = "use core

fn f(raw: f64[V]) -> (y: f64) {
    unitless = core.unitless(raw, [V])
    y = core.abs(unitless)
}
";
    gives_units(before, into, after);
}

// constant.set (#380)

fn set_named(constant: &str, value: &str) -> Op {
    Op::ConstantSet { file: FILE.to_owned(), constant: constant.to_owned(), value: value.to_owned() }
}

/// Commands.md 6.7, `constant.set`: the value of the line changes, and nothing else, its name, the wire that reads it and
/// its entries of `layout` staying. Written by hand from that row and spec 5.1 (`limit = 240 V` is a named constant).
#[test]
fn a_named_constant_takes_a_new_value_and_keeps_its_wires_and_place() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    limit = 240 V\n    a = core.add(x, limit)\n    y = a\n}\n\nlayout {\n    node limit at (10, 20)\n    wire limit -> a.b via (30, 20)\n}\n";
    let after = "use core\n\nfn f(x: f64) -> (y: f64) {\n    limit = 250 V\n    a = core.add(x, limit)\n    y = a\n}\n\nlayout {\n    node limit at (10, 20)\n    wire limit -> a.b via (30, 20)\n}\n";
    gives(before, set_named("limit", "250 V"), after);
    // The type is not judged (spec 3.4): a text where a voltage was is written, and `check` will say it.
    gives(
        before,
        set_named("limit", "\"high\""),
        "use core\n\nfn f(x: f64) -> (y: f64) {\n    limit = \"high\"\n    a = core.add(x, limit)\n    y = a\n}\n\nlayout {\n    node limit at (10, 20)\n    wire limit -> a.b via (30, 20)\n}\n",
    );
}

/// A string, an array, a variant and a hole that the line held are constants too (spec 5.1); `@4` names the line by where
/// it starts (commands.md 9.2: line 1 is `labcraft 1`, the header takes three lines).
#[test]
fn a_named_constant_is_named_as_a_node_and_holds_any_constant() {
    gives("fn f() -> () {\n    cmd = \"MEAS?\"\n}\n", set_named("cmd", "\"*IDN?\""), "fn f() -> () {\n    cmd = \"*IDN?\"\n}\n");
    gives("fn f() -> () {\n    cmd = \"MEAS?\"\n}\n", set_named("@4", "\"*IDN?\""), "fn f() -> () {\n    cmd = \"*IDN?\"\n}\n");
    gives("fn f() -> () {\n    ks = [1, 2]\n}\n", set_named("ks", "[1, 2, 3]"), "fn f() -> () {\n    ks = [1, 2, 3]\n}\n");
    gives("fn f() -> () {\n    k = ?\n}\n", set_named("k", "2.5 mV"), "fn f() -> () {\n    k = 2.5 mV\n}\n");
    gives("fn f() -> () {\n    k = 1\n}\n", set_named("k", "Verdict.Pass"), "fn f() -> () {\n    k = Verdict.Pass\n}\n");
}

/// Commands.md 6.7: `?`, a value, and a line that is not a named constant (a call, a wire, an output bound to a constant,
/// R-4) are `params.invalid`; a name of no node is `edit.unknown`.
#[test]
fn only_a_named_constant_takes_only_a_constant() {
    let before = "use core\n\nfn f(x: f64) -> (y: f64) {\n    limit = 240 V\n    a = core.add(x, limit)\n    y = a\n}\n";
    assert_eq!(refused(before, set_named("limit", "?"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(before, set_named("limit", " ? "), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(before, set_named("limit", "x"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(before, set_named("limit", "x.volts"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(before, set_named("limit", "core.add(1, 2)"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(before, set_named("a", "1.0"), "params.invalid").parameter, Some("constant"));
    assert_eq!(refused(before, set_named("y", "1.0"), "params.invalid").parameter, Some("constant"));
    assert_eq!(refused("fn f() -> (y: f64) {\n    y = 1.0\n}\n", set_named("y", "2.0"), "params.invalid").parameter, Some("constant"));
    assert_eq!(refused(before, set_named("nothing", "1.0"), "edit.unknown").parameter, Some("constant"));
}

/// Commands.md 9.11: `constant.set` takes a function reference too (`measure = one`, spec 4), and a line that holds one is
/// a named constant (spec 4: the name of a function is a constant). A function of the library of the file is named bare
/// (`g` of the table), one of another library by its qualified name, which brings its `use` (commands.md 9.2). Written by
/// hand from those and spec 5.2 (the `use` lines first).
#[test]
fn a_named_constant_takes_a_function_reference() {
    gives("fn f() -> () {\n    measure = 1\n}\n", set_named("measure", "g"), "fn f() -> () {\n    measure = g\n}\n");
    gives("fn f() -> () {\n    measure = g\n}\n", set_named("measure", "2.5 V"), "fn f() -> () {\n    measure = 2.5 V\n}\n");
    gives("fn f() -> () {\n    measure = g\n}\n", set_named("measure", "visa.read"), "use visa\n\nfn f() -> () {\n    measure = visa.read\n}\n");
    // A bare name that is no function keeps its refusal: a value, which comes first, and a name of nothing; and a line that
    // reads a value is no named constant.
    assert_eq!(refused("fn f(x: f64) -> () {\n    measure = 1\n}\n", set_named("measure", "x"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused("fn f() -> () {\n    measure = 1\n}\n", set_named("measure", "nowhere"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused("fn f(g: f64) -> () {\n    measure = 1\n}\n", set_named("measure", "g"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused("fn f(g: f64) -> () {\n    measure = g\n}\n", set_named("measure", "1"), "params.invalid").parameter, Some("constant"));
}

/// Commands.md 9.11 (decision of the owner, 2026-12-17): `input.set_constant` takes a function reference too, `g` of the
/// table, named bare; a value of the function stays a value, which a wire gives, and a name of nothing keeps its refusal.
/// By hand from 9.11 and spec 5.2.
#[test]
fn a_constant_on_an_input_can_be_a_function_reference() {
    gives(OPEN, set("s.a", "g"), &OPEN.replace("core.add()", "core.add(g)"));
    assert_eq!(refused(OPEN, set("s.a", "x"), "params.invalid").parameter, Some("value"));
    assert_eq!(refused(OPEN, set("s.a", "nowhere"), "params.invalid").parameter, Some("value"));
}

// input.set_element (spec 10.1)

fn set_element(to: &str, element: Option<&str>) -> Op {
    Op::InputSetElement { file: FILE.to_owned(), to: to.to_owned(), element: element.map(str::to_owned) }
}

const PANEL: &str = "\npanel {\n    control halt: button\n    control stop: button\n    indicator lamp: led\n}\n";

fn ui_get(argument: &str) -> String {
    format!("use ui\n\nfn f(x: bool) -> (y: bool) {{\n    p = ui.get({argument})\n    y = x\n}}\n{PANEL}")
}

/// Rule: the name of an element is written as the first argument of `ui.get`, in place of what the argument held.
/// Expected text by hand from spec 10.1 (the argument is the name) and 5.2.
#[test]
fn set_element_writes_the_name_in_place_of_the_argument() {
    gives(&ui_get("halt"), set_element("p.element", Some("stop")), &ui_get("stop"));
}

/// Rule: when the call does not give the argument yet, it is added by position, as `wire.connect` adds one.
#[test]
fn set_element_adds_a_missing_argument() {
    gives(&ui_get(""), set_element("p.element", Some("halt")), &ui_get("halt"));
}

/// Rule: `element: null` makes the argument the hole `?`, in its place; a hole or an absent argument is refused.
#[test]
fn set_element_null_leaves_a_hole() {
    gives(&ui_get("halt"), set_element("p.element", None), &ui_get("?"));
    refused(&ui_get("?"), set_element("p.element", None), "params.invalid");
    refused(&ui_get(""), set_element("p.element", None), "params.invalid");
}

/// Rule: a value wire held by the argument goes with its `wire` entry of `layout` (spec 11).
#[test]
fn set_element_replaces_a_wire_and_its_entry() {
    let before = format!("{}\nlayout {{\n    wire x -> p.element via (10, 10)\n}}\n", ui_get("x").trim_end_matches('\n'));
    let after = ui_get("halt");
    gives(&before, set_element("p.element", Some("halt")), &after);
    // The canonical entry names no input when the value reaches the node by one wire (`wire.route`): it goes too.
    let before = format!("{}\nlayout {{\n    wire x -> p via (10, 10)\n}}\n", ui_get("x").trim_end_matches('\n'));
    gives(&before, set_element("p.element", Some("halt")), &after);
}

/// Rule: an input that is no element parameter, and a text that is not one name, are `params.invalid`.
#[test]
fn set_element_refuses_a_value_parameter_and_a_text_that_is_no_name() {
    let before = "use ui\n\nfn f(x: bool) -> (y: bool) {\n    s = ui.set(halt, x)\n    y = s\n}\n\npanel {\n    control halt: button\n}\n";
    assert_eq!(refused(before, set_element("s.value", Some("halt")), "params.invalid").parameter, Some("to"));
    for name in ["1x", "a.b", ""] {
        assert_eq!(refused(&ui_get("halt"), set_element("p.element", Some(name)), "params.invalid").parameter, Some("element"), "{name}");
    }
}

/// Rule: a name that is no element is `LC2010`, with the code in the message (`LC5023` and `LC5024` need the file of the
/// function called, which this one-file check does not have: the tests of the session show them).
#[test]
fn set_element_refuses_a_name_that_check_finds_wrong() {
    let error = refused(&ui_get("halt"), set_element("p.element", Some("nothing")), "params.invalid");
    assert!(error.message.contains("LC2010"), "{error:?}");
    // For ui.get a name designates an element even if a value has it (R-1): a value `p` that is no element is `LC2010`.
    let two = format!("use ui\n\nfn f(x: bool) -> (y: bool) {{\n    p = ui.get(halt)\n    q = ui.get(halt)\n    y = x\n}}\n{PANEL}");
    let error = refused(&two, set_element("q.element", Some("p")), "params.invalid");
    assert!(error.message.contains("LC2010"), "{error:?}");
}

/// Rule: a call that does not give the element parameter yet is given it by position, as `wire.connect` adds an argument.
/// `wait_for(stop: element, n optional)`: `wait_for()` becomes `wait_for(halt)`, written by hand.
#[test]
fn set_element_gives_a_function_its_element() {
    let before = "fn f(x: bool) -> (y: i32) {\n    w = wait_for()\n    y = 0\n}\n\npanel {\n    control halt: button\n}\n";
    let after = "fn f(x: bool) -> (y: i32) {\n    w = wait_for(halt)\n    y = 0\n}\n\npanel {\n    control halt: button\n}\n";
    gives(before, set_element("w.stop", Some("halt")), after);
}

// node.set_types, and the type arguments of node.add (commands.md 9.10, spec 3.5)

fn types(node: &str, types: &[&str]) -> Op {
    Op::NodeSetTypes { file: FILE.to_owned(), node: node.to_owned(), types: types.iter().map(|ty| (*ty).to_owned()).collect() }
}

const QUEUE: &str = "use queue

fn f() -> (q: queue<f64>, err: error) {
    r, e = queue.new(capacity: 4)
    q = r
    err = e
}
";

#[test]
fn the_type_arguments_of_a_call_are_written_and_removed() {
    let typed = "use queue

fn f() -> (q: queue<f64>, err: error) {
    r, e = queue.new<f64[A]>(capacity: 4)
    q = r
    err = e
}
";
    gives(QUEUE, types("r", &["f64[A]"]), typed);
    // Written again, they replace those it had; none removes them.
    gives(typed, types("r", &[" bool "]), &typed.replace("<f64[A]>", "<bool>"));
    gives(typed, types("r", &[]), QUEUE);
}

#[test]
fn a_type_of_a_library_adds_its_use_and_renames_a_value_of_its_name() {
    let imported = "use queue
use visa

fn f() -> (q: queue<f64>, err: error) {
    r, e = queue.new<visa.Session>(capacity: 4)
    q = r
    err = e
}
";
    gives(QUEUE, types("r", &["visa.Session"]), imported);
    // Spec R-1, commands.md 9.2: `visa` becomes the name of a library, so the value of that name takes the suffix of N-14.
    let named = "use queue

fn f() -> (q: queue<f64>, err: error) {
    visa = 4
    r, e = queue.new(capacity: visa)
    q = r
    err = e
}
";
    let renamed = "use queue
use visa

fn f() -> (q: queue<f64>, err: error) {
    visa2 = 4
    r, e = queue.new<[visa.Session]>(capacity: visa2)
    q = r
    err = e
}
";
    gives(named, types("r", &["[visa.Session]"]), renamed);
}

#[test]
fn only_a_call_of_a_generic_function_takes_type_arguments() {
    // `g`, a function of the folder with no type variable: its type arguments are written by hand, and `check` says `LC3019`.
    let by_hand = "fn f(x: f64) -> (y: f64) {
    s = g<f64>(x)
    y = s
}
";
    let error = refused(by_hand, types("s", &["bool"]), "params.invalid");
    assert!(error.message.contains("`g` is no generic function"), "{error:?}");
    let error = refused(
        "fn f(x: f64) -> (y: f64) {
    c = 1.0
    y = x
}
",
        types("c", &["f64"]),
        "params.invalid",
    );
    assert!(error.message.contains("is not a call"), "{error:?}");
    let error = refused(QUEUE, types("r", &["f64", "bool"]), "params.invalid");
    assert!(error.message.contains("one type variable, and 2 types are given"), "{error:?}");
    let error = refused(QUEUE, types("r", &["f64["]), "params.invalid");
    assert!(error.message.contains("`f64[` does not read"), "{error:?}");
    refused(QUEUE, types("r", &["element bool"]), "params.invalid");
    refused(QUEUE, types("nowhere", &["f64"]), "edit.unknown");
    // None removes them from any call: the fix of that `LC3019`.
    gives(by_hand, types("s", &[]), &by_hand.replace("<f64>", ""));
}

fn add_node(call: &str) -> Op {
    Op::NodeAdd { file: FILE.to_owned(), call: call.to_owned(), at: None, name: None, into: None, within: Default::default() }
}

#[test]
fn node_add_writes_the_type_arguments_its_call_gives() {
    let empty = "fn f(x: f64) -> (y: f64) {
    y = x
}
";
    // Its output takes the name of the library numbered, as `array.repeat` gives `array2` (N-14, R-1).
    gives(
        empty,
        add_node("queue.new<f64[A]>"),
        "use queue

fn f(x: f64) -> (y: f64) {
    queue2, _ = queue.new<f64[A]>()
    y = x
}
",
    );
    gives(
        empty,
        add_node("queue.new<visa.Session>"),
        "use queue
use visa

fn f(x: f64) -> (y: f64) {
    queue2, _ = queue.new<visa.Session>()
    y = x
}
",
    );
    let error = refused(empty, add_node("core.add<f64>"), "params.invalid");
    assert_eq!(error.parameter, Some("call"), "{error:?}");
    refused(empty, add_node("queue.new<f64"), "params.invalid");
    refused(empty, add_node("queue.new<f64, bool>"), "params.invalid");
    refused(empty, add_node("queue.new<>"), "params.invalid");
    // A text that closes the list and goes on is refused, not cut to its first call.
    refused(empty, add_node("queue.new<f64>(capacity: 4) -> (x>"), "params.invalid");
    refused(empty, add_node("queue.new<f64 // a comment>"), "params.invalid");
    // Into a wire, what it calls is looked up without its type arguments: whatever the wires say, never `internal`.
    let wired = "fn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let into = Op::NodeAdd {
        file: FILE.to_owned(),
        call: "queue.new<f64>".to_owned(),
        at: None,
        name: None,
        into: Some("x -> y".to_owned()),
        within: Default::default(),
    };
    if let Err(error) = super::run(&super::text(wired), into) {
        assert_ne!(error.code, "internal", "{error:?}");
    }
}
