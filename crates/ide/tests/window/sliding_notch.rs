//! The square of an outer value dragged along the left edge of its structure (notation 2.4; #786). Every text expected is written by hand: the
//! height from the grid of 8 and the 24 between two squares of an edge, the entry from spec 11.

use super::dialogs::says;
use super::entering::{EVENTS, FOR, HANDLE, LOOP, MATCH, PATH, drag_with_alt, drawing, edge, placed, square, text, window};
use super::structures::redrawn;
use super::*;

const STILL: [bool; 3] = [false; 3];

/// 149 is nearest to 152 on the grid, whether or not something inside reads the value; one step, which undo takes back.
#[test]
fn a_notch_slides_along_each_structure() {
    for (name, structure) in [("for", FOR), ("loop", LOOP), ("match", MATCH), ("handle", HANDLE), ("events", EVENTS)] {
        let before = placed(structure, &["input out.gain at 96"]);
        let mut harness = window(&before);
        let (from, to) = (square(&harness, "gain", false), edge(&harness, 149.0));
        drag_with_alt(&mut harness, from, to, STILL, &format!("sliding-{name}"));
        assert_eq!(text_of(&harness, PATH), placed(structure, &["input out.gain at 152"]), "{name}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, PATH), before, "one step, {name}");
    }
}

/// `x` is read inside and has no entry: the drag writes one, and "Remove the fixed position" of the menu takes it away.
#[test]
fn a_notch_that_is_read_takes_an_entry_and_gives_it_back() {
    for structure in [LOOP, MATCH] {
        let before = placed(structure, &[]);
        let mut harness = window(&before);
        let (from, to) = (square(&harness, "x", false), edge(&harness, 170.0));
        drag_with_alt(&mut harness, from, to, STILL, "sliding-read");
        assert_eq!(text_of(&harness, PATH), placed(structure, &["input out.x at 168"]));
        redrawn(&mut harness);
        let at = square(&harness, "x", false);
        right_click(&mut harness, at);
        steps(&mut harness, 3);
        harness.get_by_label("Remove the fixed position").click();
        steps(&mut harness, 5);
        assert_eq!(text_of(&harness, PATH), before);
    }
}

/// A notch keeps 24 from the next one, and stays between the tabs and the bottom of the frame: 200 high, so 184 is the last place of the grid
/// that is 12 above it.
#[test]
fn a_notch_keeps_its_room() {
    let before = placed(MATCH, &["input out.gain at 96", "input out.x at 152"]);
    for (to, y) in [(149.0, 128), (400.0, 184)] {
        let mut harness = window(&before);
        let (from, to) = (square(&harness, "gain", false), edge(&harness, to));
        drag_with_alt(&mut harness, from, to, STILL, "sliding-room");
        assert_eq!(text_of(&harness, PATH), placed(MATCH, &[&format!("input out.gain at {y}"), "input out.x at 152"]));
    }
}

/// Escape during the drag puts it back, and so does a drop where it was; the carry, the clause and an output stay, and the status bar says why.
#[test]
fn what_does_not_slide_writes_nothing() {
    let before = placed(MATCH, &["input out.gain at 96"]);
    let mut harness = window(&before);
    let (from, to) = (square(&harness, "gain", false), edge(&harness, 149.0));
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for events in
        [vec![egui::Event::PointerMoved(from), button(from, true)], vec![egui::Event::PointerMoved(to)], vec![egui::Event::PointerMoved(to)]]
    {
        harness.input_mut().events.extend(events);
        steps(&mut harness, 1);
    }
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    harness.input_mut().events.push(button(to, false));
    steps(&mut harness, 5);
    assert_eq!(text_of(&harness, PATH), before, "Escape");
    drag_with_alt(&mut harness, from, from + egui::vec2(30.0, 1.0), STILL, "sliding-nowhere");
    assert_eq!(text_of(&harness, PATH), before, "across");

    let carry = "    out = for v in xs, carry s = x {\n        next s = v\n    }\n";
    let before = text(carry, &["frame out size (240, 200)", "node gain at (64, 160)", "node out at (200, 40)"]);
    for (part, why) in [("carry s", "carry s stays"), ("in v", "clause v stays")] {
        let mut harness = window(&before);
        let drawn = drawing(&harness);
        let found = drawn.ports.iter().find(|port| port.part == part && !port.input).expect("the terminal inside");
        let (x, y, width, height) = found.square.expect("its square");
        let from = super::entering::to_screen(&harness)(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0);
        drag_with_alt(&mut harness, from, from + egui::vec2(0.0, 40.0), STILL, "sliding-refused");
        assert_eq!(text_of(&harness, PATH), before, "{part}");
        assert!(says(&harness, why), "{part}: the status bar says why");
    }
}
