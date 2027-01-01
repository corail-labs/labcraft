//! A wire drawn back from an input inside a structure, dropped on the left edge of that structure, brings a value in with a hole outside; a wire
//! dropped on the hole fills it (notation 2.6; #1408). Every text expected is written by hand: the height from the grid of 8 and the 24 between
//! two squares of an edge, the lines from commands.md 6.7 and 9.11 and the order of spec 5.2, the names from N-14.

use super::add_input::errors;
use super::dialogs::says;
use super::entering::{PATH, drag_with_alt, drawing, edge, on_the_wire, placed, square, terminal, text, to_screen, window};
use super::right_edge::{EACH, STILL, given_up};
use super::structures::redrawn;
use super::*;

const ALT: [bool; 3] = [false, true, true];
const FOR: &str = "    out = for v in xs {\n        w = core.add(v, ?)\n        collect w\n    }\n";

/// The structure of `EACH` at `rank`, whose `w` reads `read`.
fn reading(rank: usize, read: &str) -> String {
    EACH[rank].1.replace("core.neg(v)", &format!("core.neg({read})")).replace("core.neg(x)", &format!("core.neg({read})"))
}

/// The input `name`, on the screen.
fn input(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    terminal(harness, |port| port.input && port.name == name)
}

/// The output `name` in the body of the function, on the screen.
fn output(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    terminal(harness, |port| !port.input && !port.notch && port.body == 0 && port.name == name)
}

/// The middle of the pill of the constant `name`, on the screen.
fn pill(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    let drawing = drawing(harness);
    let node = drawing.placed.iter().find(|node| node.name == name).expect("the hole");
    to_screen(harness)(egui::pos2((node.x + node.width / 2) as f32, (node.y + node.height / 2) as f32) / 100.0)
}

/// A drag from the input `name` to 149 on the left edge of `out`: the text after, one step that undo takes back.
#[track_caller]
fn drags(before: &str, name: &str, alt: [bool; 3], shown: &str) -> String {
    let mut harness = window(before);
    let (from, to) = (input(&harness, name), edge(&harness, 149.0));
    drag_with_alt(&mut harness, from, to, alt, shown);
    let after = text_of(&harness, PATH);
    redrawn(&mut harness);
    shot(&mut harness, &format!("{shown}-done"));
    if after != before {
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {shown}");
    }
    after
}

/// The input is `x`, a name taken, so the hole is `x2`. 149 is nearest to 152 on the grid.
#[test]
fn an_input_asks_each_structure_a_value_with_a_hole_outside() {
    for (rank, (kind, ..)) in EACH.into_iter().enumerate() {
        let after = drags(&placed(&reading(rank, "?"), &[]), "w.x", STILL, &format!("inward-{kind}"));
        assert_eq!(after, placed(&format!("    x2 = ?\n{}", reading(rank, "x2")), &["input out.x2 at 152"]), "{kind}");
    }
}

/// A wire on the pill of the hole, or on its square on the edge, fills it: the line goes, and the value has its height. The program then checks.
#[test]
fn a_wire_on_the_hole_fills_it() {
    for (rank, (kind, ..)) in EACH.into_iter().enumerate() {
        let before = placed(&format!("    x2 = ?\n{}", reading(rank, "x2")), &["input out.x2 at 152"]);
        for on_the_square in [false, true] {
            let mut harness = window(&before);
            assert_eq!(errors(&harness).len(), 1, "the hole, {kind}");
            let from = output(&harness, "gain");
            let to = if on_the_square { square(&harness, "x2", false) } else { pill(&harness, "x2") };
            drag_with_alt(&mut harness, from, to, STILL, &format!("filling-{kind}-{on_the_square}"));
            assert_eq!(text_of(&harness, PATH), placed(&reading(rank, "gain"), &["input out.gain at 152"]), "{kind}");
            redrawn(&mut harness);
            assert_eq!(errors(&harness), Vec::<String>::new(), "{kind}");
            undo(&mut harness);
            assert_eq!(text_of(&harness, PATH), before, "one step, {kind}");
        }
    }
}

