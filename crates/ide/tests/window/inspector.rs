//! The `Inspector` (ide.md 4): its sections, that nothing of it passes its edge, and the command of each choice. Each text
//! expected is written by hand from spec 11: an entry of `layout` for what is fixed, none for what is not.

use super::*;
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::areas::Zones;

const MAIN: &str = "labcraft 1\n\nuse core\n\n/// Checks one channel of the supply.\nfn main(\n    /// The voltage read by the meter.\n    volts: f64[V],\n    gain: f64 = 2.0,\n) -> (out: f64[V]) {\n    raw = scale(volts, gain)\n    out = scale(raw, 1.5)\n}\n";
const SCALE: &str = "labcraft 1\n\nuse core\n\n/// Multiplies a voltage by a gain, and keeps its unit.\nfn scale(volts: f64[V], gain: f64) -> (scaled: f64[V]) {\n    scaled = core.mul(volts, gain)\n}\n";

fn path() -> &'static str {
    "/p/main.lcf"
}

fn on(text: &str, prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text), ("/p/scale.lcf", SCALE)]), prefs);
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// Selects in the session, as a click on the canvas does, and lets the watcher of the folder say what changed.
fn select(harness: &mut Harness<'_, State>, what: Value) {
    let mut params = json!({ "function": "main" });
    params.as_object_mut().unwrap().extend(what.as_object().unwrap().clone());
    harness.state().host.send("view.select", params).take().unwrap().unwrap();
    checked_again(harness);
}

fn checked_again(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 4);
}

