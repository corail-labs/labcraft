//! A value brought into a structure before anything there reads it (commands.md 6.7, 9.11; spec 11): `wire.enter`, `wire.disconnect` of the
//! wire to a notch that nothing reads, and the commands that would close a cycle through a notch. Every expected text is written by hand,
//! from the canonical form of spec 5.2, and every code comes from cli.md 5.

use serde_json::{Value, json};

use super::super::Author;
use super::kept_entries::check;
use super::{ok, refused, session, text};

/// A function where `gain`, given by a node, is seen from the frame of `out`, which `structure` gives.
fn around(structure: &str) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn h(xs: [f64], x: f64, on: bool, e: error, stop: notifier<bool>) -> (y: f64) {{\n    gain = core.abs(x)\n{structure}    y = core.abs(x)\n}}\n"
    )
}

const FOR: &str = "    out = for v in xs {\n        collect v\n    }\n";
const LOOP: &str = "    out = loop {\n        last x\n        until true\n    }\n";
const MATCH: &str = "    out = match on {\n        true => yield 1.0\n        false => yield x\n    }\n";
const HANDLE: &str = "    out = handle e {\n        ok => yield 1.0\n        _ => yield x\n    }\n";
const EVENTS: &str = "    out = events {\n        stop => yield 1.0\n        timeout 1 s => yield x\n    }\n";

fn layout(entries: &[&str]) -> String {
    format!("\nlayout {{\n{}}}\n", entries.iter().map(|entry| format!("    {entry}\n")).collect::<String>())
}

/// What `id` makes of `before`, then checks that undo gives it back byte for byte.
#[track_caller]
pub(super) fn makes(before: &str, id: &str, mut params: Value) -> (String, Value) {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let result = ok(&mut session, id, params);
    let after = text(&memory, "/p/h.lcf");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    (after, result)
}

/// The code and the parameter of the refusal of `id` on `before`, which stays as it is.
#[track_caller]
pub(super) fn refuses(before: &str, id: &str, mut params: Value) -> (String, Option<String>) {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    params["file"] = json!("h.lcf");
    let error = refused(&mut session, &Author::User, id, params);
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    (error.code.to_owned(), error.parameter.map(|parameter| parameter.to_string()))
}

fn enter(from: &str, structure: &str, y: i64) -> Value {
    json!({ "from": from, "structure": structure, "y": y })
}

pub(super) fn codes(found: &[String]) -> Vec<&str> {
    found.iter().filter_map(|found| found.split(':').next()).collect()
}

#[test]
fn a_value_enters_each_structure_and_leaves_it() {
    for structure in [FOR, LOOP, MATCH, HANDLE, EVENTS] {
        let before = around(structure);
        assert_eq!(codes(&check(&before)), Vec::<&str>::new(), "{before}{:?}", check(&before));
        let (after, result) = makes(&before, "wire.enter", enter("gain", "out", 104));
        assert_eq!(after, format!("{before}{}", layout(&["input out.gain at 104"])));
        assert_eq!(result["names"], json!({ "wire": "gain -> out.gain" }));
        assert_eq!(codes(&check(&after)), ["LC5026"], "{after}");
        for wire in ["gain -> out.gain", "gain -> out"] {
            assert_eq!(makes(&after, "wire.disconnect", json!({ "wire": wire })).0, before, "{wire}");
        }
    }
}

