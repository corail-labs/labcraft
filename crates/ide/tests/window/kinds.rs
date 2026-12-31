//! An input of the function that changes its kind while its body reads it (ide.md 3, "A function that no longer draws"; spec 10.1): the
//! diagram is kept, its band names the error that stops the drawing and has the ways out, and the kind, the type and the default of an
//! input are still edited. Each text expected is written by hand from spec 5.2, 10.1 and commands.md 6.7.

use super::*;
use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

const LIMITS: &str = "labcraft 1

use core

fn main(reading: f64[V], low: f64[V] = 220.0 V) -> (above: bool, below: bool) {
    above = core.ge(reading, low)
    below = core.le(reading, low)
}
";
const BY_WIRES: &str = "Read it without ui.get";
const BY_A_NODE: &str = "Read it with ui.get";

/// `reading` an element, which its readers still read as a value.
fn element() -> String {
    LIMITS.replace("reading: f64[V]", "reading: element f64[V]")
}

/// [`element`], read by one node.
fn through_a_node() -> String {
    element()
        .replace("use core\n", "use core\nuse ui\n")
        .replace("    above =", "    reading_now = ui.get(reading)\n    above =")
        .replace("(reading, low)", "(reading_now, low)")
}

/// The diagram of `main`, whose file holds `text`, with the terminal `terminal` selected.
fn on(text: &str, terminal: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/main.lcf", text)]));
    harness.state().host.send("view.select", json!({ "function": "main", "terminals": [terminal] })).take().unwrap().unwrap();
    checked(&mut harness);
    assert!(drawn(&harness, "main"), "{:?}", codes(&harness));
    harness
}

/// The session checks the folder again, as when its watcher sees a file change.
fn checked(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 6);
}

/// Presses the button `label`, then the folder is checked.
fn press(harness: &mut Harness<'_, State>, label: &str) {
    click_role(harness, label, Role::Button);
    checked(harness);
}

fn main_text(harness: &Harness<'_, State>) -> String {
    text_of(harness, "/p/main.lcf")
}

/// The diagnostics of `main.lcf`, in the order of `Problems`: another file of the project has its own.
fn of_main(harness: &Harness<'_, State>) -> Vec<String> {
    codes(harness).into_iter().filter(|code| code.contains(" main.lcf ")).collect()
}

fn kept(harness: &Harness<'_, State>) -> bool {
    harness.state().host.session.borrow().view().main.kept
}

/// "Undo" of the band: the top bar has a button of that name too, higher in the window.
fn undo_of_the_band(harness: &Harness<'_, State>) -> egui::Pos2 {
    let link = harness.get_by_label("Show in Problems ›").rect();
    let on_the_band = |node: &egui_kittest::Node<'_>| link.y_range().contains(node.rect().center().y);
    harness.query_all_by_label("Undo").find(on_the_band).expect("Undo in the band").rect().center()
}

/// The error that the band names, whose text holds `part`.
fn in_the_band(harness: &Harness<'_, State>, part: &str) -> String {
    let row = harness.get_by_label("Not drawn since the last change").rect().y_range();
    let on_the_row = |node: &egui_kittest::Node<'_>| row.contains(node.rect().center().y);
    let said = harness.query_all_by_label_contains(part).find(on_the_row).unwrap_or_else(|| panic!("{part} in the band"));
    let said = said.accesskit_node();
    said.label().or_else(|| said.value()).expect("a text")
}

fn field(harness: &Harness<'_, State>, name: &str) -> (egui::Rect, Option<String>) {
    let node = with_role(harness, name, Role::TextInput).unwrap_or_else(|| panic!("the field {name}"));
    (node.rect(), node.accesskit_node().value())
}

fn write(harness: &mut Harness<'_, State>, name: &str, text: &str) {
    let at = field(harness, name).0.center();
    click(harness, at);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.key_press(Key::Backspace);
    steps(harness, 1);
    type_then_enter(harness, text);
    checked(harness);
}