fn button(harness: &Harness<'_, State>, label: &str) -> Option<bool> {
    let node = with_role(harness, label, egui::accesskit::Role::Button)?;
    Some(node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
}

/// The option lit of the field "Position".
pub fn position(harness: &Harness<'_, State>) -> Option<&'static str> {
    let on = ["Automatic", "Fixed"].map(|option| (option, button(harness, option).expect("the field Position")));
    on.into_iter().find_map(|(option, on)| on.then_some(option))
}

fn press(harness: &mut Harness<'_, State>, label: &str) {
    click_role(harness, label, egui::accesskit::Role::Button);
    checked_again(harness);
}

/// Chooses `view` in the list of the field "View".
fn choose_view(harness: &mut Harness<'_, State>, view: &str) {
    let list = harness.query_all_by_role(egui::accesskit::Role::ComboBox).map(|node| node.rect()).find(|rect| rect.left() > 900.0);
    click_at(harness, list.expect("the field View").center(), Modifiers::NONE);
    steps(harness, 2);
    press(harness, view);
}

/// The names of the nodes fixed, in alphabetical order.
fn fixed(harness: &Harness<'_, State>) -> Vec<String> {
    let text = text_of(harness, path());
    let entries = text.lines().filter_map(|line| line.trim().strip_prefix("node ")?.split_once(" at "));
    entries.map(|(name, _)| name.to_owned()).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// `Fixed` writes the entry of the node where it is drawn, `Automatic` takes it away and gives the file back; the view is
/// taken from its list.
#[test]
fn the_position_and_the_view_of_a_node_are_choices() {
    let mut harness = on(MAIN, Prefs::default());
    select(&mut harness, json!({ "nodes": ["raw"] }));
    assert_eq!(position(&harness), Some("Automatic"));
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let raw = drawing.placed.iter().position(|placed| placed.name == "raw").unwrap();
    let (x, y) = drawing.in_frame(raw).unwrap();
    let (x, y) = ((x + 50).div_euclid(100), (y + 50).div_euclid(100));
    press(&mut harness, "Fixed");
    assert_eq!(text_of(&harness, path()), format!("{MAIN}\nlayout {{\n    node raw at ({x}, {y})\n}}\n"));
    assert_eq!(position(&harness), Some("Fixed"));
    press(&mut harness, "Automatic");
    assert_eq!(text_of(&harness, path()), MAIN);
    choose_view(&mut harness, "Compact");
    assert_eq!(text_of(&harness, path()), format!("{MAIN}\nlayout {{\n    node raw view compact\n}}\n"));
    choose_view(&mut harness, "Default");
    assert_eq!(text_of(&harness, path()), MAIN);
}

/// Two nodes, one fixed and the other not: neither option is lit, and a click on either is for both, one step.
#[test]
fn the_position_of_several_nodes_is_one_choice_and_one_step() {
    let one = format!("{MAIN}\nlayout {{\n    node raw at (200, 80)\n}}\n");
    let mut harness = on(&one, Prefs::default());
    select(&mut harness, json!({ "nodes": ["raw", "out"] }));
    assert!(harness.query_by_label("2 nodes").is_some());
    assert_eq!(position(&harness), None);
    press(&mut harness, "Fixed");
    assert_eq!(fixed(&harness), ["out", "raw"]);
    assert!(text_of(&harness, path()).contains("    node raw at (200, 80)\n"), "the one fixed stays where it is");
    assert_eq!(position(&harness), Some("Fixed"));
    undo(&mut harness);
    checked_again(&mut harness);
    assert_eq!(text_of(&harness, path()), one);
    press(&mut harness, "Automatic");
    assert_eq!(text_of(&harness, path()), MAIN);
    press(&mut harness, "Fixed");
    assert_eq!(fixed(&harness), ["out", "raw"]);
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), MAIN, "both in one step");
}

/// A terminal of the frame: fixed where it is, given back, and removed by the button at the bottom.
#[test]
fn the_position_of_a_terminal_is_a_choice_and_it_is_removed_at_the_bottom() {
    let text = MAIN.replace("    raw = scale(volts, gain)\n", "    raw = scale(volts, 3.0)\n");
    let mut harness = on(&text, Prefs { help_folded: true, ..Prefs::default() });
    select(&mut harness, json!({ "terminals": ["input gain"] }));
    assert!(harness.query_by_label("input of the function").is_some());
    assert_eq!(position(&harness), Some("Automatic"));
    press(&mut harness, "Fixed");
    assert!(text_of(&harness, path()).contains("\nlayout {\n    input gain at "), "{}", text_of(&harness, path()));
    assert_eq!(position(&harness), Some("Fixed"));
    press(&mut harness, "Automatic");
    assert_eq!(text_of(&harness, path()), text);
    press(&mut harness, "Remove this input");
    assert_eq!(text_of(&harness, path()), text.replace("    gain: f64 = 2.0,\n", ""));
}

/// An element of the panel has the same choice: `Automatic` takes its entry away (`panel.free`), `Fixed` writes it where the
/// element is, (0, 56) under `x` as spec 11.5 places it.
#[test]
fn the_position_of_an_element_is_a_choice() {
    let mut harness = panel_shown();
    let y = element_rect(&harness, "y");
    click(&mut harness, y.center());
    assert_eq!(position(&harness), Some("Automatic"));
    press(&mut harness, "Fixed");
    assert!(text_of(&harness, "/p/panelled.lcf").contains("    element y at (0, 56)\n"), "{}", text_of(&harness, "/p/panelled.lcf"));
    assert_eq!(position(&harness), Some("Fixed"));
    press(&mut harness, "Automatic");
    assert!(!text_of(&harness, "/p/panelled.lcf").contains("element y at"), "{}", text_of(&harness, "/p/panelled.lcf"));
}

/// A click on `Fixed` that leaves the field where a description, or a name, is typed: the two are written, the name last, since
/// it changes what the other command names.
#[test]
fn a_click_that_leaves_a_text_typed_writes_the_two() {
    let mut harness = on(MAIN, Prefs::default());
    select(&mut harness, json!({ "terminals": ["input gain"] }));
    let types = |harness: &mut Harness<'_, State>, field: &str, text: &str| {
        let at = with_role(harness, field, field_role(field)).expect("the field").rect().center();
        click_at(harness, at, Modifiers::NONE);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.event(egui::Event::Text(text.to_owned()));
        steps(harness, 2);
    };
    types(&mut harness, "Description", "How much.");
    press(&mut harness, "Fixed");
    let text = text_of(&harness, path());
    assert!(text.contains("    /// How much.\n    gain: f64 = 2.0,\n") && text.contains("\n    input gain at "), "{text}");
    press(&mut harness, "Automatic");
    types(&mut harness, "Name", "factor");
    press(&mut harness, "Fixed");
    let text = text_of(&harness, path());
    assert!(text.contains("    factor: f64 = 2.0,\n") && text.contains("\n    input factor at "), "{text}");
}

