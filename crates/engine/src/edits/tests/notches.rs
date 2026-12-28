//! "Make it a notch" (#808): the reason that the drawing has for the window, `Port::no_notch`, and the one with which `structure.inline_carry`
//! refuses the same carry (#832). The reasons expected are written by hand from commands.md 6.7 and spec R-3.

use serde_json::json;

use super::{drawn, session};

/// Why the carry `carry` of the loop `out` of `text` is no notch: as the drawing says it, and as the command does.
fn reasons(text: &str, carry: &str) -> (Option<String>, Option<String>) {
    let (mut session, memory) = session();
    memory.put("/p/Limits.lct", "labcraft 1\n\ntype Limits = struct { low: f64 }\n");
    memory.put("/p/h.lcf", text);
    let drawing = drawn(&mut session, "h.lcf", text);
    let of_the_loop = || drawing.ports.iter().filter(|port| port.placed.and_then(|at| drawing.placed.get(at)).is_some_and(|node| node.name == "out"));
    // The carry starts on the other side of the square of its own terminal on the left edge.
    let left = of_the_loop().find(|port| !port.input && port.part == format!("carry {carry}")).unwrap_or_else(|| panic!("no carry\n{text}"));
    let initial = of_the_loop().find(|port| port.input && port.part.is_empty() && left.shares_square(port));
    let drawn = initial.unwrap_or_else(|| panic!("no initial value\n{text}")).no_notch.clone();
    let params = json!({ "file": "h.lcf", "structure": "out", "carry": carry });
    (drawn, session.execute("structure.inline_carry", &params).err().map(|error| error.message))
}

/// The cases of #808, and those where a carry starts from an array: a node, though its elements read values (spec 5.1), so no reader of the
/// carry sees another value of their names.
#[test]
fn the_drawing_and_the_command_agree_on_what_carry_can_be_a_notch() {
    let hole = "The carry `acc` starts from a hole: there is no outer value to read";
    let typed = "The carry `acc` writes its type, which a named constant cannot keep: its readers could read another type";
    let hidden = |outer: &str| format!("A reader of the carry `acc` stands where the body binds another `{outer}` (R-3): it would read that one");
    let (reads, arm) = ("        t = core.add(acc, x)\n", |lines: &str| {
        format!("        m = match on {{\n            true => {{\n{lines}            }}\n            false => yield x\n        }}\n")
    });
    let rows: Vec<(&str, String, Option<String>)> = vec![
        ("acc: f64 = ?", reads.to_owned(), Some(hole.to_owned())),
        ("acc: f64 = 0.0", reads.to_owned(), Some(typed.to_owned())),
        ("acc: [f64] = []", "        t = array.sum(acc)\n".to_owned(), Some(typed.to_owned())),
        ("acc: [f64] = [k]", "        t = array.sum(acc)\n".to_owned(), Some(typed.to_owned())),
        ("acc: [f64] = [k, 1.0]", "        t = array.sum(acc)\n".to_owned(), Some(typed.to_owned())),
        // By a node, by a line that draws none, by a clause, in an arm, and by a field of the value.
        ("acc = k", format!("        k = core.abs(x)\n{reads}"), Some(hidden("k"))),
        ("acc: f64 = k", format!("        k = core.abs(x)\n{reads}"), Some(hidden("k"))),
        ("acc = k", format!("        k = x\n{reads}"), Some(hidden("k"))),
        ("acc = k", "        z = for k in xs {\n            u = core.add(k, acc)\n            last u\n        }\n".to_owned(), Some(hidden("k"))),
        ("acc = k", arm("                k = x\n                yield acc\n"), Some(hidden("k"))),
        ("acc = k", format!("        k = x\n{}", arm("                u = core.add(acc, k)\n                yield u\n")), Some(hidden("k"))),
        // The value is bound again in the body between that of the loop and that of the reader.
        (
            "acc = k",
            arm(
                "                k = x\n                w = for i in xs {\n                    u = core.add(acc, i)\n                    last u\n                }\n                yield w\n",
            ),
            Some(hidden("k")),
        ),
        ("acc = step.low", format!("        step = spare\n{reads}"), Some(hidden("step"))),
        // Read by the line of a second name, and by an `after:`.
        ("acc = k", "        k = core.abs(x)\n        j = acc\n".to_owned(), Some(hidden("k"))),
        ("acc = k", "        k = core.abs(x)\n        t = core.abs(k, after: acc)\n".to_owned(), Some(hidden("k"))),
        // Nothing stands between the readers and the initial value.
        ("acc = k", reads.to_owned(), None),
        ("acc: f64 = k", reads.to_owned(), None),
        ("acc = 0.0", format!("        k = core.abs(x)\n{reads}"), None),
        ("acc = [k]", "        k = core.abs(x)\n        t = array.sum(acc)\n".to_owned(), None),
        ("acc = [k, 1.0]", "        k = core.abs(x)\n        t = array.sum(acc)\n".to_owned(), None),
        ("acc = k", format!("        z = for k in xs {{\n            last k\n        }}\n{reads}"), None),
        ("acc = k", format!("{}{reads}", arm("                k = x\n                yield k\n")), None),
        ("acc = k", arm("                acc = x\n                k = x\n                u = core.add(acc, k)\n                yield u\n"), None),
        ("acc = k", "        k = core.abs(x)\n".to_owned(), None),
    ];
    let mut wrong = Vec::new();
    for (carry, body, expected) in &rows {
        // Its `next` reads no value that the body could bind again.
        let next = if carry.contains('[') { "[x]" } else { "x" };
        let text = format!(
            "labcraft 1\n\nuse array\nuse core\n\nfn h(xs: [f64], k: f64, step: Limits, spare: Limits, on: bool) -> (y: f64) {{\n    out, y = for x in xs, carry {carry} {{\n{body}        next acc = {next}\n        last x\n    }}\n}}\n"
        );
        let (drawn, command) = reasons(&text, "acc");
        if drawn != *expected || command != *expected {
            wrong.push(format!("{text}the drawing: {drawn:?}\nthe command: {command:?}\n"));
        }
    }
    // The carry has the name of its initial value: its own name hides nothing from its readers.
    let own = "labcraft 1\n\nuse core\n\nfn h(xs: [f64], k: f64) -> (y: f64) {\n    out, y = for x in xs, carry k = k {\n        t = core.add(k, x)\n        next k = t\n        last t\n    }\n}\n";
    if reasons(own, "k") != (None, None) {
        wrong.push(format!("{own}{:?}", reasons(own, "k")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
