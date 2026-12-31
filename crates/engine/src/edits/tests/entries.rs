//! Each wire keeps its route through a command that draws or removes another wire of its value to the same node (commands.md
//! 9.1). The entries expected are written by hand from spec 11, "Wires": with several wires, an entry names its input, and one
//! without designates the input without a name.

use serde_json::{Value, json};

use super::kept_entries::check;
use super::{Author, Session, ok, refused, session, text, wires_of};

/// `e` is read in an arm of `m` (`a`): the wire of `e` outside, up to the edge of `m`, is `e -> m` as long as it is alone.
const ARMS: &str = "labcraft 1

use core

fn h(x: f64, n: i64) -> (y: f64) {
    e = core.abs(x)
    m = match n {
        0 => {
            a = core.neg(e)
            yield a
        }
        1 => yield 1.0
        _ => yield ?
    }
    y = m
}
";

/// The same for a loop: `e` and `b` cross the edge of `n`.
const LOOP: &str = "labcraft 1

use core

fn h(x: f64, b: bool) -> (y: f64) {
    e = core.abs(x)
    n = loop carry s = 0.0 {
        a = core.select(b, s, e)
        next s = a
        until ?
    }
    y = n
}
";

/// An `events` whose `timeout` reads `d` as its duration, and `a` in its arm.
const TIMEOUT: &str = "labcraft 1

use core

fn h(q: notifier<duration>, d: duration, n: duration) -> (y: duration) {
    h = events {
        q(got) => yield got
        timeout d => {
            a = core.neg(d)
            yield a
        }
    }
    y = h
}
";

fn with(body: &str, entries: &[&str]) -> String {
    let lines: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    if entries.is_empty() { body.to_owned() } else { format!("{body}\nlayout {{\n{lines}}}\n") }
}

/// Runs `command` on `body` with the entries `before`, gives the text, checks its entries, and that undo gives the bytes back.
#[track_caller]
fn keeps(body: &str, before: &[&str], command: &str, params: Value, after: &[&str]) -> String {
    let (mut session, memory) = session();
    let start = with(body, before);
    memory.put("/p/h.lcf", start.as_str());
    let mut params = params;
    params["file"] = json!("h.lcf");
    ok(&mut session, command, params);
    let now = text(&memory, "/p/h.lcf");
    let entries: Vec<&str> =
        now.split_once("layout {\n").map(|(_, rest)| rest.lines().take_while(|line| *line != "}").map(str::trim).collect()).unwrap_or_default();
    assert_eq!(entries, after, "{command}\n{now}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), start);
    now
}

/// The case of the owner (2026-12-20): `e`, read in an arm and routed by hand outside, is wired to the `yield` of another
/// arm. The wire outside goes through its points, and the new one does not.
#[test]
fn a_wire_to_a_yield_leaves_the_bends_of_the_wire_outside() {
    let before = "wire e -> m via (110, 176) (130, 200)";
    let params = json!({ "from": "e", "to": "m", "arm": "_" });
    let now = keeps(ARMS, &[before], "wire.connect", params, &["wire e -> m.e via (110, 176) (130, 200)"]);
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", now.as_str());
    let wires = wires_of(&mut session, "h.lcf", &now);
    let path = |name: &str| wires.iter().find(|wire| wire.name == name).unwrap_or_else(|| panic!("no {name}: {wires:?}")).path.clone();
    assert!(super::on_path(&path("e -> m.e"), (11000, 17600)), "{:?}", path("e -> m.e"));
    assert!(!super::on_path(&path("e -> m"), (11000, 17600)), "{:?}", path("e -> m"));
}

/// Every command that adds a wire of the value to the same node: the entry of the first names its input, whatever the name
/// that the command gives the structure.
#[test]
fn a_new_wire_takes_no_route() {
    let outside = ["wire e -> m via (110, 176)"];
    let named = ["wire e -> m.e via (110, 176)"];
    keeps(ARMS, &outside, "structure.add_yield", json!({ "structure": "m", "arm": "_", "value": "e" }), &named);
    let outside = ["wire e -> n via (110, 176)"];
    let named = ["wire e -> n.e via (110, 176)"];
    keeps(LOOP, &outside, "structure.add_collect", json!({ "structure": "n", "value": "e" }), &named);
    keeps(LOOP, &outside, "structure.add_last", json!({ "structure": "n", "value": "e" }), &named);
    keeps(LOOP, &outside, "wire.connect", json!({ "from": "e", "to": "n.next.s", "replace": true }), &named);
    keeps(LOOP, &outside, "wire.connect", json!({ "from": "e", "to": "n.s", "replace": true }), &named);
    keeps(LOOP, &["wire b -> n via (110, 176)"], "wire.connect", json!({ "from": "b", "to": "n.until" }), &["wire b -> n.b via (110, 176)"]);
    // A `for` without its `until`.
    let each = "labcraft 1\n\nuse core\n\nfn h(b: bool) -> () {\n    #n: _ = for i in 0..3 {\n        c = core.not(b)\n    }\n}\n";
    keeps(
        each,
        &["wire b -> #n via (110, 176)"],
        "structure.add_until",
        json!({ "structure": "#n", "value": "b" }),
        &["wire b -> #n.b via (110, 176)"],
    );
    // A structure that gave nothing takes the name of its output; its entry names it by its label.
    let nothing = "labcraft 1\n\nuse core\n\nfn h(e: f64, n: i64) -> () {\n    #m: _ = match n {\n        0 => {\n            a = core.neg(e)\n        }\n        _ => {\n            c = core.neg(1.0)\n        }\n    }\n}\n";
    keeps(
        nothing,
        &["wire e -> #m via (110, 176)"],
        "wire.connect",
        json!({ "from": "e", "to": "#m", "arm": "_" }),
        &["wire e -> #m.e via (110, 176)"],
    );
}

/// The same for a node that is no structure: an input with a name, an element of an array, a value of a variadic parameter.
#[test]
fn a_second_input_of_a_node_takes_no_route() {
    let sum = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    p = core.add(x, ?)\n    y = p\n}\n";
    let connect = |to: &str| json!({ "from": "x", "to": to });
    keeps(sum, &["wire x -> p via (110, 176)"], "wire.connect", connect("p.b"), &["wire x -> p.a via (110, 176)"]);
    let array = "labcraft 1\n\nfn h(x: f64) -> (y: [f64]) {\n    p = [?, x, ?]\n    y = p\n}\n";
    keeps(array, &["wire x -> p via (110, 176)"], "wire.connect", connect("p.0"), &["wire x -> p.1 via (110, 176)"]);
    let merge = "labcraft 1\n\nuse errors\n\nfn h(x: error, z: error) -> (y: error) {\n    p = errors.merge(x, z)\n    y = p\n}\n";
    keeps(merge, &["wire x -> p via (110, 176)"], "wire.connect", connect("p.errs.2"), &["wire x -> p.errs.0 via (110, 176)"]);
    // One entry for the two wires of `[x, x]`, which count as one (spec 11): one for each once a third one is drawn.
    let twice = "labcraft 1\n\nfn h(x: f64) -> (y: [f64]) {\n    p = [x, x, ?]\n    y = p\n}\n";
    keeps(twice, &["wire x -> p via (110, 176)"], "wire.connect", connect("p.2"), &["wire x -> p.0 via (110, 176)", "wire x -> p.1 via (110, 176)"]);
}

/// A wire that a command removes leaves its route to no other: its entry goes. Alone again, a wire keeps the entry that
/// names its input.
#[test]
fn the_route_of_a_wire_removed_goes_to_no_other() {
    let yielded = ARMS.replace("yield ?", "yield e");
    let both = ["wire e -> m via (30, 40)", "wire e -> m.e via (110, 176)"];
    let outside = ["wire e -> m.e via (110, 176)"];
    keeps(&yielded, &both, "structure.remove_part", json!({ "structure": "m", "part": "_" }), &outside);
    keeps(&yielded, &both[..1], "structure.remove_part", json!({ "structure": "m", "part": "_" }), &[]);
    keeps(&yielded, &both, "wire.disconnect", json!({ "wire": "e -> m", "arm": "_" }), &outside);
    // An arm removed that held neither wire: nothing changes.
    keeps(&yielded, &both, "structure.remove_part", json!({ "structure": "m", "part": "1" }), &both);
}

