//! The field `Description` of a terminal of the frame in the `Inspector`, and the field `Documentation` of the function
//! (ide.md 4), from the window to the file. Each text expected is written by hand from spec 4 and 5.2: the `///` lines stand before the parameter or the output, and a side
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
pub(super) fn fill(harness: &mut Harness<'_, State>, lines: &[&str]) {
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
    select(&mut harness, "input err, error, default none");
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

/// [`PLAIN`] as the function `name`, with this documentation before it.
fn documented(name: &str, doc: &str) -> String {
    PLAIN.replace("fn main", &format!("/// {doc}\nfn {name}"))
}

/// A field of one line of the `Inspector`, by its place from the top: "Add input", then "Add output", with nothing selected.
fn line_field(harness: &Harness<'_, State>, at: usize) -> egui::Pos2 {
    let fields = harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| node.rect());
    let mut fields: Vec<_> = fields.filter(|rect| rect.left() > 900.0 && rect.top() > 60.0).collect();
    fields.sort_by(|one, other| one.top().total_cmp(&other.top()));
    fields[at].center()
}

/// #1027: the documentation of a function with a line cut by `functions.list` is shown and not edited, so that its end stays
/// in the file. A line of 200 is whole, and edits.
#[test]
fn a_documentation_with_a_line_cut_is_shown_and_not_edited() {
    let text = documented("main", &"a".repeat(201));
    let harness = on(&text);
    assert_eq!(harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput).count(), 0);
    let why = "A line of this documentation is too long to edit here: edit it in the Text view";
    assert!(harness.query_by_label_contains(why).is_some());
    assert_eq!(text_of(&harness, path()), text);
    let mut harness = on(&documented("main", &"a".repeat(200)));
    assert_eq!(field(&harness).1, "a".repeat(200));
    write(&mut harness, &["Scales."]);
    assert_eq!(text_of(&harness, path()), documented("main", "Scales."));
}

/// #1027: a function of a folder shows its documentation and its terminals, as one of the root, and each field writes its
/// own file.
#[test]
fn the_function_of_a_folder_has_the_fields_of_a_function() {
    let read = "/p/driver/read.lcf";
    let mut harness = showing(read, "driver.read", &documented("read", "Reads the driver."));
    assert_eq!(field(&harness).1, "Reads the driver.");
    fold_help(&mut harness);
    let main = text_of(&harness, path());
    shot(&mut harness, "inspector-function-of-a-folder");
    write(&mut harness, &["Reads the driver.", "In volts."]);
    let expected = documented("read", "Reads the driver.\n/// In volts.");
    assert_eq!(text_of(&harness, read), expected);
    assert_eq!(field(&harness).1, "Reads the driver.\nIn volts.");
    for (at, typed) in [(0, "gain: f64"), (1, "z: f64")] {
        let on = line_field(&harness, at);
        click_at(&mut harness, on, Modifiers::NONE);
        harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
        steps(&mut harness, 1);
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        checked_again(&mut harness);
    }
    let sent = harness.state().host.sent.borrow();
    let files: Vec<_> = sent.iter().filter(|(id, _)| id == "signature.add").map(|(_, params)| params["file"].clone()).collect();
    assert_eq!(files, ["driver/read.lcf", "driver/read.lcf"]);
    let written = text_of(&harness, read);
    assert!(written.contains("gain: f64") && written.contains("z: f64"), "{written}");
    assert_eq!(text_of(&harness, path()), main);
}

/// A copy of a file, as the system names it, declares a function of the same name: the fields show what the file they write
/// holds, never what the copy does.
#[test]
fn a_copy_of_a_file_lends_nothing_to_the_function() {
    let read = "/p/driver/read.lcf";
    let copy = documented("read", "An old copy.").replace("    y = core.mul(x, k)", "    // Old.\n    y = core.mul(x, k)");
    let own = documented("read", "Reads the driver.");
    let mut harness = harness_with(fake_with(&[("/p/driver/read - Copy.lcf", &copy), (read, &own)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "driver.read" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label("driver/read.lcf").is_some(), "the file that the fields write");
    assert_eq!(field(&harness).1, "Reads the driver.");
}

/// The same terminal of another function selected while the field `Description` holds a text, the keyboard still in it, as an
/// agent can do: the text typed for the one is never written for the other.
#[test]
fn a_description_typed_never_goes_to_the_same_terminal_of_another_function() {
    let mut harness = on(PLAIN);
    select(&mut harness, "input x, f64");
    fill(&mut harness, &["What to scale."]);
    for (id, params) in
        [("view.show_function", json!({ "function": "helper" })), ("view.select", json!({ "function": "helper", "terminals": ["input x"] }))]
    {
        harness.state().host.send(id, params).take().unwrap().unwrap();
    }
    // Both between two frames: the field of the one is that of the other in the next.
    steps(&mut harness, 6);
    assert_eq!(field(&harness).1, "");
    let (away, _) = canvas_element(&harness, "output y, f64");
    click_at(&mut harness, away, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/helper.lcf"), HELPER);
}

/// Another function shown while the field holds a text, the keyboard still in it: the text typed for the one is never
/// written over the documentation of the other.
#[test]
fn a_documentation_typed_never_goes_to_another_function() {
    let mut harness = on(PLAIN);
    fill(&mut harness, &["Scales."]);
    harness.state().host.send("view.show_function", json!({ "function": "helper" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert_eq!(field(&harness).1, "Adds one.");
    let away = line_field(&harness, 0);
    click_at(&mut harness, away, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/helper.lcf"), HELPER);
}

/// The description of an input of a shipped function shows, greyed as the rest of a function opened read only, and nothing
/// writes it. One with a line cut shows with no word on the view `Text`, which cannot edit it either.
#[test]
fn the_description_of_a_shipped_terminal_shows_and_nothing_writes_it() {
    let shipped = |doc: &str| {
        let text = format!("labcraft 1\n\nuse core\n\nfn probe(\n    /// {doc}\n    x: f64,\n) -> (y: f64) {{\n    y = core.abs(x)\n}}\n");
        let probe = labcraft_engine::ShippedFile { name: "probe.lcf", bytes: Box::leak(text.into_boxed_str()).as_bytes() };
        let library = labcraft_engine::ShippedLibrary { name: "tool", manifest: "name = \"tool\"\n", files: vec![probe], simulations: Vec::new() };
        let mut harness = harness(fake_in(&[], Arc::new(Still), Shipped::new(vec![library])));
        harness.state().host.send("view.show_function", json!({ "function": "tool.probe" })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        select(&mut harness, "input x, f64");
        harness
    };
    let mut harness = shipped("The voltage to probe.");
    let (at, held) = field(&harness);
    assert_eq!(held, "The voltage to probe.");
    let greyed = harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput).all(|node| node.accesskit_node().is_disabled());
    assert!(greyed);
    shot(&mut harness, "inspector-description-shipped");
    click_at(&mut harness, at.center(), Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("no".to_owned()));
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(field(&harness).1, "The voltage to probe.");
    assert_eq!(sent(&harness, "signature.set_doc"), 0);

    let harness = shipped(&"a".repeat(201));
    assert_eq!(harness.query_all_by_role(egui::accesskit::Role::MultilineTextInput).count(), 0);
    assert!(harness.query_by_label_contains(&"a".repeat(199)).is_some());
    assert!(harness.query_by_label_contains("too long to edit here").is_none());
}
