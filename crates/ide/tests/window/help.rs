//! The help under the `Inspector`, on F1 (ide.md 4; scenario 6 of `docs/acceptance-0.9.0.md`). What is expected is written by
//! hand from the file of the function that the node calls.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::project_menu::texts;
use super::*;

const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(volts: f64[V], gain: f64 = 2.0) -> (out: f64[V]) {\n    raw = scale(volts, gain)\n    out = core.mul(raw, 1.5)\n}\n";
const SCALE: &str = "labcraft 1\n\nuse core\n\n/// Multiplies a voltage by a `gain`, and keeps its unit.\nfn scale(\n    /// What to scale.\n    volts: f64[V],\n    gain: f64 = 1.0,\n) -> (\n    /// The voltage scaled.\n    scaled: f64[V],\n) {\n    scaled = core.mul(volts, gain)\n}\n";

/// The address of a page of the documents for this version, worked out here and not asked of the app: a release has the pages of
/// its tag, and a `-dev` version those of `main` (ide.md 10).
fn on_github(page: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let reference = if version.ends_with("-dev") { "main".to_owned() } else { format!("v{version}") };
    format!("https://github.com/corail-labs/labcraft/blob/{reference}/{page}")
}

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

/// From a line of `Project`, whose function it explains, and back to it.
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
    assert!(has_keyboard(&harness, "scale") && says(&harness, "What to scale."));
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
    // The lower 40 % of the room between the header of the Inspector and the end of the panel, at 74 and 756: 756 - 0.4 * 682.
    assert!((top - 483.2).abs() < 16.0, "{top}");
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

/// The line over it, dragged, changes its height, which is kept; a double click gives the first one back.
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
    assert!(harness.state().ide.prefs().help_part.is_some_and(|part| part < 0.4));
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
        // At the end of the help, which End reaches.
        f1(&mut harness);
        harness.key_press(Key::End);
        steps(&mut harness, 3);
        harness.get_by_label("Read more on GitHub").click();
        steps(&mut harness, 3);
        let page = on_github("docs/help/2-draw-your-first-program.md");
        assert_eq!(harness.state().outward, [Outward::OpenLink(page)]);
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
    let page = on_github("docs/language-spec-v0.md#a1-core");
    assert_eq!(harness.state().outward, [Outward::OpenLink(page)]);
}

/// `View > Help` shows it, marked, then folds it; `Reset panels` shows it again.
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

/// Selects `what` of `function`, as `view.select` names it.
fn select(harness: &mut Harness<'_, State>, function: &str, what: Value) {
    let mut params = json!({ "function": function });
    params.as_object_mut().unwrap().extend(what.as_object().unwrap().clone());
    harness.state().host.send("view.select", params).take().unwrap().unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 6);
}

/// The wire of the value `value`, as `view.select` takes it.
fn wire(harness: &Harness<'_, State>, value: &str) -> Value {
    let drawing = harness.state().host.snapshot().view.main.drawing.clone().unwrap();
    let named = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.value == value).find_map(|wire| wire.named.first());
    json!({ "wires": [named.unwrap_or_else(|| panic!("no wire {value}"))] })
}

/// The names of the terminals that the help marks.
fn marked(harness: &Harness<'_, State>) -> Vec<String> {
    let labels = harness.query_all_by_role(Role::Label).filter(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True));
    labels.filter_map(|node| node.accesskit_node().label().or_else(|| node.accesskit_node().value())).collect()
}

