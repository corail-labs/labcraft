//! The menu "…" of the toolbar of a tab (#1436; ide.md 3): what the row has no room for is in it, once, in its order. What is expected
//! is worked out by hand from that section and from the table of the commands.

use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT as _;

use super::bars::press;
use super::*;

const MORE: &str = "More buttons";

/// The whole row of `panelled`, by the names of its buttons.
const ROW: [&str; 14] = [
    "Diagram",
    "Text",
    "Block",
    "Panel",
    "Text beside the diagram",
    "Panel beside the diagram",
    "Run panelled",
    "Abort",
    "Record values",
    "Real time",
    "Fit",
    "Actual size",
    "Operator window",
    "Open in a window",
];

/// Its entries in the menu: the names of the commands, with their keys.
const MENU: [&str; 14] = [
    "Diagram",
    "Text",
    "Block",
    "Panel",
    "Text beside the diagram",
    "Panel beside the diagram",
    "Run F5",
    "Abort Shift+F5",
    "Record values",
    "Real time",
    "Fit Ctrl+0",
    "Actual size Ctrl+1",
    "Operator window",
    "Open in a window",
];

/// `panelled` in its diagram, in a window of this size.
fn panelled(size: egui::Vec2, theme: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[("/p/panelled.lcf", PANELLED)]), simulated(prefs_with("appearance.theme", json!(theme))));
    harness.state().host.send("view.show_function", json!({ "function": "panelled" })).take().unwrap().unwrap();
    harness.set_size(size);
    steps(&mut harness, 6);
    harness
}

/// The window at its smallest, with `Project` open: about half of it is left to the tab.
fn small(theme: &str) -> Harness<'static, State> {
    let mut harness = panelled(egui::vec2(640.0, 400.0), theme);
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"project\", \"on\": true}");
    steps(&mut harness, 4);
    harness
}

/// The buttons of the toolbar, from left to right: the row is above the canvas.
fn row(harness: &Harness<'_, State>) -> Vec<(String, egui::Rect)> {
    let canvas = harness.get_by_label("Diagram of panelled").rect();
    let band = egui::Rect::from_x_y_ranges(canvas.x_range(), canvas.top() - 32.0..=canvas.top());
    let mut found: Vec<_> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| band.contains(node.rect().center()))
        .filter_map(|node| Some((node.accesskit_node().label()?, node.rect())))
        .collect();
    found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    for (name, rect) in &found {
        assert!(rect.right() <= canvas.right() + 0.5, "{name} at {rect:?} is cut at {}", canvas.right());
    }
    found
}

fn names(row: &[(String, egui::Rect)]) -> Vec<&str> {
    row.iter().map(|(name, _)| name.as_str()).collect()
}

/// The entries of the menu, from top to bottom: whether each can be chosen, and its state when it has one. None when it is closed.
fn menu(harness: &Harness<'_, State>) -> Vec<(String, bool, Option<bool>)> {
    let Some(more) = harness.query_by_label(MORE).map(|node| node.rect()) else { return Vec::new() };
    let row = row(harness);
    let mut found: Vec<_> = harness
        .query_all_by(|node| matches!(node.role(), Role::Button | Role::CheckBox))
        .filter(|node| node.rect().top() > more.top() && !row.iter().any(|(_, rect)| *rect == node.rect()))
        .filter_map(|node| {
            let access = node.accesskit_node();
            let label = access.label().filter(|label| MENU.contains(&label.as_str()))?;
            let on = access.toggled().map(|toggled| toggled == Toggled::True);
            Some((node.rect().top(), (label, !access.is_disabled(), on)))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, entry)| entry).collect()
}

fn open_menu(harness: &mut Harness<'_, State>) {
    harness.get_by_label(MORE).click();
    steps(harness, 4);
}

/// With the room, the row is whole and has no "…".
#[test]
fn a_toolbar_with_the_room_has_no_menu() {
    let harness = panelled(egui::vec2(1280.0, 720.0), "light");
    assert_eq!(names(&row(&harness)), ROW);
}

/// What the row lost is in the menu, once, in its order, each with its name, its key and its state.
#[test]
fn the_menu_has_what_the_row_has_no_room_for() {
    for theme in ["light", "dark"] {
        let mut harness = small(theme);
        let shown = row(&harness);
        let count = shown.len() - 1;
        assert!((6..ROW.len()).contains(&count), "{:?}", names(&shown));
        assert_eq!((&names(&shown)[..count], shown[count].0.as_str()), (&ROW[..count], MORE));
        open_menu(&mut harness);
        shot(&mut harness, &format!("toolbar-menu-{theme}"));
        let entries = menu(&harness);
        assert_eq!(entries.iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>(), &MENU[count..]);
        for (name, enabled, on) in &entries {
            // Nothing runs, and the clock is the simulated one.
            let expected = match name.as_str() {
                "Abort Shift+F5" => (false, None),
                "Record values" | "Real time" => (true, Some(false)),
                _ => (true, None),
            };
            assert_eq!((*enabled, *on), expected, "{name}");
        }
        let window = harness.ctx.content_rect();
        for (name, ..) in &entries {
            assert!(harness.query_all_by_label(name).any(|node| window.contains_rect(node.rect())), "{name} is in the window");
        }
    }
}

