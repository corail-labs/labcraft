//! A hole with a name, `b = ?`: what makes one beside a structure, and the wire that fills it (commands.md 6.7, 9.1, 9.11), judged by the real
//! check. Every expected text is written by hand, from the canonical order of spec 5.2, and every code comes from cli.md 5 and commands.md 3.

use serde_json::{Value, json};

use super::entering::{codes, makes, refuses};
use super::kept_entries::check;
use super::{ok, session, text};

/// A loop whose `w` reads `read`, and the lines `before` it.
fn program(before: &str, read: &str, entries: &[&str]) -> String {
    let entries: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    let layout = if entries.is_empty() { String::new() } else { format!("\nlayout {{\n{entries}}}\n") };
    format!(
        "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64, t: string, n: i32) -> (y: [f64]) {{\n{before}    y = for v in xs {{\n        w = core.add(v, {read})\n        collect w\n    }}\n}}\n{layout}"
    )
}

fn connect(from: &str, to: &str) -> Value {
    json!({ "from": from, "to": to })
}

/// Commands.md 9.11: the three commands of a wire drawn back to the left edge, one step of undo.
#[test]
fn a_hole_enters_a_structure_in_one_step_then_a_wire_fills_it() {
    let before = program("", "?", &[]);
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before.as_str());
    let commands = json!([
        { "id": "constant.add", "params": { "file": "h.lcf", "value": "?", "name": "b" } },
        { "id": "wire.enter", "params": { "file": "h.lcf", "from": "b", "structure": "y", "y": 88 } },
        { "id": "wire.connect", "params": { "file": "h.lcf", "from": "b", "to": "w.b" } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands, "label": "Add input" }));
    let asked = program("    b = ?\n", "b", &["input y.b at 88"]);
    assert_eq!(text(&memory, "/p/h.lcf"), asked);
    assert_eq!(codes(&check(&asked)).iter().filter(|code| **code == "LC2101").count(), 1);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let (filled, _) = makes(&asked, "wire.connect", connect("k", "b"));
    assert_eq!(filled, program("", "k", &["input y.k at 88"]));
    assert!(!codes(&check(&filled)).iter().any(|code| code.starts_with("LC2") || code.starts_with("LC3") || code.starts_with("LC5")));
}

/// A wire of the wrong type for what reads the hole is refused as on the input itself, and written with `accept_mismatch` (6.7).
#[test]
fn the_type_is_that_of_what_reads_the_hole() {
    let hole = program("    b = ?\n", "b", &[]);
    assert_eq!(refuses(&hole, "wire.connect", connect("t", "b")).0, "wire.type_mismatch");
    let mut accepted = connect("t", "b");
    accepted["accept_mismatch"] = json!(true);
    let (after, _) = makes(&hole, "wire.connect", accepted);
    assert_eq!(after, program("", "t", &[]));
}

/// Through a second name, and in an `after:` (R-15).
#[test]
fn a_second_name_and_an_order_wire_follow() {
    let of = |hole: &str, name: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(k: f64) -> (y: f64, z: f64) {{\n{hole}    c = {name}\n    y = core.abs(c)\n    z = core.abs(1.0, after: {name})\n}}\n"
        )
    };
    assert_eq!(makes(&of("    b = ?\n", "b"), "wire.connect", connect("k", "b")).0, of("", "k"));
}

/// Out of a loop, `through` says how the value leaves (6.7), and the hole takes what comes out.
#[test]
fn a_value_leaves_a_loop_to_fill_a_hole() {
    let of = |hole: &str, outputs: &str, more: &str, read: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (y: f64) {{\n{hole}    {outputs} = for v in xs {{\n        w = core.abs(v)\n        collect v\n{more}    }}\n    y = core.abs({read})\n}}\n"
        )
    };
    let mut params = connect("w", "b");
    params["through"] = json!("last");
    let (after, _) = makes(&of("    b = ?\n", "a", "", "b"), "wire.connect", params);
    assert_eq!(after, of("", "a, w2", "        last w\n", "w2"));
}
