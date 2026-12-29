//! The names that the commands give to values by themselves (visual notation N-14): never one that R-1 refuses, that of a
//! type of the library whose variants or fields a path can name, or that of an element of the panel, and never one name for two
//! values of the body that receives the nodes surrounded. The names expected are worked out by hand: the name that the row of the
//! command gives (commands.md 6.7), which a test of a type numbers once more than without the type (`x` gives `x2`, `v2` gives `v3`).

use std::sync::Arc;

use serde_json::{Value, json};

use super::{bench, drawn, ok, text};
use crate::{Memory, Session};

/// `main.lcf` in the tests of `node.add`: `y` alone.
const PLAIN: &str = "use dev\n\nfn main() -> (y: f64) {\n    y = 1.0\n}\n";
/// A function of the library `dev` whose output is named `x`.
const MAKE: (&str, &str) = ("dev/make.lcf", "fn make() -> (x: f64) {\n    x = 1.0\n}\n");

/// What a command gave, and the project after it.
struct Done {
    result: Value,
    memory: Arc<Memory>,
    main: String,
    /// The codes of `library.check`.
    codes: Vec<String>,
}

/// The project of `main`, the text of `main.lcf`, and `others`; each text after its line `labcraft 1`.
fn project(main: &str, others: &[(&str, &str)]) -> (Session, Arc<Memory>) {
    let files: Vec<(&str, String)> = [("main.lcf", main)].iter().chain(others).map(|(name, rest)| (*name, format!("labcraft 1\n\n{rest}"))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, text.as_str())).collect();
    bench(&files)
}

/// The command `id` on `main.lcf`, in the [`project`] of `main` and `others`.
#[track_caller]
fn run(main: &str, others: &[(&str, &str)], id: &str, mut params: Value) -> Done {
    let (mut session, memory) = project(main, others);
    params["file"] = json!("main.lcf");
    let result = ok(&mut session, id, params);
    let report = ok(&mut session, "library.check", json!({}));
    let codes = report["diagnostics"].as_array().into_iter().flatten().filter_map(|found| found["code"].as_str()).map(str::to_owned).collect();
    let main = text(&memory, "/p/main.lcf");
    Done { result, memory, main, codes }
}

/// In a library that has the type `ty`, an enumeration, the command writes each text of `written` in `main.lcf`, and `check`
/// finds no name that R-1 refuses.
#[track_caller]
fn leaves(ty: &str, main: &str, others: &[(&str, &str)], id: &str, params: Value, written: &[&str]) -> Done {
    let (file, declared) = (format!("{ty}.lct"), format!("type {ty} = enum {{ Fast, Slow }}\n"));
    let done = run(main, &[&[(file.as_str(), declared.as_str())][..], others].concat(), id, params);
    for expected in written {
        assert!(done.main.contains(expected), "{id}, {expected}: {}", done.main);
    }
    assert!(!done.codes.iter().any(|code| code == "LC2014"), "{id}: {:?}\n{}", done.codes, done.main);
    done
}

/// `node.add` and `constant.add`: a node after its output `x`, a struct after its type (`StepResult` gives `step_result`), a
/// constant `constant`.
#[test]
fn a_node_added_leaves_the_name_of_a_type() {
    let done = leaves("x", PLAIN, &[MAKE], "node.add", json!({ "call": "dev.make" }), &["    x2 = dev.make()\n"]);
    assert_eq!(done.result["names"]["node"], "x2");
    assert_eq!(done.result["summary"]["errors"], 0, "{}", done.result);
    let built = ("StepResult.lct", "type StepResult = struct { low: f64 }\n");
    leaves("step_result", PLAIN, &[MAKE, built], "node.add", json!({ "call": "StepResult" }), &["    step_result2 = StepResult"]);
    leaves("constant", PLAIN, &[MAKE], "constant.add", json!({ "value": "1.5" }), &["    constant2 = 1.5\n"]);
}

/// `structure.surround` (commands.md 9.6): what the head of a new structure binds, the values that it gives outside, which
/// take a suffix inside or the name of their node, and the carry of the error chain.
#[test]
fn a_new_structure_leaves_the_name_of_a_type() {
    let surround = "structure.surround";
    let handled = "fn main(e: error) -> () {\n}\n";
    leaves("other", handled, &[], surround, json!({ "kind": "handle", "selector": "e" }), &["        _(other2) =>"]);
    let readings = "fn main(readings: [f64]) -> () {\n}\n";
    leaves("reading", readings, &[], surround, json!({ "kind": "for", "over": "readings" }), &["for reading2 in readings"]);
    let state = ("State.lct", "type State = enum { Value(f64), Missing }\n");
    let matched = "fn main(state: State) -> () {\n}\n";
    leaves("value", matched, &[state], surround, json!({ "kind": "match", "selector": "state" }), &["        State.Value(value2) =>"]);
    let nodes = "use core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    b = core.neg(x)\n    y = core.abs(b)\n}\n";
    let around = |node: &str| json!({ "kind": "match", "selector": "on", "nodes": [node] });
    leaves("b2", nodes, &[], surround, around("b"), &["    b = match on", "b3 = core.neg(x)\n", "yield b3\n"]);
    leaves("abs", nodes, &[], surround, around("y"), &["    y = match on", "abs2 = core.abs(b)\n", "yield abs2\n"]);
    let chain = "use time\n\nfn main() -> (done: error) {\n    e1 = time.wait(1 s)\n    e2 = time.wait(1 s, err: e1)\n    done = time.wait(1 s, err: e2)\n}\n";
    leaves("err", chain, &[], surround, json!({ "kind": "loop", "nodes": ["e2"] }), &["loop carry err2 = e1", "time.wait(1 s, err: err2)\n"]);
}