/// Its route is written with it, by the input that the value enters by when it reaches the structure by another too: the selector here.
#[test]
fn a_value_enters_with_its_route() {
    let via = json!([[96, 16], [96, 120]]);
    let with = |from: &str| json!({ "from": from, "structure": "out", "y": 104, "via": via });
    let before = around(FOR);
    let (after, result) = makes(&before, "wire.enter", with("gain"));
    assert_eq!(after, format!("{before}{}", layout(&["input out.gain at 104", "wire gain -> out via (96, 16) (96, 120)"])));
    assert_eq!(result["names"], json!({ "wire": "gain -> out.gain" }));
    assert_eq!(makes(&after, "wire.disconnect", json!({ "wire": "gain -> out.gain" })).0, before);
    let before = around(MATCH);
    let (after, _) = makes(&before, "wire.enter", with("on"));
    assert_eq!(after, format!("{before}{}", layout(&["input out.on at 104", "wire on -> out.on via (96, 16) (96, 120)"])));
    let before = around(FOR);
    let (after, _) = makes(&before, "wire.enter", with("xs"));
    assert_eq!(after, format!("{before}{}", layout(&["input out.xs at 104", "wire xs -> out.xs via (96, 16) (96, 120)"])));
    // By a second name: the route starts at the value (spec 11).
    let before = around(&format!("    level = gain\n{FOR}"));
    let entered = format!("{before}{}", layout(&["input out.level at 104", "wire gain -> out via (96, 16) (96, 120)"]));
    assert_eq!(makes(&before, "wire.enter", with("level")).0, entered);
    for wire in ["gain -> out.level", "level -> out.level"] {
        assert_eq!(makes(&entered, "wire.disconnect", json!({ "wire": wire })).0, before, "{wire}");
        let straight = format!("{before}{}", layout(&["input out.level at 104"]));
        assert_eq!(makes(&entered, "layout.arrange", json!({ "wires": [wire] })).0, straight, "{wire}");
        let route = json!({ "wire": wire, "via": [[96, 16], [96, 120]] });
        assert_eq!(makes(&straight, "wire.route", route).0, entered, "{wire}");
    }
    let many: Vec<[i64; 2]> = (0..257).map(|at| [at * 8, 0]).collect();
    let params = json!({ "from": "gain", "structure": "out", "y": 104, "via": many });
    assert_eq!(refuses(&before, "wire.enter", params).0, "params.invalid");
}

/// An output that only gives the `next` of a loop gets its name first (commands.md 9.2, N-14), and its route names it by that.
#[test]
fn an_output_that_only_gives_a_next_enters_by_its_new_name() {
    let of = |lines: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(a: f64, on: bool) -> (total: f64) {{\n    total = for i in 0..5, carry t = 0.0 {{\n        out = match on {{\n            true => yield 1.0\n            false => yield 2.0\n        }}\n{lines}    }}\n}}\n"
        )
    };
    let before = of("        next t = core.add(t, a)\n");
    let named = of("        sum = core.add(t, a)\n        next t = sum\n");
    let (after, result) = makes(&before, "wire.enter", enter("@11.result", "out", 104));
    assert_eq!(after, format!("{named}{}", layout(&["input out.sum at 104"])));
    assert_eq!(result["names"], json!({ "output": "sum", "wire": "sum -> out.sum" }));
    let via = json!({ "from": "@11.result", "structure": "out", "y": 104, "via": [[96, 16], [96, 120]] });
    let after = makes(&before, "wire.enter", via).0;
    assert_eq!(after, format!("{named}{}", layout(&["input out.sum at 104", "wire sum -> out via (96, 16) (96, 120)"])));
}

/// The value has a wire to the structure already, with a route: that one is named by its input then (spec 11), and keeps its points.
#[test]
fn the_route_of_another_wire_to_the_structure_stays() {
    let before = format!("{}{}", around(FOR), layout(&["wire xs -> out via (96, 16)"]));
    let after = format!("{}{}", around(FOR), layout(&["input out.xs at 104", "wire xs -> out.v via (96, 16)"]));
    assert_eq!(makes(&before, "wire.enter", enter("xs", "out", 104)).0, after);
}

/// The wire enters a structure through the one around it by a notch that the entry inside makes: the routes on its way go with it.
#[test]
fn the_routes_of_a_wire_through_two_structures_go_with_it() {
    let nested =
        around("    out = for v in xs {\n        #in: _ = for i in 0..3 {\n            _ = core.add(i, 1)\n        }\n        collect v\n    }\n");
    let entered =
        format!("{nested}{}", layout(&["input #in.gain at 48", "wire gain -> #in via (8, 40) (8, 80)", "wire gain -> out via (96, 16) (96, 120)"]));
    assert_eq!(codes(&check(&entered)), ["LC5026"], "{:?}", check(&entered));
    assert_eq!(makes(&entered, "wire.disconnect", json!({ "wire": "gain -> #in.gain" })).0, nested);
}

/// The entry of the notch is replaced, a second one goes (`LC5007`), and the notch of another name of the value stays (`m = k`).
#[test]
fn a_notch_has_one_entry_by_name() {
    let twice = format!("{}{}", around(FOR), layout(&["input out.gain at 48", "input out.gain at 80"]));
    assert_eq!(makes(&twice, "wire.enter", enter("gain", "out", 104)).0, format!("{}{}", around(FOR), layout(&["input out.gain at 104"])));
    let named = around(&format!("    level = gain\n{FOR}"));
    let one = format!("{named}{}", layout(&["input out.gain at 48"]));
    let (two, result) = makes(&one, "wire.enter", enter("level", "out", 80));
    assert_eq!(two, format!("{named}{}", layout(&["input out.gain at 48", "input out.level at 80"])));
    assert_eq!(result["names"], json!({ "wire": "level -> out.level" }));
    assert_eq!(makes(&two, "wire.disconnect", json!({ "wire": "level -> out.level" })).0, one);
    let other = format!("{named}{}", layout(&["input out.level at 80"]));
    assert_eq!(makes(&two, "wire.disconnect", json!({ "wire": "gain -> out.gain" })).0, other);
}

