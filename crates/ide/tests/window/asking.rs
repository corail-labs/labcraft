//! A wire drawn back from an input, dropped on the right edge of a structure, asks it an output (notation 2.6; #1408). Every text expected is
//! written by hand: the height from the grid of 8 and the 24 between two squares of an edge, the lines of the commands from commands.md 6.7.

use super::add_input::errors;
use super::dialogs::says;
use super::entering::{PATH, drag_with_alt, drawing, screen_from, window};
use super::right_edge::{EACH, STILL, given_up};
use super::structures::redrawn;
use super::*;

/// Alt from the way to the drop.
const ALT: [bool; 3] = [false, true, true];
const FOR: &str = "    out = for v in xs {\n        collect v\n    }\n";

/// The structure `body`, which gives `out`, and `gain`, which `reader` gives, on its right; the outputs of the function are `outputs`. `gain` reads
/// a value of the structure, or [`apart`], none: the line whose name is first goes first (spec 5.2).
fn program(outputs: &str, body: &str, reader: &str, entries: &[&str]) -> String {
    let entries: String = entries.iter().map(|entry| format!("    {entry}\n")).collect();
    format!(
        "labcraft 1\n\nuse array\nuse core\nuse errors\n\nfn main(xs: [f64], x: f64, on: bool, e: error, stop: notifier<bool>) -> ({outputs}) {{\n{body}    gain = {reader}\n}}\n\nlayout {{\n    frame out size (240, 200)\n{entries}    node gain at (520, 160)\n    node out at (200, 40)\n}}\n"
    )
}

fn apart(outputs: &str, body: &str, reader: &str, entries: &[&str]) -> String {
    let (line, text) = (format!("    gain = {reader}\n"), program(outputs, body, reader, entries));
    text.replace(&line, "").replace(") {\n", &format!(") {{\n{line}"))
}

/// The structure of `EACH` at `rank` with a second output `name`, `line` in the body of a loop and a hole in each arm.
fn asked(rank: usize, name: &str, line: &str) -> String {
    let (kind, one, _) = EACH[rank];
    let two = one.replace("    out = ", &format!("    out, {name} = "));
    match kind {
        "for" => two.replace("        collect w\n", &format!("        collect w\n        {line}\n")),
        "loop" => two.replace("        last w\n", &format!("        last w\n        {line}\n")),
        _ => two.replace("yield w", "yield (w, ?)").replace("yield x", "yield (x, ?)"),
    }
}

/// The screen for a `gain` that `reader` gives, by the call that it starts with.
fn to_screen(harness: &Harness<'_, State>, reader: &str) -> impl Fn(egui::Pos2) -> egui::Pos2 + use<> {
    screen_from(harness, reader.split('(').next().unwrap())
}

/// The terminal `name`, an input, and a point of the right edge of the structure `out`, `y` from the origin of its frame.
fn ends(harness: &Harness<'_, State>, reader: &str, name: &str, (structure, y): (&str, f32)) -> (egui::Pos2, egui::Pos2) {
    let (drawing, screen) = (drawing(harness), to_screen(harness, reader));
    let port = drawing.ports.iter().find(|port| port.input && port.name == name).unwrap_or_else(|| panic!("no input `{name}`"));
    let node = drawing.placed.iter().find(|node| node.name == structure).expect("the structure");
    let edge = egui::pos2((node.x + node.width) as f32 / 100.0, node.corner().1 as f32 / 100.0 + y);
    (screen(egui::pos2(port.x as f32, port.y as f32) / 100.0), screen(edge))
}