/// `structure.surround` around two nodes bound to outputs of the function that call the same function: each takes inside the name
/// that inserting the node would give, and the name of the second node is numbered (commands.md 9.6, N-14). By hand: `core.abs`
/// gives `abs`, then `abs2`, in the order of the lines, and the outputs keep `y` and `z`.
#[test]
fn two_nodes_of_one_function_surrounded_take_two_names() {
    let nodes = "use core\n\nfn main(a: f64, b: f64, on: bool) -> (y: f64, z: f64) {\n    y = core.abs(a)\n    z = core.abs(b)\n}\n";
    let done = run(nodes, &[], "structure.surround", json!({ "kind": "match", "selector": "on", "nodes": ["y", "z"] }));
    let renamed = json!([{ "file": "main.lcf", "from": "y", "to": "abs" }, { "file": "main.lcf", "from": "z", "to": "abs2" }]);
    assert_eq!(done.result["renamed"], renamed, "{}", done.main);
    let surrounded = "    y, z = match on {\n        true => {\n            abs = core.abs(a)\n            abs2 = core.abs(b)\n            yield (abs, abs2)\n        }\n        false => yield (?, ?)\n    }\n}\n";
    assert!(done.main.contains(surrounded), "{}", done.main);
    assert!(!done.codes.iter().any(|code| code == "LC2012"), "{:?}\n{}", done.codes, done.main);
}

/// `structure.surround` around a value `abs` read outside, then a node of `core.abs` bound to an output of the function. By hand
/// (commands.md 9.6, N-14): `abs` takes a suffix inside, `abs2`; inserting the node gives `abs`, which the output of the structure
/// keeps, then `abs2`, which the first value has taken, so `abs3`.
#[test]
fn a_node_of_an_output_surrounded_leaves_the_name_that_a_value_before_it_takes() {
    let nodes =
        "use core\n\nfn main(a: f64, b: f64, on: bool) -> (y: f64, z: f64) {\n    abs = core.abs(a)\n    y = core.abs(b)\n    z = core.neg(abs)\n}\n";
    let done = run(nodes, &[], "structure.surround", json!({ "kind": "match", "selector": "on", "nodes": ["abs", "y"] }));
    let renamed = json!([{ "file": "main.lcf", "from": "abs", "to": "abs2" }, { "file": "main.lcf", "from": "y", "to": "abs3" }]);
    assert_eq!(done.result["renamed"], renamed, "{}", done.main);
    let surrounded = "    abs, y = match on {\n        true => {\n            abs2 = core.abs(a)\n            abs3 = core.abs(b)\n            yield (abs2, abs3)\n        }\n        false => yield (?, ?)\n    }\n    z = core.neg(abs)\n}\n";
    assert!(done.main.contains(surrounded), "{}", done.main);
    assert!(!done.codes.iter().any(|code| code == "LC2012"), "{:?}\n{}", done.codes, done.main);
}

/// `structure.surround` with `params` on `main.lcf`, a program without an error, writes `written`, and `check` finds no error in it.
#[track_caller]
fn surrounds(main: &str, params: Value, written: &str) {
    surrounds_among(&[], main, params, written);
}

/// [`surrounds`], in a project that has the files `others` too.
#[track_caller]
fn surrounds_among(others: &[(&str, &str)], main: &str, params: Value, written: &str) {
    let report = ok(&mut project(main, others).0, "library.check", json!({}));
    assert_eq!(report["summary"]["errors"], 0, "{report}");
    let done = run(main, others, "structure.surround", params);
    assert!(done.main.contains(written), "{:?}\n{}", done.codes, done.main);
    assert_eq!(done.result["summary"]["errors"], 0, "{:?}\n{}", done.codes, done.main);
}

/// The clause of a new `for` and the carry of the error chain are two values of one body. By hand (commands.md 9.6, N-14): the
/// element of `errs` is `err`, so the carry, named `err` and numbered when taken, is `err2`, which the node and the `next` name;
/// `e2` ends in a digit, so its value inside is `e2_2`. Where the input of the chain is itself named `err`, the element of `errs` is
/// numbered, `err2`, and the carry takes the next number, `err3`.
#[test]
fn the_carry_of_the_error_chain_leaves_the_name_of_the_element_of_a_new_for() {
    let chain = "use time\n\nfn main(errs: [f64]) -> (done: error) {\n    e1 = time.wait(1 s)\n    e2 = time.wait(1 s, err: e1)\n    done = time.wait(1 s, err: e2)\n}\n";
    let written = "    e2 = for err in errs, carry err2 = e1 {\n        e2_2 = time.wait(1 s, err: err2)\n        next err2 = e2_2\n    }\n    done = time.wait(1 s, err: e2)\n}\n";
    surrounds(chain, json!({ "kind": "for", "over": "errs", "nodes": ["e2"] }), written);
    let from_input =
        "use time\n\nfn main(errs: [f64], err: error) -> (done: error) {\n    e2 = time.wait(1 s, err: err)\n    done = time.wait(1 s, err: e2)\n}\n";
    let written = "    e2 = for err2 in errs, carry err3 = err {\n        e2_2 = time.wait(1 s, err: err3)\n        next err3 = e2_2\n    }\n    done = time.wait(1 s, err: e2)\n}\n";
    surrounds(from_input, json!({ "kind": "for", "over": "errs", "nodes": ["e2"] }), written);
}