/// A text field of an element, its `default`, takes a path pasted without the quotes that "Copy as path" puts around it, and
/// another text between quotes as it is (#1353).
#[test]
fn a_path_pasted_in_a_text_of_an_element_loses_its_quotes() {
    let text = "labcraft 1\n\nfn main() -> () {}\n\npanel {\n    control log: text_box(default: \"a\")\n}\n";
    for (pasted, written) in
        [(r#""C:\new\test.txt""#, r#""C:\\new\\test.txt""#), (r#""Voltage""#, r#""\"Voltage\"""#), (r"C:\new\a.txt", r#""C:\\new\\a.txt""#)]
    {
        let mut harness = on(text, Prefs::default());
        beside_its_panel(&mut harness);
        select(&mut harness, json!({ "elements": ["log"] }));
        let at = field_named(&harness, "default");
        click_at(&mut harness, at, Modifiers::NONE);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 1);
        harness.event(egui::Event::Paste(pasted.to_owned()));
        steps(&mut harness, 2);
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), text.replace("\"a\"", written), "{pasted}");
    }
}

/// An array of texts as a default: a path pasted over one of them, its quotes included, is a text again (#1353). One undo in the
/// field gives back what was typed just before the paste.
#[test]
fn a_path_pasted_in_a_default_that_is_an_array_is_a_text() {
    let main = "labcraft 1\n\nfn main(logs: [string] = [\"a\", \"b\"]) -> (out: [string]) {\n    out = logs\n}\n";
    let mut harness = on(main, Prefs::default());
    select(&mut harness, json!({ "terminals": ["input logs"] }));
    let at = field_named(&harness, "Default");
    click_at(&mut harness, at, Modifiers::NONE);
    harness.key_press(Key::End);
    harness.key_press(Key::ArrowLeft);
    for _ in 0..3 {
        harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    }
    harness.event(egui::Event::Text("\"c\", ".to_owned()));
    steps(&mut harness, 1);
    harness.event(egui::Event::Paste(r#""C:\new""#.to_owned()));
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 1);
    harness.event(egui::Event::Paste(r"C:\new".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), main.replace("\"b\"", r#""c", "C:\\new""#));
}

/// The field `Default` of an input of the function, and the `default` of the control that shows it, hold a value of the
/// language: a path pasted over all of it, or in an empty field, is a text with its quotes; between the quotes of the
/// field, it is only escaped; another value is pasted as it is (#1353).
#[test]
fn a_path_pasted_in_the_default_of_an_input_is_a_text() {
    let main =
        "labcraft 1\n\nfn main(log: string = \"a\", other: string) -> (out: string) {\n    out = log\n}\n\npanel {\n    control log: text_box\n}\n";
    let written = r#""C:\\new\\test.txt""#;
    let all = [(Key::A, Modifiers::COMMAND)];
    // From the end, over the whole text; and after the first quote, over the one character between the two.
    let between = [(Key::Home, Modifiers::NONE), (Key::ArrowRight, Modifiers::NONE), (Key::ArrowRight, Modifiers::SHIFT)];
    let log = |value: &str| main.replace("\"a\"", value);
    let input = |name: &str| json!({ "terminals": [format!("input {name}")] });
    let control = json!({ "elements": ["log"] });
    for (what, field, keys, pasted, expected) in [
        (input("log"), "Default", &all[..], r#""C:\new\test.txt""#, log(written)),
        (input("log"), "Default", &all[..], r"C:\new\test.txt", log(written)),
        (input("log"), "Default", &between[..], r"C:\new\test.txt", log(written)),
        (input("log"), "Default", &all[..], r#""b\n""#, log(r#""b\n""#)),
        (input("other"), "Default", &[][..], r"C:\new\test.txt", main.replace("other: string", &format!("other: string = {written}"))),
        (control, "default", &all[..], r"C:\new\test.txt", log(written)),
    ] {
        let mut harness = on(main, Prefs::default());
        beside_its_panel(&mut harness);
        select(&mut harness, what);
        let at = field_named(&harness, field);
        click_at(&mut harness, at, Modifiers::NONE);
        for (key, modifiers) in keys {
            harness.key_press_modifiers(*modifiers, *key);
        }
        steps(&mut harness, 1);
        harness.event(egui::Event::Paste(pasted.to_owned()));
        steps(&mut harness, 2);
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, path()), expected, "{pasted} in {field}");
    }
}

/// Shows the view `Panel` of the function beside its diagram.
fn beside_its_panel(harness: &mut Harness<'_, State>) {
    let view = json!({ "function": "main", "view": "panel", "split": "diagram" });
    harness.state().host.send("view.set_view", view).take().unwrap().unwrap();
    steps(harness, 6);
}

/// The middle of the text field `named` of the inspector.
fn field_named(harness: &Harness<'_, State>, named: &str) -> egui::Pos2 {
    with_role(harness, named, egui::accesskit::Role::TextInput).expect("the field").rect().center()
}

/// A value or a terminal of the frame renamed stays selected by its new name, on the canvas (F2) as in the field "Name", and the
/// `Inspector` shows it with its type (ide.md 4, #1161). A text typed in the next field before the answer is written too.
#[test]
fn what_is_renamed_stays_selected_by_its_new_name() {
    let names = |harness: &Harness<'_, State>| {
        let selection = selection(harness);
        [selection.nodes, selection.terminals].concat()
    };
    let cases = [("terminals", "output out", "output power"), ("terminals", "input gain", "input power"), ("nodes", "raw", "power")];
    for (kind, before, after) in cases {
        for on_canvas in [true, false] {
            let mut harness = on(MAIN, Prefs::default());
            select(&mut harness, json!({ kind: [before] }));
            if on_canvas {
                harness.state_mut().ide.shown_canvas("main").unwrap().0.edit_name();
                steps(&mut harness, 3);
            } else {
                let name = with_role(&harness, "Name", field_role("Name")).expect("the field Name").rect().center();
                click_at(&mut harness, name, Modifiers::NONE);
                harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
            }
            harness.event(egui::Event::Text("power".to_owned()));
            steps(&mut harness, 1);
            harness.key_press(Key::Enter);
            steps(&mut harness, 3);
            checked_again(&mut harness);
            let case = format!("{before}, on the canvas: {on_canvas}");
            assert!(text_of(&harness, path()).contains("power"), "{case}");
            assert_eq!(names(&harness), [after], "{case}");
            let field = with_role(&harness, "Name", field_role("Name")).and_then(|node| node.accesskit_node().value());
            assert_eq!(field.as_deref(), Some("power"), "{case}");
            assert!(harness.query_by_label("Type: choose").is_none(), "its type is known, {case}");
        }
    }
}

/// A node whose name several arms of a `match` share is named by its line (`@N`); renaming it in the `Inspector` or on the
/// canvas keeps that arm's node selected with its new name (ide.md 4, #1299).
#[test]
fn renaming_a_node_shared_across_arms_keeps_the_selection() {
    const ARMS: &str = "\
labcraft 1

use core

fn main(mode: i32, flag: bool) -> (out: i32) {
    out = match mode {
        0 => {
            s = core.select(flag, 1, 2)
            yield s
        }
        1 => {
            s = core.select(flag, 3, 4)
            yield s
        }
        _ => {
            s = core.select(flag, 5, 6)
            yield s
        }
    }
}
";
    for on_canvas in [false, true] {
        let mut harness = on(ARMS, Prefs::default());
        // Show the second arm (`1`), where `s` sits on line 12 (`@12`).
        let structure = {
            let view = harness.state().host.session.borrow().view().clone();
            let drawing = view.main.drawing.as_ref().unwrap();
            drawing.placed[drawing.tabs[0].structure].key.clone()
        };
        harness.state().host.send("view.set_state", json!({ "function": "main", "state": { "arms": { structure: 1 } } })).take().unwrap().unwrap();
        steps(&mut harness, 4);
        select(&mut harness, json!({ "nodes": ["@12"] }));
        if on_canvas {
            harness.state_mut().ide.shown_canvas("main").unwrap().0.edit_name();
            steps(&mut harness, 3);
        } else {
            let name = with_role(&harness, "Name", field_role("Name")).expect("the field Name").rect().center();
            click_at(&mut harness, name, Modifiers::NONE);
            harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        }
        harness.event(egui::Event::Text("zed".to_owned()));
        steps(&mut harness, 1);
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        checked_again(&mut harness);
        steps(&mut harness, 3);
        let case = format!("shared arm node, on the canvas: {on_canvas}");
        assert!(text_of(&harness, path()).contains("zed = core.select(flag, 3, 4)"), "{case}");
        assert_eq!(selection(&harness).nodes, ["@12"], "{case}");
        let field = with_role(&harness, "Name", field_role("Name")).and_then(|node| node.accesskit_node().value());
        assert_eq!(field.as_deref(), Some("zed"), "{case}");
    }
}

/// A node that leaves the drawing is selected no more, so the `Inspector` shows the function (ide.md 4, #1271): deleted with the key, its
/// insertion undone, or taken out of the file by another program. Of two nodes, the one that stays is shown.
#[test]
fn a_node_that_is_gone_leaves_the_function_in_the_inspector() {
    const POWER: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64[V] = 5 V, i: f64[A] = 3 A) -> (p: f64[W]) {\n    p = core.mul(x, i)\n}\n";
    const TWO: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    y = core.neg(x)\n}\n";
    let of_function = |harness: &Harness<'_, State>| with_role(harness, "Add input", field_role("Add input")).is_some();
    let nodes = |harness: &Harness<'_, State>| -> Vec<String> {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        drawing.placed.iter().map(|placed| placed.name.clone()).collect()
    };

    let mut harness = on(POWER, Prefs::default());
    let (node, _) = canvas_element(&harness, "p, core.mul");
    click_at(&mut harness, node, Modifiers::NONE);
    checked_again(&mut harness);
    assert!(!of_function(&harness), "the node is shown");
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    checked_again(&mut harness);
    assert_eq!(nodes(&harness), [""; 0]);
    assert!(of_function(&harness), "after Delete");

    let mut harness = on(POWER, Prefs::default());
    harness.state().host.send("node.add", json!({ "file": "main.lcf", "call": "core.abs" })).take().unwrap().unwrap();
    checked_again(&mut harness);
    let added = nodes(&harness).into_iter().find(|name| name != "p").expect("the node added");
    select(&mut harness, json!({ "nodes": [added] }));
    assert!(!of_function(&harness), "the node added is shown");
    harness.state().host.send("history.undo", json!({})).take().unwrap().unwrap();
    checked_again(&mut harness);
    assert_eq!(nodes(&harness), ["p"]);
    assert!(of_function(&harness), "after the undo");

    let mut harness = on(TWO, Prefs::default());
    select(&mut harness, json!({ "nodes": ["a", "y"] }));
    assert!(harness.query_by_label("2 nodes").is_some());
    harness.state().host.memory.put(path(), TWO.replace("    a = core.neg(x)\n", ""));
    checked_again(&mut harness);
    assert_eq!(nodes(&harness), ["y"]);
    assert!(harness.query_by_label("2 nodes").is_none() && !of_function(&harness), "`y` alone is shown");
    assert_eq!(position(&harness), Some("Automatic"));
    harness.state().host.memory.put(path(), TWO.replace("    a = core.neg(x)\n    y = core.neg(x)\n", "    y = x\n"));
    checked_again(&mut harness);
    assert_eq!(nodes(&harness), [""; 0]);
    assert!(of_function(&harness), "after a change of the file");
}