/// The selector of a `match` serves as the notch of its value (spec 11, "A value that is also the selector"): one wire outside,
/// which keeps its route when its value becomes the selector, and when it is the selector no more.
#[test]
fn the_selector_serves_as_the_notch_of_its_value() {
    let read = ARMS.replace("x: f64, n: i64", "n: i64").replace("core.abs(x)", "core.abs(n)").replace("f64", "i64").replace("1.0", "1");
    let outside = ["wire e -> m via (110, 176)"];
    let hole = read.replace("match n", "match ?");
    keeps(&hole, &outside, "wire.connect", json!({ "from": "e", "to": "m.0" }), &outside);
    let selector = read.replace("match n", "match e");
    keeps(&selector, &outside, "wire.connect", json!({ "from": "n", "to": "m.0", "replace": true }), &outside);
    // The notch has an entry of its own (spec 11): that of the selector goes with its wire, since a wire has one (`LC5007`).
    let both = ["wire e -> m via (110, 176)", "wire e -> m.e via (30, 40)"];
    keeps(&selector, &both, "wire.connect", json!({ "from": "n", "to": "m.0", "replace": true }), &both[1..]);
    // A `yield` of the selector as it is: the selector is the input 0 of `m` (commands.md 9.2).
    keeps(&selector, &outside, "wire.connect", json!({ "from": "e", "to": "m", "arm": "_" }), &["wire e -> m.0 via (110, 176)"]);
}

/// The entry of a wire goes when a command removes that wire and others still join the two (commands.md 9.1). Once the last node that reads the
/// value inside leaves the structure, the wire that crosses its edge is gone, and the one to the selector, or to the duration of a `timeout`,
/// stays with the entry that it has, or with none.
#[test]
fn the_entry_of_a_value_that_nothing_reads_inside_goes_beside_the_selector() {
    let read = ARMS.replace("x: f64, n: i64", "n: i64").replace("core.abs(x)", "core.abs(n)").replace("f64", "i64").replace("1.0", "1");
    let selector = read.replace("match n", "match e");
    let out = json!({ "nodes": ["a"] });
    keeps(&selector, &["wire e -> m.e via (110, 176)"], "node.reframe", out.clone(), &[]);
    let both = ["wire e -> m via (110, 176)", "wire e -> m.e via (30, 40)"];
    keeps(&selector, &both, "node.reframe", out.clone(), &both[..1]);
    keeps(TIMEOUT, &["wire d -> h.d via (110, 176)"], "node.reframe", out, &[]);
}

/// `x` enters the `t` of `y`, on line 9, with the node `b`, and goes to the `t` of `z` still: the entry of that wire names its input.
#[test]
fn the_entry_of_a_node_names_its_input_once_the_value_enters_a_structure_of_its_name() {
    let body = "labcraft 1

use core

fn h(x: f64, ok: bool) -> (y: f64, z: f64) {
    y = match ok {
        true => {
            #b: b = core.neg(x)
            t = match ok {
                true => {
                    g = core.abs(1.0)
                    yield g
                }
                false => yield 2.0
            }
            yield t
        }
        false => yield 0.0
    }
    z = match ok {
        true => {
            t = core.add(x, 1.0)
            yield t
        }
        false => yield 1.0
    }
}
";
    let into_t = json!({ "nodes": ["#b"], "inside": "@9", "arm": "true" });
    keeps(body, &["wire x -> t via (8, 8)"], "node.reframe", into_t, &["wire x -> t.a via (8, 8)"]);
}

/// Two arms that yield one value as it is keep an automatic route (spec 11): no entry can name one of them, and the one that
/// did goes.
#[test]
fn a_yield_that_a_second_arm_gives_loses_its_entry() {
    let yielded = ARMS.replace("yield ?", "yield e");
    let both = ["wire e -> m via (30, 40)", "wire e -> m.e via (110, 176)"];
    let params = json!({ "from": "e", "to": "m", "arm": "1", "replace": true });
    keeps(&yielded, &both, "wire.connect", params, &["wire e -> m.e via (110, 176)"]);
}

/// The input named after the value that crosses the edge follows a rename of that value.
#[test]
fn the_input_of_a_wire_outside_follows_its_value() {
    let rename = json!({ "value": "e", "name": "g" });
    keeps(ARMS, &["wire e -> m.e via (110, 176)"], "value.rename", rename.clone(), &["wire g -> m.g via (110, 176)"]);
    keeps(ARMS, &["wire e -> m via (110, 176)"], "value.rename", rename, &["wire g -> m via (110, 176)"]);
}

/// A command that leaves the wires of the node as they are leaves its entries as they are, valid or not.
#[test]
fn an_entry_whose_wires_do_not_change_stays() {
    let entries = ["wire e -> m via (110, 176)"];
    keeps(ARMS, &entries, "node.add", json!({ "call": "core.abs" }), &entries);
    keeps(ARMS, &entries, "structure.add_arm", json!({ "structure": "m", "patterns": "2" }), &entries);
    let twice = ARMS.replace("core.neg(e)", "core.add(e, e)");
    let ambiguous = ["wire e -> a via (30, 40)", "wire e -> m via (110, 176)"];
    keeps(&twice, &ambiguous, "wire.disconnect", json!({ "wire": "e -> a.b" }), &ambiguous);
    let array = "labcraft 1\n\nfn h(x: f64, z: f64) -> (y: [f64]) {\n    p = [z, x]\n    y = p\n}\n";
    keeps(array, &["wire x -> p via (110, 176)"], "input.remove_value", json!({ "to": "p.0" }), &["wire x -> p via (110, 176)"]);
}

/// Only the outer value that crosses the edge of a structure names its input: a parameter or a field that bears the name of a
/// value renamed stays what it is.
#[test]
fn a_parameter_named_as_a_value_is_not_renamed_with_it() {
    let square = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.abs(x)\n    p = core.mul(a, a)\n    y = p\n}\n";
    keeps(
        square,
        &["wire a -> p.a via (110, 176)", "wire a -> p.b via (120, 200)"],
        "value.rename",
        json!({ "value": "a", "name": "b" }),
        &["wire b -> p.a via (110, 176)", "wire b -> p.b via (120, 200)"],
    );
}

/// The selector written `m.0` goes with its wire as `m` does.
#[test]
fn the_entry_of_the_selector_goes_with_its_wire() {
    let body = "labcraft 1\n\nfn h(e: i64) -> (y: i64) {\n    m = match e {\n        0 => yield 2\n        _ => yield 1\n    }\n    y = m\n}\n";
    for entry in ["wire e -> m.0 via (110, 176)", "wire e -> m via (110, 176)"] {
        keeps(body, &[entry], "wire.disconnect", json!({ "wire": "e -> m.0" }), &[]);
    }
}

/// The duration of a `timeout` has no name in an entry (spec 11, 6.5): `check` takes no `h.timeout`, so once an arm yields the
/// same value no entry names it. It serves as the notch of its value, and a duration replaced leaves that wire its route.
#[test]
fn the_duration_of_a_timeout_is_named_by_no_input() {
    let outside = ["wire d -> h via (110, 176)"];
    keeps(TIMEOUT, &outside, "wire.connect", json!({ "from": "n", "to": "h.timeout", "replace": true }), &outside);
    keeps(TIMEOUT, &outside, "wire.connect", json!({ "from": "d", "to": "h", "arm": "timeout d", "replace": true }), &[]);
}

/// A wire of a loop that `wire.disconnect` removes takes no other route with it: here the `until` keeps its own.
#[test]
fn a_wire_disconnected_takes_its_entry_alone() {
    let body = "labcraft 1

use core

fn h(x: f64) -> (y: bool) {
    n = loop carry s = false {
        b = core.gt(x, 1.0)
        next s = b
        until b
    }
    y = n
}
";
    let entries = ["wire b -> n via (110, 176)", "wire b -> n.s via (120, 200)"];
    keeps(body, &entries, "wire.disconnect", json!({ "wire": "b -> n.next.s" }), &entries[..1]);
    keeps(body, &entries, "wire.disconnect", json!({ "wire": "b -> n.until" }), &entries[1..]);
}

/// A fragment pasted brings entries of its own, which are none of the file, whatever their rank in it: the routes of both stay.
#[test]
fn a_fragment_pasted_takes_no_route() {
    // `count` nodes of `value`, each with its wire routed: the lines of the body, and its entries. The input of those of the file
    // has a name, that of those pasted has none.
    let nodes = |name: &str, value: &str, call: &str, count: usize| -> (String, String) {
        let body = (1..=count).map(|at| format!("    {name}{at} = {call}\n")).collect();
        (body, (1..=count).map(|at| format!("    wire {value} -> {name}{at} via ({at}, 40)\n")).collect())
    };
    let (body, wires) = nodes("p", "x", "core.neg(x)", 12);
    let file = format!("labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {{\n{body}    y = p12\n}}\n\nlayout {{\n{wires}}}\n");
    for count in 1..=12 {
        let (body, pasted) = nodes("q", "z", "[z]", count);
        let text_of = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n    z = core.abs(2.0)\n{body}}}\n\nlayout {{\n{pasted}}}\n");
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", file.as_str());
        ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": text_of, "at": [400, 400] }));
        let now = text(&memory, "/p/h.lcf");
        for at in 1..=12 {
            assert!(now.contains(&format!(" -> p{at} via ({at}, 40)\n")), "{count}: p{at}\n{now}");
        }
        for at in 1..=count {
            assert!(now.contains(&format!(" -> q{at} via (")), "{count}: q{at}\n{now}");
        }
    }
}