/// A drag from the input `name` to 149 on the right edge of `out`: the text before, and after; one step, which undo takes back.
#[track_caller]
fn drags(before: &str, (reader, name): (&str, &str), alt: [bool; 3], shown: &str) -> String {
    let mut harness = window(before);
    let (from, to) = ends(&harness, reader, name, ("out", 149.0));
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

/// An input of one value asks a loop its last value, one of an array all of them, and an arm gives either as it is.
#[test]
fn an_input_asks_each_structure_an_output() {
    for (rank, (kind, structure, _)) in EACH.into_iter().enumerate() {
        for (call, input, name, line) in [("core.abs", "gain.x", "x2", "last ?"), ("array.sum", "gain.values", "values", "collect ?")] {
            let reader = format!("{call}(?)");
            let after = drags(&apart("", structure, &reader, &[]), (&reader, input), STILL, &format!("asking-{kind}-{name}"));
            let entry = format!("    output out.{name} at 152\n");
            assert_eq!(after, program("", &asked(rank, name, line), &format!("{call}({name})"), &[entry.trim()]), "{kind}");
        }
    }
}

/// An input that takes anything asks a `for` all the values and a `loop` the last one; Alt takes the other, as for an array. An arm has one way.
#[test]
fn alt_asks_the_other_one() {
    let any = ("core.select(on, ?, ?)", "gain.if_true", "if_true", "core.select(on, if_true, ?)");
    let array = ("array.sum(?)", "gain.values", "values", "array.sum(values)");
    let cases = [(0, any, ["collect ?", "last ?"]), (1, any, ["last ?", "collect ?"]), (0, array, ["collect ?", "last ?"]), (2, any, ["", ""])];
    for (rank, (reader, input, name, wired), lines) in cases {
        for (alt, line) in [STILL, ALT].into_iter().zip(lines) {
            let after = drags(&apart("", EACH[rank].1, reader, &[]), (reader, input), alt, "asking-alt");
            let entry = format!("output out.{name} at 152");
            assert_eq!(after, program("", &asked(rank, name, line), wired, &[&entry]), "{rank} {alt:?}");
        }
    }
}

/// A `collect` gives an array, which an input of one value refuses, unless "Accept a wire of the wrong type" is on.
#[test]
fn a_collect_is_refused_where_one_value_goes() {
    let (reader, before) = ("core.add(x, ?)", apart("", EACH[0].1, "core.add(x, ?)", &[]));
    let mut harness = window(&before);
    let (from, to) = ends(&harness, reader, "gain.b", ("out", 149.0));
    drag_with_alt(&mut harness, from, to, ALT, "asking-refused");
    assert_eq!(text_of(&harness, PATH), before);
    assert!(says(&harness, "a `collect` gives an array, and `b` takes a single value"));
    let mut harness = harness_with(fake_with(&[(PATH, &before)]), prefs_with(labcraft_engine::settings::ACCEPT_MISMATCH, json!(true)));
    drag_with_alt(&mut harness, from, to, ALT, "asking-accepted");
    assert_eq!(text_of(&harness, PATH), program("", &asked(0, "b", "collect ?"), "core.add(x, b)", &["output out.b at 152"]));
}

/// The output of a structure that an output of the function asks for takes its name; a value that gave it before is replaced.
#[test]
fn an_output_of_the_function_gives_its_name() {
    let reader = "core.abs(x)";
    for (rank, (kind, structure, _)) in EACH.into_iter().enumerate() {
        for (ty, line) in [("f64", "last ?"), ("[f64]", "collect ?")] {
            let outputs = format!("latest: {ty}");
            let after = drags(&apart(&outputs, structure, reader, &[]), (reader, "output latest"), STILL, &format!("asking-{kind}-output"));
            assert_eq!(after, apart(&outputs, &asked(rank, "latest", line), reader, &["output out.latest at 152"]), "{kind}");
        }
        let held = apart("latest: f64", structure, reader, &[]).replace("core.abs(x)\n", "core.abs(x)\n    latest = x\n");
        let after = drags(&held, (reader, "output latest"), STILL, "asking-held");
        assert_eq!(after, apart("latest: f64", &asked(rank, "latest", "last ?"), reader, &["output out.latest at 152"]), "{kind}");
    }
}

/// An `error` goes on the bottom line, without a height: a hole in each arm, and for a loop a carry from `none`, which stops it. Alt takes the
/// last value, which has a height.
#[test]
fn an_error_is_asked_on_the_bottom_line() {
    let reader = "core.abs(x)";
    let of = |structure: &str, entries: &[&str]| apart("err: error", structure, reader, entries);
    // The line of a loop has another first name then, which its entries and its place in the text follow.
    let carried = |structure: &str| {
        let text = program("err: error", structure, reader, &[]).replace("frame out size", "frame err size");
        text.replace("    node out at (200, 40)\n", "").replace("    node gain", "    node err at (200, 40)\n    node gain")
    };
    let expected = [
        carried(&EACH[0].1.replace("out = for v in xs", "err, out = for v in xs, carry err2 = none")),
        carried(&EACH[1].1.replace("out = loop", "err, out = loop carry err2 = none")),
        of(&asked(2, "err", ""), &[]),
        of(&asked(3, "err", ""), &[]),
        of(&asked(4, "err", ""), &[]),
    ];
    for ((kind, structure, _), expected) in EACH.into_iter().zip(expected) {
        assert_eq!(drags(&of(structure, &[]), (reader, "output err"), STILL, &format!("asking-error-{kind}")), expected, "{kind}");
    }
    let after = drags(&of(EACH[1].1, &[]), (reader, "output err"), ALT, "asking-error-alt");
    assert_eq!(after, of(&asked(1, "err", "last ?"), &["output out.err at 152"]));
}

/// What the input holds is replaced; with "Replace only with Alt", Alt does it, and takes the other one.
#[test]
fn the_wire_replaces_what_the_input_holds() {
    let (reader, structure) = ("array.sum(xs)", EACH[0].1);
    let before = apart("", structure, reader, &[]);
    let of = |line: &str| program("", &asked(0, "values", line), "array.sum(values)", &["output out.values at 152"]);
    assert_eq!(drags(&before, (reader, "gain.values"), STILL, "asking-replaces"), of("collect ?"));
    let constant = apart("", structure, "core.add(1.0, x)", &[]);
    let replaced = program("", &asked(0, "a", "last ?"), "core.add(a, x)", &["output out.a at 152"]);
    let after = drags(&constant, ("core.add(1.0, x)", "gain.a"), STILL, "asking-constant");
    assert_eq!(after, replaced);
    // One value takes no array: Alt only replaces.
    let (sum, add) = ((reader, "gain.values"), ("core.add(1.0, x)", "gain.a"));
    for (before, (reader, input), alt, after) in
        [(&before, sum, STILL, &before), (&before, sum, ALT, &of("last ?")), (&constant, add, STILL, &constant), (&constant, add, ALT, &replaced)]
    {
        let prefs = prefs_with(labcraft_engine::settings::REPLACE_WITH_ALT, json!(true));
        let mut harness = harness_with(fake_with(&[(PATH, before)]), prefs);
        let (from, to) = ends(&harness, reader, input, ("out", 149.0));
        drag_with_alt(&mut harness, from, to, alt, "asking-with-alt");
        assert_eq!(&text_of(&harness, PATH), after);
        assert_eq!(says(&harness, "hold Alt to replace it"), alt == STILL);
    }
}

/// A structure that reads what the input feeds refuses it, and so does the one that holds the input: nothing is written, and the status bar says why.
#[test]
fn a_cycle_is_refused() {
    let feeds = apart("", "    out = for v in xs {\n        w = core.add(v, gain)\n        collect w\n    }\n", "core.abs(?)", &[]);
    let holds = apart("", "    out = for v in xs {\n        w = core.add(v, ?)\n        collect w\n    }\n", "core.abs(x)", &[]);
    for (before, call, input) in [(feeds, "core.abs(?)", "gain.x"), (holds, "core.abs(x)", "w.b")] {
        let mut harness = window(&before);
        let (from, to) = ends(&harness, call, input, ("out", 149.0));
        drag_with_alt(&mut harness, from, to, STILL, &format!("asking-cycle-{input}"));
        assert_eq!(text_of(&harness, PATH), before, "{input}");
        assert!(says(&harness, "it would close a cycle"), "{input}");
    }
}

/// A structure in a loop gives what an input of that loop asks; to one outside, its edge is none, as a wire from inside adds no output past the
/// loop that holds the value.
#[test]
fn a_structure_inside_another_gives_what_its_frame_reads() {
    let of = |first: &str, second: &str, more: &str| {
        let nested = format!(
            "    out = loop {{\n        {first} = for v in xs {{\n            last v\n{more}        }}\n        w = core.add({second}, inner)\n        last w\n        until true\n    }}\n"
        );
        let text = apart("", &nested, "core.abs(?)", &[]);
        text.replace("size (240, 200)\n", "size (480, 240)\n")
            .replace("    frame out", "    frame inner size (160, 120)\n    frame out")
            .replace("gain at (520, 160)\n", "gain at (760, 160)\n    node inner at (40, 40)\n")
            .replace("(200, 40)\n", "(200, 40)\n    node w at (320, 120)\n")
    };
    let before = of("inner", "?", "");
    let mut harness = window(&before);
    let (from, to) = ends(&harness, "core.abs(?)", "w.a", ("inner", 101.0));
    drag_with_alt(&mut harness, from, to, STILL, "asking-nested");
    let after = of("inner, a", "a", "            last ?\n").replace("size (480, 240)\n", "size (480, 240)\n    output inner.a at 104\n");
    assert_eq!(text_of(&harness, PATH), after);
    let mut harness = window(&before);
    let (from, to) = ends(&harness, "core.abs(?)", "gain.x", ("inner", 101.0));
    drag_with_alt(&mut harness, from, to, STILL, "asking-nested-outside");
    assert_eq!(text_of(&harness, PATH), before);
}

/// By two clicks and a click on the edge, the same as by a drag; Escape during a drag writes nothing.
#[test]
fn by_clicks_as_by_a_drag_and_escape_gives_it_up() {
    let before = apart("", FOR, "core.abs(?)", &[]);
    let mut harness = window(&before);
    let (from, to) = ends(&harness, "core.abs(?)", "gain.x", ("out", 149.0));
    given_up(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 5);
    let asked = FOR.replace("out =", "out, x2 =").replace("        collect v\n", "        collect v\n        last ?\n");
    assert_eq!(text_of(&harness, PATH), program("", &asked, "core.abs(x2)", &["output out.x2 at 152"]));
}

/// 24 from the next square: 135 goes to 128, which is nearer than 176; beside the header, the first place under it. On a terminal, the wire goes
/// to the output that is there.
#[test]
fn the_edge_keeps_its_room_and_a_terminal_goes_first() {
    for (to, y) in [(135.0, Some(128)), (4.0, Some(40)), (152.0, None)] {
        let entry = "output out.out at 152";
        let mut harness = window(&apart("", EACH[1].1, "core.abs(?)", &[entry]));
        let (from, to) = ends(&harness, "core.abs(?)", "gain.x", ("out", to));
        drag_with_alt(&mut harness, from, to, STILL, "asking-room");
        let expected = match y {
            Some(y) => program("", &asked(1, "x2", "last ?"), "core.abs(x2)", &[entry, &format!("output out.x2 at {y}")]),
            None => program("", EACH[1].1, "core.abs(out)", &[entry]),
        };
        assert_eq!(text_of(&harness, PATH), expected);
    }
}

/// The hole of a loop, then wired from inside, leaves a program that checks.
#[test]
fn the_hole_is_then_filled_from_inside() {
    let reader = "core.abs(?)";
    let mut harness = window(&apart("", EACH[0].1, reader, &[]));
    let (from, to) = ends(&harness, reader, "gain.x", ("out", 149.0));
    drag_with_alt(&mut harness, from, to, STILL, "asking-then");
    redrawn(&mut harness);
    let (drawing, screen) = (drawing(&harness), to_screen(&harness, reader));
    let of = |wanted: &dyn Fn(&labcraft_diagram::Port) -> bool| {
        let port = drawing.ports.iter().find(|port| wanted(port)).expect("the terminal");
        screen(egui::pos2(port.x as f32, port.y as f32) / 100.0)
    };
    let (from, to) = (of(&|port| !port.input && port.name == "w"), of(&|port| port.input && port.frame && port.part == "last x2"));
    drag_with_alt(&mut harness, from, to, STILL, "asking-filled");
    let after = program("", &asked(0, "x2", "last w"), "core.abs(x2)", &["output out.x2 at 152"]);
    assert_eq!(text_of(&harness, PATH), after);
    assert_eq!(errors(&harness), Vec::<String>::new());
}