/// The clause of a new `for` and a value read outside, renamed inside, are two values of one body, and the clause takes its name
/// first: the preview shows that name before it knows the nodes (notation 2.7). By hand (commands.md 9.6, N-14): the element of
/// `b2s` is `b2`, which is free; `b` takes a suffix inside, and `b2` is taken, so `b3`. Outside, `b` becomes an array, which
/// `core.eq` takes as it takes a number.
#[test]
fn a_value_surrounded_leaves_the_name_of_the_element_of_a_new_for() {
    let nodes = "use core\n\nfn main(b2s: [f64], a: f64) -> (y: bool) {\n    b = core.neg(a)\n    y = core.eq(b, b)\n}\n";
    let written = "    b = for b2 in b2s {\n        b3 = core.neg(a)\n        collect b3\n    }\n    y = core.eq(b, b)\n}\n";
    surrounds(nodes, json!({ "kind": "for", "over": "b2s", "nodes": ["b"] }), written);
}

/// A new `for` around values that have the name of its element, or that name numbered. By hand (commands.md 9.6, N-14):
/// - the element of `readings` is `reading`, taken, so `reading2`, and the value `reading` is `reading3` inside;
/// - the element of `bs` is `b`, and `b` and `b2` are taken, so `b3`; inside, in the order of the lines, `b` is `b4`, and `b2`,
///   which ends in a digit, `b2_2`.
#[test]
fn values_surrounded_that_have_the_name_of_the_element_of_a_new_for_are_numbered_after_it() {
    let g = ("g.lcf", "fn g(a: f64) -> (y: f64) {\n    y = a\n}\n");
    let one = "use core\n\nfn main(a: f64, readings: [f64]) -> (y: bool) {\n    reading = g(a)\n    y = core.eq(reading, reading)\n}\n";
    let written =
        "    reading = for reading2 in readings {\n        reading3 = g(a)\n        collect reading3\n    }\n    y = core.eq(reading, reading)\n}\n";
    surrounds_among(&[g], one, json!({ "kind": "for", "over": "readings", "nodes": ["reading"] }), written);
    let two = "use core\n\nfn main(a: f64, bs: [f64]) -> (y: bool) {\n    b = core.neg(a)\n    b2 = core.abs(b)\n    y = core.eq(b, b2)\n}\n";
    let written = "    b, b2 = for b3 in bs {\n        b4 = core.neg(a)\n        b2_2 = core.abs(b4)\n        collect b4\n        collect b2_2\n    }\n    y = core.eq(b, b2)\n}\n";
    surrounds(two, json!({ "kind": "for", "over": "bs", "nodes": ["b", "b2"] }), written);
}

/// What an arm of a new `handle` or of a new `match` binds and a value read outside, renamed inside, have two names. By hand
/// (commands.md 9.6, N-14): the last arm of the `handle` binds `other`, taken, so `other2`, and the value `other` is `other3` inside;
/// the variant that holds an `f64` binds `value`, taken, so `value2`, and the value `value` is `value3` inside. One error enters the
/// node and one leaves it, so the arm without the node yields the error that enters.
#[test]
fn a_value_surrounded_leaves_the_name_that_an_arm_of_the_new_structure_binds() {
    let handled = "use time\n\nfn main(e: error) -> (done: error) {\n    other = time.wait(1 s, err: e)\n    done = time.wait(1 s, err: other)\n}\n";
    let written = "    other = handle e {\n        ok => {\n            other3 = time.wait(1 s, err: e)\n            yield other3\n        }\n        _(other2) => yield e\n    }\n    done = time.wait(1 s, err: other)\n}\n";
    surrounds(handled, json!({ "kind": "handle", "selector": "e", "nodes": ["other"] }), written);
    let state = ("State.lct", "type State = enum { Value(f64), Missing }\n");
    let matched = "use time\n\nfn main(state: State, e: error) -> (done: error) {\n    value = time.wait(1 s, err: e)\n    done = time.wait(1 s, err: value)\n}\n";
    let written = "    value = match state {\n        State.Value(value2) => {\n            value3 = time.wait(1 s, err: e)\n            yield value3\n        }\n        State.Missing => yield e\n    }\n    done = time.wait(1 s, err: value)\n}\n";
    surrounds_among(&[state], matched, json!({ "kind": "match", "selector": "state", "nodes": ["value"] }), written);
}

/// The clause of a new `for` and a node bound to an output of the function, which takes inside the name that inserting the node
/// gives, are two values of one body. By hand (commands.md 9.6, N-14):
/// - the element of `sums` is `sum`, and inserting the node of `core.add` gives `sum`, taken, so `sum2`; the output `y` receives an
///   array, which is `LC3003`;
/// - the element of `errs` is `err`, and inserting the node of `time.wait` gives `err`, taken, so `err2`; the carry of the error
///   chain, named last, is `err3`.
#[test]
fn a_node_of_an_output_surrounded_leaves_the_name_of_the_element_of_a_new_for() {
    let sum = "use core\n\nfn main(a: f64, sums: [f64]) -> (y: f64) {\n    y = core.add(a, 1.0)\n}\n";
    let done = run(sum, &[], "structure.surround", json!({ "kind": "for", "over": "sums", "nodes": ["y"] }));
    let written = "    y = for sum in sums {\n        sum2 = core.add(a, 1.0)\n        collect sum2\n    }\n}\n";
    assert!(done.main.contains(written), "{:?}\n{}", done.codes, done.main);
    assert_eq!(done.codes, ["LC3003"], "{}", done.main);
    let chain = "use time\n\nfn main(errs: [f64], e: error) -> (done: error) {\n    done = time.wait(1 s, err: e)\n}\n";
    let written = "    done = for err in errs, carry err3 = e {\n        err2 = time.wait(1 s, err: err3)\n        next err3 = err2\n    }\n}\n";
    surrounds(chain, json!({ "kind": "for", "over": "errs", "nodes": ["done"] }), written);
}