/// The answer of a rename can come while the next field holds a text: that text stays, and is written on the new name.
#[test]
fn a_text_typed_after_the_name_of_a_terminal_is_written_on_its_new_name() {
    let mut harness = on(MAIN, Prefs::default());
    select(&mut harness, json!({ "terminals": ["input gain"] }));
    let types = |harness: &mut Harness<'_, State>, field: &str, text: &str| {
        let at = with_role(harness, field, field_role(field)).expect("the field").rect().center();
        click_at(harness, at, Modifiers::NONE);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.event(egui::Event::Text(text.to_owned()));
        steps(harness, 2);
    };
    types(&mut harness, "Name", "factor");
    *harness.state().host.hold.borrow_mut() = Some("signature.rename");
    types(&mut harness, "Default", "3.0");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    checked_again(&mut harness);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    assert!(text_of(&harness, path()).contains("    factor: f64 = 3.0,\n"), "{}", text_of(&harness, path()));
}

fn field_role(field: &str) -> egui::accesskit::Role {
    if field == "Description" { egui::accesskit::Role::MultilineTextInput } else { egui::accesskit::Role::TextInput }
}

/// Two nodes that commands name by their line, on lines 6 and 7: `Fixed` gives each the label of what it calls (N-14), and
/// they stay selected by it. The view that they do not share shows none of the list.
#[test]
fn nodes_with_no_name_stay_selected_once_fixed() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> () {\n    _ = core.add(x, 1.0)\n    _ = core.mul(x, 2.0)\n}\n";
    let mut harness = on(text, Prefs::default());
    select(&mut harness, json!({ "nodes": ["@6", "@7"] }));
    assert!(harness.query_by_label("2 nodes").is_some());
    press(&mut harness, "Fixed");
    assert_eq!(fixed(&harness), ["#add", "#mul"]);
    let selected = harness.state().host.session.borrow().view().main.selection.nodes.clone();
    assert_eq!(selected, ["#add", "#mul"]);
    assert_eq!(position(&harness), Some("Fixed"));
    let view = |harness: &Harness<'_, State>| {
        let mut lists = harness.query_all_by_role(egui::accesskit::Role::ComboBox).filter(|node| node.rect().left() > 900.0);
        lists.next().and_then(|node| node.accesskit_node().value())
    };
    assert_eq!(view(&harness).as_deref(), Some("Default"));
    select(&mut harness, json!({ "nodes": ["#add"] }));
    choose_view(&mut harness, "Compact");
    select(&mut harness, json!({ "nodes": ["#add", "#mul"] }));
    assert_eq!(view(&harness).unwrap_or_default(), "");
}

