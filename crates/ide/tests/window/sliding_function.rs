//! The square of an input or of an output dragged along the edge of the function (notation 2.4; #1497). Every text expected is written by hand:
//! the height from the grid of 8 and the 24 between two squares of an edge, the entry from spec 11.

use super::entering::{PATH, drag_then_escape, drag_with_alt, drawing, window};
use super::*;

const STILL: [bool; 3] = [false; 3];
const ALT: [bool; 3] = [true; 3];

/// `gain` has a default, `x` and `k` a `?` outside, `err` its `none`; `k` and `y` are off the grid of 8.
fn text(x: i64, gain: i64, k: i64, y: i64) -> String {
    format!(
        "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64, gain: f64 = 2.5, k: f64, err: error = none) -> (y: f64, err: error) {{\n    a = core.mul(x, gain)\n    err = time.wait(1 s, err: err)\n    y = core.add(a, k)\n}}\n\nlayout {{\n    input x at {x}\n    input gain at {gain}\n    input k at {k}\n    output y at {y}\n    node a at (160, 40)\n    node err at (160, 300)\n    node y at (320, 40)\n}}\n"
    )
}

/// The middle of the square of an input or an output, and its terminal inside, on the screen.
fn ends(harness: &Harness<'_, State>, name: &str, is_output: bool) -> (egui::Pos2, egui::Pos2) {
    let drawing = drawing(harness);
    let found = |port: &&labcraft_diagram::Port| port.frame && port.placed.is_none() && port.caption == name && port.input == is_output;
    let port = drawing.ports.iter().find(found).expect("the terminal");
    let (x, y, width, height) = port.square.expect("its square");
    let to = |x: i64, y: i64| screen_of(harness, "a", "a, core.mul")(egui::pos2(x as f32, y as f32) / 100.0);
    (to(x + width / 2, y + height / 2), to(port.x, port.y))
}

/// How far `units` is down, on the screen.
fn down(harness: &Harness<'_, State>, units: f32) -> egui::Vec2 {
    let to = screen_of(harness, "a", "a, core.mul");
    to(egui::pos2(0.0, units)) - to(egui::Pos2::ZERO)
}

/// One `terminal.move`, which undo takes back to the byte, with Alt and without: 120 + 29 = 149 is nearest to 152, 181 + 30 = 211 to 208,
/// 45 + 30 = 75 to 72. The wires and the default stay what they are.
#[test]
fn a_square_of_the_function_slides() {
    let before = text(40, 120, 181, 45);
    let after =
        [("gain", false, 29.0, text(40, 152, 181, 45)), ("k", false, 30.0, text(40, 120, 208, 45)), ("y", true, 30.0, text(40, 120, 181, 72))];
    for (name, is_output, by, after) in after {
        for alt in [STILL, ALT] {
            let mut harness = window(&before);
            let (square, _) = ends(&harness, name, is_output);
            let to = square + down(&harness, by);
            drag_with_alt(&mut harness, square, to, alt, &format!("sliding-function-{name}"));
            assert_eq!(text_of(&harness, PATH), after, "{name}, {alt:?}");
            undo(&mut harness);
            assert_eq!(text_of(&harness, PATH), before, "one step, {name}, {alt:?}");
        }
    }
}

/// The terminal inside starts a wire: the file gets the wire, and no height changes.
#[test]
fn the_terminal_inside_starts_a_wire() {
    let before = text(40, 120, 181, 45);
    let mut harness = window(&before);
    let (_, from) = ends(&harness, "k", false);
    let drawing = drawing(&harness);
    let port = drawing.ports.iter().find(|port| port.input && port.name == "a.b").expect("the second input of a");
    let to = screen_of(&harness, "a", "a, core.mul")(egui::pos2(port.x as f32, port.y as f32) / 100.0);
    drag_with_alt(&mut harness, from, to, STILL, "wire-from-inside");
    assert_eq!(text_of(&harness, PATH), before.replace("core.mul(x, gain)", "core.mul(x, k)"));
}

/// Pressed and released in place, off the grid too, or put back by Escape: nothing is written.
#[test]
fn a_square_of_the_function_put_back_writes_nothing() {
    let before = text(40, 120, 181, 45);
    for (name, is_output) in [("gain", false), ("k", false), ("y", true)] {
        let mut harness = window(&before);
        let (from, _) = ends(&harness, name, is_output);
        let aside = egui::vec2(if is_output { -30.0 } else { 30.0 }, 0.0);
        drag_with_alt(&mut harness, from, from + aside, STILL, "sliding-function-nowhere");
        assert_eq!(text_of(&harness, PATH), before, "{name}, across");
        let to = from + down(&harness, 48.0);
        drag_then_escape(&mut harness, from, to);
        assert_eq!(text_of(&harness, PATH), before, "{name}, Escape");
    }
}
