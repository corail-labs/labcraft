//! The help under the `Inspector`, on F1 (ide.md 4; scenario 6 of `docs/acceptance-0.9.0.md`). What is expected is written by
//! hand from the file of the function that the node calls.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::project_menu::texts;
use super::*;

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(volts: f64[V], gain: f64 = 2.0) -> (out: f64[V]) {\n    raw = scale(volts, gain)\n    out = core.mul(raw, 1.5)\n}\n";
const SCALE: &str = "labcraft 1\n\nuse core\n\n/// Multiplies a voltage by a `gain`, and keeps its unit.\nfn scale(\n    /// What to scale.\n    volts: f64[V],\n    gain: f64 = 1.0,\n) -> (\n    /// The voltage scaled.\n    scaled: f64[V],\n) {\n    scaled = core.mul(volts, gain)\n}\n";

fn on_files(files: &[(&str, &str)], prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(files), prefs);
    show(&mut harness, "main");
    harness
}

fn on(prefs: Prefs) -> Harness<'static, State> {
    on_files(&[("/p/main.lcf", MAIN), ("/p/scale.lcf", SCALE)], prefs)
}

fn show(harness: &mut Harness<'_, State>, function: &str) {
    harness.state().host.send("view.show_function", json!({ "function": function })).take().unwrap().unwrap();
    steps(harness, 6);
}

/// A click on the node `name` of the canvas, which its element names with what it calls.
fn click_node(harness: &mut Harness<'_, State>, name: &str) {
    let label = if name == "raw" { "raw, scale" } else { "out, core.mul" };
    let (at, _) = canvas_element(harness, label);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 4);
}

fn f1(harness: &mut Harness<'_, State>) {
    harness.key_press(Key::F1);
    steps(harness, 4);
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    texts(harness).iter().any(|found| found == text)
}

/// The header of the help, a button that says whether the panel is shown.
fn header(harness: &Harness<'_, State>) -> egui::Rect {
    let headers = harness.query_all_by_role(Role::Button).filter(|node| node.accesskit_node().label().as_deref() == Some("Help"));
    // The menu `Help` of the top bar has the same name.
    headers.map(|node| node.rect()).find(|rect| rect.top() > 60.0).expect("the header of the help")
}

fn has_keyboard(harness: &Harness<'_, State>, about: &str) -> bool {
    harness.query_by_label(&format!("Help {about}")).is_some_and(|node| node.is_focused())
}

/// Scenario 6, points 1 and 2.
#[test]
fn f1_shows_the_help_of_the_node_selected() {
    for theme in ["light", "dark"] {
        let mut harness = on(Prefs { help_folded: true, ..prefs_with("appearance.theme", json!(theme)) });
        click_node(&mut harness, "raw");
        assert!(harness.query_by_label("The block of scale").is_none(), "folded");
        f1(&mut harness);
        assert!(harness.query_by_label("The block of scale").is_some());
        let texts = texts(&harness);
        let from = texts.iter().position(|text| text.starts_with("Multiplies")).expect("the documentation");
        let expected = [
            "Multiplies a voltage by a gain, and keeps its unit.",
            "Inputs",
            "volts",
            "f64[V]",
            "What to scale.",
            "gain",
            "f64 = 1.0",
            "Outputs",
            "scaled",
            "f64[V]",
            "The voltage scaled.",
        ];
        assert_eq!(texts[from..from + expected.len()], expected);
        assert_eq!(texts.iter().filter(|text| text.starts_with("Multiplies")).count(), 1, "in the help alone");
        assert!(!texts.iter().any(|text| text.starts_with("fn scale")), "nor its signature in the Inspector: {texts:?}");
        shot(&mut harness, &format!("help-node-{theme}"));
    }
}

/// F1 takes the keyboard, and gives it back to the canvas: Delete then deletes the node.
#[test]
fn f1_again_gives_the_keyboard_back() {
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    f1(&mut harness);
    assert!(has_keyboard(&harness, "scale"));
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "the canvas has no key while the help has the keyboard");
    f1(&mut harness);
    assert!(!has_keyboard(&harness, "scale") && harness.query_by_label("The block of scale").is_some(), "it stays shown");
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_ne!(text_of(&harness, "/p/main.lcf"), MAIN);
}

/// From a line of `Project`, and back to it.
#[test]
fn f1_goes_back_to_the_line_of_project_it_came_from() {
    let mut harness = on(Prefs::default());
    let line = harness.get_all_by_label("scale").next().unwrap().rect().center();
    click_at(&mut harness, line, Modifiers::NONE);
    steps(&mut harness, 6);
    let focused = |harness: &Harness<'_, State>| harness.ctx.memory(|memory| memory.focused());
    let before = focused(&harness);
    assert!(before.is_some(), "CONTROL: the line has the keyboard");
    f1(&mut harness);
    assert!(has_keyboard(&harness, "Diagram"));
    f1(&mut harness);
    assert_eq!(focused(&harness), before);
}