/// The clause of a new `for` over a hole and a value read outside, renamed inside, are two values of one body. By hand (commands.md
/// 9.6, N-14): the clause is named `item`, taken, so `item2`, and the value `item` is `item3` inside. The hole is `LC2101`.
#[test]
fn a_value_surrounded_leaves_the_name_of_the_element_of_a_new_for_over_a_hole() {
    let nodes = "use core\n\nfn main(a: f64) -> (y: bool) {\n    item = core.neg(a)\n    y = core.eq(item, item)\n}\n";
    let done = run(nodes, &[], "structure.surround", json!({ "kind": "for", "over": "?", "nodes": ["item"] }));
    let written = "    item = for item2 in ? {\n        item3 = core.neg(a)\n        collect item3\n    }\n    y = core.eq(item, item)\n}\n";
    assert!(done.main.contains(written), "{:?}\n{}", done.codes, done.main);
    assert_eq!(done.codes, ["LC2101"], "{}", done.main);
}

/// The value that the arm of a new `events` binds and a value read outside, renamed inside, are two values of one body. By hand
/// (commands.md 9.6, N-14): `x` takes a suffix inside, and the arm binds `x2`, so `x3`.
#[test]
fn a_value_surrounded_leaves_the_name_of_the_value_of_the_event() {
    let nodes = "use core\n\nfn main(level: notifier<f64>, a: f64) -> (y: f64) {\n    x = core.neg(a)\n    y = core.abs(x)\n}\n";
    let written =
        "    x = events {\n        level(x2) => {\n            x3 = core.neg(a)\n            yield x3\n        }\n    }\n    y = core.abs(x)\n}\n";
    surrounds(nodes, json!({ "kind": "events", "arm": "level(x2)", "nodes": ["x"] }), written);
}

/// The value that the arm of a new `events` binds and a node bound to an output of the function are two values of one body. By hand
/// (commands.md 9.6, N-14): inserting the node of `core.abs` gives `abs`, which the arm binds, so `abs2`; the output keeps `y`.
#[test]
fn a_node_of_an_output_surrounded_leaves_the_name_of_the_value_of_the_event() {
    let node = "use core\n\nfn main(level: notifier<f64>, a: f64) -> (y: f64) {\n    y = core.abs(a)\n}\n";
    let written = "    y = events {\n        level(abs) => {\n            abs2 = core.abs(a)\n            yield abs2\n        }\n    }\n}\n";
    surrounds(node, json!({ "kind": "events", "arm": "level(abs)", "nodes": ["y"] }), written);
}

/// The commands of a part of a structure: the clause and the outputs that they name after a value, `collected` or `value`, the
/// output of a carry, and what stands in place of a carry that goes.
#[test]
fn a_part_of_a_structure_leaves_the_name_of_a_type() {
    let on = |mut params: Value| {
        params["structure"] = json!("#l");
        params
    };
    let repeated = "fn main(xs: [f64], readings: [f64], k: f64) -> () {\n    #l: _ = for x in xs {\n    }\n}\n";
    leaves("reading", repeated, &[], "structure.add_clause", on(json!({ "over": "readings" })), &["for x in xs, reading2 in readings"]);
    leaves("collected", repeated, &[], "structure.add_collect", on(json!({ "value": "2.5" })), &["    #l: collected2 = for x in xs"]);
    leaves("k2", repeated, &[], "structure.add_carry", on(json!({ "name": "k", "initial": "k" })), &["    #l: k3 = for x in xs, carry k = k"]);
    let matched = "fn main(on: bool) -> () {\n    #l: _ = match on {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    leaves("value", matched, &[], "structure.add_yield", on(json!({ "arm": "true", "value": "2.5" })), &["    #l: value2 = match on"]);
    // A node that binds the `next` of the carry binds a value named after it, while the carry has its name.
    let carried =
        "use core\n\nfn main() -> () {\n    #l: t = loop carry acc = 0.0 {\n        next acc = core.add(1.0, 2.0)\n        until true\n    }\n}\n";
    let passage = on(json!({ "part": "carry acc", "to": "collect" }));
    leaves("acc2", carried, &[], "structure.set_passage", passage, &["        acc3 = core.add(1.0, 2.0)\n", "        collect acc3\n"]);
    // The line of the constant beside the input `s`, then the node that bound the `next`.
    let started =
        "use core\n\nfn main(s: i64) -> () {\n    #l: t = loop carry s = 5 {\n        next s = core.add(s, 1)\n        until true\n    }\n}\n";
    let inlined = &["    s3 = 5\n", "        s4 = core.add(s3, 1)\n"];
    leaves("s2", started, &[], "structure.inline_carry", on(json!({ "carry": "s" })), inlined);
}

