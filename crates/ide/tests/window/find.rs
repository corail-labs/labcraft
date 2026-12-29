//! `Find…` (ide.md 3), and the marks of what a search found on the canvas (ide.md 3 and 4). What is expected is counted by hand in the
//! texts below, from ide.md and commands.md 6.2.

use egui::accesskit::Role;
use egui::epaint::Shape;

use super::bars::press;
#[cfg(feature = "native-windows")]
use super::detached::{detached, in_window, send};
use super::types::settle;
use super::*;

/// `volts` is in the documentation (5), in the comment of `limit` (7), in the name of `volts` (9) and where it is read (10).
const METER: &str = "labcraft 1

use core

/// Reads the volts of a meter.
fn meter(x: f64[V]) -> (y: f64[V]) {
    // The volts now.
    limit = core.min(x, 240 V)
    volts = core.min(limit, 1 V)
    y = core.max(volts, limit)
}
";
const OTHER: &str = "labcraft 1\n\nfn other(volts: f64) -> (y: f64) {\n    y = volts\n}\n";
const PICK: &str = "labcraft 1\n\nfn pick(n: i64) -> (y: f64) {\n    y = match n {\n        0 => yield 11.5\n        _ => yield 12.5\n    }\n}\n";

fn meters(theme: &str) -> Harness<'static, State> {
    let host = fake_with(&[("/p/meter.lcf", METER), ("/p/other.lcf", OTHER), ("/p/pick.lcf", PICK)]);
    let mut harness = harness_with(host, prefs_with("appearance.theme", json!(theme)));
    show_function(&mut harness, "meter");
    harness
}

fn show_function(harness: &mut Harness<'_, State>, function: &str) {
    run_in_palette(harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
    steps(harness, 4);
}

/// Its key gives the keyboard to the field, with what it holds selected: `text` takes its place.
fn find(harness: &mut Harness<'_, State>, text: &str) {
    press(harness, Modifiers::COMMAND, Key::F);
    steps(harness, 2);
    typed(harness, text);
}

fn typed(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    // Longer than the wait after the last letter.
    steps(harness, 20);
}

fn enter(harness: &mut Harness<'_, State>, modifiers: Modifiers) {
    press(harness, modifiers, Key::Enter);
    steps(harness, 8);
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label(text).next().is_some()
}

/// How many nodes and terminals are marked on the canvas.
fn marked(harness: &Harness<'_, State>) -> usize {
    let edges: Vec<egui::Color32> = [false, true].map(|dark| kit_shell::theme::Tokens::new(kit_shell::theme::Look::Studio, dark).found_edge).to_vec();
    let is_mark = |shape: &Shape| matches!(shape, Shape::Rect(rect) if rect.stroke.width > 0.0 && edges.contains(&rect.stroke.color));
    harness.output().shapes.iter().filter(|clipped| is_mark(&clipped.shape)).count()
}

/// The first node found is selected as the text is typed, Enter goes to the last and round again, and Escape closes the field and leaves the
/// selection on the last one, the keyboard on the canvas. `other`, which says the text too, is not searched.
#[test]
fn a_text_is_found_on_the_diagram_shown() {
    for theme in ["light", "dark"] {
        let mut harness = meters(theme);
        find(&mut harness, "volts");
        assert!(says(&harness, "1 of 2"));
        assert_eq!((selection(&harness).nodes, marked(&harness)), (vec!["limit".to_owned()], 2));
        shot(&mut harness, &format!("find-{theme}"));
        for (modifiers, node, said) in [
            (Modifiers::NONE, "volts", "2 of 2"),
            (Modifiers::NONE, "limit", "1 of 2"),
            (Modifiers::SHIFT, "volts", "2 of 2"),
            (Modifiers::SHIFT, "limit", "1 of 2"),
        ] {
            enter(&mut harness, modifiers);
            assert_eq!(selection(&harness).nodes, [node]);
            assert!(says(&harness, said), "{said}");
        }
        press(&mut harness, Modifiers::NONE, Key::Escape);
        steps(&mut harness, 4);
        assert!(!says(&harness, "1 of 2"));
        assert_eq!((selection(&harness).nodes, marked(&harness)), (vec!["limit".to_owned()], 0));
        // The keyboard is on the canvas: Delete takes the node, and not a letter.
        press(&mut harness, Modifiers::NONE, Key::Delete);
        steps(&mut harness, 4);
        assert!(!text_of(&harness, "/p/meter.lcf").contains("limit = core.min"));
    }
}

/// A terminal of the function is found too, and what draws nothing is no result; the options narrow it.
#[test]
fn a_terminal_is_found_and_the_options_narrow_the_search() {
    let mut harness = meters("light");
    find(&mut harness, "x");
    harness.get_by_label("Whole word").click();
    steps(&mut harness, 10);
    assert!(says(&harness, "1 of 1"));
    assert_eq!((selection(&harness).terminals, marked(&harness)), (vec!["input x".to_owned()], 1));
    shot(&mut harness, "find-terminal");
    // Its documentation alone says it: no node to go to.
    find(&mut harness, "meter");
    assert!(says(&harness, "No result"));
    assert_eq!(marked(&harness), 0);
    find(&mut harness, "nowhere");
    enter(&mut harness, Modifiers::NONE);
    assert!(says(&harness, "No result"));
}

/// The label given to `y`, on line 10, while the field is open is counted, and the selection does not move. Once the file does not read, the
/// field says it, and marks nothing on the drawing of before.
#[test]
fn the_results_follow_the_project() {
    let mut harness = meters("light");
    find(&mut harness, "volts");
    assert!(says(&harness, "1 of 2"));
    run_in_palette(&mut harness, "node.set_label {\"file\": \"meter.lcf\", \"line\": 10, \"label\": \"#volts_out\"}");
    settle(&mut harness);
    steps(&mut harness, 8);
    let text = text_of(&harness, "/p/meter.lcf");
    assert!(text.contains("#volts_out"), "{text}");
    assert!(says(&harness, "1 of 3"));
    assert_eq!((selection(&harness).nodes, marked(&harness)), (vec!["limit".to_owned()], 3));
    let broken = METER.replace("y = core.max(", "y = = core.max(");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "meter.lcf", "text": broken })).unwrap();
    settle(&mut harness);
    steps(&mut harness, 8);
    assert!(says(&harness, "Not searched"));
    assert_eq!(marked(&harness), 0);
}