/// In a field, F1 shows the help and leaves the keyboard: what is typed goes on, and is written once, whole.
#[test]
fn f1_in_a_field_loses_nothing() {
    let mut harness = on(Prefs { help_folded: true, ..Prefs::default() });
    click_node(&mut harness, "raw");
    let field = harness.query_all_by_role(Role::TextInput).find(|node| node.accesskit_node().value().as_deref() == Some("raw"));
    let at = field.expect("the field of the name").rect().center();
    click_at(&mut harness, at, Modifiers::NONE);
    harness.key_press(Key::End);
    harness.input_mut().events.push(egui::Event::Text("_vol".to_owned()));
    steps(&mut harness, 2);
    f1(&mut harness);
    assert!(harness.query_by_label("The block of scale").is_some() && !has_keyboard(&harness, "scale"));
    harness.input_mut().events.push(egui::Event::Text("ts".to_owned()));
    steps(&mut harness, 2);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "not written yet");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("raw", "raw_volts"));
}

/// So does the view `Text`, which is no field of egui.
#[test]
fn f1_in_the_view_text_leaves_it_the_keyboard() {
    let mut harness = on(Prefs { help_folded: true, ..Prefs::default() });
    harness.state().host.send("view.set_view", json!({ "function": "main", "view": "text" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 2);
    let focused = |harness: &Harness<'_, State>| harness.ctx.memory(|memory| memory.focused());
    let before = focused(&harness);
    assert!(before.is_some(), "CONTROL: the text has the keyboard");
    f1(&mut harness);
    assert!(!harness.state().ide.prefs().help_folded, "the help shows");
    assert_eq!(focused(&harness), before);
}

/// Behind a dialog, and behind the command palette, F1 does nothing.
#[test]
fn f1_does_nothing_behind_a_dialog() {
    let folded = Prefs { help_folded: true, ..Prefs::default() };
    let mut harness = on(folded.clone());
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 4);
    f1(&mut harness);
    assert!(harness.state().ide.prefs().help_folded, "behind the settings");
    let mut harness = on(folded);
    palette_key(&mut harness);
    steps(&mut harness, 3);
    f1(&mut harness);
    assert!(harness.state().ide.prefs().help_folded && palette_field(&harness).is_focused(), "behind the palette");
}

/// Scenario 6, point 6: its height is the same for a long help, a short one and none; folded, it stays so for another
/// selection, and the next window opens with it folded.
#[test]
fn the_help_keeps_its_height_and_stays_folded() {
    let mut harness = on(Prefs::default());
    let top = header(&harness).top();
    // Half of the room between the header of the Inspector and the end of the panel.
    assert!((top - (74.0 + 756.0) / 2.0).abs() < 16.0, "{top}");
    for node in ["raw", "out"] {
        click_node(&mut harness, node);
        assert_eq!(header(&harness).top(), top, "{node}");
    }
    let at = header(&harness).center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    let folded = header(&harness).top();
    assert!(folded > top + 200.0, "at the bottom: {folded}");
    click_node(&mut harness, "raw");
    assert_eq!(header(&harness).top(), folded);
    assert!(harness.query_by_label("The block of scale").is_none());
    let harness = harness_with(fake_with(&[("/p/main.lcf", MAIN), ("/p/scale.lcf", SCALE)]), harness.state().ide.prefs());
    assert_eq!(header(&harness).top(), folded, "the user's, for the next window");
}

/// The line over it, dragged, changes its height, which is kept; a double click gives the half back.
#[test]
fn the_line_over_the_help_changes_its_height() {
    let mut harness = on(Prefs::default());
    let top = header(&harness).top();
    let from = egui::pos2(header(&harness).center().x, top);
    drag_to(&mut harness, from, from + egui::vec2(0.0, 100.0));
    release_at(&mut harness, from + egui::vec2(0.0, 100.0));
    steps(&mut harness, 3);
    let lower = header(&harness).top();
    assert!((lower - top - 100.0).abs() < 2.0, "{top} {lower}");
    assert!(harness.state().ide.prefs().help_part.is_some_and(|part| part < 0.5));
    super::open::double_click(&mut harness, egui::pos2(from.x, lower));
    assert_eq!(header(&harness).top(), top);
}

/// Scenario 6, point 4: the description of an input, written with its command, is in the help of a call to the function.
#[test]
fn the_description_of_an_input_shows_in_the_help_of_a_call() {
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    let doc = "How much larger.";
    let params = json!({ "file": "scale.lcf", "terminal": "input gain", "doc": doc });
    harness.state().host.send("signature.set_doc", params).take().unwrap().unwrap();
    // The watcher of the folder says what changed.
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(says(&harness, doc));
    undo(&mut harness);
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(!says(&harness, doc), "undo takes it away");
}

/// With nothing selected, the first gestures, with the key of the table.
#[test]
fn a_canvas_with_nothing_selected_has_the_first_gestures() {
    for theme in ["light", "dark"] {
        let mut harness = on(prefs_with("appearance.theme", json!(theme)));
        for text in ["Adds a node: type a few letters of its name.", "Drag from a terminal", "Click a node, a wire or a terminal"] {
            assert!(says(&harness, text), "{text}");
        }
        assert!(harness.query_by_label("Space").is_some(), "the key of `Add a node…`");
        shot(&mut harness, &format!("help-nothing-{theme}"));
        harness.get_by_label("Read more on GitHub").click();
        steps(&mut harness, 3);
        let page = "https://github.com/corail-labs/labcraft/blob/main/docs/help/2-draw-your-first-program.md";
        assert_eq!(harness.state().outward, [Outward::OpenLink(page.to_owned())]);
    }
}

/// A primitive has its page; a function of the project has none.
#[test]
fn the_link_of_a_shipped_function_is_the_page_of_its_library() {
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    assert!(harness.query_by_label("Read more on GitHub").is_none());
    click_node(&mut harness, "out");
    assert!(harness.query_by_label("The block of core.mul").is_some());
    // At the end of the help, which End reaches.
    f1(&mut harness);
    harness.key_press(Key::End);
    steps(&mut harness, 3);
    harness.get_by_label("Read more on GitHub").click();
    steps(&mut harness, 3);
    let page = "https://github.com/corail-labs/labcraft/blob/main/docs/language-spec-v0.md#a1-core";
    assert_eq!(harness.state().outward, [Outward::OpenLink(page.to_owned())]);
}

/// `View > Help` shows it, marked, then folds it; `Reset panels` shows it again at its half.
#[test]
fn the_menu_shows_the_help_and_folds_it() {
    let mut harness = on(Prefs::default());
    for folded in [true, false, true] {
        harness.state_mut().ide.ask("view.toggle_help");
        steps(&mut harness, 3);
        assert_eq!(harness.state().ide.prefs().help_folded, folded);
    }
    run_in_palette(&mut harness, "view.reset_layout {}");
    assert!(!harness.state().ide.prefs().help_folded);
    // With the Inspector behind another view of its area, it is not seen: the command shows both.
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"agent\"}");
    assert!(harness.query_by_label("Height of Help").is_none(), "CONTROL: behind the agent");
    harness.state_mut().ide.ask("view.toggle_help");
    steps(&mut harness, 3);
    assert!(harness.query_by_label("Height of Help").is_some());
}