/// Each entry that numbers its place keeps it when one more element reads the value (spec 11).
#[test]
fn an_entry_that_numbers_its_place_stays() {
    let count = 10;
    let body = format!("labcraft 1\n\nfn h(x: f64) -> (y: [f64]) {{\n    p = [{}?]\n    y = p\n}}\n", "x, ".repeat(count));
    let entries: String = (0..count).map(|at| format!("    wire x -> p.{at} via (110, 176)\n")).collect();
    let after = with(&body, &[]) + "\nlayout {\n" + &entries + "}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", after.as_str());
    ok(&mut session, "wire.connect", json!({ "file": "h.lcf", "from": "x", "to": format!("p.{count}") }));
    let now = text(&memory, "/p/h.lcf");
    assert!(now.ends_with(&format!("\nlayout {{\n{entries}}}\n")), "the entries changed");
}

/// `k` read in the body of `y`.
const EACH: &str =
    "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, k)\n        last t\n    }\n}\n";

/// #785: a value read in a loop becomes its carry. The wire outside, to the notch `n.e`, is now that of the initial value,
/// which has the same name (spec 11), and the one inside leaves the carry: both keep their routes, and undo gives every byte.
#[test]
fn a_value_made_a_carry_keeps_its_wires() {
    let entries = ["node e at (80, 40)", "node n at (240, 40)", "wire e -> a via (40, 60) (60, 60)", "wire e -> n via (200, 60) (200, 90)"];
    let params = json!({ "structure": "n", "name": "e", "initial": "e" });
    let now = keeps(LOOP, &entries, "structure.add_carry", params, &entries);
    assert!(now.contains("    n, e2 = loop carry s = 0.0, carry e = e {\n        a = core.select(b, s, e)\n"), "{now}");
    // The first output of the loop is now that of the carry: its entries follow its name.
    keeps(
        EACH,
        &["node y at (80, 40)", "wire k -> t via (40, 60) (60, 60)", "wire k -> y via (40, 90) (60, 90)"],
        "structure.add_carry",
        json!({ "structure": "y", "name": "k", "initial": "k" }),
        // In canonical order (spec 5.2): the node `k2` comes before `t`.
        &["node k2 at (80, 40)", "wire k -> k2 via (40, 90) (60, 90)", "wire k -> t via (40, 60) (60, 60)"],
    );
}

/// An open wire starts at a name that one body binds (spec 11): a carry of that name would take the wire off the drawing.
#[test]
fn a_carry_is_refused_the_name_of_a_value_with_an_open_wire() {
    let (mut session, memory) = session();
    let start = with(EACH, &["wire k -> ? via (110, 200) at (220, 200)"]);
    memory.put("/p/h.lcf", start.as_str());
    let params = json!({ "file": "h.lcf", "structure": "y", "name": "k", "initial": "k" });
    let error = refused(&mut session, &Author::User, "structure.add_carry", params);
    assert_eq!((error.code, error.parameter.as_deref()), ("name.taken", Some("name")));
    assert!(error.message.contains("left open"), "{}", error.message);
    assert_eq!(text(&memory, "/p/h.lcf"), start);
}

/// `ui.get(gain)` and the source `gain` name the element of the panel, even where a value has that name (R-1, R-23): a
/// carry `gain` hides the input, and takes nothing from them.
#[test]
fn a_carry_hides_an_input_whose_element_the_body_reads() {
    let before = "labcraft 1\n\nuse ui\n\nfn h(gain: f64, xs: [f64]) -> (y: f64) {\n    y = for x in xs {\n        e = events {\n            gain(v) => yield v\n        }\n        g = ui.get(gain)\n        last e\n    }\n}\n\npanel {\n    control gain: numeric\n}\n";
    let params = json!({ "structure": "y", "name": "gain", "initial": "0.0" });
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    let mut all = params;
    all["file"] = json!("h.lcf");
    ok(&mut session, "structure.add_carry", all);
    assert_eq!(text(&memory, "/p/h.lcf"), before.replace("y = for x in xs {", "gain2, y = for x in xs, carry gain = 0.0 {"));
}

/// #808, the way back: the wire of the initial value is again the one by which `k` enters the loop, and the one inside
/// leaves the notch; both keep their routes, the node its place under the name of its line, and undo gives every byte.
/// After "Make it a carry", the first file, byte for byte.
#[test]
fn a_carry_inlined_keeps_its_wires() {
    let entries = ["node y at (80, 40)", "wire k -> t via (40, 60) (60, 60)", "wire k -> y via (40, 90) (60, 90)"];
    let carried = EACH
        .replace("    y = for x in xs {\n", "    k2, y = for x in xs, carry k = k {\n")
        .replace("        last t\n", "        next k = t\n        last t\n");
    let made = ["node k2 at (80, 40)", "wire k -> k2 via (40, 90) (60, 90)", "wire k -> t via (40, 60) (60, 60)"];
    let now = keeps(&carried, &made, "structure.inline_carry", json!({ "structure": "k2", "carry": "k" }), &entries);
    assert_eq!(now, with(EACH, &entries));
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", with(EACH, &entries).as_str());
    ok(&mut session, "structure.add_carry", json!({ "file": "h.lcf", "structure": "y", "name": "k", "initial": "k" }));
    ok(&mut session, "structure.inline_carry", json!({ "file": "h.lcf", "structure": "k2", "carry": "k" }));
    assert_eq!(text(&memory, "/p/h.lcf"), with(EACH, &entries));
}

/// A carry whose name is not that of its initial value: the wires inside, from the carry, are those of `k` now; the wire
/// to its `next` goes; the one of its initial value takes the name of the value that crosses the edge (spec 11).
#[test]
fn the_wires_of_a_carry_inlined_take_the_name_of_its_initial_value() {
    let carried = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (y: f64) {\n    acc, y = for x in xs, carry acc = k {\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }\n}\n";
    let before = [
        "node acc at (80, 40)",
        "wire acc -> t via (40, 60) (60, 60)",
        "wire k -> acc.acc via (40, 90) (60, 90)",
        "wire t -> acc.acc via (120, 60) (140, 60)",
    ];
    keeps(
        carried,
        &before,
        "structure.inline_carry",
        json!({ "structure": "acc", "carry": "acc" }),
        &["node y at (80, 40)", "wire k -> t via (40, 60) (60, 60)", "wire k -> y.k via (40, 90) (60, 90)"],
    );
}

/// After the review of #808: an entry renamed onto one that names the same wire goes (one entry per wire, `LC5007`); one
/// from the output to a reader outside goes with the wire, though a value takes that name again (`k2`, N-14); one into a
/// structure of the body by the name of the carry takes the name of the value read now (spec 11).
#[test]
fn the_routes_of_a_carry_inlined_stay_one_per_wire() {
    let each = |body: &str, after: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64, n: i32) -> (y: f64) {{\n    acc, y = for x in xs, carry acc = k {{\n{body}        next acc = x\n        last t\n    }}\n{after}}}\n"
        )
    };
    let twice = each("        t = core.add(acc, k)\n", "");
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", with(&twice, &["wire acc -> t via (40, 60) (60, 60)", "wire k -> t via (40, 80) (60, 80)"]).as_str());
    ok(&mut session, "structure.inline_carry", json!({ "file": "h.lcf", "structure": "acc", "carry": "acc" }));
    let now = text(&memory, "/p/h.lcf");
    assert!(now.contains("        t = core.add(k, k)\n"), "{now}");
    assert_eq!(now.matches("wire k -> t").count(), 1, "{now}");
    let output = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (z: f64) {\n    k2, y = for x in xs, carry k = k {\n        next k = core.add(x, k)\n        last x\n    }\n    z = core.add(y, k2)\n}\n";
    keeps(output, &["wire k2 -> z via (300, 60) (320, 60)"], "structure.inline_carry", json!({ "structure": "k2", "carry": "k" }), &[]);
    let nested = each("        m = match n {\n            0 => yield acc\n            _ => yield x\n        }\n        t = core.add(m, x)\n", "");
    keeps(
        &nested,
        &["wire acc -> m.acc via (100, 60) (120, 60)"],
        "structure.inline_carry",
        json!({ "structure": "acc", "carry": "acc" }),
        &["wire k -> m.k via (100, 60) (120, 60)"],
    );
}

