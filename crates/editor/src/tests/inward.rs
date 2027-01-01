//! A wire from an input inside a structure between the two edges of that structure, and a hole as the end of a wire by the keys (notation 2.6,
//! #1408). The points are worked out by hand, from the size of the frame in `layout` and the box of the pill.

use super::*;
use crate::asking::Asks;
use crate::wiring::{State, Wiring};

/// A `loop` 160 wide, whose node is at its top: nothing takes the wire further down.
const NARROW: &str = "labcraft 1

use core

fn main() -> (y: f64) {
    out = loop {
        w = core.neg(?)
        last w
        until true
    }
    y = out
}

layout {
    frame out size (160, 800)
    node out at (160, 40)
    node w at (40, 40)
}
";

/// Of the two edges of a narrow structure, both within reach at a small zoom, the nearer one answers: the right one refuses, for the cycle.
#[test]
fn between_the_edges_of_a_narrow_structure_the_nearer_one_answers() {
    let drawn = drawing(NARROW, &ViewState::default());
    let from = drawn.ports.iter().position(|port| port.input && port.name == "w.x").expect("the input");
    let out = drawn.placed.iter().find(|node| node.name == "out").expect("the loop");
    let (left, width, y) = (out.x as f32 / 100.0, out.width as f32 / 100.0, (out.y + out.height) as f32 / 100.0 - 60.0);
    assert!((160.0..200.0).contains(&width), "{width}");
    let mut wiring = Wiring::new(&drawn, from, port_of(&drawn, "w.x", true), State::Dragging).expect("a wire");
    for (share, inward) in [(0.25, true), (0.45, true), (0.55, false), (0.75, false)] {
        // 6 points at 3 % are 200 units.
        wiring.lead(&drawn, Pos2::new(left + width * share, y), 0.03, &|_| true);
        assert_eq!(wiring.asks.as_ref().map(|asks| matches!(asks, Asks::Input(_))), Some(inward), "{share}");
    }
}

/// Tab goes to a hole as to any terminal that takes the wire, and ends it at the left of its pill; Enter fills it, by the name of its line.
#[test]
fn tab_and_enter_fill_a_hole() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    b = ?\n    y = core.neg(b)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let shown = Shown::default();
    let (ctx, mut canvas) = canvas_of(&drawn);
    let from = drawn.ports.iter().position(|port| !port.input && port.name == "x").expect("the input of the function");
    canvas.wiring = Wiring::new(&drawn, from, port_of(&drawn, "x", false), State::Clicks);
    let hole = drawn.placed.iter().find(|node| node.name == "b").expect("the hole");
    let left = Pos2::new(hole.x as f32 / 100.0, (hole.y + hole.height / 2) as f32 / 100.0);
    let on_it = (0..drawn.ports.len()).any(|step| {
        frame_shown(&ctx, &mut canvas, 1.0 + step as f64, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &shown);
        canvas.wiring.as_ref().is_some_and(|wiring| wiring.over.is_some_and(|over| drawn.ports[over].name == "b" && !drawn.ports[over].input))
    });
    assert!(on_it, "Tab goes to the hole");
    assert_eq!(canvas.wiring.as_ref().map(|wiring| wiring.at), Some(left));
    let intents = frame_shown(&ctx, &mut canvas, 90.0, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &shown).2;
    assert_eq!(intents, vec![wiring_of("x", "b", false)]);
}
