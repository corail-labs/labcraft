//! "Add input" with a default (notation 2.6, #827), from the menu of a terminal of the frame to the file: the list of types
//! opens on the type of the default, chosen, and Enter takes it; a default that reads as no constant, or as a name of no
//! value, is written as a text, between quotes. Each signature expected is written by hand from the issue and spec 4
//! (`name: type = default`), and `check` must find no error in the function made.

use super::*;

/// A function with one input, whose terminal has the menu of the frame, and an enumeration of the project.
const BENCH: &str = "labcraft 1\n\nfn main(v: f64) -> () {\n}\n";
const MODE: &str = "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n";

fn bench(theme: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[("/p/main.lcf", BENCH), ("/p/Mode.lct", MODE)]), prefs_with("appearance.theme", json!(theme)));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// "Add input" of the menu of the terminal of `v`, `typed` in its field, then Enter: the list of types opens.
fn add_input(harness: &mut Harness<'_, State>, typed: &str) {
    type_input(harness, typed);
    harness.key_press(Key::Enter);
    steps(harness, 3);
}

/// The menu of the terminal of the input `name` of the function shown.
pub(super) fn input_menu(harness: &mut Harness<'_, State>, name: &str) {
    use egui_kittest::kittest::NodeT as _;
    let terminal = format!("input {name},");
    let at = harness
        .query_all_by_label_contains(&terminal)
        .find(|node| {
            let node = node.accesskit_node();
            node.role() == egui::accesskit::Role::ListBoxOption && node.label().is_some_and(|found| found.starts_with(&terminal))
        })
        .map(|node| node.rect().center())
        .expect("the terminal of the input on the canvas");
    click_with(harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    steps(harness, 2);
}

/// "Add input" of the menu of the terminal of `v`, and `typed` in its field.
fn type_input(harness: &mut Harness<'_, State>, typed: &str) {
    input_menu(harness, "v");
    menu_entry(harness, "Add input").click();
    steps(harness, 3);
    harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
    steps(harness, 2);
}

/// Ctrl+S on the name of a new input opens the list of types, as Enter does: the input is not written yet, so the status bar
/// does not answer (ide.md 2, #888).
#[test]
fn ctrl_s_on_a_new_input_opens_its_types_and_does_not_answer() {
    let mut harness = bench("light");
    type_input(&mut harness, "gain = 2.0");
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "its type is still to choose");
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "still, pressed again");
    assert_eq!(text_of(&harness, "/p/main.lcf"), BENCH);
    take(&mut harness);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("fn main(v: f64, gain: f64 = 2.0) -> ()"), "{text}");
}

/// Enter in the list of types: the row chosen, then the frames of the command and of its check.
fn take(harness: &mut Harness<'_, State>) {
    harness.key_press(Key::Enter);
    steps(harness, 3);
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 6);
}

/// The errors that `check` finds in `main.lcf` (the project of the window tests holds a broken file of its own).
pub(super) fn errors(harness: &Harness<'_, State>) -> Vec<String> {
    let report = harness.state().host.session.borrow_mut().execute("library.check", &json!({})).unwrap();
    let diagnostics = report["diagnostics"].as_array().cloned().unwrap_or_default();
    let in_main = |diagnostic: &&Value| diagnostic["severity"] == "error" && diagnostic["file"] == "main.lcf";
    diagnostics.iter().filter(in_main).map(ToString::to_string).collect()
}

/// #827, the inputs of the issue typed without quotes, and one of each type of "What to do": each opens the list on the
/// type of its default (its title names the input), Enter takes it, and `check` finds no error.
#[test]
fn add_input_takes_its_type_from_the_default_and_a_text_without_quotes() {
    let mut harness = bench("light");
    let inputs = [
        ("supply = ASRL3::INSTR", "supply: string = \"ASRL3::INSTR\""),
        ("limit = 0.5 A", "limit: f64[A] = 0.5 A"),
        ("period = 200 ms", "period: duration = 200 ms"),
        ("log = soak_bench.log", "log: string = \"soak_bench.log\""),
        ("trace = soak.log", "trace: string = \"soak.log\""),
        ("count = 3", "count: i32 = 3"),
        ("on = true", "on: bool = true"),
        ("mode = Mode.Fast", "mode: Mode = Mode.Fast"),
        ("name = \"bench 1\"", "name: string = \"bench 1\""),
    ];
    for (typed, written) in inputs {
        add_input(&mut harness, typed);
        let name = typed.split(' ').next().unwrap_or_default();
        assert!(harness.query_by_label_contains(&format!("The type of input {name}")).is_some(), "the list of types is open for `{typed}`");
        if name == "limit" || name == "mode" {
            shot(&mut harness, &format!("add-input-{name}"));
        }
        take(&mut harness);
        let text = text_of(&harness, "/p/main.lcf");
        assert!(text.contains(written), "`{typed}` writes `{written}`:\n{text}");
    }
    assert_eq!(errors(&harness), Vec::<String>::new());
}

