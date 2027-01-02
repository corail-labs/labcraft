//! What the commands do with the height of an output of a structure, `output total.low at 152` (spec 11, commands.md 6.7 and 9.11): the entry
//! follows its structure and its output, and goes with either; undo gives the file back byte for byte (`makes`). Every expected line is
//! written by hand, from the canonical form of spec 5.2, and every code comes from cli.md 5.

use serde_json::{Value, json};

use super::entering::{codes, makes, refuses};
use super::kept_entries::check;
use super::{ok, session, text};

/// A loop with a carry, a `collect` and a `last`: its outputs are `total`, `all` and `low`, in this order.
const SUM: &str = "labcraft 1

use core

fn h(xs: [f64], k: f64) -> (y: f64, all: [f64]) {
    total, all, low = for x in xs, carry sum = 0.0 {
        s = core.mul(x, k)
        next sum = core.add(sum, s)
        collect s
        last s
    }
    y = core.add(total, low)
}
";

fn with(program: &str, entries: &[&str]) -> String {
    format!("{program}\nlayout {{\n{}}}\n", entries.iter().map(|entry| format!("    {entry}\n")).collect::<String>())
}

/// The entries of the structures in `text`, `output x.y at …`.
fn placed(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim).filter(|line| line.starts_with("output "));
    lines.filter(|line| line.split(" at ").next().is_some_and(|name| name.contains('.'))).collect()
}

/// What `id` makes of `SUM` with `output total.low at 152`: the entries left are `after`, and each names what it should.
#[track_caller]
fn leaves(id: &str, params: Value, after: &[&str]) -> String {
    let before = with(SUM, &["output total.low at 152"]);
    assert_eq!(codes(&check(&before)), Vec::<&str>::new());
    let (now, _) = makes(&before, id, params);
    assert_eq!(placed(&now), after, "{now}");
    let found = check(&now);
    assert!(!codes(&found).iter().any(|code| ["LC5004", "LC5006", "LC5007"].contains(code)), "{found:?}\n{now}");
    now
}

#[test]
fn a_move_writes_the_height() {
    let (after, result) = makes(SUM, "terminal.move", json!({ "terminal": "output total.low", "y": 152 }));
    assert_eq!(after, with(SUM, &["output total.low at 152"]));
    assert_eq!(result["names"]["terminal"], "output total.low");
    // In place of the entry there, with its comment, off the grid.
    let commented = |y: i64| with(SUM, &["// by hand", &format!("output total.low at {y}")]);
    assert_eq!(makes(&commented(152), "terminal.move", json!({ "terminal": "output total.low", "y": 77 })).0, commented(77));
    // Beside the terminal of the function of the same name, whose entry comes first.
    let (after, _) = makes(&with(SUM, &["output all at 40"]), "terminal.move", json!({ "terminal": "output total.all", "y": 96 }));
    assert_eq!(after, with(SUM, &["output all at 40", "output total.all at 96"]));
}

#[test]
fn a_move_names_an_output_that_has_a_height() {
    let refusal = |terminal: &str| refuses(SUM, "terminal.move", json!({ "terminal": terminal, "y": 48 }));
    let of = |code: &str| (code.to_owned(), Some("terminal".to_owned()));
    // A carry, by its name and by that of its output; a node that is no structure.
    for terminal in ["output total.sum", "output total.total", "output y.y"] {
        assert_eq!(refusal(terminal), of("params.invalid"), "{terminal}");
    }
    for terminal in ["output total.nothing", "output total.x", "output nothing.low"] {
        assert_eq!(refusal(terminal), of("edit.unknown"), "{terminal}");
    }
    let far = refuses(SUM, "terminal.move", json!({ "terminal": "output total.low", "y": 1_000_001 }));
    assert_eq!(far, ("params.invalid".to_owned(), Some("y".to_owned())));
}