/// An array comes in whole, also on a `for`, and so does what a generic input takes; Alt changes nothing.
#[test]
fn a_value_comes_in_whole() {
    let of = |call: &str| format!("    out = for v in xs {{\n        w = {call}\n        collect v\n    }}\n");
    let cases = [
        ("array.sum(?)", "w.values", "values", "array.sum(values)", "use array\nuse core\n"),
        ("core.select(true, ?, 1.0)", "w.if_true", "if_true", "core.select(true, if_true, 1.0)", "use core\n"),
    ];
    for (call, name, hole, wired, uses) in cases {
        for alt in [STILL, ALT] {
            let after = drags(&placed(&of(call), &[]).replace("use core\n", uses), name, alt, "inward-whole");
            let expected = placed(&format!("    {hole} = ?\n{}", of(wired)), &[&format!("input out.{hole} at 152")]);
            assert_eq!(after, expected.replace("use core\n", uses), "{call}");
        }
    }
}

/// The parts of a structure ask their own structure: a `collect`, and the `yield` of an arm.
#[test]
fn a_part_of_the_structure_asks_it_too() {
    let of_for = |value: &str| format!("    out = for v in xs {{\n        collect {value}\n    }}\n");
    let of_match = |value: &str| format!("    out = match on {{\n        true => yield {value}\n        false => yield x\n    }}\n");
    for (before, after) in [(of_for("?"), of_for("out2")), (of_match("?"), of_match("out2"))] {
        let before = placed(&before, &[]);
        let mut harness = window(&before);
        let from = terminal(&harness, |port| port.input && port.frame && port.holds == labcraft_diagram::Holds::Hole);
        let to = edge(&harness, 149.0);
        drag_with_alt(&mut harness, from, to, STILL, "inward-part");
        assert_eq!(text_of(&harness, PATH), placed(&format!("    out2 = ?\n{after}"), &["input out.out2 at 152"]));
    }
}

/// What the input holds is replaced; with "Replace only with Alt", Alt does it.
#[test]
fn the_wire_replaces_what_the_input_holds() {
    for held in ["v", "2.0"] {
        let of = |value: &str| FOR.replace("v, ?", &format!("x, {value}"));
        let (before, after) = (placed(&of(held), &[]), placed(&format!("    b = ?\n{}", of("b")), &["input out.b at 152"]));
        // `b` comes before `gain`.
        let after = after.replace("    gain = core.abs(x)\n    b = ?\n", "    b = ?\n    gain = core.abs(x)\n");
        assert_eq!(drags(&before, "w.b", STILL, "inward-replaces"), after);
        for (alt, expected) in [(STILL, &before), (ALT, &after)] {
            let prefs = prefs_with(labcraft_engine::settings::REPLACE_WITH_ALT, json!(true));
            let mut harness = harness_with(fake_with(&[(PATH, &before)]), prefs);
            steps(&mut harness, 4);
            let (from, to) = (input(&harness, "w.b"), edge(&harness, 149.0));
            drag_with_alt(&mut harness, from, to, alt, "inward-with-alt");
            assert_eq!(&text_of(&harness, PATH), expected);
            assert_eq!(says(&harness, "hold Alt to replace it"), alt == STILL);
        }
    }
}

/// By clicks as by a drag; Escape writes nothing; a drop on a value that enters already takes that value; 24 from the next square.
#[test]
fn by_clicks_and_beside_another_square() {
    let hole = |more: &[&str]| {
        placed(&format!("    b = ?\n{}", FOR.replace('?', "b")), more)
            .replace("    gain = core.abs(x)\n    b = ?\n", "    b = ?\n    gain = core.abs(x)\n")
    };
    let before = placed(FOR, &["input out.x at 152"]);
    let mut harness = window(&before);
    let (from, to) = (input(&harness, "w.b"), edge(&harness, 101.0));
    given_up(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 5);
    assert_eq!(text_of(&harness, PATH), hole(&["input out.b at 104", "input out.x at 152"]));
    for (at, expected) in
        [(135.0, hole(&["input out.b at 128", "input out.x at 152"])), (152.0, placed(&FOR.replace('?', "x"), &["input out.x at 152"]))]
    {
        let mut harness = window(&before);
        let (from, to) = (input(&harness, "w.b"), edge(&harness, at));
        drag_with_alt(&mut harness, from, to, STILL, "inward-room");
        assert_eq!(text_of(&harness, PATH), expected, "{at}");
    }
}