/// Spec 11: each name of a value enters a structure by a wire of its own, and goes to each input of a node by one, so the entry renamed stays
/// beside that of another name of its value (#1193, #1337). It stays too beside an entry of another value that has one of these names where a
/// body binds it again (R-3).
#[test]
fn a_carry_inlined_leaves_one_entry_for_each_wire_of_a_value_with_two_names() {
    let small = |carry: &str, read: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(n: i32) -> (y: i32) {{\n    h = n\n    b = for i in 0..3, carry f = {carry} {{\n{read}        next f = i\n    }}\n    y = n\n}}\n"
        )
    };
    let params = json!({ "structure": "b", "carry": "f" });
    let inlined = |carry: &str, read: &str, before: &[&str], after: &[&str]| {
        let now = keeps(&small(carry, read), before, "structure.inline_carry", params.clone(), after);
        let found = check(&now);
        assert!(found.iter().all(|said| !said.starts_with("LC50")), "{found:?}\n{now}");
    };
    // Into the loop, and to a node of its body.
    for (carry, other, [h, n]) in [("h", "n", ["(8, 8)", "(16, 16)"]), ("n", "h", ["(16, 16)", "(8, 8)"])] {
        inlined(
            carry,
            &format!("        s = [f, {other}]\n"),
            &[&format!("wire {carry} -> b.f via (8, 8)"), &format!("wire {other} -> b.{other} via (16, 16)")],
            &[&format!("wire h -> #for_node.h via {h}"), &format!("wire n -> #for_node.n via {n}")],
        );
    }
    let to_s = ["wire f -> s via (8, 8)", "wire n -> s via (16, 16)"];
    // To a structure of the body, whose edge the value crosses by each name.
    let arms = "        s = match i {\n            0 => {\n                a = core.add(f, n)\n                yield a\n            }\n            _ => yield 0\n        }\n";
    inlined("h", arms, &to_s, &["wire h -> s.h via (8, 8)", "wire n -> s.n via (16, 16)"]);
    // Two places of an array are two wires, and so are two inputs of a call and two values of a variadic parameter.
    inlined("h", "        s = [f, n]\n", &to_s, &["wire h -> s.0 via (8, 8)", "wire n -> s.1 via (16, 16)"]);
    inlined("h", "        s = core.add(f, n)\n", &to_s, &["wire h -> s.a via (8, 8)", "wire n -> s.b via (16, 16)"]);
    let joined = small("h", "        s = string.concat(f, n)\n")
        .replace("i32", "string")
        .replace("use core", "use string")
        .replace("next f = i", "next f = s");
    let entries = ["wire f -> s.parts via (8, 8)", "wire n -> s.parts via (16, 16)"];
    let numbered = ["wire h -> s.parts.0 via (8, 8)", "wire n -> s.parts.1 via (16, 16)"];
    keeps(&joined, &entries, "structure.inline_carry", params.clone(), &numbered);
    // The value goes to the range of the loop too, so an entry names its input.
    let ranged = small("h", "        s = [f, n]\n").replace("0..3", "0..n");
    let entries = ["wire h -> b.f via (8, 8)", "wire n -> b.n via (16, 16)"];
    let after = ["wire h -> #for_node.h via (8, 8)", "wire n -> #for_node.n via (16, 16)"];
    keeps(&ranged, &entries, "structure.inline_carry", params.clone(), &after);
    // The `n` of the body, which stands for another value there, keeps its entry, and so does the wire of `h`.
    let hidden = small("h", "        n = core.neg(i)\n        s = [f, n]\n");
    keeps(&hidden, &to_s, "structure.inline_carry", params.clone(), &["wire h -> s via (8, 8)", "wire n -> s.1 via (16, 16)"]);
}

/// #1364: a carry that gives itself back (`next f = f`) has a wire round the loop, whose route goes with it. That of the initial value stays, once,
/// by whichever entry gave it, as long as the value enters the loop: for what read the carry, or by a notch that `layout` places (spec 11).
#[test]
fn a_carry_inlined_that_gives_itself_back_takes_that_route_with_it() {
    let read = "        s = core.neg(f)\n";
    let notch = "input b.n at 80";
    let round = "wire f -> b via (92, 40) (92, 48)";
    let first = "wire n -> b.f via (16, 16) (24, 16)";
    let cases: [(&str, &[&str], &[&str]); 8] = [
        // The value enters the loop no more.
        ("", &[round, first], &[]),
        ("", &[notch, round, first], &["input #loop_node.n at 80", "wire n -> #loop_node.n via (16, 16) (24, 16)"]),
        ("", &[notch, round], &["input #loop_node.n at 80"]),
        // The notch has a route already, by the second name of its value.
        ("", &[notch, "wire h -> b.n via (40, 20)", first], &["input #loop_node.n at 80", "wire h -> #loop_node.n via (40, 20)"]),
        (read, &[round, first], &["wire n -> #loop_node.n via (16, 16) (24, 16)"]),
        (read, &[round], &[]),
        // The only wire of its value to the loop needs no input, and another name of the value names it too.
        (read, &["wire n -> b via (16, 16)"], &["wire n -> #loop_node via (16, 16)"]),
        (read, &["wire h -> b.f via (16, 16)"], &["wire h -> #loop_node.h via (16, 16)"]),
    ];
    let on_layout = |program: &str| -> Vec<String> {
        let codes = check(program).into_iter().filter_map(|said| said.split(':').next().map(str::to_owned));
        codes.filter(|code| code.starts_with("LC50")).collect()
    };
    for (body, before, after) in cases {
        let program = format!(
            "labcraft 1\n\nuse core\n\nfn h(n: i32) -> (y: i32) {{\n    h = n\n    b = loop carry f = n {{\n{body}        next f = f\n        until true\n    }}\n    y = n\n}}\n"
        );
        let now = keeps(&program, before, "structure.inline_carry", json!({ "structure": "b", "carry": "f" }), after);
        assert_eq!(on_layout(&now), on_layout(&with(&program, before)), "{now}");
    }
}

/// After the code review of #808: a carry that the body did not read leaves no notch, and the route of its initial value
/// goes; an open wire of the output goes with it; a node that binds `next` among its outputs, whose line takes the name
/// of the carry as its first output, keeps its place under that name (spec 11).
#[test]
fn the_entries_of_a_carry_inlined_follow_what_is_left() {
    let unread = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (y: f64) {\n    acc, y = for x in xs, carry acc = k {\n        next acc = x\n        last x\n    }\n}\n";
    keeps(unread, &["wire k -> acc.acc via (40, 90) (60, 90)"], "structure.inline_carry", json!({ "structure": "acc", "carry": "acc" }), &[]);
    let open = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> () {\n    k2, y = for x in xs, carry k = k {\n        next k = core.add(x, k)\n        last x\n    }\n}\n";
    keeps(open, &["wire k2 -> ? via (300, 60) at (320, 60)"], "structure.inline_carry", json!({ "structure": "k2", "carry": "k" }), &[]);
    let pair = "labcraft 1\n\nuse visa\n\nfn h(xs: [string], k: string, e: error) -> (y: string) {\n    acc, y = for x in xs, carry acc = k {\n        next acc, e2 = visa.open(x, err: e)\n        last x\n    }\n}\n";
    keeps(pair, &["node e2 at (80, 40)"], "structure.inline_carry", json!({ "structure": "acc", "carry": "acc" }), &["node acc at (80, 40)"]);
}

/// #829: the type of a carry changes, and nothing else does: its `next`, its readers inside and outside, and the routes of
/// their wires stay, and undo gives every byte back. A type that its initial value does not fit is for `check` to say
/// (`LC3007`, spec 6.2); one it fits says nothing.
#[test]
fn a_carry_retyped_keeps_its_wires() {
    let body = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (y: f64, z: f64) {\n    acc, y = for x in xs, carry acc = k {\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }\n    z = core.abs(acc)\n}\n";
    let entries = [
        "node acc at (80, 40)",
        "wire acc -> t via (40, 60) (60, 60)",
        "wire acc -> z via (300, 60) (320, 60)",
        "wire k -> acc.acc via (40, 90) (60, 90)",
    ];
    let now = keeps(body, &entries, "structure.set_carry_type", json!({ "structure": "acc", "carry": "acc", "type": "f64" }), &entries);
    assert!(now.contains("carry acc: f64 = k {\n        t = core.add(x, acc)\n        next acc = t\n"), "{now}");
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", body);
    let fits = ok(&mut session, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "acc", "carry": "acc", "type": "f64" }));
    assert_eq!(fits["summary"]["errors"], 0, "{fits}");
    // Without its type, it has that of `k`, an `f64`: the same, so "No type" changes nothing (decision of the owner,
    // 2026-12-22).
    ok(&mut session, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "acc", "carry": "acc" }));
    assert_eq!(text(&memory, "/p/h.lcf"), body);
    let wrong = ok(&mut session, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "acc", "carry": "acc", "type": "bool" }));
    let codes: Vec<&str> = wrong["diagnostics"].as_array().into_iter().flatten().filter_map(|diagnostic| diagnostic["code"].as_str()).collect();
    assert!(codes.contains(&"LC3007"), "{wrong}");
}

