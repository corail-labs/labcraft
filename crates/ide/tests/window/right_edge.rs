//! The right edge of a structure (notation 2.4 to 2.7; #1408): a wire from inside makes an output at the height of its drop, and the square of an
//! output slides. Every text expected is written by hand: the height from the grid of 8 and the 24 between two squares of an edge, the entry from
//! spec 11, its place in the canonical order of spec 5.2, the line that the command adds from commands.md 6.7.

use super::dialogs::says;
use super::entering::{PATH, drag_with_alt, drawing, placed, to_screen, window};
use super::structures::redrawn;
use super::*;

pub(super) const STILL: [bool; 3] = [false; 3];
/// Each structure, which gives `out` and holds `w`; the same once `w` leaves by a second output, `w2`.
pub(super) const EACH: [(&str, &str, &str); 5] = [
    (
        "for",
        "    out = for v in xs {\n        w = core.neg(v)\n        collect w\n    }\n",
        "    out, w2 = for v in xs {\n        w = core.neg(v)\n        collect w\n        collect w\n    }\n",
    ),
    (
        "loop",
        "    out = loop {\n        w = core.neg(x)\n        last w\n        until true\n    }\n",
        "    out, w2 = loop {\n        w = core.neg(x)\n        last w\n        collect w\n        until true\n    }\n",
    ),
    (
        "match",
        "    out = match on {\n        true => {\n            w = core.neg(x)\n            yield w\n        }\n        false => yield x\n    }\n",
        "    out, w2 = match on {\n        true => {\n            w = core.neg(x)\n            yield (w, w)\n        }\n        false => yield (x, ?)\n    }\n",
    ),
    (
        "handle",
        "    out = handle e {\n        ok => {\n            w = core.neg(x)\n            yield w\n        }\n        _ => yield x\n    }\n",
        "    out, w2 = handle e {\n        ok => {\n            w = core.neg(x)\n            yield (w, w)\n        }\n        _ => yield (x, ?)\n    }\n",
    ),
    (
        "events",
        "    out = events {\n        stop => {\n            w = core.neg(x)\n            yield w\n        }\n        timeout 1 s => yield x\n    }\n",
        "    out, w2 = events {\n        stop => {\n            w = core.neg(x)\n            yield (w, w)\n        }\n        timeout 1 s => yield (x, ?)\n    }\n",
    ),
];
const FIRST: &str = "output out.out at 64";

/// The terminal of `w` inside, on the screen.
fn inside(harness: &Harness<'_, State>) -> egui::Pos2 {
    let drawing = drawing(harness);
    let port = drawing.ports.iter().find(|port| !port.input && port.name == "w").expect("w");
    to_screen(harness)(egui::pos2(port.x as f32, port.y as f32) / 100.0)
}

/// A point of the right edge of `out`, `y` from the origin of its frame.
fn edge(harness: &Harness<'_, State>, y: f32) -> egui::Pos2 {
    let drawing = drawing(harness);
    let out = drawing.placed.iter().find(|node| node.name == "out").expect("the structure");
    to_screen(harness)(egui::pos2((out.x + out.width) as f32 / 100.0, out.corner().1 as f32 / 100.0 + y))
}

