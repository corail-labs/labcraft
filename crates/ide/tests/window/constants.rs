//! The double-click on a constant (notation 2.7; scenario 4 of acceptance-0.8.0.md, point 2), from the window to the file.
//! Each text expected is written by hand from commands.md 6.7 (`input.set_constant`) and spec 5.1: a boolean changes in
//! one step, which undo takes back byte for byte; the category of an `errors.make` is picked in a list, and a category of a
//! library that the file does not use adds its `use`.

use super::*;

const MAIN: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: bool) -> (y: bool, b: error) {\n    b = errors.make(io.timeout)\n    y = core.and(x, true)\n}\n";

fn path() -> &'static str {
    "/p/main.lcf"
}

fn on(text: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

fn body(harness: &Harness<'_, State>) -> String {
    text_of(harness, path()).split("\nlayout {").next().unwrap_or_default().to_owned()
}

/// A point of the drawing, in units, on the screen: from the centres of the nodes `y` and `b`, which the canvas names.
fn on_screen(harness: &Harness<'_, State>, unit: egui::Pos2) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let centre = |name: &str| {
        let node = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
        egui::pos2((node.x + node.width / 2) as f32, (node.y + node.height / 2) as f32) / 100.0
    };
    let shown = |start: &str| {
        let node = harness
            .query_all_by(|node| node.role() == egui::accesskit::Role::ListBoxOption && node.label().is_some_and(|label| label.starts_with(start)));
        node.map(|node| node.rect().center()).next().unwrap_or_else(|| panic!("no `{start}` on the canvas"))
    };
    let (a, b) = (centre("y"), centre("b"));
    let (on_a, on_b) = (shown("y, "), shown("b, "));
    let zoom = (on_b - on_a).length() / (b - a).length();
    on_a + (unit - a) * zoom
}

fn area(harness: &Harness<'_, State>, of: impl Fn(&labcraft_diagram::Drawing) -> labcraft_diagram::Area) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = of(&drawing);
    on_screen(harness, egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
    steps(harness, 4);
}

/// A boolean changes with a double-click, one step; undo gives the text back.
#[test]
fn a_double_click_changes_a_boolean() {
    let mut harness = on(MAIN);
    let toggle = area(&harness, |drawing| drawing.ports.iter().find(|port| port.name == "y.b" && port.input).and_then(|port| port.constant).unwrap());
    double_click(&mut harness, toggle);
    assert_eq!(body(&harness), MAIN.replace("core.and(x, true)", "core.and(x, false)"));
    harness.state().host.session.borrow_mut().execute("history.undo", &json!({})).unwrap();
    steps(&mut harness, 2);
    assert_eq!(text_of(&harness, path()), MAIN);
}

/// The category of an `errors.make`: a double-click opens the list of the categories, and a row clicked writes it.
#[test]
fn a_category_is_picked_in_a_list() {
    let mut harness = on(MAIN);
    let category = area(&harness, |drawing| drawing.placed.iter().find(|node| node.name == "b").and_then(|node| node.category.clone()).unwrap().area);
    double_click(&mut harness, category);
    shot(&mut harness, "constants-category-list");
    let row = harness
        .query_all_by(|node| node.label().is_some_and(|label| label == "string.parse"))
        .map(|node| node.rect().center())
        .next()
        .expect("the row `string.parse` in the list of the categories");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 4);
    let written = MAIN.replace("errors.make(io.timeout)", "errors.make(string.parse)").replace("use errors\n", "use errors\nuse string\n");
    assert_eq!(body(&harness), written);
}

/// Point 2 of scenario 4: a click on the box of a constant gives its terminal the focus, and Delete clears it, one step
/// (commands.md 6.7, `input.clear_constant`): the last argument of `core.and`, which no other follows, is left out
/// rather than a hole (9.1, "Holes").
#[test]
fn a_click_then_delete_clears_a_constant() {
    let mut harness = on(MAIN);
    let toggle = area(&harness, |drawing| drawing.ports.iter().find(|port| port.name == "y.b" && port.input).and_then(|port| port.constant).unwrap());
    click_at(&mut harness, toggle, Modifiers::NONE);
    steps(&mut harness, 2);
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(body(&harness), MAIN.replace("core.and(x, true)", "core.and(x)"));
}
