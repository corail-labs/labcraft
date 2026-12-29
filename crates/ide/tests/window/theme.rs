//! One theme for the window (#639): what the Craft runtime paints takes the colours of the shell, for each look and in
//! each theme, and follows a change of them while the window runs.

use egui::{Color32, Shape};
use kit_shell::theme::{Look, Tokens};

use super::*;

/// Each look in each theme, one of the two changing at a time.
const LOOKS: [(Look, &str); 6] =
    [(Look::Studio, "light"), (Look::Lab, "light"), (Look::LabCraft, "light"), (Look::LabCraft, "dark"), (Look::Lab, "dark"), (Look::Studio, "dark")];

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
    for (look, theme) in LOOKS {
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

/// Whether the pixel of `image` at (`x`, `y`) is `colour`, give or take what a renderer rounds: the window and its panels are
/// at least 14 apart in each channel.
fn painted(image: &image::RgbaImage, x: u32, y: u32, colour: Color32) -> bool {
    image.get_pixel(x, y).0.iter().zip(colour.to_array()).all(|(seen, given)| seen.abs_diff(given) <= 3)
}

/// The panels stand out of the window by their colour (ide.md 2): the tab shown is on a plate in the colour of what is selected,
/// in the centre and in the bottom area, the others are on none; between two panels, 6 points of the window, with no line.
#[test]
fn the_tab_shown_is_on_a_plate_and_the_window_shows_between_the_panels() {
    for (look, theme) in LOOKS {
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
        // The plates stand apart, and from the edge of the panel: 3 points at each side of a tab. An edge says which is shown.
        let image = harness.render().unwrap();
        for (title, edge) in [("main", tokens.border), ("helper", tokens.accent), ("Problems", tokens.accent), ("Run", tokens.border)] {
            let tab = tab(&harness, title).unwrap().rect();
            let (left, y) = (tab.left().round() as u32, tab.center().y as u32);
            assert!(painted(&image, left + 1, y, tokens.chrome), "beside {title}, {look:?}, {theme}");
            // The first tab starts at the edge of its panel, where the line of the dock has the colour of the window.
            if title == "main" || title == "Problems" {
                assert!(painted(&image, left, y, tokens.window), "left of {title}, {look:?}, {theme}");
            }
            assert!((left + 2..left + 6).any(|x| painted(&image, x, y, edge)), "the edge of {title}, {look:?}, {theme}");
        }
        // The colour on the screen over the tabs of the bottom area: the background of the window for the height of the gap.
        let strip = tab(&harness, "Problems").unwrap().rect();
        let mut tops = Vec::new();
        let x = strip.right() as u32;
        assert!(painted(&image, 640, 10, tokens.window), "the top bar, {look:?}, {theme}");
        assert!(painted(&image, 640, 790, tokens.window), "the status bar, {look:?}, {theme}");
        let window = (strip.top() as u32 - 20..strip.center().y as u32).filter(|y| painted(&image, x, *y, tokens.window)).count();
        let seen: Vec<[u8; 4]> = (strip.top() as u32 - 20..strip.center().y as u32).map(|y| image.get_pixel(x, y).0).collect();
        assert_eq!(window, 6, "points of the window between the centre and the bottom area, {look:?}, {theme}: {seen:?}");
        // The panels start at one height, those with a header and those with tabs.
        let project = with_role(&harness, "Project", egui::accesskit::Role::Heading).unwrap().rect();
        for x in [project.left() + 20.0, tab(&harness, "main").unwrap().rect().left() + 20.0] {
            let top = (40..60).find(|y| painted(&image, x as u32, *y, tokens.chrome));
            tops.push(top.unwrap());
        }
        assert_eq!(tops[0], tops[1], "the tops of `Project` and of the centre, {look:?}, {theme}");
    }
}

/// The button “…” at the end of the tabs of the bottom area is as high as a tab, and its ground under the pointer is as far from
/// the right of the panel as from its top (ide.md 2).
#[test]
fn the_button_of_the_menu_of_a_panel_keeps_equal_margins() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let tokens = Tokens::new(Look::Studio, theme == "dark");
        let tabs = tab(&harness, "Debug").unwrap().rect();
        // The dock's own button, against the edge of the panel: the first after the tabs that is no wider than an icon.
        let on_line = |rect: &egui::Rect| (rect.center().y - tabs.center().y).abs() < 1.0 && rect.left() > tabs.right() && rect.width() < 24.0;
        let button = harness
            .query_all_by_role(egui::accesskit::Role::Button)
            .map(|node| node.rect())
            .filter(on_line)
            .min_by(|a, b| a.left().total_cmp(&b.left()))
            .unwrap();
        harness.hover_at(button.center());
        steps(&mut harness, 20);
        let image = harness.render().unwrap();
        // From a point of the ground, above the dots and where its edges are straight, to the first point of the window: how much is the ground, then the panel.
        let (x, y) = (button.left() as u32 + 3, tabs.center().y as u32 - 3);
        let count = |points: Vec<(u32, u32)>, colour| points.into_iter().filter(|(x, y)| painted(&image, *x, *y, colour)).count();
        let right: Vec<_> = (x..x + 60).map(|x| (x, y)).take_while(|(x, y)| !painted(&image, *x, *y, tokens.window)).collect();
        let up: Vec<_> = (0..60).map(|up| (x, y - up)).take_while(|(x, y)| !painted(&image, *x, *y, tokens.window)).collect();
        assert!(count(right.clone(), tokens.hover) > 10, "the ground under the pointer, {theme}");
        assert_eq!((count(right, tokens.chrome), count(up, tokens.chrome)), (3, 3), "right and top, {theme}");
    }
}

/// `LabCraft look` turns the look on in the window that runs, and off gives `Studio` back; the dialog names it as the mark is
/// written, and the next start keeps it, here with errors and a warning on the screen.
#[test]
fn the_look_labcraft_is_turned_on_and_off_and_is_kept() {
    let mut first = harness_with(fake(), prefs_with("appearance.look", json!("lab")));
    steps(&mut first, 4);
    for look in [Look::LabCraft, Look::Studio, Look::LabCraft] {
        from_palette(&mut first, "ide.look_labcraft");
        assert_eq!(first.state().ide.prefs().settings.get("appearance.look"), Some(&json!(look.name())));
        assert_eq!(Tokens::of(&first.ctx), Tokens::new(look, false), "{look:?}");
    }
    first.get_by_label("Settings…").click();
    steps(&mut first, 4);
    assert!(first.query_by_label("LabCraft").is_some(), "its name in the dialog");
    shot(&mut first, "look-labcraft-settings");

    let kept: Prefs = serde_json::from_value(serde_json::to_value(first.state().ide.prefs()).unwrap()).unwrap();
    let twice = "labcraft 1\n\nuse core\nuse core\n\nfn limits(x: f64) -> (y: f64) {\n    y = core.add(low, 1.0)\n}\n";
    for theme in ["light", "dark"] {
        let mut prefs = kept.clone();
        prefs.settings.insert("appearance.theme".to_owned(), json!(theme));
        let mut later = harness_with(fake_with(&[("/p/limits.lcf", twice)]), prefs);
        steps(&mut later, 4);
        assert_eq!(Tokens::of(&later.ctx), Tokens::new(Look::LabCraft, theme == "dark"), "{theme}");
        shot(&mut later, &format!("look-labcraft-{theme}"));
    }
}