/// A terminal of a node keeps the help of its node and is marked there, by a click, then by the keys; what the type variable of
/// `core.and` takes is that of appendix A.1 of the spec. Another node selected marks nothing.
#[test]
fn a_terminal_selected_is_marked_in_the_help_of_its_node() {
    let main =
        "labcraft 1\n\nuse core\n\nfn main(on: bool, ready: bool) -> (y: bool, z: bool) {\n    y = core.and(on, ready)\n    z = core.not(y)\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main)], Prefs::default());
    let node = ("y", "y, core.and");
    for (name, input, mark) in [("y.a", true, "a"), ("y.b", true, "b"), ("y", false, "result")] {
        let at = super::dialogs::port_at(&harness, node, (name, input));
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 4);
        assert!(harness.query_by_label("Help core.and").is_some(), "{name}: {:?}", texts(&harness));
        assert_eq!(marked(&harness), [mark], "{name}");
        shot(&mut harness, &format!("help-terminal-{mark}"));
    }
    assert!(help_starts(&harness, "T stands for a type: a bool or an integer without a unit. Each call has its own."), "{:?}", texts(&harness));
    f1(&mut harness);
    assert!(has_keyboard(&harness, "core.and") && marked(&harness) == ["result"], "F1 keeps it");
    f1(&mut harness);
    // Over the `Inspector`, it is on what is selected.
    let at = header(&harness).center() - egui::vec2(0.0, 100.0);
    hover(&mut harness, at);
    f1(&mut harness);
    assert!(has_keyboard(&harness, "core.and") && marked(&harness) == ["result"], "{:?}", texts(&harness));
    f1(&mut harness);
    let (at, _) = canvas_element(&harness, "z, core.not");
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Help core.not").is_some() && marked(&harness).is_empty());
    let at = super::dialogs::port_at(&harness, node, ("y.b", true));
    right_click(&mut harness, at);
    super::canvas_menus::choose(&mut harness, "Help F1");
    assert!(has_keyboard(&harness, "core.and") && marked(&harness) == ["b"], "{:?}", marked(&harness));
}

/// Whether a text of the help starts so.
fn help_starts(harness: &Harness<'_, State>, start: &str) -> bool {
    let line = harness.get_by_label("Height of Help").rect();
    let below = |rect: egui::Rect| rect.top() > line.top() && line.x_range().contains(rect.left());
    harness.query_all_by_role(Role::Label).any(|node| below(node.rect()) && node.accesskit_node().value().is_some_and(|text| text.starts_with(start)))
}

fn hover(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    harness.hover_at(at);
    steps(harness, 2);
}

/// Of the canvas, each thing selected has its help: a structure of each kind, a wire by what it carries, a constant, a terminal,
/// several.
#[test]
fn each_thing_selected_on_the_canvas_has_its_help() {
    let main = "labcraft 1\n\nuse core\nuse errors\n\nfn main(volts: f64[V], xs: [f64], on: bool, err: error = none) -> (y: f64, all: [f64], n: f64, code: f64, raw: f64[V]) {\n    k = 2.0\n    y = match on {\n        true => yield k\n        false => yield 0.0\n    }\n    all = for x in xs {\n        t = core.mul(x, k)\n        collect t\n    }\n    n = loop carry c = 0.0 {\n        d = core.add(c, 1.0)\n        next c = d\n        until on\n    }\n    code = handle err {\n        ok => yield 0.0\n        _ => yield y\n    }\n    raw = core.abs(volts)\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main)], Prefs::default());
    let expected = [
        (json!({ "nodes": ["y"] }), "match", "Runs one of its arms, chosen by the value"),
        (json!({ "nodes": ["all"] }), "for", "Runs its body once for each element"),
        (json!({ "nodes": ["n"] }), "loop", "Runs its body at least once"),
        (json!({ "nodes": ["code"] }), "handle", "Runs one of its arms, chosen by an error"),
        (json!({ "nodes": ["k"] }), "k", "A value written on the canvas."),
        (wire(&harness, "volts"), "f64[V]", "A number in V."),
        (wire(&harness, "y"), "f64", "A number without a unit."),
        (wire(&harness, "on"), "bool", "True or false."),
        (wire(&harness, "xs"), "[f64]", "A list of values of one type."),
        (wire(&harness, "err"), "error", "An error, or none."),
        (json!({ "terminals": ["input volts"] }), "input volts", "What the function receives"),
        (json!({ "terminals": ["output y"] }), "output y", "What the function gives back"),
        (json!({ "nodes": ["y", "all"] }), "selection", "What you do now acts on all"),
    ];
    for (what, about, start) in expected {
        select(&mut harness, "main", what.clone());
        let has = harness.query_by_label(&format!("Help {about}")).is_some();
        assert!(has && help_starts(&harness, start), "{what}: {:?}", texts(&harness));
    }
    select(&mut harness, "main", json!({ "nodes": ["y"] }));
    shot(&mut harness, "help-structure");
}