#[test]
fn the_band_of_an_input_made_an_element_undoes_it_or_reads_it_through_one_node() {
    let mut harness = on(LIMITS, "input reading");
    press(&mut harness, "Element");
    assert!(kept(&harness));
    assert_eq!(main_text(&harness), element());
    // The first reader: line 6, column 21 of the text above.
    let said = in_the_band(&harness, "  ·  LC2001  6:21");
    assert!(said.starts_with("`reading` is an element parameter"), "the message first: {said}");
    shot(&mut harness, "kept-element");
    let back = undo_of_the_band(&harness);
    assert!(!harness.get_by_label("Not drawn since the last change").rect().contains(back), "the text leaves the button free");
    click(&mut harness, back);
    checked(&mut harness);
    assert_eq!(main_text(&harness), LIMITS, "the file as it was, byte for byte");
    assert!(drawn(&harness, "main"));

    press(&mut harness, "Element");
    press(&mut harness, BY_A_NODE);
    assert_eq!(main_text(&harness), through_a_node());
    assert!(drawn(&harness, "main") && of_main(&harness).is_empty(), "{:?}", of_main(&harness));
    assert!(harness.query_by_label(BY_A_NODE).is_none(), "the band goes");
    undo(&mut harness);
    checked(&mut harness);
    assert_eq!(main_text(&harness), element(), "one step");
}

#[test]
fn the_band_of_an_element_made_a_value_takes_its_nodes_out() {
    let mut harness = on(&through_a_node(), "input reading");
    press(&mut harness, "Value");
    assert!(kept(&harness));
    // Line 7, column 26 of `through_a_node`.
    assert_eq!(in_the_band(&harness, "LC2010"), "`reading` is an input that is a value, not an element: read it without `ui.get`  ·  LC2010  7:26");
    assert!(harness.query_by_label(BY_A_NODE).is_none());
    press(&mut harness, BY_WIRES);
    assert_eq!(main_text(&harness), LIMITS.replace("use core\n", "use core\nuse ui\n"));
    assert!(drawn(&harness, "main"));
}

/// The rest of the terminal is not edited, nor is an output: the drawing kept is not the file.
#[test]
fn the_kind_the_type_and_the_default_of_an_input_are_edited_while_the_drawing_is_kept() {
    let refused = "This function does not draw now: its drawing is not the file, see Problems";
    let mut harness = on(LIMITS, "input reading");
    press(&mut harness, "Element");
    assert!(kept(&harness));
    assert!(with_role(&harness, "Type: f64[V]", Role::Button).is_some(), "`Kind` says that it is an element");
    press(&mut harness, "Remove this input");
    assert_eq!(main_text(&harness), element());
    assert!(harness.query_by_label(refused).is_some());
    press(&mut harness, "Value");
    assert_eq!(main_text(&harness), LIMITS);
    assert!(drawn(&harness, "main"));

    // Another input, while `reading` keeps the function from being drawn.
    let mut harness = on(LIMITS, "input low");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": element() })).unwrap();
    checked(&mut harness);
    assert!(kept(&harness));
    write(&mut harness, "Default", "210.0 V");
    assert_eq!(main_text(&harness), element().replace("220.0 V", "210.0 V"));
    assert_eq!(field(&harness, "Default").1.as_deref(), Some("210.0 V"), "the default of the file, not of the drawing");
    write(&mut harness, "Default", "");
    assert_eq!(main_text(&harness), element().replace(" = 220.0 V", ""));
    click_role(&mut harness, "Type: f64[V]", Role::Button);
    type_then_enter(&mut harness, "bool");
    checked(&mut harness);
    assert_eq!(main_text(&harness), element().replace("low: f64[V] = 220.0 V", "low: bool"));
    assert!(with_role(&harness, "Type: bool", Role::Button).is_some(), "the type of the file, not of the drawing");
}

/// A hole is drawn (spec 5.6), so it is not what stops the drawing, though it is the first error of the file.
#[test]
fn the_band_names_the_error_that_stops_the_drawing() {
    let holed = |text: &str| text.replace("core.ge(reading, low)", "core.ge(?, low)");
    let mut harness = on(&holed(LIMITS), "input reading");
    press(&mut harness, "Element");
    assert_eq!(main_text(&harness), holed(&element()));
    assert!(of_main(&harness).first().is_some_and(|code| !code.starts_with("LC2001")), "the hole is before: {:?}", of_main(&harness));
    in_the_band(&harness, "  ·  LC2001  7:21");
}