/// #829, decision of the owner (2026-12-22): a carry loses its type only when that changes nothing. `carry n: f64 = 100`
/// without its type is an `i32` (spec 6.2, 3.4), and `core.div` would divide integers: refused, nothing written, as the
/// check of the real session says it. `carry n: f64 = 100.0` is an `f64` either way.
#[test]
fn a_carry_keeps_a_type_that_its_initial_value_does_not_give() {
    let body = |initial: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (y: f64) {{\n    y = for x in xs, carry n: f64 = {initial} {{\n        next n = core.div(n, 2.0)\n    }}\n}}\n"
        )
    };
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", body("100").as_str());
    let author = Author::User;
    let error = refused(&mut session, &author, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "y", "carry": "n" }));
    assert_eq!(error.code, "params.invalid", "{}", error.to_json());
    assert!(error.message.contains("`i32`") && error.message.contains("`f64`"), "{}", error.message);
    assert_eq!(text(&memory, "/p/h.lcf"), body("100"));
    // After the code review: the output `b` is that of the carry `a`, an `i32`; the carry `b` is judged by its own type.
    let crossed = "labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (y: i32) {\n    b, total = for x in xs, carry a = 0, carry b: f64 = 100 {\n        next b = core.div(b, 2.0)\n    }\n    y = b\n}\n";
    memory.put("/p/h.lcf", crossed);
    let error = refused(&mut session, &author, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "b", "carry": "b" }));
    assert_eq!(error.code, "params.invalid", "{}", error.to_json());
    memory.put("/p/h.lcf", body("100.0").as_str());
    ok(&mut session, "structure.set_carry_type", json!({ "file": "h.lcf", "structure": "y", "carry": "n" }));
    assert_eq!(text(&memory, "/p/h.lcf"), body("100.0").replace("carry n: f64 = 100.0", "carry n = 100.0"));
}

/// Commands.md 9.2 and spec 11: `y.i.1` names the end of a range where a command wires or sets an input. The entry of the wire of each bound ends
/// at `y.i`, or at `y` when its value reaches `y` by one wire, and no command writes one that ends at `y.i.1`: `wire.route` and
/// `layout.arrange` know no wire of that name.
#[test]
fn no_entry_ends_at_a_bound_of_a_range() {
    let body = "labcraft 1\n\nuse core\n\nfn h(m: i32, n: i32) -> (y: [i32]) {\n    a = core.abs(m)\n    b = core.abs(n)\n    y = for i in a..b {\n        collect i\n    }\n}\n";
    let (first, end) = ("wire a -> y.i via (200, 40) (208, 40)", "wire b -> y.i via (200, 120) (208, 120)");
    let now = keeps(body, &[first, end], "wire.connect", json!({ "from": "n", "to": "y.i.1", "replace": true }), &[first]);
    assert!(now.contains("for i in a..n {"), "{now}");
    let (mut session, memory) = session();
    let start = with(body, &[first]);
    memory.put("/p/h.lcf", start.as_str());
    ok(&mut session, "wire.route", json!({ "file": "h.lcf", "wire": "b -> y.i", "via": [[200, 120], [208, 120]] }));
    let routed = with(body, &[first, "wire b -> y via (200, 120) (208, 120)"]);
    assert_eq!(text(&memory, "/p/h.lcf"), routed);
    for (command, params) in [
        ("wire.route", json!({ "file": "h.lcf", "wire": "b -> y.i.1", "via": [[200, 128], [208, 128]] })),
        ("layout.arrange", json!({ "file": "h.lcf", "wires": ["b -> y.i.1"] })),
    ] {
        let error = refused(&mut session, &Author::User, command, params);
        assert_eq!(error.code, "edit.unknown", "{command}: {}", error.to_json());
    }
    assert_eq!(text(&memory, "/p/h.lcf"), routed);
}

/// Spec 11: `x -> t` and `x -> t.a` match two wires each here, one of them by `v`, the second name of `x`, so they designate neither, and
/// "Arrange this wire" takes them away with neither (#1020). The entry that names one of the two wires goes with it.
#[test]
fn an_entry_that_a_second_name_makes_ambiguous_stays_when_one_wire_is_arranged() {
    let one = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    v = x\n    t = core.add(x, v)\n    y = t\n}\n";
    let arms = "labcraft 1\n\nuse core\n\nfn h(x: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            t = core.add(x, 1)\n            yield t\n        }\n        false => {\n            v = x\n            t = core.add(v, 1)\n            yield t\n        }\n    }\n}\n";
    let [alone, input] = ["wire x -> t via (16, 8)", "wire x -> t.a via (16, 8)"];
    for (body, entry, wire) in [(one, alone, "x -> t.a"), (one, alone, "v -> t.b"), (arms, input, "x -> @8.a"), (arms, input, "v -> @13.a")] {
        let (mut session, memory) = session();
        let before = with(body, &[entry]);
        memory.put("/p/h.lcf", before.as_str());
        ok(&mut session, "layout.arrange", json!({ "file": "h.lcf", "wires": [wire] }));
        assert_eq!(text(&memory, "/p/h.lcf"), before, "{wire}");
    }
    keeps(one, &[alone, input], "layout.arrange", json!({ "wires": ["x -> t.a"] }), &[alone]);
}

/// Spec 11: beside `v`, a second name of `x`, two wires join `x` and `t`, so the entry that `wire.route` writes names its input; else it
/// would designate neither (`LC5006`), and the wire would keep its automatic route (#1020).
#[test]
fn a_wire_routed_beside_one_of_a_second_name_names_its_input() {
    let one = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    v = x\n    t = core.add(x, v)\n    y = t\n}\n";
    for (wire, entry) in [("x -> t.a", "wire x -> t.a via (16, 8)"), ("v -> t.b", "wire v -> t.b via (16, 8)")] {
        let now = keeps(one, &[], "wire.route", json!({ "wire": wire, "via": [[16, 8]] }), &[entry]);
        assert_eq!(check(&now), Vec::<String>::new(), "{now}");
    }
}

/// Lines of a function, its entries before a wire is routed, that wire, and the entries after.
type Row<'a> = (&'a str, &'a [&'a str], &'a str, &'a [&'a str]);

/// Spec 11: the names of a value are those of one wire, so the entry that `wire.route` writes takes the place of one that writes another name
/// (#1204): into an input, to an output, to a selector, by its place too, and to the edge of a structure. The entry of another wire stays.
#[test]
fn a_wire_routed_takes_the_place_of_its_entry_by_another_name() {
    let one = |line: &str| format!("labcraft 1\n\nuse core\n\nfn h(x: f64, c: bool) -> (y: f64, z: f64) {{\n    v = x\n    d = c\n{line}}}\n");
    let two_arms = "    z = core.neg(x)\n    m = match c {\n        true => {\n            a = core.neg(x)\n            yield a\n        }\n        false => yield 1.0\n    }\n    y = m\n";
    // The `x` of the arm is another value than that of `v`, whose wire goes to `t.b` alone (R-3).
    let hidden = "    y = match c {\n        true => {\n            x = core.abs(v)\n            t = core.add(x, v)\n            yield t\n        }\n        false => yield 1.0\n    }\n    z = core.neg(1.0)\n";
    let rows: [Row; 7] = [
        ("    t = core.neg(x)\n    y = t\n    z = 1.0\n", &["wire v -> t via (160, 24)"], "x -> t", &["wire x -> t via (200, 64)"]),
        (
            "    t = core.add(x, v)\n    y = t\n    z = 1.0\n",
            &["wire v -> t.a via (160, 24)", "wire v -> t.b via (8, 8)"],
            "x -> t.a",
            &["wire v -> t.b via (8, 8)", "wire x -> t.a via (200, 64)"],
        ),
        (
            "    y = x\n    z = core.neg(x)\n",
            &["wire v -> y via (160, 24)", "wire v -> z via (8, 8)"],
            "x -> y",
            &["wire v -> z via (8, 8)", "wire x -> y via (200, 64)"],
        ),
        (two_arms, &["wire d -> m via (160, 24)"], "c -> m", &["wire c -> m via (200, 64)"]),
        (two_arms, &["wire d -> m.0 via (160, 24)"], "c -> m", &["wire c -> m via (200, 64)"]),
        (two_arms, &["wire d -> m via (8, 8)", "wire v -> m.v via (160, 24)"], "x -> m.x", &["wire d -> m via (8, 8)", "wire x -> m via (200, 64)"]),
        (
            hidden,
            &["wire x -> t.a via (8, 8)", "wire x -> t.b via (160, 24)"],
            "v -> t.b",
            &["wire v -> t via (200, 64)", "wire x -> t.a via (8, 8)"],
        ),
    ];
    for (lines, before, wire, after) in rows {
        let now = keeps(&one(lines), before, "wire.route", json!({ "wire": wire, "via": [[200, 64]] }), after);
        assert_eq!(check(&now), Vec::<String>::new(), "{now}");
        // `layout.arrange` finds the same entry, and writes none (#1206).
        let others: Vec<&str> = after.iter().copied().filter(|entry| !entry.ends_with("via (200, 64)")).collect();
        keeps(&one(lines), before, "layout.arrange", json!({ "wires": [wire] }), &others);
    }
}

/// The entries before a command, the command with its parameters, and the entries after.
type Run<'a> = (&'a [&'a str], (&'a str, Value), &'a [&'a str]);