/// A structure that `layout` cannot name gets a label, and an output without a name gets one.
#[test]
fn a_structure_and_an_output_without_a_name_get_one() {
    let nameless =
        "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> () {\n    _ = core.neg(k)\n    _ = for v in xs {\n        _ = core.abs(v)\n    }\n}\n";
    let (after, result) = makes(nameless, "wire.enter", enter("k", "@7", 48));
    let labelled = nameless.replace("    _ = for", "    #for_node: _ = for");
    assert_eq!(after, format!("{labelled}{}", layout(&["input #for_node.k at 48"])));
    assert_eq!(result["renamed"], json!([{ "file": "h.lcf", "from": "@7", "to": "#for_node" }]));
    let (after, result) = makes(nameless, "wire.enter", enter("@6.result", "@7", 48));
    let named = result["names"]["output"].as_str().unwrap_or_default().to_owned();
    assert!(after.contains(&format!("    {named} = core.neg(k)\n")) && after.contains(&format!("input #for_node.{named} at 48\n")), "{after}");
}

#[test]
fn what_cannot_enter_is_refused() {
    let refused = |before: &str, from: &str, structure: &str| refuses(before, "wire.enter", enter(from, structure, 48));
    let says = |code: &str, parameter: &str| (code.to_owned(), Some(parameter.to_owned()));
    let before = around(FOR);
    // Of the structure itself, of its body, and of a body beside it.
    assert_eq!(refused(&before, "out", "out"), says("wire.cycle", "from"));
    assert_eq!(refused(&before, "v", "out"), says("wire.out_of_scope", "from"));
    let beside = before.replace("    y = ", "    #other: _ = for w in xs {\n        _ = core.abs(w)\n    }\n    y = ");
    assert_eq!(refused(&beside, "w", "out"), says("wire.out_of_scope", "from"));
    // A value that a node makes of what the structure gives.
    let after_it = before.replace("fn h(", "fn h(k: f64, ").replace("    y = ", "    n = core.size(out)\n    y = ").replace("core.size", "core.abs");
    assert_eq!(refused(&after_it, "n", "out"), says("wire.cycle", "from"));
    // Hidden by a clause, and in every arm; in one arm alone, it enters.
    let clause = before.replace("for v in xs", "for gain in xs").replace("collect v", "collect gain");
    assert_eq!(refused(&clause, "gain", "out"), says("wire.out_of_scope", "from"));
    let arms = |first: &str, second: &str| {
        around(&format!(
            "    out = match on {{\n        true => {{\n            {first} = core.neg(x)\n            yield {first}\n        }}\n        false => {{\n            {second} = core.neg(x)\n            yield {second}\n        }}\n    }}\n"
        ))
    };
    assert_eq!(refused(&arms("gain", "gain"), "gain", "out"), says("wire.out_of_scope", "from"));
    makes(&arms("gain", "other"), "wire.enter", enter("gain", "out", 48));
    // What is no value, no structure, no height.
    assert_eq!(refused(&before, "1.5", "out"), says("params.invalid", "from"));
    assert_eq!(refused(&before, "gain.low", "out"), says("params.invalid", "from"));
    assert_eq!(refused(&before, "#gain", "out").0, "edit.unknown");
    assert_eq!(refused(&before, "nothing", "out"), says("edit.unknown", "from"));
    assert_eq!(refused(&before, "gain", "nothing"), says("edit.unknown", "structure"));
    assert_eq!(refused(&before, "x", "gain"), says("params.invalid", "structure"));
    assert_eq!(refuses(&before, "wire.enter", enter("gain", "out", 1 << 40)), says("params.invalid", "y"));
}

