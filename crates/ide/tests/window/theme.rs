//! One theme for the window (#639): what the Craft runtime paints takes the colours of the shell, for each look and in
//! each theme, and follows a change of them while the window runs.

use egui::{Color32, Shape};
use kit_shell::theme::{Look, Tokens};

use super::*;

/// Whether `shape`, or a shape in it, fills with `colour` a rectangle that holds `at`.
fn fills(shape: &Shape, colour: Color32, at: egui::Pos2) -> bool {
    match shape {
        Shape::Vec(shapes) => shapes.iter().any(|shape| fills(shape, colour, at)),
        // A popup of the runtime is painted as a chunk.
        Shape::PaintChunk(chunk) => chunk.iter().any(|clipped| fills(&clipped.shape, colour, at)),
        Shape::Rect(rect) => rect.fill == colour && rect.rect.contains(at),
        _ => false,
    }
}

#[test]
fn a_menu_of_the_runtime_takes_the_look_and_the_theme_as_they_change() {
    let mut harness = harness(fake());
    let at = menu_item(&harness, "File").unwrap().rect().center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 4);
    let row = menu_item(&harness, "Settings…").unwrap().rect().center();
    harness.hover_at(row);
    // The menu stays open while the settings change under it.
    for (look, theme) in [(Look::Studio, "light"), (Look::Lab, "light"), (Look::Lab, "dark"), (Look::Studio, "dark")] {
        for (key, value) in [("appearance.look", look.name()), ("appearance.theme", theme)] {
            let set = json!({ "key": key, "value": value, "scope": "user" });
            harness.state().host.session.borrow_mut().execute("settings.set", &set).unwrap();
        }
        steps(&mut harness, 20);
        let tokens = Tokens::new(look, theme == "dark");
        for (colour, what) in [(tokens.accent_soft, "the row under the pointer"), (tokens.raised, "the menu")] {
            let filled = harness.output().shapes.iter().any(|clipped| fills(&clipped.shape, colour, row));
            assert!(filled, "{what}, {look:?}, {theme}");
        }
        shot(&mut harness, &format!("menu-{}-{theme}", look.name()));
    }
}
