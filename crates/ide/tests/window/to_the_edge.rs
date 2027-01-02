//! A wire from a terminal of a node dropped on the edge of the function makes an input or an output of it, already wired, at the height of the drop
//! (notation 2.6, "A terminal made by a wire"; #1501). Every text expected is written by hand: the height from the grid of 8 and the 24 between two
//! terminals of an edge, the lines from commands.md 6.7 and the order of spec 5.2, the names from N-14 and notation 2.4.

use super::dialogs::says;
use super::entering::{PATH, drag_with_alt, drawing, terminal, to_screen, window};
use super::right_edge::{STILL, given_up};
use super::structures::redrawn;
use super::*;

const ALT: [bool; 3] = [false, true, true];

/// A function of these `inputs` and `outputs`, whose `gain` is given by a node, with these lines after it and these entries of `layout` between the
/// size of its frame and the place of `gain`.
fn function(inputs: &str, outputs: &str, lines: &str, entries: &[&str]) -> String {
    let entries: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    format!(
        "labcraft 1\n\nuse core\n\nfn main({inputs}) -> ({outputs}) {{\n    gain = core.abs(x)\n{lines}}}\n\nlayout {{\n    frame size (560, 360)\n{entries}    node gain at (80, 24)\n}}\n"
    )
}

/// A point of the edge of the function, the left one or the right one, `y` from the origin of its frame.
fn edge(harness: &Harness<'_, State>, left: bool, y: f32) -> egui::Pos2 {
    let drawing = drawing(harness);
    let body = &drawing.bodies[0];
    let x = if left { body.frame.0 } else { body.frame.0 + body.frame.2 };
    to_screen(harness)(egui::pos2(x as f32 / 100.0, body.origin.1 as f32 / 100.0 + y))
}

/// The terminal `name` of a node or of a structure, an input or an output, on the screen.
fn of_a_node(harness: &Harness<'_, State>, name: &str, input: bool) -> egui::Pos2 {
    terminal(harness, |port| port.placed.is_some() && port.input == input && !port.notch && port.name == name)
}

/// A drag from the terminal `name` to the height `y` of the edge of its side: the text after, one step that undo takes back byte for byte.
#[track_caller]
fn drops(before: &str, (name, input): (&str, bool), y: f32, shown: &str) -> String {
    let mut harness = window(before);
    let (from, to) = (of_a_node(&harness, name, input), edge(&harness, input, y));
    drag_with_alt(&mut harness, from, to, STILL, shown);
    let after = text_of(&harness, PATH);
    redrawn(&mut harness);
    shot(&mut harness, &format!("{shown}-done"));
    if after != before {
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {shown}");
    }
    after
}

fn added(value: &str) -> String {
    format!("    y = core.add(gain, {value})\n")
}

/// 149 is nearest to 152 on the grid. 54 is within 24 of `x`, at 40: the free places nearest are 16 and 64.
#[test]
fn a_free_input_becomes_an_input_at_the_height_of_the_drop() {
    let before = function("x: f64", "y: f64", &added("?"), &["input x at 40"]);
    for (at, y) in [(149.0, 152), (54.0, 64)] {
        let expected = function("x: f64, b: f64", "y: f64", &added("b"), &["input x at 40", &format!("input b at {y}")]);
        assert_eq!(drops(&before, ("y.b", true), at, &format!("edge-input-{y}")), expected);
    }
}

/// The value of `gain`, which nothing reads, takes the name of the output: `result`, that of the terminal.
#[test]
fn a_free_output_becomes_an_output_at_the_height_of_the_drop() {
    let before = function("x: f64", "y: f64", "    y = core.neg(x)\n", &["output y at 40"]);
    for (at, y) in [(149.0, 152), (54.0, 64)] {
        let expected = function("x: f64", "y: f64, result: f64", "    y = core.neg(x)\n", &["output y at 40", &format!("output result at {y}")]);
        // The lines by name, `result` before `y` as `gain` was.
        let expected = expected.replace("    gain = ", "    result = ").replace("node gain at", "node result at");
        assert_eq!(drops(&before, ("gain", false), at, &format!("edge-output-{y}")), expected);
    }
}

