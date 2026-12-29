//! The palette and the inspector of each detached window (ide.md 9): each window has its own. What is expected is written by hand from
//! that section.

use egui::accesskit::Role;

use super::detached::{INSPECTOR, PALETTE, bar_of_project, click_in, detached, focus, in_window, open_windows, place_in, send};
use super::*;

/// Whether the window of `function` shows the palette, whose search field is at its left, and the inspector, which has the help under it.
pub(super) fn sides_of(function: &str) -> (bool, bool) {
    in_window(function, |elements| {
        let palette = elements.iter().any(|element| element.role == Role::TextInput && (1.0..300.0).contains(&element.rect.right()));
        let inspector = elements.iter().any(|element| element.text.as_deref().is_some_and(|text| text.starts_with("Help ")));
        (palette, inspector)
    })
}

/// `main` and `helper`, each in a window of its own.
pub(super) fn two_windows() -> Harness<'static, State> {
    let mut harness = detached();
    detach(&mut harness, "main");
    assert_eq!((sides_of("helper"), sides_of("main")), ((false, true), (false, true)), "before any choice");
    harness
}

fn detach(harness: &mut Harness<'_, State>, function: &str) {
    for id in ["view.show_function", "view.detach"] {
        harness.state().host.session.borrow_mut().execute(id, &json!({ "function": function })).unwrap();
    }
    steps(harness, 4);
}

pub(super) fn ask(harness: &mut Harness<'_, State>, id: &str) {
    harness.state_mut().ide.ask(id);
    steps(harness, 4);
}

/// A toggle acts on its window, and a new window opens with the last choice of each, made in any window.
#[test]
fn each_window_has_its_own_sides_and_a_new_one_the_last_choice() {
    let mut harness = two_windows();
    click_in(&mut harness, "helper", place_in("helper", PALETTE));
    steps(&mut harness, 4);
    assert_eq!((sides_of("helper"), sides_of("main")), ((true, true), (false, true)));
    focus(&mut harness, Some("main"));
    click_in(&mut harness, "main", place_in("main", INSPECTOR));
    steps(&mut harness, 4);
    assert_eq!((sides_of("helper"), sides_of("main")), ((true, true), (false, false)));
    detach(&mut harness, "broken");
    assert_eq!(sides_of("broken"), (true, false));
    // From the window of the project there is no window to act on, and the status bar says so.
    focus(&mut harness, None);
    ask(&mut harness, "ide.detached_palette");
    let said = "Palette in this window: go to the window of a function first";
    assert!(bar_of_project(&harness).iter().any(|text| text == said), "{:?}", bar_of_project(&harness));
    assert_eq!((sides_of("helper"), sides_of("main"), sides_of("broken")), ((true, true), (false, false), (true, false)));
}

/// F1 shows the inspector of the window that has the focus, with the help under it, and of no other.
#[test]
fn f1_shows_the_inspector_of_its_window_alone() {
    let mut harness = two_windows();
    for function in ["main", "helper"] {
        focus(&mut harness, Some(function));
        ask(&mut harness, "ide.detached_inspector");
    }
    assert_eq!((sides_of("helper"), sides_of("main")), ((false, false), (false, false)));
    for pressed in [true, false] {
        let key = egui::Event::Key { key: Key::F1, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        send(&mut harness, "helper", key);
    }
    steps(&mut harness, 4);
    assert_eq!((sides_of("helper"), sides_of("main")), ((false, true), (false, false)));
}

/// The one choice for every window, as an earlier LabCraft kept it, is the last one.
#[test]
fn settings_of_an_earlier_labcraft_give_the_last_choice() {
    let prefs: Prefs = serde_json::from_value(json!({ "detached_inspector": false, "detached_palette": true })).unwrap();
    let mut harness = harness_with(fake(), prefs);
    open_windows(&harness.ctx);
    detach(&mut harness, "helper");
    assert_eq!(sides_of("helper"), (true, false));
}
