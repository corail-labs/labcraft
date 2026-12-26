//! The field `Description` of a terminal of the frame in the `Inspector` (ide.md 4), from the window to the file. Each text
//! expected is written by hand from spec 4 and 5.2: the `///` lines stand before the parameter or the output, and a side
//! that holds one is written one terminal per line.

use super::*;
use egui_kittest::kittest::NodeT as _;

const PLAIN: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, k: f64 = 2.0) -> (y: f64) {\n    y = core.mul(x, k)\n}\n";

fn path() -> &'static str {
    "/p/main.lcf"
}

fn on(text: &str) -> Harness<'static, State> {
    showing(path(), "main", text)
}

fn showing(path: &str, function: &str, text: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path, text)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": function })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

fn select(harness: &mut Harness<'_, State>, terminal: &str) {
    let (at, _) = canvas_element(harness, terminal);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 2);
}

/// The field, the only one of several lines beside the diagram: its place, and the text it holds.
fn field(harness: &Harness<'_, State>) -> (egui::Rect, String) {
    let fields: Vec<_> = harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput).collect();
    let [field] = fields.as_slice() else { panic!("{} fields of several lines", fields.len()) };
    (field.rect(), field.accesskit_node().value().unwrap_or_default())
}

/// Puts `lines` in the field in place of what it holds, Enter between two, and leaves it the keyboard.
fn fill(harness: &mut Harness<'_, State>, lines: &[&str]) {
    let at = field(harness).0.center();
    click_at(harness, at, Modifiers::NONE);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(harness, 1);
    harness.key_press(Key::Delete);
    steps(harness, 1);
    for (at, line) in lines.iter().enumerate() {
        if at > 0 {
            harness.key_press(Key::Enter);
            steps(harness, 1);
        }
        harness.input_mut().events.push(egui::Event::Text((*line).to_owned()));
        steps(harness, 1);
    }
}

fn write(harness: &mut Harness<'_, State>, lines: &[&str]) {
    fill(harness, lines);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    steps(harness, 4);
    checked_again(harness);
}

/// What the watcher of the folder does after a change of files: a new check, after which the window lists the functions.
fn checked_again(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 4);
}

/// Scenario 6, point 4, but the help: the description of an input is in the file before that input, that of an output
/// before that output, each in one step; the field shows it, and an empty text removes it.
#[test]
fn the_description_of_a_terminal_goes_to_the_file_and_back() {
    let mut harness = on(PLAIN);
    select(&mut harness, "input x, f64");
    assert_eq!(field(&harness).1, "");
    write(&mut harness, &["What to scale.", "In volts."]);
    let input = PLAIN.replace(
        "fn main(x: f64, k: f64 = 2.0) -> (y: f64) {",
        "fn main(\n    /// What to scale.\n    /// In volts.\n    x: f64,\n    k: f64 = 2.0,\n) -> (y: f64) {",
    );
    assert_eq!(text_of(&harness, path()), input);
    assert_eq!(field(&harness).1, "What to scale.\nIn volts.", "the field shows what the file says");
    shot(&mut harness, "inspector-description");

    select(&mut harness, "output y, f64");
    assert_eq!(field(&harness).1, "", "that of another terminal");
    write(&mut harness, &["Scaled."]);
    let both = input.replace(") -> (y: f64) {", ") -> (\n    /// Scaled.\n    y: f64,\n) {");
    assert_eq!(text_of(&harness, path()), both);
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), input);
    checked_again(&mut harness);
    assert_eq!(field(&harness).1, "", "undo takes it away");

    select(&mut harness, "input x, f64");
    write(&mut harness, &[]);
    assert_eq!(text_of(&harness, path()), PLAIN, "an empty text removes it");
    assert_eq!(sent(&harness, "signature.set_doc"), 3);
}

/// A click on another terminal in the middle of the text writes it for the terminal it was typed for.
#[test]
fn a_description_left_for_another_terminal_is_written_for_its_own() {
    let mut harness = on(PLAIN);
    select(&mut harness, "input x, f64");
    fill(&mut harness, &["What to scale."]);
    select(&mut harness, "output y, f64");
    checked_again(&mut harness);
    let expected = PLAIN
        .replace("fn main(x: f64, k: f64 = 2.0) -> (y: f64) {", "fn main(\n    /// What to scale.\n    x: f64,\n    k: f64 = 2.0,\n) -> (y: f64) {");
    assert_eq!(text_of(&harness, path()), expected);
    assert_eq!(field(&harness).1, "");
    select(&mut harness, "input x, f64");
    assert_eq!(field(&harness).1, "What to scale.");
}

/// The field entered and left with nothing typed writes nothing, on an `err` as on another terminal.
#[test]
fn a_description_left_as_it_is_writes_nothing() {
    let text = "labcraft 1\n\nuse core\n\nfn main(\n    x: f64,\n    /// What came before.\n    err: error = none,\n) -> (y: f64) {\n    y = core.mul(x, 2.0)\n}\n";
    let mut harness = on(text);
    select(&mut harness, "input err, error");
    let (at, held) = field(&harness);
    assert_eq!(held, "What came before.");
    click_at(&mut harness, at.center(), Modifiers::NONE);
    select(&mut harness, "input x, f64");
    assert_eq!(sent(&harness, "signature.set_doc"), 0);
    assert_eq!(text_of(&harness, path()), text);
}

/// A function of a folder of the project has the field too.
#[test]
fn a_function_of_a_folder_has_the_field() {
    let text = PLAIN.replace("fn main", "fn scale");
    let mut harness = showing("/p/driver/scale.lcf", "driver.scale", &text);
    select(&mut harness, "output y, f64");
    write(&mut harness, &["Scaled."]);
    // The outputs are split only when the parameters are (spec 5.2).
    let expected = text.replace(
        "fn scale(x: f64, k: f64 = 2.0) -> (y: f64) {",
        "fn scale(\n    x: f64,\n    k: f64 = 2.0,\n) -> (\n    /// Scaled.\n    y: f64,\n) {",
    );
    assert_eq!(text_of(&harness, "/p/driver/scale.lcf"), expected);
    assert_eq!(field(&harness).1, "Scaled.");
}

/// `functions.list` cuts a line past 200 code points (commands.md 6.1): the text is shown, with why, and no field would
/// write it back cut. A line of 200 is whole, and edits.
#[test]
fn a_description_with_a_line_cut_is_shown_and_not_edited() {
    let described = |length: usize| {
        let line = "a".repeat(length);
        format!("labcraft 1\n\nuse core\n\nfn main(\n    /// {line}\n    x: f64,\n) -> (y: f64) {{\n    y = core.mul(x, 2.0)\n}}\n")
    };
    let mut harness = on(&described(201));
    select(&mut harness, "input x, f64");
    assert_eq!(harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput).count(), 0);
    assert!(harness.query_by_label_contains("too long to edit here: edit it in the Text view").is_some());
    let mut harness = on(&described(200));
    select(&mut harness, "input x, f64");
    assert_eq!(field(&harness).1, "a".repeat(200));
}