/// The `Inspector` moved to the left takes the help with it, and a narrow window calls both back on F1.
#[test]
fn the_help_goes_where_the_inspector_goes() {
    let mut harness = on(Prefs::default());
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
    assert!(header(&harness).right() < 400.0);
    let mut harness = on(Prefs::default());
    harness.set_size(egui::vec2(900.0, 700.0));
    steps(&mut harness, 6);
    assert!(harness.query_by_label("Height of Help").is_none(), "CONTROL: the areas are folded");
    f1(&mut harness);
    assert!(harness.query_by_label("Height of Help").is_some() && has_keyboard(&harness, "Diagram"));
    shot(&mut harness, "help-narrow");
}

/// A function that nothing declares, one with no documentation, and one of thirty inputs whose help scrolls to its end.
#[test]
fn a_node_whose_function_says_little_or_much() {
    let inputs: Vec<String> = (1..=30).map(|at| format!("input_number_{at}: f64 = {at}.0")).collect();
    let many = format!(
        "labcraft 1\n\n/// {}\nfn many({}) -> (y: f64) {{\n    y = input_number_1\n}}\n",
        "A long line. ".repeat(12).trim(),
        inputs.join(", ")
    );
    let main = "labcraft 1\n\nfn main() -> (a: f64, c: f64) {\n    a = many()\n    c = plain(a)\n}\n";
    let plain = "labcraft 1\n\nfn plain(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main), ("/p/many.lcf", &many), ("/p/plain.lcf", plain)], Prefs::default());
    let select = |harness: &mut Harness<'_, State>, node: &str| {
        harness.state().host.send("view.select", json!({ "function": "main", "nodes": [node] })).take().unwrap().unwrap();
        harness.state().host.session.borrow_mut().files_changed();
        steps(harness, 6);
    };
    select(&mut harness, "c");
    assert!(says(&harness, "It has no documentation yet."));
    select(&mut harness, "a");
    shot(&mut harness, "help-many");
    let last = |harness: &Harness<'_, State>| harness.query_by_label("y").map(|node| node.rect().bottom());
    f1(&mut harness);
    let before = last(&harness);
    harness.key_press(Key::End);
    steps(&mut harness, 3);
    assert!(last(&harness).is_some_and(|bottom| bottom < 756.0), "{before:?} {:?}", last(&harness));
}