/// The error that a structure of arms gives stays on the bottom line (notation 2.1); the `last` of an error in a loop does not.
#[test]
fn the_error_on_the_bottom_line_does_not_move() {
    let arms = "labcraft 1\n\nfn h(on: bool, e: error) -> (y: f64, err: error, other: error) {\n    y, err, other = match on {\n        true => yield (1.0, e, e)\n        false => yield (2.0, e, e)\n    }\n}\n";
    let (code, parameter) = refuses(arms, "terminal.move", json!({ "terminal": "output y.err", "y": 48 }));
    assert_eq!((code.as_str(), parameter.as_deref()), ("params.invalid", Some("terminal")));
    assert_eq!(codes(&check(&with(arms, &["output y.err at 48"]))), ["LC5006"]);
    // The second error has a height, as another value has.
    for name in ["y", "other"] {
        let (after, _) = makes(arms, "terminal.move", json!({ "terminal": format!("output y.{name}"), "y": 48 }));
        assert_eq!(after, with(arms, &[&format!("output y.{name} at 48")]));
        assert_eq!(codes(&check(&after)), Vec::<&str>::new());
    }
    let turns = "labcraft 1\n\nfn h(xs: [f64], e: error) -> (all: [f64], err: error) {\n    all, err = for x in xs {\n        collect x\n        last e\n    }\n}\n";
    let (after, _) = makes(turns, "terminal.move", json!({ "terminal": "output all.err", "y": 48 }));
    assert_eq!(after, with(turns, &["output all.err at 48"]));
}

/// A structure that `layout` cannot name gets a label, as one that is moved does (commands.md 9.2).
#[test]
fn a_structure_whose_name_two_arms_bind_gets_a_label() {
    let program = "labcraft 1\n\nfn h(xs: [f64], on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            t = for x in xs {\n                last x\n            }\n            yield t\n        }\n        false => {\n            t = for x in xs {\n                last x\n            }\n            yield t\n        }\n    }\n}\n";
    let (after, result) = makes(program, "terminal.move", json!({ "terminal": "output @6.t", "y": 48 }));
    let name = result["names"]["terminal"].as_str().unwrap();
    assert!(name.starts_with("output #") && name.ends_with(".t"), "{name}");
    assert_eq!(placed(&after), [format!("{name} at 48")]);
    assert_eq!(codes(&check(&after)), Vec::<&str>::new(), "{after}");
}

#[test]
fn a_rename_of_the_output_takes_the_entry_with_it() {
    let now = leaves("value.rename", json!({ "value": "low", "name": "least" }), &["output total.least at 152"]);
    assert_eq!(now, with(&SUM.replace("low", "least"), &["output total.least at 152"]));
}

#[test]
fn a_rename_of_the_structure_takes_the_entry_with_it() {
    let now = leaves("value.rename", json!({ "value": "total", "name": "acc" }), &["output acc.low at 152"]);
    assert_eq!(now, with(&SUM.replace("total", "acc"), &["output acc.low at 152"]));
}

#[test]
fn a_rename_of_an_output_of_the_function_takes_the_entry_with_it() {
    let (now, _) = makes(&with(SUM, &["output total.all at 96"]), "signature.rename", json!({ "terminal": "output all", "name": "kept" }));
    assert_eq!(now, with(&SUM.replace("all", "kept"), &["output total.kept at 96"]));
}

/// A wire to an output of the function gives the value its name, and the entry follows; the wire that goes takes it back (notation 2.4).
#[test]
fn a_wire_that_renames_the_output_takes_the_entry_with_it() {
    let program = SUM.replace("all: [f64])", "all: [f64], z: f64)");
    let wire = json!({ "from": "low", "to": "z" });
    let (now, _) = makes(&with(&program, &["output total.low at 152"]), "wire.connect", wire);
    assert!(now.contains("    total, all, z = for x in xs"), "{now}");
    assert_eq!(placed(&now), ["output total.z at 152"]);
    let (now, _) = makes(&now, "wire.disconnect", json!({ "wire": "z -> z" }));
    let line = now.lines().find(|line| line.contains(" = for x in xs")).unwrap();
    let name = line.trim().split(" = ").next().unwrap().rsplit(", ").next().unwrap();
    assert_eq!(placed(&now), [format!("output total.{name} at 152")], "{now}");
}

#[test]
fn the_entry_goes_with_its_output() {
    let now = leaves("structure.remove_part", json!({ "structure": "total", "part": "last low" }), &[]);
    assert!(!now.contains("layout"), "{now}");
    leaves("structure.remove_part", json!({ "structure": "total", "part": "collect all" }), &["output total.low at 152"]);
}

#[test]
fn the_entry_goes_with_its_structure() {
    let now = leaves("node.delete", json!({ "nodes": ["total"] }), &[]);
    assert!(!now.contains("layout"), "{now}");
}