/// A square on the edge of a loop has the help of what crosses there, on both edges for a carry, and so has the terminal beside it. That of a
/// value that enters as it is keeps the help of the structure (#1355).
#[test]
fn a_square_on_the_edge_of_a_loop_has_its_help() {
    let main = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64, all: [f64], top: f64) {\n    y, all, top = for x in xs, carry sum = 0.0 {\n        t = core.mul(x, k)\n        next sum = core.add(sum, t)\n        collect t\n        last t\n    }\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main)], Prefs::default());
    let expected: [(&str, bool, &str, &str); 5] = [
        ("carry sum", false, "carry sum", "A value kept from one turn to the next."),
        ("carry sum", true, "carry sum", "A value kept from one turn to the next."),
        ("collect all", true, "collect all", "One value per turn, in an array."),
        ("last top", true, "last top", "The value of the last turn."),
        ("in x", false, "clause x", "What the for goes through:"),
    ];
    for (part, input, about, start) in expected {
        let middle = super::structures::square_at(&harness, &|port| port.part == part && port.input == input);
        for at in [middle, middle + egui::vec2(if input { -7.0 } else { 7.0 }, 0.0)] {
            click_at(&mut harness, at, Modifiers::NONE);
            steps(&mut harness, 4);
            let has = harness.query_by_label(&format!("Help {about}")).is_some();
            assert!(has && help_starts(&harness, start), "{part}, input {input}: {:?}", texts(&harness));
        }
        if part == "carry sum" && input {
            shot(&mut harness, "help-square");
        }
    }
    let outer = super::structures::square_at(&harness, &|port| port.notch && port.caption == "k");
    click_at(&mut harness, outer, Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Help for").is_some() && help_starts(&harness, "Runs its body once for each element"), "{:?}", texts(&harness));
}

/// The line of `Problems` that has this text.
fn problem(harness: &Harness<'_, State>, text: &str) -> egui::Pos2 {
    let line = harness.query_all_by_label_contains(text).find(|node| node.rect().top() > 500.0);
    line.unwrap_or_else(|| panic!("no line {text}")).rect().left_center() + egui::vec2(40.0, 0.0)
}

/// Two problems: an input left without a wire, and in `broken`, a file of every test, a name that nothing has.
fn on_two_problems(prefs: Prefs) -> Harness<'static, State> {
    let main = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64, z: f64) {\n    y = core.add(a, 1.0)\n    z = core.add(a, ?)\n}\n";
    on_files(&[("/p/main.lcf", main)], prefs)
}

/// Scenario 6, point 3: the message, what to do, what the code means. F1 goes on from one line to the other, then gives the keyboard
/// back.
#[test]
fn f1_on_a_line_of_problems_says_what_its_code_means() {
    for theme in ["light", "dark"] {
        let mut harness = on_two_problems(Prefs { help_folded: true, ..prefs_with("appearance.theme", json!(theme)) });
        let (name, input) = (problem(&harness, "LC2001"), problem(&harness, "LC2101"));
        hover(&mut harness, name);
        f1(&mut harness);
        assert!(has_keyboard(&harness, "LC2001"), "{:?}", texts(&harness));
        for start in ["What to do", "What the code means", "Unknown value, also a path"] {
            assert!(help_starts(&harness, start), "{start}: {:?}", texts(&harness));
        }
        shot(&mut harness, &format!("help-problem-{theme}"));
        hover(&mut harness, input);
        f1(&mut harness);
        assert!(has_keyboard(&harness, "LC2101"), "the next line, the keyboard still there");
        assert!(help_starts(&harness, "Look at the inputs of this node"), "{:?}", texts(&harness));
        f1(&mut harness);
        assert!(!has_keyboard(&harness, "LC2101") && harness.query_by_label("Help LC2101").is_some(), "the keyboard back, the help stays");
    }
}