/// The function of the node selected goes from the folder: the diagram keeps its last drawing, and the help says that nothing has
/// this name.
#[test]
fn a_node_whose_function_is_gone_says_so() {
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    harness.state().host.send("file.delete", json!({ "path": "scale.lcf" })).take().unwrap().unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(harness.state().host.snapshot().view.main.kept, "CONTROL: the drawing is the last one");
    assert!(texts(&harness).iter().any(|text| text.starts_with("No function of this name")), "{:?}", texts(&harness));
    assert!(harness.query_by_label("The block of scale").is_none());
}

/// F1 with no project open says why nothing shows.
#[test]
fn f1_without_a_project_says_so() {
    let mut harness = on(Prefs::default());
    harness.state_mut().closed = true;
    steps(&mut harness, 3);
    f1(&mut harness);
    assert!(harness.query_by_label("Help: open a project first").is_some());
}

/// A drawing kept while its file does not read: the block of its node is drawn in another file of the project, and a session that
/// refuses it is not asked at every frame.
#[test]
fn a_drawing_kept_keeps_the_help_of_its_node() {
    let asked = |harness: &Harness<'_, State>| {
        let sent = harness.state().host.sent.borrow();
        sent.iter()
            .filter(|(id, params)| id == "functions.block" && params.get("names").is_some())
            .map(|(_, params)| params["file"].clone())
            .collect::<Vec<_>>()
    };
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    let broken = MAIN.replace("raw = scale(", "raw = scale((");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": broken })).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    assert!(harness.state().host.snapshot().view.main.kept, "CONTROL: the drawing is the last one");
    assert!(harness.query_by_label("The block of scale").is_some());
    let before = asked(&harness);
    assert_ne!(before.last(), Some(&json!("main.lcf")), "{before:?}");
    // No other file reads: the session refuses.
    for file in ["helper.lcf", "scale.lcf", "broken.lcf"] {
        harness.state().host.memory.put(format!("/p/{file}"), "labcraft 1\n\nfn (");
    }
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 6);
    let before = asked(&harness).len();
    steps(&mut harness, 30);
    assert_eq!(asked(&harness).len(), before, "asked again at each frame");
    assert!(harness.query_by_label_contains("is coming").is_none(), "no block to come, so no room for it");
}

/// A session that refuses each block: asked once, and no room is kept. The list still says that an input can be left out.
#[test]
fn a_block_that_the_session_refuses_is_asked_once() {
    let mut harness = on(Prefs::default());
    *harness.state().host.hold.borrow_mut() = Some("functions.block");
    click_node(&mut harness, "raw");
    assert!(harness.query_by_label("The block of scale is coming").is_some(), "its room, until it comes");
    let asked = |harness: &Harness<'_, State>| sent(harness, "functions.block");
    let before = asked(&harness);
    let refused = labcraft_engine::CommandError::new("params.invalid", "no");
    for (sender, _) in harness.state().host.held.borrow_mut().drain(..) {
        let _ = sender.send(Err(refused.clone()));
    }
    steps(&mut harness, 30);
    assert_eq!(asked(&harness), before, "asked again at each frame");
    assert!(harness.query_by_label_contains("The block of scale").is_none());
    assert!(says(&harness, "f64, optional") && says(&harness, "f64[V]"), "{:?}", texts(&harness));
}

/// A node that makes a value of a type: its fields, or its variants with what each holds.
#[test]
fn a_node_that_makes_a_value_says_what_its_type_holds() {
    let main = "labcraft 1\n\nfn main(gain: f64) -> (a: Setup, b: Mode) {\n    a = Setup { gain: gain, offset: 0.0 }\n    b = Mode.Every(gain)\n}\n";
    let setup = "labcraft 1\n\n/// How a channel is set.\ntype Setup = struct { gain: f64, offset: f64 }\n";
    let mode = "labcraft 1\n\ntype Mode = enum { Once, Every(f64) }\n";
    let mut harness = on_files(&[("/p/main.lcf", main), ("/p/Setup.lct", setup), ("/p/Mode.lct", mode)], Prefs::default());
    let expected = [("a", ["How a channel is set.", "Fields", "gain", "offset"].as_slice()), ("b", &["Variants", "Once", "Every(f64)"])];
    for (node, said) in expected {
        harness.state().host.send("view.select", json!({ "function": "main", "nodes": [node] })).take().unwrap().unwrap();
        harness.state().host.session.borrow_mut().files_changed();
        steps(&mut harness, 6);
        for text in said {
            assert!(help_says(&harness, text), "{node}: `{text}` in {:?}", texts(&harness));
        }
    }
}