/// `view.select` takes the names that the drawing gives to the wires of notches that nothing reads, each as `wire.disconnect` does: `k -> out.m`
/// for `m = k`.
#[test]
fn the_wire_to_a_notch_that_nothing_reads_is_selected_and_removed_by_its_name() {
    let named = around(&format!("    level = gain\n{MATCH}"));
    let before = format!("{named}{}", layout(&["input out.gain at 104", "input out.level at 152"]));
    let (mut session, memory) = session();
    session.with_window();
    memory.put("/p/h.lcf", before.as_str());
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "h" }));
    let drawing = super::drawn(&mut session, "h.lcf", &before);
    let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.value == "gain");
    let mut names: Vec<String> = wires.flat_map(|wire| wire.named.iter().map(|name| name.wire.clone())).collect();
    names.sort();
    assert_eq!(names, ["gain -> out.gain", "gain -> out.level"]);
    ok(&mut session, "view.select", json!({ "function": "h", "wires": names }));
    refused(&mut session, &Author::User, "view.select", json!({ "function": "h", "wires": ["x -> out.level"] }));
    ok(&mut session, "wire.disconnect", json!({ "file": "h.lcf", "wire": "gain -> out.level" }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{named}{}", layout(&["input out.gain at 104"])));
}

/// No node goes into a wire that nothing reads at its end.
#[test]
fn no_node_goes_into_the_wire_to_a_notch_that_nothing_reads() {
    let before = format!("{}{}", around(FOR), layout(&["input out.gain at 48"]));
    let into = json!({ "call": "core.abs", "into": "gain -> out.gain" });
    assert_eq!(refuses(&before, "node.add", into), ("params.invalid".to_owned(), Some("into".to_owned())));
}

/// A notch that a node or another notch inside reads is no wire that a command removes.
#[test]
fn a_notch_that_is_read_is_not_disconnected() {
    let read = FOR.replace("        collect v\n", "        w = core.add(v, gain)\n        collect w\n");
    let before = format!("{}{}", around(&read), layout(&["input out.gain at 48"]));
    assert_eq!(refuses(&before, "wire.disconnect", json!({ "wire": "gain -> out.gain" })).0, "edit.unknown");
    let inner =
        FOR.replace("        collect v\n", "        #in: _ = for i in 0..3 {\n            _ = core.add(i, 1)\n        }\n        collect v\n");
    let before = format!("{}{}", around(&inner), layout(&["input #in.gain at 48", "input out.gain at 48"]));
    assert_eq!(refuses(&before, "wire.disconnect", json!({ "wire": "gain -> out.gain" })).0, "edit.unknown");
    let after = format!("{}{}", around(&inner), layout(&["input out.gain at 48"]));
    assert_eq!(makes(&before, "wire.disconnect", json!({ "wire": "gain -> #in.gain" })).0, after);
    // The route to the outer notch stays with it.
    let (route, entry) = ("wire gain -> out via (96, 16) (96, 120)", "input out.gain at 48");
    let before = format!("{}{}", around(&inner), layout(&["input #in.gain at 48", entry, route]));
    let after = format!("{}{}", around(&inner), layout(&[entry, route]));
    assert_eq!(makes(&before, "wire.disconnect", json!({ "wire": "gain -> #in.gain" })).0, after);
}

/// Spec 5.2, 6.2: a wire that would make the value of a notch depend on the structure is refused, and so is a second notch that closes a cycle
/// with the first. A file that has such an entry already stays open to the other commands, which can repair it.
#[test]
fn no_command_makes_a_notch_depend_on_its_structure() {
    let two = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> () {\n    k = core.abs(x)\n    a = match on {\n        true => yield 1.0\n        false => yield x\n    }\n    b = match on {\n        true => yield 1.0\n        false => yield x\n    }\n}\n";
    let entered = format!("{two}{}", layout(&["input a.k at 104"]));
    let wire = json!({ "from": "a", "to": "k", "replace": true });
    assert_eq!(refuses(&entered, "wire.connect", wire.clone()).0, "wire.cycle");
    makes(two, "wire.connect", wire.clone());
    // While a hole waits elsewhere in the function, which is an error of `check` (LC2101), all the same.
    let drawn = entered.replace("    k = core.abs(x)\n", "    hole = core.abs(?)\n    k = core.abs(x)\n");
    assert_eq!(refuses(&drawn, "wire.connect", wire).0, "wire.cycle");
    let entered = format!("{two}{}", layout(&["input a.b at 104"]));
    assert_eq!(refuses(&entered, "wire.enter", enter("a", "b", 104)).0, "wire.cycle");
    let broken = two.replace("core.abs(x)", "core.abs(a)") + &layout(&["input a.k at 104"]);
    let (after, _) = makes(&broken, "value.rename", json!({ "value": "k", "name": "m" }));
    assert!(after.contains("input a.m at 104"), "{after}");
}