/// The line clicked last, when the pointer went to the canvas to see its node; the help goes back to the selection with the next one.
#[test]
fn f1_is_on_the_problem_clicked_last_until_another_selection() {
    let mut harness = on_two_problems(Prefs::default());
    let line = problem(&harness, "LC2101");
    click_at(&mut harness, line, Modifiers::NONE);
    steps(&mut harness, 6);
    let canvas = harness.query_by_label("z, core.add").map_or(egui::pos2(640.0, 200.0), |node| node.rect().center());
    hover(&mut harness, canvas);
    f1(&mut harness);
    assert!(has_keyboard(&harness, "LC2101"));
    select(&mut harness, "main", json!({ "nodes": ["y"] }));
    assert!(harness.query_by_label("Help core.add").is_some(), "{:?}", texts(&harness));
}

/// A press in the help leaves it what it says: its link opens the page of the code, not that of the selection. The menu and the
/// command palette are on the line clicked last too.
#[test]
fn a_press_in_the_help_and_a_menu_keep_what_it_says() {
    let mut harness = on_two_problems(Prefs { help_part: Some(0.7), ..Prefs::default() });
    let line = problem(&harness, "LC2101");
    hover(&mut harness, line);
    f1(&mut harness);
    harness.key_press(Key::End);
    steps(&mut harness, 3);
    let link = harness.get_by_label("Read more on GitHub").rect().center();
    click_at(&mut harness, link, Modifiers::NONE);
    steps(&mut harness, 3);
    let page = on_github("docs/cli.md#calls-lc21");
    assert_eq!(harness.state().outward, [Outward::OpenLink(page)]);
    assert!(harness.query_by_label("Help LC2101").is_some());

    let mut harness = on_two_problems(Prefs::default());
    let line = problem(&harness, "LC2101");
    click_at(&mut harness, line, Modifiers::NONE);
    steps(&mut harness, 4);
    run_in_palette(&mut harness, "Help for this panel");
    assert!(harness.query_by_label("Help LC2101").is_some(), "{:?}", texts(&harness));
}

/// A wire by the type of its value, and one that only orders two nodes: the texts are those of ide.md 4, by the families of
/// notation 4.1.
#[test]
fn a_wire_has_the_help_of_what_it_carries() {
    let step = "labcraft 1\n\ntype Step = struct { high: f64 }\n";
    let mode = "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n";
    let main = "labcraft 1\n\nuse core\nuse time\n\nfn main(s: Step, m: Mode, d: duration, t: timestamp, x: string, b: bytes, w: waveform<f64>, q: queue<f64>, n: notifier<f64>, f: fn(f64) -> (f64), e: error, a: f64) -> (s2: Step, m2: Mode, d2: duration, t2: timestamp, x2: string, b2: bytes, w2: waveform<f64>, q2: queue<f64>, n2: notifier<f64>, f2: fn(f64) -> (f64), e2: error, now: timestamp) {\n    s2 = s\n    m2 = m\n    d2 = d\n    t2 = t\n    x2 = x\n    b2 = b\n    w2 = w\n    q2 = q\n    n2 = n\n    f2 = f\n    e2 = e\n    now = time.now(after: a)\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main), ("/p/Step.lct", step), ("/p/Mode.lct", mode)], Prefs::default());
    let expected = [
        ("s", "Several values together"),
        ("m", "One value of a list."),
        ("d", "A length of time."),
        ("t", "A date and a time."),
        ("x", "A text."),
        ("b", "Raw bytes"),
        ("w", "Samples at a regular interval"),
        ("q", "A queue between loops"),
        ("n", "A signal between loops"),
        ("f", "A function given as a value."),
        ("e", "An error, or none."),
        ("a", "It carries no value"),
    ];
    for (value, start) in expected {
        let what = wire(&harness, value);
        select(&mut harness, "main", what);
        assert!(help_starts(&harness, start), "{value}: {:?}", texts(&harness));
    }
}