/// Out of an arm, out of a loop, from an output without a name, and with the end of a wire left open: `v` read outside the
/// structure that holds it gives an output `v2`, and `a` of two arms, `a2` in one.
#[test]
fn a_wire_leaves_the_name_of_a_type() {
    let arm = "use core\n\nfn main(on: bool, x: f64) -> (y: f64) {\n    #m: _ = match on {\n        true => {\n            v = core.abs(x)\n        }\n        false => {\n        }\n    }\n    y = core.neg(?)\n}\n";
    let done = leaves("v2", arm, &[], "wire.connect", json!({ "from": "v", "to": "y.x" }), &["    #m: v3 = match on", "    y = core.neg(v3)\n"]);
    assert_eq!(done.result["names"]["output"], "v3");
    let looped = "use core\n\nfn main(xs: [f64]) -> (y: f64) {\n    #l: _ = for x in xs {\n        v = core.abs(x)\n    }\n    y = core.neg(?)\n}\n";
    let last = json!({ "from": "v", "to": "y.x", "through": "last" });
    leaves("v2", looped, &[], "wire.connect", last, &["    #l: v3 = for x in xs", "    y = core.neg(v3)\n"]);
    let two = ("dev/two.lcf", "fn two() -> (a: f64, x: f64) {\n    a = 1.0\n    x = 2.0\n}\n");
    let unnamed = "use core\nuse dev\n\nfn main() -> (y: f64) {\n    a, _ = dev.two()\n    y = core.neg(?)\n}\n";
    leaves("x", unnamed, &[two], "wire.connect", json!({ "from": "a.x", "to": "y.x" }), &["    a, x2 = dev.two()\n", "    y = core.neg(x2)\n"]);
    let arms = "use core\n\nfn main(on: bool, x: f64) -> () {\n    #m: _ = match on {\n        true => {\n            a = core.abs(x)\n        }\n        false => {\n            a = core.neg(x)\n        }\n    }\n}\n";
    let open = json!({ "from": "a", "inside": "#m", "arm": "true", "at": [200, 120] });
    leaves(
        "a2",
        arms,
        &[],
        "wire.leave",
        open,
        &["            a3 = core.abs(x)\n", "            a = core.neg(x)\n", "    wire a3 -> ? at (200, 120)\n"],
    );
}

/// A node moved into an arm keeps the name of its value outside and takes a suffix inside; the node of an output takes the name
/// that inserting the node would have given, when the output or its wire goes, and inside an arm that the node moves into; a value
/// named after a library that a command imports takes a suffix.
#[test]
fn a_value_renamed_by_a_command_leaves_the_name_of_a_type() {
    let moved = "use core\n\nfn main(on: bool, x: f64) -> (y: f64) {\n    a = core.abs(x)\n    #m: _ = match on {\n        true => {\n        }\n        false => {\n        }\n    }\n    y = core.neg(a)\n}\n";
    let into = json!({ "nodes": ["a"], "inside": "#m", "arm": "true" });
    leaves("a2", moved, &[], "node.reframe", into, &["    #m: a = match on", "            a3 = core.abs(x)\n", "            yield a3\n"]);
    let given = "use dev\n\nfn main() -> (y: f64) {\n    y = dev.make()\n}\n";
    leaves("x", given, &[MAKE], "signature.remove", json!({ "terminal": "output y" }), &["    x2 = dev.make()\n"]);
    leaves("x", given, &[MAKE], "wire.disconnect", json!({ "wire": "y -> output y" }), &["    x2 = dev.make()\n"]);
    let beside = "use dev\n\nfn main(on: bool) -> (y: f64) {\n    #m: _ = match on {\n        true => {\n        }\n        false => {\n        }\n    }\n    y = dev.make()\n}\n";
    let into = json!({ "nodes": ["y"], "inside": "#m", "arm": "true" });
    leaves("x", beside, &[MAKE], "node.reframe", into, &["    #m: y = match on", "            x2 = dev.make()\n", "            yield x2\n"]);
    let named = "fn main() -> () {\n    dev = 1.0\n}\n";
    leaves("dev2", named, &[MAKE], "node.add", json!({ "call": "dev.make", "name": "made" }), &["    dev3 = 1.0\n", "    made = dev.make()\n"]);
}

/// `fragment.paste`: a line, and the clause or the carry of a loop, named as a type or as a library, take a suffix, their readers
/// following.
#[test]
fn a_paste_leaves_the_name_of_a_type() {
    let pasted = |body: &str| json!({ "text": format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{body}}}\n"), "at": [0, 0] });
    let done =
        leaves("x", PLAIN, &[MAKE], "fragment.paste", pasted("    x = 1.0\n    z = core.neg(x)\n"), &["    x2 = 1.0\n", "    z = core.neg(x2)\n"]);
    assert_eq!(done.result["renamed"], json!([{ "file": "main.lcf", "from": "x", "to": "x2" }]));
    let each = pasted("    v = [1.0, 2.0]\n    #l: _ = for x in v {\n        w = core.neg(x)\n    }\n");
    leaves("x", PLAIN, &[MAKE], "fragment.paste", each, &["for x2 in v", "        w = core.neg(x2)\n"]);
    // The file imports `dev` and the paste brings `use core`: neither names a value. `core2` is a type, so `core3`.
    let libraries = pasted("    v = [1.0, 2.0]\n    #l: t = for dev in v, carry core = 0.0 {\n        next core = core.add(dev, core)\n    }\n");
    let written = &["for dev2 in v, carry core3 = 0.0", "        next core3 = core.add(dev2, core3)\n"];
    leaves("core2", PLAIN, &[MAKE], "fragment.paste", libraries, written);
    // The elements `gain` and `level` show an input and an output, which the head of a loop can hide (R-1, R-3): they keep their names.
    let shown = "fn main(gain: f64) -> (level: f64) {\n    level = gain\n}\n\npanel {\n    control gain: numeric\n    indicator level: numeric\n}\n";
    let hiding = pasted("    v = [1.0, 2.0]\n    #l: t = for gain in v, carry level = 0.0 {\n        next level = core.add(gain, level)\n    }\n");
    let written = &["for gain in v, carry level = 0.0", "        next level = core.add(gain, level)\n"];
    leaves("x", shown, &[], "fragment.paste", hiding, written);
    // R-1 refuses to a value the name of an element parameter (spec 10.1), at the head of a loop too.
    let element = "fn main(stop: element bool) -> () {\n}\n";
    let named = pasted("    v = [1.0, 2.0]\n    #l: _ = for stop in v {\n        w = core.neg(stop)\n    }\n");
    leaves("x", element, &[], "fragment.paste", named, &["for stop2 in v", "        w = core.neg(stop2)\n"]);
}