/// In tabs, what an arm that does not show yields: the arm shows.
#[test]
fn a_result_in_an_arm_shows_that_arm() {
    let mut harness = meters("light");
    show_function(&mut harness, "pick");
    run_in_palette(&mut harness, "view.set_state {\"function\": \"pick\", \"state\": {\"tabs\": true}}");
    find(&mut harness, "12.5");
    let arm = harness.state().host.session.borrow().view().main.arms.values().copied().next();
    assert_eq!((selection(&harness).nodes, arm), (vec!["y".to_owned()], Some(1)));
}

/// The view `Text`: every place, the one of a read and of the documentation too; the last is left selected.
#[test]
fn a_text_is_found_in_the_view_text() {
    let mut harness = meters("light");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"meter\", \"view\": \"text\"}");
    steps(&mut harness, 4);
    find(&mut harness, "VOLTS");
    assert!(says(&harness, "1 of 4"));
    shot(&mut harness, "find-text");
    for said in ["2 of 4", "3 of 4", "4 of 4", "1 of 4"] {
        enter(&mut harness, Modifiers::NONE);
        assert!(says(&harness, said), "{said}");
    }
    enter(&mut harness, Modifiers::SHIFT);
    assert!(says(&harness, "4 of 4"));
    harness.get_by_label("Match case").click();
    steps(&mut harness, 4);
    assert!(says(&harness, "No result"));
    harness.get_by_label("Match case").click();
    steps(&mut harness, 4);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    steps(&mut harness, 4);
    // The keyboard is in the text, on the last one: what is typed takes its place.
    typed(&mut harness, "tension");
    steps(&mut harness, 20);
    let text = text_of(&harness, "/p/meter.lcf");
    assert!(text.contains("core.max(tension, limit)"), "{text}");
}