/// The middle of the square of the output `name` of `out`.
fn square(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    let drawing = drawing(harness);
    let port = drawing.ports.iter().find(|port| !port.input && !port.frame && port.square.is_some() && port.value == name).expect("the output");
    let (x, y, width, height) = port.square.expect("its square");
    to_screen(harness)(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

/// 149 is nearest to 152 on the grid; one step, which undo takes back.
#[test]
fn a_wire_leaves_each_structure_at_the_height_of_its_drop() {
    for (name, structure, left) in EACH {
        let before = placed(structure, &[FIRST]);
        let mut harness = window(&before);
        let (from, to) = (inside(&harness), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, STILL, &format!("leaving-{name}"));
        assert_eq!(text_of(&harness, PATH), placed(left, &[FIRST, "output out.w2 at 152"]), "{name}");
        redrawn(&mut harness);
        shot(&mut harness, &format!("leaving-{name}-done"));
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {name}");
    }
}

/// Alt at the drop gives the last value, at the same height.
#[test]
fn with_alt_a_loop_gives_the_last_value_there() {
    let (_, structure, left) = EACH[0];
    let mut harness = window(&placed(structure, &[FIRST]));
    let (from, to) = (inside(&harness), edge(&harness, 149.0));
    drag_with_alt(&mut harness, from, to, [false, false, true], "leaving-alt");
    let last = left.replace("collect w\n        collect w", "collect w\n        last w");
    assert_eq!(text_of(&harness, PATH), placed(&last, &[FIRST, "output out.w2 at 152"]));
}

/// 24 from the next one, past the reach of its terminal, which takes the wire first: 135 goes to 128, which is nearer than 176. On the header of 24, and on the tabs under it, the first place of the grid
/// 12 under them; at the bottom of the frame, 200 high, the last one 12 above it.
#[test]
fn a_new_output_keeps_the_room_of_the_edge() {
    for (rank, top) in [(0, 40), (2, 64)] {
        let (name, structure, left) = EACH[rank];
        for (first, to, y) in [("output out.out at 152", 135.0, 128), ("output out.out at 152", 4.0, top), (FIRST, 197.0, 184)] {
            let mut harness = window(&placed(structure, &[first]));
            let (from, to) = (inside(&harness), edge(&harness, to));
            drag_with_alt(&mut harness, from, to, STILL, "leaving-room");
            assert_eq!(text_of(&harness, PATH), placed(left, &[first, &format!("output out.w2 at {y}")]), "{name}, {y}");
        }
    }
}

/// The corner above the bottom of a `for` still takes a `bool` as its `until`, and the edge above it an output; Escape writes nothing.
#[test]
fn the_corner_of_the_until_goes_first() {
    let of = |outputs: &str, more: &str| format!("    {outputs} = for v in xs {{\n        w = core.gt(v, x)\n        collect v\n{more}    }}\n");
    let before = placed(&of("out", ""), &[FIRST]);
    let cases = [
        (188.0, placed(&of("out", "        until w\n"), &[FIRST])),
        (149.0, placed(&of("out, w2", "        collect w\n"), &[FIRST, "output out.w2 at 152"])),
    ];
    for (at, after) in cases {
        let mut harness = window(&before);
        let (from, to) = (inside(&harness), edge(&harness, at));
        drag_with_alt(&mut harness, from, to, STILL, "leaving-until");
        assert_eq!(text_of(&harness, PATH), after);
    }
    let mut harness = window(&before);
    let (from, to) = (inside(&harness), edge(&harness, 149.0));
    given_up(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
}

/// The first error that the arms give goes to the bottom line, wherever it is dropped, and does not slide.
#[test]
fn an_error_goes_to_the_bottom_line_and_stays() {
    let of = |outputs: &str, first: &str, second: &str| {
        let structure = format!(
            "    {outputs} = match on {{\n        true => {{\n            w = errors.merge(e, e)\n            yield {first}\n        }}\n        false => yield {second}\n    }}\n"
        );
        placed(&structure, &[FIRST]).replace("use core\n", "use core\nuse errors\n")
    };
    let written = of("out, w2", "(x, w)", "(x, ?)");
    let mut harness = window(&of("out", "x", "x"));
    let (from, to) = (inside(&harness), edge(&harness, 149.0));
    drag_with_alt(&mut harness, from, to, STILL, "leaving-error");
    assert_eq!(text_of(&harness, PATH), written);
    redrawn(&mut harness);
    let from = square(&harness, "w2");
    drag_with_alt(&mut harness, from, from - egui::vec2(0.0, 60.0), STILL, "sliding-error");
    assert_eq!(text_of(&harness, PATH), written);
    assert!(says(&harness, "The error stays on the bottom line"));
}

/// The square of an output, which nothing reads, slides; one step. "Remove the fixed position" gives the height back.
#[test]
fn an_output_slides_along_each_structure() {
    for (name, structure, _) in EACH {
        let before = placed(structure, &[FIRST]);
        let mut harness = window(&before);
        let (from, to) = (square(&harness, "out"), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, STILL, &format!("sliding-output-{name}"));
        assert_eq!(text_of(&harness, PATH), placed(structure, &["output out.out at 152"]), "{name}");
        redrawn(&mut harness);
        let at = square(&harness, "out");
        right_click(&mut harness, at);
        steps(&mut harness, 3);
        harness.get_by_label("Remove the fixed position").click();
        steps(&mut harness, 5);
        assert_eq!(text_of(&harness, PATH), placed(structure, &[]), "{name}");
        undo(&mut harness);
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "two steps, {name}");
    }
}

/// It keeps 24 from the next one, and stays between the tabs and the bottom of the frame. Escape puts it back, and a click writes nothing.
#[test]
fn an_output_keeps_its_room_and_escape_puts_it_back() {
    let (_, _, two) = EACH[2];
    let before = placed(two, &["output out.out at 96", "output out.w2 at 152"]);
    for (to, y) in [(149.0, 128), (400.0, 184), (-40.0, 64)] {
        let mut harness = window(&before);
        let (from, to) = (square(&harness, "out"), edge(&harness, to));
        drag_with_alt(&mut harness, from, to, STILL, "sliding-output-room");
        assert_eq!(text_of(&harness, PATH), placed(two, &[&format!("output out.out at {y}"), "output out.w2 at 152"]));
    }
    let mut harness = window(&before);
    let (from, to) = (square(&harness, "out"), edge(&harness, 180.0));
    given_up(&mut harness, from, to);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
    click_at(&mut harness, from, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(text_of(&harness, PATH), before, "a click");
}

/// Delete on the square of an output of a loop takes its entry with it; no command removes that of an arm, which stays, and the status bar says so.
#[test]
fn delete_takes_the_entry_with_the_output_of_a_loop() {
    for (name, one, two) in EACH {
        let before = placed(two, &[FIRST, "output out.w2 at 152"]);
        let mut harness = window(&before);
        let at = square(&harness, "w2");
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 2);
        harness.key_press(Key::Delete);
        steps(&mut harness, 4);
        if ["for", "loop"].contains(&name) {
            assert_eq!(text_of(&harness, PATH), placed(one, &[FIRST]), "{name}");
        } else {
            assert_eq!(text_of(&harness, PATH), before, "{name}");
            assert!(says(&harness, "`w2` is an output: Delete does not remove it"), "{name}");
        }
    }
}

/// A drag from `from` to `to` that Escape ends before the drop.
pub(super) fn given_up(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for events in
        [vec![egui::Event::PointerMoved(from), button(from, true)], vec![egui::Event::PointerMoved(to)], vec![egui::Event::PointerMoved(to)]]
    {
        harness.input_mut().events.extend(events);
        steps(harness, 1);
    }
    harness.key_press(Key::Escape);
    steps(harness, 2);
    harness.input_mut().events.push(button(to, false));
    steps(harness, 5);
}