/// `function.extract`: an error that enters and one that leaves become no `err` where `err` is a type (commands.md 9.8, as when
/// another value has that name), and the node that keeps an open wire beside the input `err` takes the first free name.
#[test]
fn a_function_made_of_nodes_leaves_the_name_of_a_type() {
    let chain = "use time\n\nfn main() -> (done: error) {\n    e1 = time.wait(1 s)\n    e2 = time.wait(2 s, err: e1)\n    done = time.wait(3 s, err: e2)\n}\n";
    let done = leaves("err", chain, &[], "function.extract", json!({ "nodes": ["e2"], "name": "again" }), &["    e2 = again(e1)\n"]);
    let made = text(&done.memory, "/p/again.lcf");
    assert!(made.contains("fn again(e1: error) -> (e2: error) {\n    e2 = time.wait(2 s, err: e1)\n}\n"), "{made}");
    let open = "use time\n\nfn main(d: duration) -> (err: error) {\n    e1 = time.wait(d)\n    err = time.wait(d, err: e1)\n}\n\nlayout {\n    node e1 at (100, 40)\n    node err at (300, 40)\n    wire err -> ? at (500, 190)\n}\n";
    let done = leaves("err2", open, &[], "function.extract", json!({ "nodes": ["err"], "name": "mid" }), &[]);
    let made = text(&done.memory, "/p/mid.lcf");
    for expected in ["    err3 = time.wait(d, err: err)\n", "    err = err3\n", "    wire err3 -> ? at ("] {
        assert!(made.contains(expected), "{expected}: {made}");
    }
}

/// R-1 refuses to a value the name of an element of the panel that is neither an input nor an output (spec 10.1): the names that
/// the commands give leave it too.
#[test]
fn a_node_added_or_pasted_leaves_the_name_of_an_element() {
    let main = format!("{PLAIN}\npanel {{\n    control x: numeric(default: 0.0)\n}}\n");
    let pasted = json!({ "text": "labcraft 1\n\nfn clipboard() -> () {\n    x = 2.0\n}\n", "at": [0, 0] });
    for (id, params, written) in [("node.add", json!({ "call": "dev.make" }), "    x2 = dev.make()\n"), ("fragment.paste", pasted, "    x2 = 2.0\n")]
    {
        let done = run(&main, &[MAKE], id, params);
        assert!(done.main.contains(written), "{id}: {}", done.main);
        assert!(!done.codes.iter().any(|code| code == "LC2014"), "{id}: {:?}\n{}", done.codes, done.main);
    }
}

/// The names that R-1 leaves to a value (spec 3.2): that of an opaque type, of an alias of one, and of a type of another library;
/// `check` says nothing either of a value named as an alias of a type that does not exist (`LC2003`, the mistake of the alias).
#[test]
fn a_node_added_takes_the_name_of_a_type_that_no_path_can_name() {
    let takes = |types: &[(&str, &str)], codes: &[&str]| {
        let done = run(PLAIN, &[&[MAKE][..], types].concat(), "node.add", json!({ "call": "dev.make" }));
        assert_eq!(done.result["names"]["node"], "x", "{types:?}");
        assert_eq!(done.codes, codes, "{types:?}: {}", done.main);
    };
    takes(&[("x.lct", "type x = opaque\n")], &[]);
    takes(&[("conn.lct", "type conn = opaque\n"), ("x.lct", "type x = conn\n")], &[]);
    takes(&[("other/x.lct", "type x = enum { Fast, Slow }\n")], &[]);
    takes(&[("x.lct", "type x = nowhere\n")], &["LC2003"]);
}

/// A name that the caller gives is judged as any text, by `check` (commands.md 9.1), and is never numbered behind their back; a
/// label is no value, so a type does not number it.
#[test]
fn a_name_that_the_caller_gives_and_a_label_keep_the_name_of_a_type() {
    let ty = ("x.lct", "type x = enum { Fast, Slow }\n");
    let done = run(PLAIN, &[MAKE, ty], "node.add", json!({ "call": "dev.make", "name": "x" }));
    assert!(done.main.contains("    x = dev.make()\n"), "{}", done.main);
    assert_eq!(done.codes, ["LC2014"], "{}", done.main);
    let beep = [("dev/x.lcf", "fn x() -> () {\n}\n"), ty];
    let done = run(PLAIN, &beep, "node.add", json!({ "call": "dev.x" }));
    assert_eq!(done.result["names"]["node"], "#x", "{}", done.main);
    // `#q` is taken, so `#q2`, though `q2` is a type.
    let labelled = "use dev\n\nfn main() -> () {\n    #q: dev.x()\n}\n";
    let fragment = json!({ "text": "labcraft 1\n\nuse dev\n\nfn clipboard() -> () {\n    #q: dev.x()\n    #x: dev.x()\n}\n", "at": [0, 0] });
    let q2 = ("q2.lct", "type q2 = enum { Fast, Slow }\n");
    let done = run(labelled, &[beep[0], ty, q2], "fragment.paste", fragment);
    assert!(done.main.contains("    #q2: dev.x()\n") && done.main.contains("    #x: dev.x()\n"), "{}", done.main);
    assert_eq!(done.codes, Vec::<String>::new(), "{}", done.main);
}

