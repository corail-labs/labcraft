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

/// The panels stand out of the window by their colour (ide.md 2): the tab shown is on a plate in the colour of what is selected,
/// in the centre and in the bottom area, the others are on none; between two panels, 6 points of the window, with no line.
#[test]
fn the_tab_shown_is_on_a_plate_and_the_window_shows_between_the_panels() {
    for (look, theme) in [(Look::Studio, "light"), (Look::Lab, "light"), (Look::Lab, "dark"), (Look::Studio, "dark")] {
        let mut prefs = prefs_with("appearance.look", json!(look.name()));
        prefs.settings.insert("appearance.theme".to_owned(), json!(theme));
        let mut harness = harness_with(fake(), prefs);
        let _ = harness.state().host.send("view.show_function", json!({ "function": "helper" })).take();
        steps(&mut harness, 20);
        let tokens = Tokens::new(look, theme == "dark");
        for (title, shown) in [("helper", true), ("main", false), ("Problems", true), ("Run", false)] {
            let tab = tab(&harness, title).unwrap().rect();
            let at = egui::pos2(tab.left() + 4.0, tab.center().y);
            let plate = harness.output().shapes.iter().any(|clipped| fills(&clipped.shape, tokens.accent_soft, at));
            assert_eq!(plate, shown, "{title}, {look:?}, {theme}");
        }
        // The colour on the screen over the tabs of the bottom area: the background of the window for the height of the gap.
        let strip = tab(&harness, "Problems").unwrap().rect();
        let image = harness.render().unwrap();
        let mut tops = Vec::new();
        let x = strip.right() as u32;
        assert_eq!(image.get_pixel(640, 10).0, tokens.window.to_array(), "the top bar, {look:?}, {theme}");
        assert_eq!(image.get_pixel(640, 790).0, tokens.window.to_array(), "the status bar, {look:?}, {theme}");
        let window = (strip.top() as u32 - 20..strip.center().y as u32).filter(|y| image.get_pixel(x, *y).0 == tokens.window.to_array()).count();
        assert_eq!(window, 6, "points of the window between the centre and the bottom area, {look:?}, {theme}");
        // The panels start at one height, those with a header and those with tabs.
        let project = with_role(&harness, "Project", egui::accesskit::Role::Heading).unwrap().rect();
        for x in [project.left() + 20.0, tab(&harness, "main").unwrap().rect().left() + 20.0] {
            let top = (40..60).find(|y| image.get_pixel(x as u32, *y).0 == tokens.chrome.to_array());
            tops.push(top.unwrap());
        }
        assert_eq!(tops[0], tops[1], "the tops of `Project` and of the centre, {look:?}, {theme}");
    }
}