/// An output that is read keeps its readers, which follow its name; one that gives an output of the function gives the new one too, by a line of its
/// own (notation 2.4).
#[test]
fn an_output_that_is_read_gives_the_new_output_too() {
    let before = function("x: f64", "y: f64", &added("2.0"), &["output y at 40"]);
    let of = |lines: &str| function("x: f64", "y: f64, result: f64", lines, &["output y at 40", "output result at 152"]);
    let read = of("    y = core.add(result, 2.0)\n").replace("    gain = ", "    result = ").replace("node gain at", "node result at");
    assert_eq!(drops(&before, ("gain", false), 149.0, "edge-output-read"), read);
    let twice = of(&format!("{}    result = y\n", added("2.0")));
    assert_eq!(drops(&before, ("y", false), 149.0, "edge-output-twice"), twice);
}

/// The new input takes the place of the wire or of the constant, which becomes its default; with "Replace only with Alt", Alt does it.
#[test]
fn a_wired_input_and_one_that_holds_a_constant_are_taken() {
    let before = function("x: f64", "y: f64", &added("2.0"), &["input x at 40"]);
    let wired = function("x: f64, a: f64", "y: f64", "    y = core.add(a, 2.0)\n", &["input x at 40", "input a at 152"]);
    let constant = function("x: f64, b: f64 = 2.0", "y: f64", &added("b"), &["input x at 40", "input b at 152"]);
    for (name, after) in [("y.a", &wired), ("y.b", &constant)] {
        assert_eq!(&drops(&before, (name, true), 149.0, "edge-replaces"), after);
        for (alt, expected) in [(STILL, &before), (ALT, after)] {
            let prefs = prefs_with(labcraft_engine::settings::REPLACE_WITH_ALT, json!(true));
            let mut harness = harness_with(fake_with(&[(PATH, &before)]), prefs);
            steps(&mut harness, 4);
            let (from, to) = (of_a_node(&harness, name, true), edge(&harness, true, 149.0));
            drag_with_alt(&mut harness, from, to, alt, "edge-with-alt");
            assert_eq!(&text_of(&harness, PATH), expected, "{name}");
            assert_eq!(says(&harness, "hold Alt to replace it"), alt == STILL, "{name}");
        }
    }
}

/// An input of a type variable that nothing else settles: the type is that of what it holds.
#[test]
fn a_wire_or_a_constant_gives_its_type() {
    for (held, made) in [("gain", "x2: f64"), ("2.0", "x2: f64 = 2.0")] {
        let before = function("x: f64", "y: f64", &format!("    y = core.neg({held})\n"), &["input x at 40"]);
        let expected = function(&format!("x: f64, {made}"), "y: f64", "    y = core.neg(x2)\n", &["input x at 40", "input x2 at 152"]);
        assert_eq!(drops(&before, ("y.x", true), 149.0, "edge-held"), expected, "{held}");
    }
}

/// Of two operands of two types, each keeps its own (spec 3.4): the sum stays an `f64`. An integer beside an `f64` is an `f64`.
#[test]
fn an_operand_keeps_its_own_type() {
    for (other, held, made) in [("n", "0.5", "b: f64 = 0.5"), ("n", "gain", "b: f64"), ("gain", "2", "b: f64 = 2")] {
        let inputs = "x: f64, n: i32";
        let before = function(inputs, "y: f64", &format!("    y = core.add({other}, {held})\n"), &["input x at 40", "input n at 72"]);
        let after = format!("    y = core.add({other}, b)\n");
        let expected = function(&format!("{inputs}, {made}"), "y: f64", &after, &["input x at 40", "input n at 72", "input b at 152"]);
        assert_eq!(drops(&before, ("y.b", true), 149.0, "edge-operand"), expected, "{other}, {held}");
    }
}

/// The input of a `for` that walks a range is the start of it (commands.md 9.2): a constant there becomes the default, and the end keeps its wire.
#[test]
fn the_start_of_a_range_is_taken() {
    for (start, made) in [("0", "i2: i64 = 0"), ("n", "i2: i64")] {
        let range = |start: &str| format!("    y = for i in {start}..n {{\n        last x\n    }}\n");
        let inputs = "x: f64, n: i64";
        let before = function(inputs, "y: f64", &range(start), &["input x at 40", "input n at 72"]);
        let expected = function(&format!("{inputs}, {made}"), "y: f64", &range("i2"), &["input x at 40", "input n at 72", "input i2 at 296"]);
        assert_eq!(drops(&before, ("y.i", true), 298.0, "edge-range"), expected, "{start}");
    }
}