/// The one output of a node that is no call, and of a variant, is drawn as `value`: the canvas offers that name as the start of a wire, and
/// `wire.connect` and `structure.surround` take it (commands.md 9.2, `node.output`; 9.6). Without a name it gets one (N-14): that
/// of its type for a construction, `constant` for a constant and for an array.
#[test]
fn an_output_without_a_name_is_taken_under_the_name_that_the_drawing_gives_it() {
    let types = [("State.lct", "type State = enum { Value(f64), Missing }\n"), ("StepResult.lct", "type StepResult = struct { high: f64 }\n")];
    // The value of the line, the parameters of the function that takes it, its name after the command, and the structure that takes it.
    let cases = [
        ("State.Value(1.0)", "State", "state", Some(("match", "selector"))),
        ("StepResult { high: 1.0 }", "StepResult", "step_result", None),
        ("true", "bool", "constant", Some(("match", "selector"))),
        ("[x, 2.0]", "[f64]", "constant", Some(("for", "over"))),
    ];
    for (value, ty, name, structure) in cases {
        let main = format!("use dev\n\nfn main(x: f64) -> (y: f64) {{\n    #n: _ = {value}\n    y = dev.take(?)\n}}\n");
        let take = format!("fn take(a: {ty}) -> (out: f64) {{\n    out = 1.0\n}}\n");
        let others = [&types[..], &[("dev/take.lcf", take.as_str())]].concat();
        let (mut session, _) = project(&main, &others);
        let drawing = drawn(&mut session, "main.lcf", &format!("labcraft 1\n\n{main}"));
        let output = |port: &&labcraft_diagram::Port| {
            !port.input && port.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|placed| placed.name == "#n")
        };
        let from = drawing.ports.iter().find(output).unwrap().name.as_str();
        assert_eq!(from, "#n.value", "{value}");
        let named = format!("    #n: {name} = {value}\n");
        let done = run(&main, &others, "wire.connect", json!({ "from": from, "to": "y.a" }));
        assert!(done.main.contains(&named) && done.main.contains(&format!("    y = dev.take({name})\n")), "{value}: {}", done.main);
        assert_eq!(done.result["names"]["output"], name, "{value}");
        if let Some((kind, reads)) = structure {
            let done = run(&main, &others, "structure.surround", json!({ "kind": kind, reads: from }));
            let head = if kind == "for" { format!(" in {name} ") } else { format!("match {name} ") };
            assert!(done.main.contains(&named) && done.main.contains(&head), "{value}: {}", done.main);
        }
        // With a name of its own, the output keeps it.
        let done = run(&main.replace("#n: _", "#n: kept"), &others, "wire.connect", json!({ "from": from, "to": "y.a" }));
        assert!(done.main.contains("    y = dev.take(kept)\n"), "{value}: {}", done.main);
    }
}

/// `n.value` of a struct with a field `value` is that field (commands.md 9.11), also when the type of the struct is not known.
#[test]
fn the_field_value_of_a_struct_is_read_before_its_output() {
    let main = "use core\n\nfn main(x: f64) -> (y: f64) {\n    n = Reading { value: x }\n    y = core.neg(?)\n}\n";
    for types in [&[("Reading.lct", "type Reading = struct { value: f64 }\n")][..], &[]] {
        let done = run(main, types, "wire.connect", json!({ "from": "n.value", "to": "y.x" }));
        assert!(done.main.contains("    y = core.neg(n.value)\n"), "{types:?}: {}", done.main);
    }
}

/// The drawing gives a `last` whose name another node has its line for a name, and `wire.connect` takes it (commands.md 9.2). In a batch,
/// where a node added before moves that line, the name is that of the same `last` still (6.7): its loop, on line 8, gets a label.
#[test]
fn a_last_is_wired_under_the_name_that_the_drawing_gives_it() {
    let program = |last: &str| {
        format!(
            "use core\n\nfn main(c: bool, x: f64, k: f64, xs: [f64]) -> (y: f64) {{\n    r = match c {{\n        true => {{\n            v = loop {{\n                last {last}\n                until c\n            }}\n            yield v\n        }}\n        false => {{\n            v = core.abs(x)\n            yield v\n        }}\n    }}\n    y = r\n}}\n"
        )
    };
    let main = program("x");
    let (mut session, memory) = project(&main, &[]);
    let drawing = drawn(&mut session, "main.lcf", &format!("labcraft 1\n\n{main}"));
    let to = &drawing.ports.iter().find(|port| port.input && port.frame && port.caption == "v" && port.arm.is_empty()).unwrap().name;
    assert_eq!(to, "@9");
    let connect = json!({ "file": "main.lcf", "from": "k", "to": to, "replace": true });
    let done = run(&main, &[], "wire.connect", connect.clone());
    assert_eq!((done.main, done.codes), (format!("labcraft 1\n\n{}", program("k")), Vec::new()));
    let commands = json!([
        { "id": "node.add", "params": { "file": "main.lcf", "call": "core.neg" } },
        { "id": "wire.connect", "params": connect },
    ]);
    let result = ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = text(&memory, "/p/main.lcf");
    assert!(after.contains("                last k\n") && after.contains("core.abs(x)\n"), "{after}");
    assert_eq!(result["commands"][1]["renamed"][0]["from"], "@8", "{result}");
}