/// Between `collect` and `last` the output stays one; a carry has no height of its own.
#[test]
fn a_change_of_passage_keeps_the_entry_of_an_output() {
    let to = |to: &str| json!({ "structure": "total", "part": "last low", "to": to });
    let now = leaves("structure.set_passage", to("collect"), &["output total.low at 152"]);
    assert!(now.contains("        collect s\n        collect s\n"), "{now}");
    let now = leaves("structure.set_passage", to("carry"), &[]);
    assert!(!now.contains("layout"), "{now}");
    // The carry that becomes a `last`: the name of the line may change, and the entry follows.
    let unread = SUM.replace("next sum = core.add(sum, s)", "next sum = core.abs(s)");
    let (now, _) = makes(
        &with(&unread, &["output total.low at 152"]),
        "structure.set_passage",
        json!({ "structure": "total", "part": "carry sum", "to": "last" }),
    );
    let first = now.lines().find(|line| line.contains(" = for x in xs")).unwrap().trim().split([',', ' ']).next().unwrap().to_owned();
    assert_eq!(placed(&now), [format!("output {first}.low at 152")], "{now}");
}

#[test]
fn an_inlined_carry_keeps_the_entries_of_the_others() {
    let now = leaves("structure.inline_carry", json!({ "structure": "total", "carry": "sum" }), &["output all.low at 152"]);
    assert!(now.contains("    all, low = for x in xs {"), "{now}");
}