/// Spec 11 and commands.md 6.7: `k` and its second name `j` enter the loop by a wire each, so each has its route: a command that writes, takes
/// away or follows that of one keeps the other, and `wire.route` offers two names that differ.
#[test]
fn each_name_of_a_value_that_enters_a_structure_keeps_its_own_route() {
    let body = "labcraft 1\n\nuse core\n\nfn h(v: [f64], k: f64) -> (y: [f64]) {\n    j = k\n    y = for x in v {\n        a = core.add(x, k)\n        b = core.mul(a, j)\n        collect b\n    }\n}\n";
    // No route goes through the first point of the other, which would be its junction.
    let [first, second, by_first] = ["wire k -> y.k via (8, 8)", "wire j -> y.j via (24, 400)", "wire k -> y.j via (24, 400)"];
    let route = |wire: &str| ("wire.route", json!({ "wire": wire, "via": [[200, 64]] }));
    let (first_now, second_now) = ("wire k -> y.k via (200, 64)", "wire k -> y.j via (200, 64)");
    let delete = |node: &str| ("node.delete", json!({ "nodes": [node] }));
    let arrange = |wire: &str| ("layout.arrange", json!({ "wires": [wire] }));
    let rows: [Run; 14] = [
        (&[], route("k -> y.k"), &[first_now]),
        (&[], route("k -> y.j"), &[second_now]),
        (&[], route("j -> y.j"), &[second_now]),
        (&[second], route("k -> y.k"), &[second, first_now]),
        (&[first], route("j -> y.j"), &[second_now, first]),
        (&[first, second], route("k -> y.j"), &[second_now, first]),
        (&[first, by_first], route("k -> y.k"), &[by_first, first_now]),
        (&[first, second], arrange("k -> y.k"), &[second]),
        (&[first, second], arrange("j -> y.j"), &[first]),
        (&[first, second], delete("a"), &[second]),
        (&[first, second], delete("b"), &[first]),
        (&[first, by_first], delete("b"), &[first]),
        (&[by_first], ("value.rename", json!({ "value": "j", "name": "p" })), &["wire k -> y.p via (24, 400)"]),
        (&[first, second], ("signature.rename", json!({ "terminal": "input k", "name": "p" })), &[second, "wire p -> y.p via (8, 8)"]),
    ];
    for (before, (command, params), after) in rows {
        let mut before = before.to_vec();
        before.sort_unstable();
        let now = keeps(body, &before, command, params, after);
        assert!(!check(&now).iter().any(|found| found.contains("(11)")), "{command}: {:?}\n{now}", check(&now));
    }
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", body);
    let error = refused(&mut session, &Author::User, "wire.route", json!({ "file": "h.lcf", "wire": "k -> y", "via": [[8, 8]] }));
    assert_eq!(error.code, "edit.ambiguous", "{}", error.to_json());
    assert_eq!(error.expected, ["k -> y.k", "k -> y.j"], "{}", error.to_json());
    // `j` alone is read inside: each name of the value is that of its wire, which needs no input.
    let alone = body.replace("core.add(x, k)", "core.add(x, 1.0)");
    for wire in ["k -> y", "k -> y.k", "k -> y.j", "j -> y.j"] {
        keeps(&alone, &[], "wire.route", json!({ "wire": wire, "via": [[200, 64]] }), &["wire k -> y via (200, 64)"]);
    }
}

/// Spec 11 and commands.md 6.7: whatever the names of a value and the structures that they enter, `wire.route` takes each wire that the drawing
/// brings into a structure, by the name that the drawing gives it, and once all are routed each has the points asked for it and `check` finds
/// no fault in the entries.
#[test]
fn every_wire_into_a_structure_takes_a_route_beside_those_of_the_other_names() {
    let of = |lines: &str| {
        format!("labcraft 1\n\nuse core\n\nfn h(v: [f64], k: f64, c: bool) -> (y: [f64], z: f64) {{\n    j = k\n    i = j\n{lines}}}\n")
    };
    let sum = |reads: &str| format!("    z = 1.0\n    y = for x in v {{\n        s = [x, {reads}]\n        collect x\n    }}\n");
    let nested = "    z = k\n    y = for x in v {\n        inner = for w in v {\n            s = [w, i, j, z]\n            last w\n        }\n        a = core.add(k, inner)\n        collect a\n    }\n";
    let arms = "    z = 1.0\n    d = c\n    y = match c {\n        true => {\n            s = [k, i]\n            t = [c, d]\n            yield s\n        }\n        false => yield [j]\n    }\n";
    let carried = "    z = 1.0\n    e, y = for x in v, carry k = k, carry m = j {\n        s = [x, m, i, j]\n        n = core.add(k, 1.0)\n        next k = n\n        next m = x\n        collect x\n    }\n";
    let programs = [
        (of(&sum("k, j, i")), 4),
        (of(&sum("i, k")), 3),
        (of(&sum("i, j")), 3),
        (of(&sum("i")), 2),
        (of(nested), 10),
        (of(arms), 4),
        (of(carried), 7),
        (of(&sum("k")) + "\nlayout {\n    input y.i at 200\n    input y.j at 248\n}\n", 4),
    ];
    let mut wrong = Vec::new();
    for (program, count) in programs {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", program.as_str());
        let of_wires = |session: &mut Session, text: &str| -> Vec<(String, bool)> {
            let drawing = super::drawn(session, "h.lcf", text);
            let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref());
            let entries = wires.flat_map(|wire| wire.entries.iter().zip(&wire.vias).map(|(entry, via)| (entry.clone().unwrap_or_default(), *via)));
            entries.filter(|(entry, _)| ["-> y.", "-> e.", "-> inner."].iter().any(|end| entry.contains(end) && !entry.ends_with(".0"))).collect()
        };
        let names: Vec<String> = of_wires(&mut session, &program).into_iter().map(|(name, _)| name).collect();
        for (at, wire) in names.iter().enumerate() {
            ok(&mut session, "wire.route", json!({ "file": "h.lcf", "wire": wire, "via": [[8 + 8 * at, 800 + 40 * at]] }));
        }
        let now = text(&memory, "/p/h.lcf");
        let faults: Vec<String> =
            check(&now).into_iter().filter(|found| ["LC5004", "LC5006", "LC5007"].iter().any(|code| found.starts_with(code))).collect();
        let automatic: Vec<String> = of_wires(&mut session, &now).into_iter().filter(|(_, routed)| !routed).map(|(name, _)| name).collect();
        let lost = (0..names.len()).filter(|at| !now.contains(&format!("via ({}, {})", 8 + 8 * at, 800 + 40 * at))).count();
        if names.len() != count || !faults.is_empty() || !automatic.is_empty() || lost > 0 {
            wrong.push(format!("{names:?}, not {count}; {faults:?}; without a route: {automatic:?}; {lost} lost\n{now}"));
        }
    }
    assert!(wrong.is_empty(), "{} programs\n{}", wrong.len(), wrong.join("\n"));
}