/// A function that no longer draws keeps its last drawing, which is not the file: `Fixed` writes nothing of it, for one node, for
/// several and for a terminal, and the window says why (ide.md 3).
#[test]
fn nothing_is_fixed_from_a_drawing_kept() {
    for selected in [json!({ "nodes": ["raw"] }), json!({ "nodes": ["raw", "out"] }), json!({ "terminals": ["input gain"] })] {
        let mut harness = on(MAIN, Prefs::default());
        select(&mut harness, selected.clone());
        let broken = MAIN.replace("scale(raw, 1.5)", "scale(nowhere, 1.5)");
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": broken })).unwrap();
        checked_again(&mut harness);
        assert!(harness.state().host.session.borrow().view().main.kept);
        press(&mut harness, "Fixed");
        assert_eq!(text_of(&harness, path()), broken, "{selected}");
        let why = "This function does not draw now: its drawing is not the file, see Problems";
        assert!(harness.query_by_label(why).is_some(), "{selected}");
    }
}

/// The sections come in the order of ide.md 4, and one folded for a node stays folded for the next thing selected, and in what
/// the window keeps; also in a function of a shipped library, whose fields do not edit.
#[test]
fn a_section_folded_stays_folded_whatever_is_selected() {
    let mut harness = on(MAIN, Prefs::default());
    let titles = |harness: &Harness<'_, State>| -> Vec<&'static str> {
        let all = ["Documentation", "Description", "Last run", "Terminals", "Placement", "Drawing"];
        let top = |title: &str| {
            let mut found = harness.query_all_by_label(title).filter(|node| node.rect().left() > 900.0);
            found.find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button).map(|node| node.rect().top())
        };
        let mut shown: Vec<(f32, &str)> = all.into_iter().filter_map(|title| Some((top(title)?, title))).collect();
        shown.sort_by(|one, other| one.0.total_cmp(&other.0));
        shown.into_iter().map(|(_, title)| title).collect()
    };
    assert_eq!(titles(&harness), ["Documentation", "Terminals", "Drawing"]);
    select(&mut harness, json!({ "nodes": ["raw"] }));
    // The documentation of the function called is in the help.
    assert_eq!(titles(&harness), ["Placement"]);
    assert!(button(&harness, "Fixed").is_some());
    press(&mut harness, "Placement");
    assert!(button(&harness, "Fixed").is_none());
    select(&mut harness, json!({ "terminals": ["input volts"] }));
    assert_eq!(titles(&harness), ["Description", "Placement"]);
    assert!(button(&harness, "Fixed").is_none(), "for an input too");
    let kept = harness.state().ide.prefs();
    assert_eq!(kept.folded_sections.iter().collect::<Vec<_>>(), ["Placement"]);
    let mut again = on(MAIN, kept);
    select(&mut again, json!({ "nodes": ["out"] }));
    assert!(button(&again, "Fixed").is_none(), "in the next session");
    press(&mut again, "Placement");
    assert!(button(&again, "Fixed").is_some());

    let mut shipped = harness_shipped();
    fold_help(&mut shipped);
    assert!(shipped.query_by_label("Frame").is_some());
    press(&mut shipped, "Drawing");
    assert!(shipped.query_by_label("Frame").is_none());
}