#[test]
fn a_part_added_keeps_the_entries_of_the_others() {
    let on = |more: Value| {
        let mut params = json!({ "structure": "total" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    for (id, more) in [
        ("structure.add_last", json!({ "value": "x" })),
        ("structure.add_collect", json!({ "value": "x" })),
        ("structure.add_carry", json!({ "name": "count", "initial": "0.0" })),
    ] {
        leaves(id, on(more), &["output total.low at 152"]);
    }
    let arms =
        "labcraft 1\n\nfn h(on: bool, x: f64) -> (y: f64) {\n    y = match on {\n        true => yield 1.0\n        false => yield x\n    }\n}\n";
    let (now, _) = makes(&with(arms, &["output y.y at 96"]), "structure.add_yield", json!({ "structure": "y", "arm": "true", "value": "x" }));
    assert_eq!(placed(&now), ["output y.y at 96"], "{now}");
}

#[test]
fn arrange_gives_back_the_height_of_the_outputs() {
    let before = with(SUM, &["output total.all at 96", "output total.low at 152"]);
    assert_eq!(makes(&before, "layout.arrange", json!({})).0, SUM);
    assert_eq!(makes(&before, "layout.arrange", json!({ "nodes": ["total"] })).0, SUM);
    // One that places nothing, of a carry (`LC5006`), goes with them.
    let idle = with(SUM, &["output total.sum at 48"]);
    assert_eq!(makes(&idle, "layout.arrange", json!({ "nodes": ["total"] })).0, SUM);
    let one = makes(&before, "layout.arrange", json!({ "terminals": ["output total.low"] })).0;
    assert_eq!(one, with(SUM, &["output total.all at 96"]));
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before.as_str());
    ok(&mut session, "layout.arrange", json!({ "file": "h.lcf", "nodes": ["y"] }));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let unknown = refuses(&before, "layout.arrange", json!({ "terminals": ["output total.nothing"] }));
    assert_eq!(unknown, ("edit.unknown".to_owned(), Some("terminals".to_owned())));
}

/// The structure goes into another frame, where a command can give its outputs other names: the entry has those.
#[test]
fn a_structure_that_is_surrounded_keeps_the_entry() {
    for params in [json!({ "kind": "match", "selector": "?", "nodes": ["total"] }), json!({ "kind": "for", "over": "xs", "nodes": ["total", "y"] })] {
        let (now, _) = makes(&with(SUM, &["output total.low at 152"]), "structure.surround", params);
        let found = placed(&now);
        let [one] = found[..] else { panic!("{now}") };
        // The `last` of the loop, whose line comes first in the text of the new structure: its third output.
        let line = now.lines().find(|line| line.contains("carry sum")).unwrap().trim();
        let low = line.split(" = ").next().unwrap().rsplit(", ").next().unwrap();
        assert!(one.ends_with(&format!(".{low} at 152")), "{one}\n{now}");
        assert!(!codes(&check(&now)).iter().any(|code| ["LC5004", "LC5006"].contains(code)), "{:?}\n{now}", check(&now));
    }
}

/// A node that leaves the loop, and one that enters it, rewrite its line: the entry stays.
#[test]
fn a_node_that_changes_frame_leaves_the_entry() {
    let program = SUM.replace("    y = core.add(total, low)\n", "    y = core.add(total, low)\n    #spare: core.abs(k)\n");
    let before = with(&program, &["output total.low at 152"]);
    let (now, _) = makes(&before, "node.reframe", json!({ "nodes": ["#spare"], "inside": "total" }));
    assert_eq!(placed(&now), ["output total.low at 152"], "{now}");
    let (now, _) = makes(&now, "node.reframe", json!({ "nodes": ["#spare"] }));
    assert_eq!(placed(&now), ["output total.low at 152"], "{now}");
}

#[test]
fn an_extraction_takes_the_entry_with_its_structure() {
    let (mut session, memory) = session();
    let before = with(SUM, &["output total.low at 152"]);
    memory.put("/p/h.lcf", before.as_str());
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["total"], "name": "sums" }));
    assert_eq!(placed(&text(&memory, "/p/sums.lcf")), ["output total.low at 152"], "{}", text(&memory, "/p/sums.lcf"));
    assert_eq!(placed(&text(&memory, "/p/h.lcf")), Vec::<&str>::new());
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// A copy keeps the entry of a structure that it holds, and a paste gives it the names of what comes in (N-14); that of the file stays.
#[test]
fn a_copy_and_a_paste() {
    let (mut session, memory) = session();
    let before = with(SUM, &["output total.low at 152"]);
    memory.put("/p/h.lcf", before.as_str());
    let copied = |session: &mut _, nodes: Value| ok(session, "fragment.copy", json!({ "file": "h.lcf", "nodes": nodes }))["text"].clone();
    let fragment = copied(&mut session, json!(["total"]));
    assert_eq!(placed(fragment.as_str().unwrap()), ["output total.low at 152"]);
    assert_eq!(placed(copied(&mut session, json!(["y"])).as_str().unwrap()), Vec::<&str>::new());
    ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": fragment, "at": [400, 400] }));
    assert_eq!(placed(&text(&memory, "/p/h.lcf")), ["output total.low at 152", "output total2.low2 at 152"]);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// `y` on the commands that add an output (commands.md 6.7): the line that they write without it, and the entry, in one step.
#[test]
fn a_new_output_takes_the_height_given() {
    for (id, line) in [("structure.add_collect", "collect"), ("structure.add_last", "last")] {
        let (after, result) = makes(SUM, id, json!({ "structure": "total", "value": "x", "y": 200 }));
        let program = SUM.replace("all, low = for", "all, low, x2 = for").replace("        last s\n", &format!("        last s\n        {line} x\n"));
        assert_eq!(after, with(&program, &["output total.x2 at 200"]));
        assert_eq!(result["names"]["output"], "x2");
        // Without it, nothing is placed; beside another one, that one stays.
        assert_eq!(makes(SUM, id, json!({ "structure": "total", "value": "x" })).0, program);
        let (after, _) = makes(&with(SUM, &["output total.low at 152"]), id, json!({ "structure": "total", "value": "x", "y": 200 }));
        assert_eq!(after, with(&program, &["output total.low at 152", "output total.x2 at 200"]));
    }
}

/// The first output of a structure that gives nothing names it, also in the entry; the other arms have a hole.
#[test]
fn a_new_yield_takes_the_height_given() {
    let empty =
        "labcraft 1\n\nfn h(on: bool, x: f64) -> () {\n    _ = match on {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    let (after, result) = makes(empty, "structure.add_yield", json!({ "structure": "@4", "arm": "true", "value": "x", "y": 96 }));
    let name = result["names"]["output"].as_str().unwrap();
    assert_eq!(placed(&after), [format!("output {name}.{name} at 96")], "{after}");
    assert_eq!(codes(&check(&after)), ["LC2101"], "{after}");
    let handled =
        "labcraft 1\n\nfn h(e: error, x: f64) -> (y: f64) {\n    #tried: y = handle e {\n        ok => yield x\n        _ => yield 0.0\n    }\n}\n";
    let (after, _) = makes(handled, "structure.add_yield", json!({ "structure": "#tried", "arm": "ok", "value": "x", "name": "again", "y": 120 }));
    assert_eq!(placed(&after), ["output #tried.again at 120"], "{after}");
}

/// The first error of the arms goes to the bottom line, which takes no height (notation 2.1): the command writes nothing. Without `y` it adds
/// it, and the second error has a height.
#[test]
fn an_error_for_the_bottom_line_takes_no_height() {
    let program =
        "labcraft 1\n\nfn h(on: bool, e: error) -> (y: f64) {\n    y = match on {\n        true => yield 1.0\n        false => yield 2.0\n    }\n}\n";
    let add = |y: Option<i64>| {
        let mut params = json!({ "structure": "y", "arm": "true", "value": "e" });
        if let Some(y) = y {
            params["y"] = json!(y);
        }
        params
    };
    assert_eq!(refuses(program, "structure.add_yield", add(Some(96))), ("params.invalid".to_owned(), Some("y".to_owned())));
    let (one, _) = makes(program, "structure.add_yield", add(None));
    assert_eq!(placed(&one), Vec::<&str>::new());
    let (two, result) = makes(&one, "structure.add_yield", add(Some(96)));
    assert_eq!(placed(&two), [format!("output y.{} at 96", result["names"]["output"].as_str().unwrap())]);
}

#[test]
fn the_height_of_a_new_output_is_judged() {
    let of = |y: Value| refuses(SUM, "structure.add_last", json!({ "structure": "total", "value": "x", "y": y }));
    for y in [json!(1_000_001), json!("low"), json!(1.5)] {
        assert_eq!(of(y.clone()), ("params.invalid".to_owned(), Some("y".to_owned())), "{y}");
    }
}

/// `?` as the value of the three commands: a hole, in the arm named too, under the name given or one that says nothing of it.
#[test]
fn a_new_output_takes_a_hole() {
    for (id, line) in [("structure.add_collect", "collect"), ("structure.add_last", "last")] {
        for (name, given) in [("asked", Some("asked")), ("collected", None)] {
            let mut params = json!({ "structure": "total", "value": "?", "y": 200 });
            if let Some(given) = given {
                params["name"] = json!(given);
            }
            let (after, result) = makes(SUM, id, params);
            let program = SUM
                .replace("all, low = for", &format!("all, low, {name} = for"))
                .replace("        last s\n", &format!("        last s\n        {line} ?\n"));
            assert_eq!(after, with(&program, &[&format!("output total.{name} at 200")]));
            assert_eq!(result["names"]["output"], name);
            assert_eq!(codes(&check(&after)), ["LC2101"]);
        }
        // Only the hole itself: a path that holds one, and a hole for a clause, stay refused.
        assert_eq!(refuses(SUM, id, json!({ "structure": "total", "value": "??" })), ("params.invalid".to_owned(), Some("value".to_owned())));
    }
    let armed = "labcraft 1\n\nfn h(on: bool) -> (y: f64) {\n    y = match on {\n        true => yield 1.0\n        false => yield 2.0\n    }\n}\n";
    let (after, _) = makes(armed, "structure.add_yield", json!({ "structure": "y", "arm": "true", "value": "?", "y": 120 }));
    let program = armed.replace("y = match", "y, value = match").replace("yield 1.0", "yield (1.0, ?)").replace("yield 2.0", "yield (2.0, ?)");
    assert_eq!(after, with(&program, &["output y.value at 120"]));
}

/// The output that an input asks for, then its wire, in one batch: when the wire is refused, the output goes too; else one undo takes both back.
#[test]
fn an_asked_output_and_its_wire_are_one_step() {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", SUM);
    let batch = |from: &str| {
        json!({ "commands": [
            { "id": "structure.add_last", "params": { "file": "h.lcf", "structure": "total", "value": "?", "name": "a", "y": 200 } },
            { "id": "wire.connect", "params": { "file": "h.lcf", "from": from, "to": "y.a", "replace": true } },
        ] })
    };
    assert!(session.execute("commands.batch", &batch("nowhere")).is_err());
    assert_eq!(text(&memory, "/p/h.lcf"), SUM);
    ok(&mut session, "commands.batch", batch("a"));
    let program = SUM.replace("all, low = for", "all, low, a = for").replace("        last s\n", "        last s\n        last ?\n");
    assert_eq!(text(&memory, "/p/h.lcf"), with(&program.replace("core.add(total, low)", "core.add(a, low)"), &["output total.a at 200"]));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), SUM);
}