/// The type of the output `y` of a function and its lines, its entries, what is arranged, and the entries left.
type Arranged<'a> = (&'a str, &'a str, &'a [&'a str], Value, &'a [&'a str]);

/// Commands.md 9.1 and spec 11: "Arrange" takes away the route of a wire whose entry writes another name of the value (#1206): that of a wire
/// named, also where a node of another arm has the name of its end, and by the place in an array, and that of a wire between two nodes. The
/// entries of the other wires stay.
#[test]
fn a_wire_arranged_loses_its_entry_by_another_name() {
    let one = |result: &str, lines: &str| format!("labcraft 1\n\nuse core\n\nfn h(x: f64, c: bool) -> (y: {result}) {{\n    v = x\n{lines}}}\n");
    // Two wires of the name `x` go to a `t`, of which `v` names that on line 9 alone (R-3).
    let two_arms = "    y = match c {\n        true => {\n            t = core.neg(x)\n            yield t\n        }\n        false => {\n            x = core.abs(v)\n            t = core.neg(x)\n            yield t\n        }\n    }\n";
    let nodes = "    a = core.abs(x)\n    w = a\n    t = core.add(a, v)\n    y = core.neg(w)\n";
    let between = ["wire a -> y via (24, 8)", "wire v -> a via (8, 8)", "wire v -> t.b via (16, 8)", "wire w -> t.a via (160, 24)"];
    let rows: [Arranged; 7] = [
        ("f64", two_arms, &["wire v -> t via (160, 24)", "wire v -> x via (8, 8)"], json!({ "wires": ["x -> @9"] }), &["wire v -> x via (8, 8)"]),
        (
            "[f64]",
            "    y = [x, v]\n",
            &["wire v -> y.0 via (160, 24)", "wire v -> y.1 via (8, 8)"],
            json!({ "wires": ["x -> y.0"] }),
            &["wire v -> y.1 via (8, 8)"],
        ),
        ("[f64]", "    y = [1.0, x]\n", &["wire v -> y via (160, 24)"], json!({ "wires": ["x -> y.1"] }), &[]),
        ("[f64]", "    k = [1.0, x]\n    y = k\n", &["wire v -> k via (160, 24)"], json!({ "wires": ["x -> k.1"] }), &[]),
        ("f64", nodes, &between, json!({ "nodes": ["a", "t"] }), &["wire a -> y via (24, 8)", "wire v -> a via (8, 8)", "wire v -> t.b via (16, 8)"]),
        (
            "f64",
            nodes,
            &between,
            json!({ "nodes": ["a", "y"] }),
            &["wire v -> a via (8, 8)", "wire v -> t.b via (16, 8)", "wire w -> t.a via (160, 24)"],
        ),
        ("f64", nodes, &between, json!({ "nodes": ["a", "t", "y"] }), &["wire v -> a via (8, 8)", "wire v -> t.b via (16, 8)"]),
    ];
    for (result, lines, before, params, after) in rows {
        keeps(&one(result, lines), before, "layout.arrange", params, after);
    }
}

/// Commands.md 6.7: the entries of a node go with it, also when a node of another arm has its name (#1020), and so do those of a node
/// that goes with its arm. The entry of the wire that is left stays, and so does one that matched no wire before.
#[test]
fn the_entries_of_a_node_deleted_go_beside_a_node_of_its_name() {
    let arms = "labcraft 1\n\nuse core\n\nfn h(x: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            w = core.abs(x)\n            t = core.add(w, 1)\n            yield t\n        }\n        false => {\n            t = core.neg(x)\n            yield t\n        }\n    }\n}\n";
    let [gone, none, left] = ["wire w -> t.a via (160, 24)", "wire w -> t.b via (24, 24)", "wire x -> t.x via (8, 8)"];
    keeps(arms, &[gone, none, left], "node.delete", json!({ "nodes": ["@9"] }), &[none, left]);
    keeps(arms, &[gone, left], "node.delete", json!({ "nodes": ["w"] }), &[left]);
    keeps(arms, &[gone, left], "node.delete", json!({ "nodes": ["@13"] }), &[gone]);
    keeps(arms, &[gone, left], "structure.remove_part", json!({ "structure": "y", "part": "true" }), &[left]);
    // `w` goes to the selector of one `t`, which the entry designates, and to `t.x` of the other: that wire does not take the route.
    let selector = "labcraft 1\n\nuse core\n\nfn h(x: f64, c: bool) -> (y: f64) {\n    w = core.not(c)\n    y = match c {\n        true => {\n            t = match w {\n                true => yield 1.0\n                false => yield x\n            }\n            yield t\n        }\n        false => {\n            t = core.not(w)\n            yield 2.0\n        }\n    }\n}\n";
    keeps(selector, &["wire w -> t via (8, 8)"], "node.delete", json!({ "nodes": ["@9"] }), &[]);
}

/// Runs [`keeps`], and `check` finds nothing in the file before the command nor after it.
#[track_caller]
fn keeps_right(body: &str, before: &[&str], command: &str, params: Value, after: &[&str]) {
    assert_eq!(check(&with(body, before)), Vec::<String>::new(), "before {command}");
    let now = keeps(body, before, command, params, after);
    assert_eq!(check(&now), Vec::<String>::new(), "{now}");
}

/// Commands.md 9.1: the entries of a node follow the new name of its line, also when an input or a structure has the name that it leaves
/// (#1224). `n -> v` ends at the node, whose only input has no name of its own there, and `n -> v.a` at one of two.
#[test]
fn the_entries_of_a_node_follow_its_name_beside_another_of_that_name() {
    let add = |input: &str| format!("labcraft 1\n\nuse core\n\nfn h(n: i32, {input}: i32) -> (v: i32) {{\n    v = core.add(n, {input})\n}}\n");
    let neg = "labcraft 1\n\nuse core\n\nfn h(n: i32, v: i32) -> (v: i32) {\n    v = core.neg(n)\n}\n";
    let at = "node v at (200, 24)";
    for input in ["v", "u"] {
        let (name, body) = (format!("wire {input} -> v.b via (120, 80) (120, 96)"), add(input));
        let before = [at, "wire n -> v.a via (120, 24) (120, 40)", &name];
        let renamed = format!("wire {input} -> total.b via (120, 80) (120, 96)");
        let after = ["node total at (200, 24)", "wire n -> total.a via (120, 24) (120, 40)", &renamed];
        keeps_right(&body, &before, "signature.rename", json!({ "terminal": "output v", "name": "total" }), &after);
        let left = format!("wire {input} -> sum.b via (120, 80) (120, 96)");
        let after = ["node sum at (200, 24)", "wire n -> sum.a via (120, 24) (120, 40)", &left];
        keeps(&body, &before, "signature.remove", json!({ "terminal": "output v" }), &after);
    }
    let one = ["wire n -> v via (120, 24) (120, 40)"];
    let rename = json!({ "terminal": "output v", "name": "total" });
    keeps_right(neg, &one, "signature.rename", rename, &["wire n -> total via (120, 24) (120, 40)"]);
    keeps(neg, &one, "signature.remove", json!({ "terminal": "output v" }), &["wire n -> neg via (120, 24) (120, 40)"]);
    let arm = "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32) {\n    v = match k {\n        1 => {\n            v = core.add(n, 8)\n            yield v\n        }\n        _ => yield n\n    }\n}\n";
    let leave = json!({ "from": "v", "at": [496, 96], "inside": "@6", "arm": "1" });
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", with(arm, &["wire n -> v.a via (120, 24) (120, 40)"]).as_str());
    let mut params = leave;
    params["file"] = json!("h.lcf");
    ok(&mut session, "wire.leave", params);
    let now = text(&memory, "/p/h.lcf");
    assert!(now.contains("    wire n -> v2.a via (120, 24) (120, 40)\n"), "{now}");
    assert!(!check(&now).iter().any(|found| found.contains("LC5004")), "{now}");
}

/// Commands.md 9.1: beside another value of its name, in an arm or an input, the entries of an output follow the new name of its line, and those
/// of the other value stay (#1234).
#[test]
fn the_entries_of_an_output_follow_its_name_beside_a_value_of_that_name() {
    // Each function, its entries, the command, and the entries after. `check` finds nothing after a rename.
    let rename = || ("signature.rename", json!({ "terminal": "output v", "name": "total" }));
    let node = "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32, y: i32) {\n    v = core.add(k, 8)\n    w = match k {\n        1 => {\n            v = core.neg(n)\n            yield v\n        }\n        _ => yield n\n    }\n    y = core.neg(v)\n}\n";
    type Case = (&'static str, &'static [&'static str], (&'static str, Value), &'static [&'static str]);
    let cases: [Case; 13] = [
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32) {\n    v = match k {\n        1 => {\n            v = core.add(n, 8)\n            yield v\n        }\n        _ => yield n\n    }\n    w = core.neg(v)\n}\n",
            &["k -> v", "n -> v.a", "v -> w"],
            rename(),
            &["k -> total", "n -> v.a", "total -> w"],
        ),
        // The value of the arm is no node: it only gives `n` a second name.
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32) {\n    v = match k {\n        1 => {\n            v = n\n            yield v\n        }\n        _ => yield 1\n    }\n}\n",
            &["node v at (200, 24)", "k -> v"],
            rename(),
            &["node total at (200, 24)", "k -> total"],
        ),
        (node, &["k -> v", "n -> v", "v -> w", "v -> y"], rename(), &["k -> total", "n -> v", "total -> y", "v -> w"]),
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32, y: i32) {\n    q = core.neg(n)\n    v = q\n    w = match k {\n        1 => {\n            v = core.abs(n)\n            yield v\n        }\n        _ => yield n\n    }\n    y = core.neg(v)\n}\n",
            &["n -> v", "q -> v", "v -> w", "v -> y"],
            rename(),
            &["n -> v", "q -> total", "total -> y", "v -> w"],
        ),
        // `v` is an input too.
        (
            "labcraft 1\n\nuse core\n\nfn h(v: i32, n: i32) -> (v: i32, w: i32) {\n    q = core.add(n, v)\n    v = q\n    w = match n {\n        1 => {\n            v = core.abs(n)\n            yield v\n        }\n        _ => yield n\n    }\n}\n",
            &["n -> v", "q -> v", "v -> w"],
            rename(),
            &["n -> v", "q -> total", "v -> w"],
        ),
        // The node takes its own name back.
        (
            node,
            &["k -> v", "n -> v", "v -> w", "v -> y"],
            ("signature.remove", json!({ "terminal": "output v" })),
            &["k -> sum", "n -> v", "sum -> y", "v -> w"],
        ),
        (
            node,
            &["k -> v", "n -> v", "v -> w", "v -> y"],
            ("wire.disconnect", json!({ "wire": "v -> output v" })),
            &["k -> sum", "n -> v", "sum -> y", "v -> w"],
        ),
        // The line takes the name of the output.
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32) {\n    t = core.add(k, 8)\n    w = match k {\n        1 => {\n            t = core.neg(n)\n            yield t\n        }\n        _ => yield n\n    }\n}\n",
            &["k -> t", "n -> t", "t -> w"],
            ("wire.connect", json!({ "from": "t", "to": "output v" })),
            &["k -> v", "n -> t", "t -> w"],
        ),
        // The output is a second name of the wire of another value of its name, which the end of the entry reads: the input (R-2).
        (
            "labcraft 1\n\nuse core\n\nfn h(v: i32, n: i32) -> (v: i32, w: i32) {\n    g = v\n    m = core.neg(v)\n    v = g\n    w = core.add(m, n)\n}\n",
            &["v -> m"],
            rename(),
            &["v -> m"],
        ),
        // The value of the arm (R-3).
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32) {\n    q = core.neg(n)\n    v = q\n    w = match k {\n        1 => {\n            v = q\n            t = core.abs(v)\n            yield t\n        }\n        _ => yield n\n    }\n}\n",
            &["v -> t"],
            rename(),
            &["v -> t"],
        ),
        // The value of the arm, where the wire ends at the structure from inside.
        (
            "labcraft 1\n\nuse core\n\nfn h(k: i32, n: i32) -> (v: i32, w: i32) {\n    q = core.neg(n)\n    v = q\n    w = match k {\n        1 => {\n            v = q\n            yield v\n        }\n        _ => yield n\n    }\n}\n",
            &["v -> w"],
            rename(),
            &["v -> w"],
        ),
        // The entry ends at the output, and starts at the input.
        ("labcraft 1\n\nuse core\n\nfn h(v: i32) -> (v: i32) {\n    g = v\n    v = g\n}\n", &["v -> v"], rename(), &["v -> total"]),
        // The input that the end reads by the name is on another wire: only the output names this one.
        (
            "labcraft 1\n\nuse core\n\nfn h(v: i32, n: i32) -> (v: i32, w: i32, y: i32) {\n    g = core.neg(n)\n    v = g\n    w = core.abs(g)\n    y = core.neg(v)\n}\n",
            &["v -> w", "v -> y"],
            rename(),
            &["total -> w", "v -> y"],
        ),
    ];
    let routed = |entry: &&str| if entry.contains("->") { format!("wire {entry} via (120, 24) (120, 40)") } else { (*entry).to_owned() };
    for (body, before, (command, params), after) in cases {
        let (before, after): (Vec<String>, Vec<String>) = (before.iter().map(routed).collect(), after.iter().map(routed).collect());
        let (before, after): (Vec<&str>, Vec<&str>) = (before.iter().map(String::as_str).collect(), after.iter().map(String::as_str).collect());
        let now = keeps(body, &before, command, params, &after);
        if command == "signature.rename" {
            assert_eq!(check(&with(body, &before)), Vec::<String>::new(), "before");
            assert_eq!(check(&now), Vec::<String>::new(), "{now}");
        }
    }
}