/// Of two structures, one in the other, the edge under the drop says where the hole goes: in the frame of the structure that takes the wire.
#[test]
fn each_structure_around_the_input_answers() {
    let of = |outside: &str, inside: &str, read: &str| {
        format!(
            "{outside}    out = loop {{\n{inside}        inner = for v in xs {{\n            w = core.add(v, {read})\n            last w\n        }}\n        last inner\n        until true\n    }}\n"
        )
    };
    let entries = |more: &[&str]| -> Vec<String> { ["frame inner size (160, 120)"].iter().chain(more).map(|entry| (*entry).to_owned()).collect() };
    let text = |structure: &str, more: &[&str]| {
        let entries = entries(more);
        let text = placed(structure, &entries.iter().map(String::as_str).collect::<Vec<_>>()).replace("out size (240, 200)", "out size (360, 240)");
        // The frames by name, and the nodes too (spec 5.2).
        let text = text.replace(
            "    frame out size (360, 240)\n    frame inner size (160, 120)\n",
            "    frame inner size (160, 120)\n    frame out size (360, 240)\n",
        );
        text.replace("    node out at", "    node inner at (80, 40)\n    node out at")
            .replace("    gain = core.abs(x)\n    b = ?\n", "    b = ?\n    gain = core.abs(x)\n")
    };
    let before = text(&of("", "", "?"), &[]);
    let of_inner = |harness: &Harness<'_, State>, y: f32| {
        let drawing = drawing(harness);
        let corner = drawing.placed.iter().find(|node| node.name == "inner").expect("inner").corner();
        to_screen(harness)(egui::pos2(corner.0 as f32 / 100.0, corner.1 as f32 / 100.0 + y))
    };
    let mut harness = window(&before);
    let (from, to) = (input(&harness, "w.b"), of_inner(&harness, 85.0));
    drag_with_alt(&mut harness, from, to, STILL, "inward-inner");
    assert_eq!(text_of(&harness, PATH), text(&of("", "        b = ?\n", "b"), &["input inner.b at 88"]));
    let mut harness = window(&before);
    // Below the square of `xs`, which goes through to `inner`.
    let (from, to) = (input(&harness, "w.b"), edge(&harness, 197.0));
    drag_with_alt(&mut harness, from, to, STILL, "inward-outer");
    assert_eq!(text_of(&harness, PATH), text(&of("    b = ?\n", "", "b"), &["input out.b at 200"]));
}

/// A branch of a wire fills the hole as the wire of its value does, and leaves no route: what it would name is gone.
#[test]
fn a_branch_fills_the_hole() {
    let of = |lines: &str, read: &str, hole: &[&str]| {
        let entries =
            [&["frame out size (240, 200)", "node #low at (560, 320)"], hole, &["node gain at (64, 280)", "node out at (200, 40)"]].concat();
        let structure = FOR.replace('?', read);
        let text = text(&format!("    #low: core.abs(gain)\n{structure}"), &entries);
        text.replace("    gain = core.abs(x)\n", &format!("{lines}    gain = core.abs(x)\n"))
    };
    let before = of("    b = ?\n", "b", &["node b at (64, 80)"]);
    let mut harness = window(&before);
    let from = to_screen(&harness)(on_the_wire(&drawing(&harness), "gain"));
    let to = pill(&harness, "b");
    drag_with_alt(&mut harness, from, to, [true; 3], "filling-branch");
    assert_eq!(text_of(&harness, PATH), of("", "gain", &[]));
    undo(&mut harness);
    assert_eq!(text_of(&harness, PATH), before, "one step");
}

/// A value that what reads the hole does not take, that an arm hides (R-3) or that depends on the hole is refused, nothing is written, and the
/// status bar says why.
#[test]
fn a_hole_refuses_what_its_readers_refuse() {
    let hidden = "    b = ?\n    out = match on {\n        true => {\n            x = core.neg(1.0)\n            w = core.add(x, b)\n            yield w\n        }\n        false => yield x\n    }\n";
    let plain = format!("    b = ?\n{}", FOR.replace('?', "b"));
    let first = |text: String| text.replace("    gain = core.abs(x)\n    b = ?\n", "    b = ?\n    gain = core.abs(x)\n");
    let cycle = placed(&plain, &[]).replace("    gain = core.abs(x)\n    b = ?\n", "    b = ?\n    gain = core.abs(b)\n");
    let cases = [
        (first(placed(hidden, &[])), "x", "hides it"),
        (first(placed(&plain, &[])), "on", "where `f64` is expected"),
        (cycle, "gain", "it would close a cycle"),
    ];
    for (before, from, why) in cases {
        let mut harness = window(&before);
        let (from, to) = (output(&harness, from), pill(&harness, "b"));
        drag_with_alt(&mut harness, from, to, STILL, "filling-refused");
        assert_eq!(text_of(&harness, PATH), before, "{why}");
        assert!(says(&harness, why), "{why}");
    }
}