/// A view with nothing to look in says so.
#[test]
fn the_panel_is_not_searched() {
    let mut harness = meters("light");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"meter\", \"view\": \"panel\"}");
    steps(&mut harness, 4);
    press(&mut harness, Modifiers::COMMAND, Key::F);
    steps(&mut harness, 2);
    assert!(harness.query_all_by_label_contains("show the view Text, or the diagram of a function").next().is_some());
}

/// A detached window has the field over its own canvas.
#[cfg(feature = "native-windows")]
#[test]
fn a_detached_window_finds_in_its_function() {
    let mut harness = detached();
    let sent = |harness: &Harness<'_, State>| {
        let sent = harness.state().host.sent.borrow();
        sent.iter().rfind(|(id, _)| id == "project.search").map(|(_, params)| params["file"].clone())
    };
    let key = |key, modifiers| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    let act = |harness: &mut Harness<'_, State>, events: Vec<egui::Event>| {
        events.into_iter().for_each(|event| send(harness, "helper", event));
        steps(harness, 20);
    };
    act(&mut harness, key(Key::F, Modifiers::COMMAND).to_vec());
    act(&mut harness, vec![egui::Event::Text("core".to_owned())]);
    assert_eq!(sent(&harness), Some(json!("helper.lcf")));
    let has = |text: &str| in_window("helper", |elements| elements.iter().any(|element| element.text.as_deref() == Some(text)));
    assert!(has("1 of 1"));
    let selected = |harness: &Harness<'_, State>| harness.state().host.session.borrow().view().detached[0].selection.nodes.clone();
    assert_eq!(selected(&harness), ["y"]);
    act(&mut harness, key(Key::Escape, Modifiers::NONE).to_vec());
    assert!(!has("1 of 1"));
}

/// The view is narrower than its toolbar: the whole field shows, over the diagram and over the text, whose first line is under it.
#[test]
fn the_field_fits_a_small_window() {
    let mut harness = meters("light");
    harness.set_size(egui::vec2(1000.0, 700.0));
    steps(&mut harness, 4);
    for view in ["diagram", "text"] {
        run_in_palette(&mut harness, &format!("view.set_view {{\"function\": \"meter\", \"view\": \"{view}\"}}"));
        steps(&mut harness, 4);
        find(&mut harness, "volts");
        let inspector = harness.get_by_role_and_label(Role::Heading, "Inspector").rect();
        let close = harness.get_by_label("Close (Esc)").rect();
        assert!(close.right() < inspector.left(), "{view}: {close:?} {inspector:?}");
        shot(&mut harness, &format!("find-small-{view}"));
    }
}

/// The view `Text` of a function of a shipped library, just shown: no click in it is needed.
#[test]
fn the_text_of_a_shipped_library_is_searched() {
    let mut harness = harness(fake_shipped(&[]));
    show_function(&mut harness, "tool.probe");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"tool.probe\", \"view\": \"text\"}");
    steps(&mut harness, 8);
    find(&mut harness, "input");
    assert!(says(&harness, "1 of 1"));
}

/// The text of `Search` marks what it found on the function shown, while that view shows; the uses of a function mark nothing.
#[test]
fn the_results_of_search_are_marked_on_the_diagram() {
    for theme in ["light", "dark"] {
        let mut harness = meters(theme);
        press(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
        steps(&mut harness, 2);
        typed(&mut harness, "volts");
        assert_eq!((marked(&harness), selection(&harness).nodes.len()), (2, 0));
        shot(&mut harness, &format!("search-marks-{theme}"));
        // Another view in its place, then back.
        run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"project\"}");
        steps(&mut harness, 4);
        assert_eq!(marked(&harness), 0, "`Search` does not show");
        press(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
        steps(&mut harness, 4);
        assert_eq!(marked(&harness), 2);
        // The field of `Find…` over the canvas says what is marked there.
        find(&mut harness, "240 V");
        assert_eq!((marked(&harness), selection(&harness).nodes), (1, vec!["limit".to_owned()]));
        press(&mut harness, Modifiers::NONE, Key::Escape);
        steps(&mut harness, 4);
        assert_eq!(marked(&harness), 2);
        press(&mut harness, Modifiers::SHIFT, Key::F12);
        steps(&mut harness, 6);
        assert_eq!(marked(&harness), 0, "uses");
    }
}
