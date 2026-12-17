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

const WAIT: &str =
    "labcraft 1\n\nuse core\nuse time\n\nfn main(x: bool) -> (y: bool, b: error) {\n    b = time.wait(200 ms)\n    y = core.and(x, true)\n}\n";

/// Point 3 of scenario 4 (notation 2.7, "Moving"): the box of `200 ms` dragged off its terminal gives `duration = 200 ms`
/// and `time.wait(duration)`, one step; the named constant dragged back near its terminal goes onto it, and the text
/// comes back byte for byte.
#[test]
fn a_constant_goes_off_its_terminal_and_back() {
    let mut harness = on(WAIT);
    let input = |drawing: &labcraft_diagram::Drawing| drawing.ports.iter().find(|port| port.name == "b.duration" && port.input).cloned().unwrap();
    let from = area(&harness, |drawing| input(drawing).constant.unwrap());
    let below = on_screen(&harness, egui::pos2(0.0, 48.0)) - on_screen(&harness, egui::pos2(0.0, 0.0));
    drag(&mut harness, from, from + below, Some("constants-off-its-terminal"));
    let written = WAIT.replace("    b = time.wait(200 ms)\n", "    duration = 200 ms\n    b = time.wait(duration)\n");
    assert_eq!(body(&harness), written);
    // The new drawing, which the window takes on a later frame (architecture 12.7).
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let duration = drawing.placed.iter().find(|node| node.name == "duration").unwrap();
    let ((x, y, width, height), home) = (duration.constant.unwrap(), duration.home.clone().unwrap().area);
    let by = egui::vec2((home.0 + home.2 - x - width) as f32, (home.1 + home.3 / 2 - y - height / 2) as f32) / 100.0;
    let centre = egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0;
    let (start, end) = (on_screen(&harness, centre), on_screen(&harness, centre + by + egui::vec2(4.0, -3.0)));
    drag(&mut harness, start, end, Some("constants-back-on-its-terminal"));
    assert_eq!(text_of(&harness, path()), WAIT);
}

/// Point 5 of scenario 4 (notation 2.7, "What stays in its place"): the category of an `errors.make` dragged moves nothing,
/// and the status bar says why.
#[test]
fn a_category_dragged_stays_and_says_why() {
    let mut harness = on(MAIN);
    let category = area(&harness, |drawing| drawing.placed.iter().find(|node| node.name == "b").and_then(|node| node.category.clone()).unwrap().area);
    let below = on_screen(&harness, egui::pos2(0.0, 40.0)) - on_screen(&harness, egui::pos2(0.0, 0.0));
    drag(&mut harness, category, category + below, None);
    shot(&mut harness, "constants-category-stays");
    assert_eq!(text_of(&harness, path()), MAIN);
    assert!(harness.query_by_label_contains("An error category is text of the call").is_some());
}

const ARRAY: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: bool) -> (y: bool, b: error, z: [f64]) {\n    \
                     b = errors.make(io.timeout)\n    k = [1.0, 2.0, 3.0]\n    y = core.and(x, true)\n    z = k\n}\n\nlayout {\n    \
                     node k at (40, 120) size (80, 64)\n}\n";

/// Notation 2.7, "Size": a double-click on the second element of an enlarged array, `9.5` typed and Enter, writes it alone;
/// a click on the `+` under the box, `4.5` and Enter, adds a fourth element, one step.
#[test]
fn an_element_of_an_enlarged_array_is_edited_and_added() {
    let mut harness = on(ARRAY);
    let box_of = |harness: &Harness<'_, State>| {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).unwrap();
        egui::Rect::from_min_size(egui::pos2(x as f32, y as f32) / 100.0, egui::vec2(width as f32, height as f32) / 100.0)
    };
    let area = box_of(&harness);
    let second = on_screen(&harness, egui::pos2(area.center().x, area.min.y + 24.0));
    double_click(&mut harness, second);
    type_then_enter(&mut harness, "9.5");
    assert_eq!(text_of(&harness, path()), ARRAY.replace("[1.0, 2.0, 3.0]", "[1.0, 9.5, 3.0]"));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let area = box_of(&harness);
    let plus = on_screen(&harness, egui::pos2(area.min.x + 5.0, area.max.y + 7.0));
    harness.hover_at(plus);
    steps(&mut harness, 2);
    shot(&mut harness, "constants-array-plus");
    click_at(&mut harness, plus, Modifiers::NONE);
    steps(&mut harness, 2);
    type_then_enter(&mut harness, "4.5");
    assert_eq!(text_of(&harness, path()), ARRAY.replace("[1.0, 2.0, 3.0]", "[1.0, 9.5, 3.0, 4.5]"));
}

/// Notation 2.7, "Size": the `+` of an enlarged array of booleans opens the list of `false` and `true`, never a field to
/// type in; `true` clicked adds it, one step.
#[test]
fn the_plus_of_an_array_of_booleans_picks_in_a_list() {
    let flags = ARRAY.replace("z: [f64]", "z: [bool]").replace("[1.0, 2.0, 3.0]", "[true, false]");
    let mut harness = on(&flags);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, _, height) = drawing.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).unwrap();
    let plus = on_screen(&harness, egui::pos2(x as f32 / 100.0 + 5.0, (y + height) as f32 / 100.0 + 7.0));
    click_at(&mut harness, plus, Modifiers::NONE);
    steps(&mut harness, 4);
    shot(&mut harness, "constants-array-bool-list");
    let row = harness
        .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == "true"))
        .map(|node| node.rect().center())
        .next()
        .expect("the row `true` in the list of `bool`");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), flags.replace("[true, false]", "[true, false, true]"));
}