/// Another row can still be chosen: ArrowDown, then Enter, takes the row after the type of the default, and the default
/// stays as typed (notation 2.6, #827).
#[test]
fn another_type_than_that_of_the_default_can_be_chosen() {
    let mut harness = bench("dark");
    add_input(&mut harness, "gain = 2");
    shot(&mut harness, "add-input-gain-dark");
    harness.key_press(Key::ArrowDown);
    steps(&mut harness, 2);
    take(&mut harness);
    let text = text_of(&harness, "/p/main.lcf");
    // The rows: `i32`, the type of `2`, then those of the language in their order, `f64` first.
    assert!(text.contains("gain: f64 = 2"), "{text}");
}

/// A default that opens like a number and does not read is a number mistyped, never a text (decision of the owner,
/// 2026-12-22): the list opens as without a default, the default stays as typed, `signature.add` refuses it, and the
/// notice says it is neither a number nor a text. Nothing is written.
#[test]
fn a_number_mistyped_is_refused_and_not_made_a_text() {
    let mut harness = bench("light");
    for typed in ["limit = 0,5 A", "step = 1.", "host = 192.168.1.5"] {
        add_input(&mut harness, typed);
        let name = typed.split(' ').next().unwrap_or_default();
        assert!(harness.query_by_label_contains(&format!("The type of input {name}")).is_some(), "the list of types is open for `{typed}`");
        take(&mut harness);
        assert_eq!(text_of(&harness, "/p/main.lcf"), BENCH, "`{typed}` is not written");
        let default = typed.split_once("= ").map(|(_, default)| default).unwrap_or_default();
        assert!(
            harness.query_by_label_contains(&format!("`{default}` is neither a number nor a text")).is_some(),
            "the notice says why `{typed}` is refused"
        );
    }
}

/// #1110: in `Inspector`, `Add input` says that it takes a default (`name, or name = 12 V`), typing `voltage = 12 V` opens
/// the list of types on `f64[V]`, Enter adds `voltage: f64[V] = 12 V`, and `Add output` keeps its hint.
#[test]
fn inspector_add_input_hint_says_it_takes_a_default() {
    use egui_kittest::kittest::NodeT as _;
    let mut harness = bench("light");
    let field = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, "Add input");
    assert_eq!(field.accesskit_node().placeholder(), Some("name, or name = 12 V"));
    let output = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, "Add output");
    assert_eq!(output.accesskit_node().placeholder(), Some("name, then Enter"));
    let at = field.rect().center();
    click_at(&mut harness, at, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("voltage = 12 V".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains("The type of input voltage").is_some(), "the list of types is open for `voltage = 12 V`");
    take(&mut harness);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("voltage: f64[V] = 12 V"), "{text}");
}

/// "Type…" on the input `v`, and `typed` in the search field of the list.
fn search_type(harness: &mut Harness<'_, State>, typed: &str) {
    input_menu(harness, "v");
    menu_entry(harness, "Type…").click();
    steps(harness, 3);
    harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
    steps(harness, 3);
}

/// #1420: what is typed is told from the types, and is not offered when only its case differs from one. The signatures are
/// written by hand from the issue.
#[test]
fn what_is_typed_is_told_from_the_types_of_the_list() {
    for theme in ["light", "dark"] {
        let files = [("/p/main.lcf", BENCH), ("/p/meas/raw/Mode.lct", MODE)];
        let mut harness = harness_with(fake_with(&files), prefs_with("appearance.theme", json!(theme)));
        harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        search_type(&mut harness, "mode");
        assert!(harness.query_by_label("meas.raw.Mode").is_some(), "the type is listed");
        assert!(harness.query_by_label_contains("as typed").is_none(), "`mode` is no type of its own");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        search_type(&mut harness, "mod");
        let (ty, typed) = (harness.get_by_label("meas.raw.Mode").rect(), harness.get_by_label("Write `mod` as typed").rect());
        assert!(typed.top() > ty.bottom() + 4.0, "under a separator: {ty:?} {typed:?}");
        shot(&mut harness, &format!("type-as-typed-{theme}"));
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        for written in ["[f64[V]]", "Nothing"] {
            search_type(&mut harness, written);
            assert!(harness.query_by_label(&format!("Write `{written}` as typed")).is_some(), "{written}");
            take(&mut harness);
            assert_eq!(text_of(&harness, "/p/main.lcf"), format!("labcraft 1\n\nfn main(v: {written}) -> () {{}}\n"));
            harness.state().host.session.borrow_mut().execute("history.undo", &json!({})).unwrap();
            harness.state().host.session.borrow_mut().files_changed();
            steps(&mut harness, 6);
        }
    }
}