/// The panel `Run`, the inspector and the tooltip of a wire write a value alike (#1272): quotes say that it is a `string`.
#[test]
fn a_value_of_the_last_run_is_written_as_the_panel_run_writes_it() {
    let text = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64[V] = 5 V, i: f64[A] = 3 A) -> (p: f64[W], said: string) {\n    p = core.mul(x, i)\n    said = string.concat(\"5 V\", \" 3 A\")\n}\n";
    written_as_the_panel_run(&[(path(), text)], ("p", "p, core.mul"), &[("p", "f64[W]", "15.0 W"), ("said", "string", "\"5 V 3 A\"")]);
}

/// The same for an array and a struct (#1350): only the `string` has quotes, though it reads as a number.
#[test]
fn an_array_and_a_struct_of_the_last_run_are_written_as_the_panel_run_writes_them() {
    let text = "labcraft 1\n\nuse core\n\nfn main(v: f64[V] = 5 V, name: string = \"15.0 W\") -> (list: [f64[V]], one: Reading) {\n    w = core.add(v, 1 V)\n    list = [v, w]\n    one = Reading { name: name, volt: v }\n}\n";
    let reading = "labcraft 1\n\ntype Reading = struct {\n    name: string,\n    volt: f64[V],\n}\n";
    let values = [("list", "[f64[V]]", "[5.0 V, 6.0 V]"), ("one", "Reading", "Reading { name: \"15.0 W\", volt: 5.0 V }")];
    written_as_the_panel_run(&[(path(), text), ("/p/Reading.lct", reading)], ("w", "w, core.add"), &values);
}

/// Runs the `main` of `files`, then reads each of `values`, its name, its type and its text, in the panel `Run`, in the inspector
/// and in the tooltip of its wire. `node` is a node of `main`, by its name and as a reader of the screen says it.
fn written_as_the_panel_run(files: &[(&str, &str)], (node, label): (&str, &str), values: &[(&str, &str, &str)]) {
    let mut harness = harness_with(fake_with(files), simulated(prefs_with(labcraft_engine::settings::RECORD_VALUES, json!(true))));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.state().host.session.borrow_mut().keep_texts();
    click_role(&mut harness, "Run", egui::accesskit::Role::Tab);
    harness.key_press(Key::F5);
    for _ in 0..200 {
        steps(&mut harness, 2);
        if harness.query_by_label_contains("Ended").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let to_screen = screen_of(&harness, node, label);
    for &(value, ty, written) in values {
        assert!(harness.query_all_by_label_contains(&format!("{value} = {written}")).next().is_some(), "the panel Run");
        let wire = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.value == value).unwrap();
        select(&mut harness, json!({ "wires": [wire.named.first().unwrap()] }));
        let inspected = harness.query_all_by_label(written).any(|node| node.rect().left() > 900.0);
        assert!(inspected, "the inspector writes {written}");
        let points = &wire.readers.first().unwrap().1;
        let [.., (from_x, from_y), (to_x, to_y)] = points.as_slice() else { panic!("a wire with no segment") };
        // Near its start, out of reach of the terminal at its end, whose tooltip has no value.
        let at = egui::pos2((from_x * 4 + to_x) as f32, (from_y * 4 + to_y) as f32) / 500.0;
        hover(&mut harness, to_screen(at), Modifiers::NONE);
        steps(&mut harness, 60);
        let shown = harness.query_all_by_label_contains(written).filter(|node| node.rect().left() < 900.0);
        let shown: Vec<String> = shown.filter_map(|node| messages::said_by(&node)).collect();
        assert!(shown.contains(&format!("{value}: {ty}\n{written}")), "the tooltip writes {written}: {shown:?}");
    }
}

/// The field of a type in the section `Terminals`, `named` as a reader of the screen says it.
fn choose_type(harness: &mut Harness<'_, State>, named: &str, ty: &str) {
    press(harness, named);
    type_then_enter(harness, ty);
    checked_again(harness);
}

/// With nothing selected, the type of an input, then of an output, is chosen in the section `Terminals`, each one step (#1092).
/// The texts are written by hand from spec 4: the type after the name, the default and the comments as they were.
#[test]
fn the_types_of_the_terminals_are_chosen_with_nothing_selected() {
    let mut harness = on(MAIN, Prefs { help_folded: true, ..Prefs::default() });
    let cases = [
        ("input gain: f64", "input gain: f32", MAIN.replace("    gain: f64 = 2.0", "    gain: f32 = 2.0")),
        ("input volts: f64[V]", "input volts: bool", MAIN.replace("    volts: f64[V],", "    volts: bool,")),
        ("output out: f64[V]", "output out: bool", MAIN.replace("(out: f64[V])", "(out: bool)")),
    ];
    for (before, after, written) in cases {
        let ty = after.split_once(": ").unwrap().1;
        choose_type(&mut harness, before, ty);
        assert_eq!(text_of(&harness, path()), written, "{after}");
        assert!(button(&harness, after).is_some(), "the field shows {after}");
        assert!(selection(&harness).terminals.is_empty(), "nothing is selected, {after}");
        undo(&mut harness);
        checked_again(&mut harness);
        assert_eq!(text_of(&harness, path()), MAIN, "{after}, undone");
    }
}

/// An element parameter keeps `element` (spec 10.1), and a function of a shipped library shows its types and opens no list.
#[test]
fn the_type_of_an_element_keeps_element_and_that_of_a_shipped_function_does_not_edit() {
    let text = "labcraft 1\n\nuse ui\n\nfn main(stop: element bool) -> () {\n    halt = ui.get(stop)\n}\n";
    let mut harness = on(text, Prefs { help_folded: true, ..Prefs::default() });
    choose_type(&mut harness, "input stop: element bool", "f64");
    assert_eq!(text_of(&harness, path()), text.replace("element bool", "element f64"));

    let mut shipped = harness_shipped();
    fold_help(&mut shipped);
    press(&mut shipped, "input x: f64");
    assert!(shipped.query_by_label_contains("A new type for").is_none(), "no list of types");
}

fn harness_shipped() -> Harness<'static, State> {
    let mut harness = harness(fake_shipped(&[]));
    harness.state().host.send("view.show_function", json!({ "function": "tool.probe" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// A name and a signature much longer than the panel, at its default width and at the least that the dock gives it: no element
/// of the tree of AccessKit in the panel ends after its edge, whatever is selected.
#[test]
fn nothing_of_the_inspector_passes_its_edge() {
    let long = "the_voltage_read_by_the_meter_of_the_first_channel_of_the_supply";
    let text = MAIN.replace("raw", long).replace("volts", &format!("{long}_in"));
    let text = format!("{text}\nlayout {{\n    node {long} at (200, 80)\n}}\n");
    let mut widths = Vec::new();
    for width in [280.0, 1.0] {
        let mut zones = Zones::default();
        zones.right.size = width;
        let prefs = Prefs { layout: Some(craft_behavior::dock::Workspace::new(zones.layout())), ..Prefs::default() };
        let mut harness = on(&text, prefs);
        // The bar of icons at the right edge of the window, 1,280 points wide.
        let icons = harness.query_all_by_role(egui::accesskit::Role::Button).map(|node| node.rect());
        let bar = icons.filter(|rect| rect.left() > 1200.0 && rect.right() > 1250.0 && rect.width() < 45.0 && rect.top() > 60.0);
        let bar = bar.map(|rect| rect.left()).fold(f32::INFINITY, f32::min);
        assert!(bar.is_finite());
        for selected in [
            json!({}),
            json!({ "nodes": [long] }),
            json!({ "terminals": [format!("input {long}_in")] }),
            json!({ "wires": [format!("{long} -> out.volts")] }),
            json!({ "nodes": [long, "out"] }),
        ] {
            if selected != json!({}) {
                select(&mut harness, selected.clone());
            }
            // The title of a section goes from one edge to the other, and ends before the bar of icons.
            let title = if selected == json!({}) { "Drawing" } else { "Placement" };
            let edges = harness.get_by_label(title).rect().x_range();
            let inside = |rect: &egui::Rect| rect.left() >= edges.min - 1.0 && rect.top() > 60.0 && rect.bottom() < 770.0;
            // The text that a field scrolls is cut by the field.
            let drawn = harness.root().children_recursive().filter(|node| {
                let node = node.accesskit_node();
                node.bounding_box().is_some() && node.role() != egui::accesskit::Role::TextRun
            });
            let rects = drawn.map(|node| node.rect()).filter(inside);
            assert!(edges.max <= bar, "{selected}: the panel ends at {}, the bar starts at {bar}", edges.max);
            // The bar of icons is after the panel.
            let past: Vec<_> = rects.filter(|rect| rect.left() < edges.max && rect.right() > edges.max + 0.5).collect();
            assert!(past.is_empty(), "{selected} in {edges:?}: {past:?}");
            widths.push(edges.span());
        }
        shot(&mut harness, &format!("inspector-narrow-{width}"));
    }
    assert!(widths.iter().any(|width| *width < 200.0), "{widths:?}");
}