/// #1544 (diagram-editing.md 2.4): unwiring a value from the output whose name it carries promotes another output it
/// still gives (first in signature order), updates readers and `layout`, and `history.undo` gives the file back byte
/// for byte (`makes`).
#[test]
fn a_value_unwired_from_one_of_its_outputs_promotes_the_other_and_undoes() {
    let two = "labcraft 1\n\nuse core\n\nfn h(raw: f64 = 500.0) -> (ok: f64, volts: f64, volts2: f64) {\n    volts2 = core.abs(raw)\n    ok = core.add(volts2, 1.0)\n    volts = volts2\n}\n";
    let (after, _) = makes(two, "wire.disconnect", json!({ "wire": "volts2 -> volts2" }));
    assert_eq!(
        after,
        "labcraft 1\n\nuse core\n\nfn h(raw: f64 = 500.0) -> (ok: f64, volts: f64, volts2: f64) {\n    volts = core.abs(raw)\n    ok = core.add(volts, 1.0)\n}\n"
    );
    // Only the unwired output `volts2` is unbound (`LC4002`, R-2).
    assert_eq!(codes(&check(&after)), ["LC4002"]);

    // Unwiring the second name instead keeps the first name, as before.
    let (after, _) = makes(two, "wire.disconnect", json!({ "wire": "volts2 -> volts" }));
    assert_eq!(
        after,
        "labcraft 1\n\nuse core\n\nfn h(raw: f64 = 500.0) -> (ok: f64, volts: f64, volts2: f64) {\n    volts2 = core.abs(raw)\n    ok = core.add(volts2, 1.0)\n}\n"
    );
    assert_eq!(codes(&check(&after)), ["LC4002"]);

    // Three outputs left: first in signature order (`first`) becomes the name; `third` stays an alias.
    let three = "labcraft 1\n\nuse core\n\nfn h(raw: f64) -> (first: f64, second: f64, third: f64) {\n    second = core.abs(raw)\n    third = second\n    first = second\n}\n";
    let (after, _) = makes(three, "wire.disconnect", json!({ "wire": "second -> second" }));
    assert_eq!(
        after,
        "labcraft 1\n\nuse core\n\nfn h(raw: f64) -> (first: f64, second: f64, third: f64) {\n    first = core.abs(raw)\n    third = first\n}\n"
    );
    assert_eq!(codes(&check(&after)), ["LC4002"]);

    // Single output: takes back the node name, as before.
    let one = "labcraft 1\n\nuse core\n\nfn h(raw: f64) -> (volts: f64) {\n    volts = core.abs(raw)\n}\n";
    let (after, _) = makes(one, "wire.disconnect", json!({ "wire": "volts -> volts" }));
    assert_eq!(after, "labcraft 1\n\nuse core\n\nfn h(raw: f64) -> (volts: f64) {\n    abs = core.abs(raw)\n}\n");
    assert_eq!(codes(&check(&after)), ["LC4002"]);

    // Output that is also an input: kept as alias when the value has other readers, folded when it has none.
    let shared_with_reader =
        "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (x: f64, y: f64, z: f64) {\n    y = core.abs(x)\n    z = core.add(y, 1.0)\n    x = y\n}\n";
    let (after, _) = makes(shared_with_reader, "wire.disconnect", json!({ "wire": "y -> y" }));
    assert_eq!(
        after,
        "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (x: f64, y: f64, z: f64) {\n    abs = core.abs(x)\n    z = core.add(abs, 1.0)\n    x = abs\n}\n"
    );
    assert_eq!(codes(&check(&after)), ["LC4002"]);
    let shared_alone = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (x: f64, y: f64) {\n    y = core.abs(x)\n    x = y\n}\n";
    let (after, _) = makes(shared_alone, "wire.disconnect", json!({ "wire": "y -> y" }));
    assert_eq!(after, "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (x: f64, y: f64) {\n    x = core.abs(x)\n}\n");
    assert_eq!(codes(&check(&after)), ["LC4002"]);

    // Layout entries on the node and its kept wires follow the promoted output name; the unwired wire's entry goes.
    let laid = with(
        two,
        &[
            "node volts2 at (160, 80)",
            "wire volts2 -> ok.a via (240, 80)",
            "wire volts2 -> volts via (240, 120)",
            "wire volts2 -> volts2 via (240, 60)",
        ],
    );
    let (after, _) = makes(&laid, "wire.disconnect", json!({ "wire": "volts2 -> volts2" }));
    assert_eq!(
        after,
        with(
            "labcraft 1\n\nuse core\n\nfn h(raw: f64 = 500.0) -> (ok: f64, volts: f64, volts2: f64) {\n    volts = core.abs(raw)\n    ok = core.add(volts, 1.0)\n}\n",
            &["node volts at (160, 80)", "wire volts -> ok.a via (240, 80)", "wire volts -> volts via (240, 120)"],
        )
    );
    assert_eq!(codes(&check(&after)), ["LC4002"]);
}