/// A value that has the name of the new output gives it by that name alone, read or not (spec 4): no line is added.
#[test]
fn a_value_named_as_the_output_gives_it() {
    for read in ["x", "result"] {
        let lines = format!("    result = core.neg(x)\n    y = core.add({read}, 2.0)\n");
        let before = function("x: f64", "y: f64", &lines, &["output y at 40"]);
        let expected = function("x: f64", "y: f64, result: f64", &lines, &["output y at 40", "output result at 152"]);
        assert_eq!(drops(&before, ("result", false), 149.0, "edge-output-named"), expected, "{read}");
    }
}

/// #1503: as by a drop, "Make an output of the function" leaves the line of a value that has the name of
/// the output as it is; a value of another name takes that of the output.
#[test]
fn by_the_menu_a_value_named_as_the_output_gives_it() {
    let sum = "    y = core.add(x, 2.0)\n";
    let named = format!("    result = core.neg(x)\n{sum}");
    for (value, lines) in [("result", named.as_str()), ("gain", sum)] {
        let before = function("x: f64", "y: f64", lines, &["output y at 40"]);
        let mut expected = function("x: f64", "y: f64, result: f64", lines, &["output y at 40"]);
        if value == "gain" {
            expected = expected.replace("gain = ", "result = ").replace("node gain", "node result");
        }
        let mut harness = window(&before);
        let at = terminal(&harness, |port| port.placed.is_some() && !port.input && !port.notch && port.value == value);
        right_click(&mut harness, at);
        let entry = menu_entry(&harness, "Make an output of the function").rect().center();
        click_at(&mut harness, entry, Modifiers::NONE);
        steps(&mut harness, 5);
        assert_eq!(text_of(&harness, PATH), expected, "{value}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {value}");
    }
}

/// What the body of a structure gives it, wired or not, and the initial value of a carry, by the names and the types of the menu (#831).
#[test]
fn the_inputs_of_a_structure_are_taken() {
    let of_loop =
        |first: &str, next: &str, until: &str| format!("    y = loop carry s = {first} {{\n        next s = {next}\n        until {until}\n    }}\n");
    let of_match = |value: &str| format!("    y = match on {{\n        true => yield {value}\n        false => yield x\n    }}\n");
    let (inputs, above) = ("x: f64, on: bool", ["input x at 40", "input on at 72"]);
    let cases = [
        ("y.s", of_loop("gain", "x", "on"), of_loop("s2", "x", "on"), "s2: f64"),
        ("y.next.s", of_loop("gain", "x", "on"), of_loop("gain", "s2", "on"), "s2: f64"),
        ("y.next.s", of_loop("gain", "2.5", "on"), of_loop("gain", "s2", "on"), "s2: f64 = 2.5"),
        ("y.until", of_loop("gain", "x", "on"), of_loop("gain", "x", "stop"), "stop: bool"),
        ("y.until", of_loop("gain", "x", "?"), of_loop("gain", "x", "stop"), "stop: bool"),
        ("y", of_match("gain"), of_match("y2"), "y2: f64"),
        ("y", of_match("1.5"), of_match("y2"), "y2: f64 = 1.5"),
    ];
    for (name, lines, after, made) in cases {
        let input = made.split(':').next().unwrap();
        let expected = function(&format!("{inputs}, {made}"), "y: f64", &after, &[above[0], above[1], &format!("input {input} at 296")]);
        assert_eq!(drops(&function(inputs, "y: f64", &lines, &above), (name, true), 298.0, "edge-structure"), expected, "{name}, {made}");
    }
}

/// An input in a loop in an arm, dropped past the edges of both: an input of the function, which the loop reads through them.
#[test]
fn an_input_deep_inside_goes_out_past_each_edge() {
    let of = |read: &str| {
        format!(
            "    y = match on {{\n        true => {{\n            z = loop {{\n                w = core.add(gain, {read})\n                last w\n                until true\n            }}\n            yield z\n        }}\n        false => yield gain\n    }}\n"
        )
    };
    let before = function("x: f64, on: bool", "y: f64", &of("?"), &["input x at 40", "input on at 72"]);
    let expected = function("x: f64, on: bool, b: f64", "y: f64", &of("b"), &["input x at 40", "input on at 72", "input b at 296"]);
    assert_eq!(drops(&before, ("w.b", true), 298.0, "edge-deep"), expected);
}