/// A pointer left over a panel takes nothing from who works with the keys: F1 is on the selection.
#[test]
fn a_pointer_that_rests_on_a_panel_leaves_f1_to_the_selection() {
    let mut harness = on(Prefs::default());
    click_node(&mut harness, "raw");
    let project = harness.get_all_by_label("helper").next().unwrap().rect().center();
    hover(&mut harness, project);
    harness.key_press(Key::ArrowRight);
    harness.key_press(Key::Escape);
    steps(&mut harness, 2);
    select(&mut harness, "main", json!({ "nodes": ["raw"] }));
    f1(&mut harness);
    assert!(has_keyboard(&harness, "scale"));
}

/// The pointer on a line of `Project`, a tile or a function of `Palette`, and a panel.
#[test]
fn f1_is_on_what_the_pointer_is_on_in_a_panel() {
    let files = [("/p/main.lcf", MAIN), ("/p/psu/scale.lcf", SCALE)];
    let mut harness = on_files(&files, Prefs { help_folded: true, ..Prefs::default() });
    let explains = |harness: &mut Harness<'_, State>, at: egui::Pos2, about: &str, start: &str| {
        hover(harness, at);
        f1(harness);
        assert!(harness.query_by_label(&format!("Help {about}")).is_some() && help_starts(harness, start), "{about}: {:?}", texts(harness));
    };
    let of = |harness: &Harness<'_, State>, label: &str| harness.get_all_by_label(label).next().unwrap().rect().center();
    let at = of(&harness, "psu");
    explains(&mut harness, at, "psu", "A library of your project.");
    let at = of(&harness, "scale");
    explains(&mut harness, at, "psu.scale", "Multiplies a voltage");
    let at = of(&harness, "p");
    explains(&mut harness, at, "Project", "The functions and the types of your project");
    let at = of(&harness, "Shipped libraries");
    explains(&mut harness, at, "Shipped libraries", "A library that comes with LabCraft.");
    let at = of(&harness, "Errors only");
    explains(&mut harness, at, "Problems", "The errors, which keep");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"palette\", \"on\": true}");
    let at = of(&harness, "match");
    explains(&mut harness, at, "match", "Runs one of its arms");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"build\", \"on\": true}");
    let at = of(&harness, "What it will do:");
    explains(&mut harness, at, "Build", "Still to come.");
}

/// `Help` of the context menus: on the canvas, of a line of `Problems`, of a function of the project.
#[test]
fn help_of_a_context_menu_shows_the_help_of_what_it_is_on() {
    let folded = || Prefs { help_folded: true, ..Prefs::default() };
    let mut harness = on(folded());
    let (at, _) = canvas_element(&harness, "raw, scale");
    right_click(&mut harness, at);
    super::canvas_menus::choose(&mut harness, "Help F1");
    assert!(has_keyboard(&harness, "scale"));
    let line = harness.get_all_by_label("helper").next().unwrap().rect().center();
    right_click(&mut harness, line);
    super::project_menu::choose_entry(&mut harness, "Help F1");
    assert!(harness.query_by_label("Help helper").is_some(), "{:?}", texts(&harness));
    let mut harness = on_two_problems(folded());
    let line = problem(&harness, "LC2101");
    right_click(&mut harness, line);
    super::project_menu::choose_entry(&mut harness, "Help F1");
    assert!(has_keyboard(&harness, "LC2101"));
}