/// Commands.md 9.1: an output that has the name of an input goes with the entries that end at it, and the entry of a node of that name in an
/// arm stays (#1240).
#[test]
fn the_entry_of_a_node_in_an_arm_stays_when_an_output_of_its_name_goes() {
    let arms = "    w = match n {\n        1 => {\n            v = core.abs(n)\n            yield v\n        }\n        _ => yield n\n    }\n}\n";
    // The line of the output and the entry of the wire to it: `v -> v` starts at the node `v`, not at the input (R-2).
    let given = [
        ("    q = core.add(n, v)\n    v = q\n", "wire q -> v via (120, 24) (120, 40)"),
        ("    v = core.neg(v)\n", "wire v -> v via (120, 24) (120, 40)"),
    ];
    let (into, out) = ("wire n -> v via (120, 24) (120, 40)", "wire v -> w via (120, 24) (120, 40)");
    for (line, entry) in given {
        let body = format!("labcraft 1\n\nuse core\n\nfn h(v: i32, n: i32) -> (v: i32, w: i32) {{\n{line}{arms}");
        let before = [into, entry, out];
        assert_eq!(check(&with(&body, &before)), Vec::<String>::new(), "before");
        let now = keeps(&body, &before, "signature.remove", json!({ "terminal": "output v" }), &[into, out]);
        assert_eq!(check(&now), Vec::<String>::new(), "{now}");
    }
}

/// Commands.md 9.1: the entry goes with the last wire of its value to the node (#1225), and stays while another is left.
#[test]
fn an_entry_goes_with_the_last_wire_that_it_can_name() {
    let arms = |other: &str| {
        format!(
            "labcraft 1\n\nfn h(k: i32, n: i32, v: i32) -> (x: i32) {{\n    x = match k {{\n        1 => yield n\n        2 => yield {other}\n        _ => yield v\n    }}\n}}\n"
        )
    };
    let each = |other: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(n: i32, ok: bool, v: i32) -> (x: i32) {{\n    x = loop carry c = v {{\n        z = core.add(n, 1)\n        w = core.add({other}, 2)\n        next c = v\n        until ok\n    }}\n}}\n"
        )
    };
    let entry = "wire n -> x via (120, 24) (120, 40)";
    let part = json!({ "structure": "x", "part": "1" });
    keeps_right(&arms("v"), &[entry], "structure.remove_part", part, &[]);
    let nodes = json!({ "nodes": ["z"] });
    keeps_right(&each("v"), &[entry], "node.delete", nodes.clone(), &[]);
    keeps_right(&each("n"), &[entry], "node.delete", nodes, &[entry]);
    // No wire is left in the function.
    let last = "labcraft 1\n\nuse core\n\nfn h(n: i32) -> (x: i32) {\n    x = loop carry c = 0 {\n        z = core.add(n, 1)\n        next c = 1\n        until true\n    }\n}\n";
    keeps(last, &[entry], "node.delete", json!({ "nodes": ["z"] }), &[]);
}

/// Commands.md 9.8: the route of a wire that crossed the edge of the selection goes, by whatever name of its value the entry writes (#1226).
/// The wire of `n` itself to another node keeps its own.
#[test]
fn an_entry_by_another_name_goes_when_the_second_name_moves_into_a_function() {
    let body = "labcraft 1\n\nuse core\n\nfn h(n: i32) -> (m: i32, o: i32) {\n    b = n\n    m = core.add(b, 1)\n    o = core.neg(n)\n}\n";
    let params = || json!({ "nodes": ["b"], "name": "made" });
    let own = "wire n -> o via (8, 8)";
    for start in ["n", "b"] {
        let entry = format!("wire {start} -> m.a via (120, 24) (120, 40)");
        assert_eq!(check(&with(body, &[&entry, own])), Vec::<String>::new());
        keeps(body, &[&entry, own], "function.extract", params(), &[own]);
    }
}