/// An entry does what its button does, and closes the menu.
#[test]
fn an_entry_of_the_menu_does_what_its_button_does() {
    let mut harness = small("light");
    let real_time = |harness: &Harness<'_, State>| menu(harness).into_iter().find(|(name, ..)| name == "Real time").and_then(|(.., on)| on);
    open_menu(&mut harness);
    assert_eq!(real_time(&harness), Some(false));
    harness.get_by_role_and_label(Role::CheckBox, "Real time").click();
    steps(&mut harness, 4);
    assert_eq!(menu(&harness), [], "it closes");
    open_menu(&mut harness);
    assert_eq!(real_time(&harness), Some(true));
    press(&mut harness, Modifiers::NONE, Key::Escape);

    let zoom = |harness: &Harness<'_, State>| harness.state().ide.viewport("panelled").unwrap().0;
    let segment = format!("{:.0} %", zoom(&harness) * 100.0);
    harness.get_by_label(&segment).click();
    steps(&mut harness, 3);
    menu_entry(&harness, "200 %").click();
    steps(&mut harness, 4);
    assert_eq!(zoom(&harness), 2.0, "CONTROL");
    open_menu(&mut harness);
    menu_entry(&harness, "Actual size").click();
    steps(&mut harness, 4);
    assert_eq!(zoom(&harness), 1.0);

    open_menu(&mut harness);
    menu_entry(&harness, "Open in a window").click();
    steps(&mut harness, 2);
    assert_eq!(sent(&harness, "view.detach"), 1);
}

/// `Run`, greyed since `x` has no default, keeps its key in the menu, as `Abort` does. The tab is narrower than any that the window
/// gives, so that `Run` leaves the row.
#[test]
fn an_action_that_is_greyed_keeps_its_key_in_the_menu() {
    let mut harness = small("light");
    harness.set_size(egui::vec2(480.0, 400.0));
    steps(&mut harness, 6);
    open_menu(&mut harness);
    let entries = menu(&harness);
    for name in ["Run F5", "Abort Shift+F5"] {
        assert!(entries.contains(&(name.to_owned(), false, None)), "{name}: {entries:?}");
    }
}

/// Escape closes it, and the keyboard alone opens it, goes down it and chooses.
#[test]
fn the_keyboard_reaches_the_menu() {
    let mut harness = small("light");
    let more = harness.get_by_label(MORE);
    more.focus();
    steps(&mut harness, 2);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(!menu(&harness).is_empty(), "Enter opens it");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(menu(&harness), [], "Escape closes it");
    harness.get_by_label(MORE).focus();
    steps(&mut harness, 2);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    let entries = menu(&harness);
    let down = entries.iter().filter(|(_, enabled, _)| *enabled).position(|(name, ..)| name == "Real time").expect("in the menu");
    for _ in 0..=down {
        press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    }
    press(&mut harness, Modifiers::NONE, Key::Enter);
    open_menu(&mut harness);
    assert!(menu(&harness).contains(&("Real time".to_owned(), true, Some(true))), "the entry reached is chosen");
}

/// From the large window to the smallest one and back, by a few points at a time: no button is cut, lost or there twice, and what the row
/// shows is the same at each frame of a width.
#[test]
fn a_window_that_changes_its_width_never_makes_the_row_flicker() {
    let mut harness = panelled(egui::vec2(1280.0, 500.0), "light");
    let mut seen = std::collections::BTreeSet::new();
    let widths: Vec<f32> = (0..=91).map(|step| 1280.0 - 7.0 * step as f32).collect();
    for width in widths.iter().chain(widths.iter().rev()) {
        harness.set_size(egui::vec2(*width, 500.0));
        steps(&mut harness, 2);
        let shown = row(&harness);
        let names = names(&shown);
        let count = names.iter().position(|name| *name == MORE).unwrap_or(names.len());
        assert_eq!(names[..count], ROW[..count], "{width}");
        assert_eq!(names.len(), if count == ROW.len() { count } else { count + 1 }, "{width}: {names:?}");
        seen.insert(count);
        for _ in 0..2 {
            steps(&mut harness, 1);
            assert_eq!(row(&harness), shown, "{width}");
        }
    }
    assert!(seen.len() > 1, "CONTROL: some widths have the menu: {seen:?}");
}

/// The menu open while the window grows: it keeps what the row has no room for, and goes with "…" once all of it fits.
#[test]
fn the_menu_open_follows_a_window_that_grows() {
    let mut harness = small("light");
    open_menu(&mut harness);
    let before = menu(&harness).len();
    for width in [660.0, 700.0, 740.0, 780.0] {
        harness.set_size(egui::vec2(width, 400.0));
        steps(&mut harness, 4);
        let shown = row(&harness);
        let entries = menu(&harness);
        if shown.last().is_some_and(|(name, _)| name == MORE) {
            assert_eq!(entries.iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>(), &MENU[shown.len() - 1..], "{width}");
        }
    }
    let after = menu(&harness).len();
    assert!((1..before).contains(&after), "CONTROL: the row took some of the {before}, and the menu is open with {after}");
    harness.set_size(egui::vec2(1280.0, 720.0));
    steps(&mut harness, 6);
    assert_eq!((names(&row(&harness)), menu(&harness)), (ROW.to_vec(), vec![]));
    assert!(harness.query_by_role_and_label(Role::Button, "Actual size Ctrl+1").is_none(), "no menu is left");
}