/// The wire into a `last` whose name another node has, as the drawing names it: by the output of its loop, or by its line, 9, when its value
/// goes into that node too (commands.md 9.2). That name selects it, routes it, also in a batch where a node added before moves the line, and
/// arranges it. Its entry names the loop, by the label that the command gives it (spec 11).
#[test]
fn the_wire_into_a_last_is_selected_routed_and_arranged_by_the_name_of_the_drawing() {
    for (last, name) in [("k", "k -> v"), ("x", "x -> @9")] {
        let main = format!(
            "use core\n\nfn main(c: bool, x: f64, k: f64) -> (y: f64) {{\n    r = match c {{\n        true => {{\n            v = loop {{\n                last {last}\n                until c\n            }}\n            yield v\n        }}\n        false => {{\n            v = core.abs(x)\n            yield v\n        }}\n    }}\n    y = r\n}}\n"
        );
        let (mut session, memory) = project(&main, &[]);
        session.with_window();
        let drawing = drawn(&mut session, "main.lcf", &format!("labcraft 1\n\n{main}"));
        let named: Vec<String> =
            drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| &wire.named).map(ToString::to_string).collect();
        assert_eq!(named.iter().filter(|wire| *wire == name).count(), 1, "{name}: {named:?}");
        ok(&mut session, "view.open", json!({ "folder": "." }));
        ok(&mut session, "view.show_function", json!({ "function": "main" }));
        assert_eq!(ok(&mut session, "view.select", json!({ "function": "main", "wires": [name] })), json!({ "selected": 1 }), "{name}");

        let route = json!({ "file": "main.lcf", "wire": name, "via": [[24, 40]] });
        let entry = format!("    wire {last} -> #v via (24, 40)\n");
        ok(&mut session, "wire.route", route.clone());
        let routed = text(&memory, "/p/main.lcf");
        assert!(routed.contains("            #v: v = loop {\n") && routed.contains(&entry), "{name}: {routed}");
        ok(&mut session, "layout.arrange", json!({ "file": "main.lcf", "wires": [name] }));
        let arranged = text(&memory, "/p/main.lcf");
        assert!(!arranged.contains(" via "), "{name}: {arranged}");

        let (mut session, memory) = project(&main, &[]);
        let commands = json!([
            { "id": "node.add", "params": { "file": "main.lcf", "call": "core.neg" } },
            { "id": "wire.route", "params": route },
        ]);
        ok(&mut session, "commands.batch", json!({ "commands": commands }));
        let routed = text(&memory, "/p/main.lcf");
        assert!(routed.contains("            #v: v = loop {\n") && routed.contains(&entry), "{name}, in a batch: {routed}");
    }
}

/// A new wire drawn with a bend into a `last` whose name another node has: the window connects it and writes its route in one batch, both by
/// the line of the `last`.
#[test]
fn a_wire_drawn_with_a_bend_into_a_last_beside_a_node_of_its_name_has_its_route() {
    let main = "use core\n\nfn main(c: bool, x: f64, k: f64) -> (y: f64) {\n    r = match c {\n        true => {\n            v = loop {\n                last ?\n                until c\n            }\n            yield v\n        }\n        false => {\n            v = core.abs(k)\n            yield v\n        }\n    }\n    y = r\n}\n";
    let (mut session, memory) = project(main, &[]);
    let commands = json!([
        { "id": "wire.connect", "params": { "file": "main.lcf", "from": "k", "to": "@9" } },
        { "id": "wire.route", "params": { "file": "main.lcf", "wire": "k -> @9", "via": [[24, 40]] } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = text(&memory, "/p/main.lcf");
    assert!(after.contains("                last k\n") && after.contains("    wire k -> #v via (24, 40)\n"), "{after}");
}

/// A `collect` whose output is an output of the function too, which the bare name names (commands.md 9.2): the drawing names it, and its
/// wire, by its line, 8 by hand, which wires it, selects it, routes it and disconnects it (#1098).
#[test]
fn a_collect_of_an_output_of_the_function_goes_by_its_line() {
    let program = |collected: &str| {
        format!(
            "use core\n\nfn main(xs: [f64]) -> (all: [f64]) {{\n    all = for x in xs {{\n        w = core.neg(x)\n        collect {collected}\n    }}\n}}\n"
        )
    };
    let main = program("w");
    let (mut session, memory) = project(&main, &[]);
    session.with_window();
    let drawing = drawn(&mut session, "main.lcf", &format!("labcraft 1\n\n{main}"));
    let inside = drawing.ports.iter().find(|port| port.input && port.frame && port.part == "collect all").unwrap();
    assert_eq!(inside.name, "@8");
    let named: Vec<String> =
        drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| &wire.named).map(ToString::to_string).collect();
    assert_eq!(named.iter().filter(|wire| *wire == "w -> @8").count(), 1, "{named:?}");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "main" }));
    assert_eq!(ok(&mut session, "view.select", json!({ "function": "main", "wires": ["w -> @8"] })), json!({ "selected": 1 }));
    let route = json!({ "file": "main.lcf", "wire": "w -> @8", "via": [[80, 40]] });
    ok(&mut session, "commands.batch", json!({ "commands": [{ "id": "wire.route", "params": route }] }));
    let routed = text(&memory, "/p/main.lcf");
    assert!(routed.contains("    wire w -> all via (80, 40)\n"), "{routed}");
    ok(&mut session, "layout.arrange", json!({ "file": "main.lcf", "wires": ["w -> @8"] }));
    assert_eq!(text(&memory, "/p/main.lcf"), format!("labcraft 1\n\n{main}"));
    ok(&mut session, "wire.connect", json!({ "file": "main.lcf", "from": "x", "to": "@8", "replace": true }));
    assert_eq!(text(&memory, "/p/main.lcf"), format!("labcraft 1\n\n{}", program("x")));
    ok(&mut session, "wire.disconnect", json!({ "file": "main.lcf", "wire": "x -> @8" }));
    assert_eq!(text(&memory, "/p/main.lcf"), format!("labcraft 1\n\n{}", program("?")));
}