/// The line of a terminal low in a long help comes into view, the first time that this help shows too, and again after another
/// selection; each value of an input that takes several marks its line.
#[test]
fn the_line_of_a_terminal_comes_into_view() {
    let inputs: Vec<String> = (1..=14).map(|at| format!("input_{at}: f64 = 0.0")).collect();
    let many = format!("labcraft 1\n\nfn many({}) -> (last: f64) {{\n    last = input_1\n}}\n", inputs.join(", "));
    let main = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (y: f64, t: string) {\n    y = many(x)\n    t = string.concat(\"a\", \"b\")\n}\n";
    let mut harness = on_files(&[("/p/main.lcf", main), ("/p/many.lcf", &many)], Prefs::default());
    let visible = |harness: &Harness<'_, State>| {
        // The status bar is under 756, in a window of 800.
        let (top, bottom) = (header(harness).bottom(), 756.0);
        let labels = harness.query_all_by_role(Role::Label).filter(|node| node.accesskit_node().toggled().is_some());
        labels.map(|node| node.rect()).any(|rect| rect.top() >= top && rect.bottom() <= bottom)
    };
    for _ in 0..2 {
        let at = super::dialogs::port_at(&harness, ("y", "y, many"), ("y", false));
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 40);
        assert_eq!(marked(&harness), ["last"]);
        shot(&mut harness, "help-terminal-low");
        assert!(visible(&harness), "the line is out of view");
        let at = super::dialogs::port_at(&harness, ("t", "t, string.concat"), ("t.parts.1", true));
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 40);
        assert_eq!(marked(&harness), ["parts"], "{:?}", texts(&harness));
    }
}

/// The views `Text`, `Block` and `Panel`, and a type, with nothing selected.
#[test]
fn each_view_has_its_help() {
    let mut harness = on_files(
        &[("/p/main.lcf", MAIN), ("/p/scale.lcf", SCALE), ("/p/Setup.lct", "labcraft 1\n\ntype Setup = struct { gain: f64 }\n")],
        Prefs::default(),
    );
    for (view, start) in [("text", "The file of the function"), ("block", "The block that a call"), ("panel", "What the person who runs")] {
        harness.state().host.send("view.set_view", json!({ "function": "main", "view": view })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        assert!(help_starts(&harness, start), "{view}: {:?}", texts(&harness));
    }
    harness.state().host.send("view.show_file", json!({ "file": "Setup.lct" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert!(help_starts(&harness, "What a type of the project is made of"), "{:?}", texts(&harness));
}

/// A click on a problem opens its function, also one in a folder, and not another function of its name. A problem of the mask of a
/// library is in its manifest, and names the first function that has it (spec 11.4).
#[test]
fn a_click_on_a_problem_opens_its_function_in_a_folder() {
    let of = |value: &str| format!("labcraft 1\n\nuse core\n\nfn limits(x: f64) -> (y: f64) {{\n    y = core.add({value}, 1.0)\n}}\n");
    let (sound, broken) = (of("x"), of("low"));
    let root = ("/p/limits.lcf", sound.as_str());
    let mask = "[mask]\noutline = '''\npath (0, 0) (w, zz) (w, h) (0, h)\n'''\n";
    let of_mask = [("/p/psu/labcraft.toml", mask), ("/p/psu/limits.lcf", sound.as_str())];
    let of_body = [("/p/psu/limits.lcf", broken.as_str())];
    let shown = |files: &[(&str, &str)], said: &str| {
        let mut harness = on_files(files, Prefs::default());
        let at = problem(&harness, said);
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 5);
        harness.state().host.snapshot().view.main.function.clone().unwrap_or_default()
    };
    let opened = [(&of_body[..], "unknown value `low`"), (&of_mask[..], "LC5017")]
        .map(|(files, said)| (said, shown(files, said), shown(&[&[root][..], files].concat(), said)));
    let limits = || "psu.limits".to_owned();
    assert_eq!(opened, [("unknown value `low`", limits(), limits()), ("LC5017", limits(), limits())]);
}