/// A type that `check` does not know, a value inside a loop and what is no constant: nothing is written, and the status bar says why.
#[test]
fn what_makes_no_terminal_says_why() {
    let of_a_loop = "    y = for v in [1.0] {\n        w = core.neg(v)\n        last w\n    }\n";
    for (lines, name, input, why) in [
        ("    y = core.neg(gain)\n    z = core.select(true, ?, ?)\n", "z.if_true", true, "Its type is not known"),
        (of_a_loop, "w", false, "`w` is inside a loop: take it out by the right edge of the loop first"),
        ("    y = core.add(gain, foo)\n", "y.b", true, "What it holds is no constant that an input can have as its default"),
    ] {
        let before = function("x: f64, n: i64", "y: f64", lines, &[]);
        let mut harness = window(&before);
        let (from, to) = (of_a_node(&harness, name, input), edge(&harness, input, 298.0));
        drag_with_alt(&mut harness, from, to, STILL, &format!("edge-refused-{name}"));
        assert_eq!(text_of(&harness, PATH), before, "{name}");
        assert!(says(&harness, why), "{name}");
    }
}

/// By clicks as by a drag, on each edge; Escape writes nothing; a drop on a terminal takes that terminal.
#[test]
fn by_clicks_and_on_a_terminal() {
    let before = function("x: f64", "y: f64", &added("?"), &["input x at 40"]);
    let mut harness = window(&before);
    let (from, to) = (of_a_node(&harness, "y.b", true), edge(&harness, true, 149.0));
    given_up(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 5);
    let expected = function("x: f64, b: f64", "y: f64", &added("b"), &["input x at 40", "input b at 152"]);
    assert_eq!(text_of(&harness, PATH), expected);
    undo(&mut harness);
    redrawn(&mut harness);
    let (from, to) = (of_a_node(&harness, "gain", false), edge(&harness, false, 149.0));
    start_wire_at(&mut harness, from);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 5);
    let expected = function("x: f64", "y: f64, result: f64", "    y = core.add(result, ?)\n", &["input x at 40", "output result at 152"]);
    assert_eq!(text_of(&harness, PATH), expected.replace("    gain = ", "    result = ").replace("node gain at", "node result at"));
    let reads_x = function("x: f64", "y: f64", &added("x"), &["input x at 40"]);
    assert_eq!(drops(&before, ("y.b", true), 44.0, "edge-on-a-terminal"), reads_x);
}

/// With "Replace only with Alt", a click on the edge replaces nothing without Alt, and says why; the wire goes on.
#[test]
fn by_clicks_alt_replaces() {
    let before = function("x: f64", "y: f64", &added("2.0"), &["input x at 40"]);
    let prefs = prefs_with(labcraft_engine::settings::REPLACE_WITH_ALT, json!(true));
    let mut harness = harness_with(fake_with(&[(PATH, &before)]), prefs);
    steps(&mut harness, 4);
    let (from, to) = (of_a_node(&harness, "y.b", true), edge(&harness, true, 149.0));
    start_wire_at(&mut harness, from);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, PATH), before);
    assert!(says(&harness, "hold Alt to replace it"));
    click_at(&mut harness, to, Modifiers::ALT);
    steps(&mut harness, 5);
    let expected = function("x: f64, b: f64 = 2.0", "y: f64", &added("b"), &["input x at 40", "input b at 152"]);
    assert_eq!(text_of(&harness, PATH), expected);
}

/// A drag in progress on each edge, light and dark, in a window of 1280 by 720 and in a small one.
#[test]
fn pictures_of_a_drag_on_each_edge() {
    let before = function("x: f64", "y: f64", &added("2.0"), &["input x at 40", "output y at 48"])
        .replace("(80, 24)\n", "(80, 24)\n    node y at (280, 24)\n");
    for theme in ["light", "dark"] {
        for (size, of_size) in [(egui::vec2(1280.0, 720.0), ""), (egui::vec2(900.0, 560.0), "-small")] {
            for (name, input) in [("y.b", true), ("gain", false)] {
                let mut harness = harness_with(fake_with(&[(PATH, &before)]), prefs_with("appearance.theme", json!(theme)));
                harness.set_size(size);
                steps(&mut harness, 6);
                let (from, to) = (of_a_node(&harness, name, input), edge(&harness, input, 149.0));
                let side = if input { "left" } else { "right" };
                drag_with_alt(&mut harness, from, to, STILL, &format!("edge-picture-{side}-{theme}{of_size}"));
                assert_ne!(text_of(&harness, PATH), before, "{side}, {theme}{of_size}");
            }
        }
    }
}
