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

/// [`ARRAY`] with forty elements, `0.5` to `39.5`, in a box of 80, which holds 5 lines: 35 do not hold.
fn forty() -> String {
    forty_with(&[])
}

/// [`forty`] with each element of `changed`, by its place, written as given.
fn forty_with(changed: &[(usize, &str)]) -> String {
    let values: Vec<String> = (0..40)
        .map(|index| changed.iter().find(|(place, _)| *place == index).map_or_else(|| format!("{index}.5"), |(_, value)| (*value).to_owned()))
        .collect();
    ARRAY.replace("[1.0, 2.0, 3.0]", &format!("[{}]", values.join(", "))).replace("size (80, 64)", "size (80, 80)")
}

/// The box of `k` on the screen, and the points of the screen for a unit of the drawing.
fn box_of_k(harness: &Harness<'_, State>) -> (egui::Rect, f32) {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).unwrap();
    let (x, y, width, height) = (x as f32, y as f32, width as f32, height as f32);
    let area = egui::Rect::from_min_max(on_screen(harness, egui::pos2(x, y) / 100.0), on_screen(harness, egui::pos2(x + width, y + height) / 100.0));
    (area, area.width() / width * 100.0)
}

/// The wheel turned at `at`, `dy` points (down for less than nothing), with `modifiers`, then the frames that its smoothing
/// spreads it over.
fn wheel_at(harness: &mut Harness<'_, State>, at: egui::Pos2, dy: f32, modifiers: Modifiers) {
    harness.input_mut().events.extend([
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::PointerMoved(at),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        },
    ]);
    steps(harness, 40);
    harness.input_mut().events.push(egui::Event::ModifiersChanged(Modifiers::NONE));
    steps(harness, 1);
}

/// A double-click on the line of `area` whose middle is `y` units down, then `value` typed and Enter.
fn edit_line(harness: &mut Harness<'_, State>, (area, zoom): (egui::Rect, f32), y: f32, value: &str) {
    double_click(harness, egui::pos2(area.center().x - 10.0, area.min.y + y * zoom));
    type_then_enter(harness, value);
}

/// Notation 2.7, "Size": the wheel over an enlarged array whose elements do not all hold moves its lines, 16 units a line;
/// a double-click on the second line then edits the element it shows, not the second of the array; the wheel past its last
/// line pans the canvas (decision of the owner, 2026-12-17). The lines move the view only: the file does not change.
#[test]
fn the_wheel_scrolls_an_enlarged_array_then_the_canvas() {
    // The pictures in both themes; the assertions, which no theme changes, once otherwise.
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        wheel_in(theme);
    }
}

fn wheel_in(theme: &str) {
    let text = forty();
    let mut harness = harness_with(fake_with(&[(path(), &text)]), prefs_with("appearance.theme", json!(theme)));
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let (area, zoom) = box_of_k(&harness);
    shot(&mut harness, &format!("constants-array-scroll-top-{theme}"));
    // Ten lines down.
    wheel_at(&mut harness, area.center(), -160.0 * zoom, Modifiers::NONE);
    assert_eq!(text_of(&harness, path()), text, "scrolling writes nothing");
    assert_eq!(box_of_k(&harness).0, area, "the lines moved, not the canvas");
    // The pointer away, for a picture without the tooltip of `k`.
    harness.hover_at(area.min - egui::vec2(40.0, 40.0));
    steps(&mut harness, 2);
    shot(&mut harness, &format!("constants-array-scroll-moved-{theme}"));
    // The second line shows the element 11.
    edit_line(&mut harness, (area, zoom), 24.0, "9.25");
    assert_eq!(text_of(&harness, path()), forty_with(&[(11, "9.25")]));
    // Shift with the wheel pans the canvas, the lines staying: the box moves on the screen.
    wheel_at(&mut harness, area.center(), -40.0, Modifiers::SHIFT);
    let (panned, _) = box_of_k(&harness);
    assert_ne!(panned, area, "Shift with the wheel pans the canvas");
    // Far past the last line: the lines stop there, 35 lines down, and the canvas pans.
    wheel_at(&mut harness, panned.center(), -1600.0 * zoom, Modifiers::NONE);
    let (last, _) = box_of_k(&harness);
    assert!(last.min.y < panned.min.y - 1.0, "the canvas panned: {last:?} {panned:?}");
    edit_line(&mut harness, (last, zoom), 8.0, "8.25");
    assert_eq!(text_of(&harness, path()), forty_with(&[(11, "9.25"), (35, "8.25")]));
}

/// Notation 2.7, "Size": the thumb of the scroll bar of an enlarged array, dragged, moves its lines; worked out by hand: a
/// track of 80 - 2 - 12 = 66, a thumb of 66 × 80 / 640 = 8.25, so 33 units down move the lines 33 × 560 / 57.75 = 320,
/// 20 lines, and the first line shows the element 20. A click on the track under the thumb then moves them a box, 5
/// lines: the first shows the element 25.
#[test]
fn the_thumb_of_an_enlarged_array_moves_its_lines() {
    let text = forty();
    let mut harness = on(&text);
    let (area, zoom) = box_of_k(&harness);
    // On the thumb, on the right of the box: 1.6 from its edge, 3 wide; its top 2 below that of the box.
    let thumb = egui::pos2(area.max.x - 3.1 * zoom, area.min.y + 6.0 * zoom);
    drag_from(&mut harness, thumb, thumb + egui::vec2(0.0, 33.0 * zoom));
    assert_eq!(text_of(&harness, path()), text, "the drag writes nothing");
    edit_line(&mut harness, (area, zoom), 8.0, "9.25");
    assert_eq!(text_of(&harness, path()), forty_with(&[(20, "9.25")]));
    // The thumb is now 20 × 16 × 57.75 / 560 = 33 down, from 35 to 43.25; the track ends at 68.
    click_at(&mut harness, egui::pos2(thumb.x, area.min.y + 60.0 * zoom), Modifiers::NONE);
    steps(&mut harness, 2);
    edit_line(&mut harness, (area, zoom), 8.0, "9.25");
    assert_eq!(text_of(&harness, path()), forty_with(&[(20, "9.25"), (25, "9.25")]));
}

/// Notation 2.7, "Size": the `+` of an enlarged array that scrolls brings its last line in, and the element it adds once
/// written: a double-click on the last line of the box then edits that new element, the 41st.
#[test]
fn the_plus_of_an_array_that_scrolls_shows_the_new_element() {
    let text = forty();
    let mut harness = on(&text);
    let (area, zoom) = box_of_k(&harness);
    let plus = egui::pos2(area.min.x + 5.0 * zoom, area.max.y + 7.0 * zoom);
    click_at(&mut harness, plus, Modifiers::NONE);
    steps(&mut harness, 2);
    type_then_enter(&mut harness, "40.5");
    steps(&mut harness, 6);
    let added = text.replace("39.5]", "39.5, 40.5]");
    assert_eq!(text_of(&harness, path()), added);
    // The last line of the box, 64 to 80 down, shows the new element.
    edit_line(&mut harness, (area, zoom), 72.0, "9.25");
    assert_eq!(text_of(&harness, path()), added.replace("40.5]", "9.25]"));
}

/// Notation 2.7: an input of an enumeration that holds nothing yet, a hole, opens the list of its values by a double-click,
/// with nothing to type: the row `Mode.Slow` clicked is written.
#[test]
fn a_hole_of_an_enumeration_is_filled_from_the_list() {
    let main = MAIN.replace("(y: bool, b: error) {", "(y: bool, b: error, m: Mode) {\n    m = pick(?)");
    let pick = "labcraft 1\n\nfn pick(mode: Mode) -> (y: Mode) {\n    y = mode\n}\n";
    let mode = "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n";
    let mut harness = harness_with(fake_with(&[(path(), &main), ("/p/pick.lcf", pick), ("/p/Mode.lct", mode)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let hole =
        area(&harness, |drawing| drawing.ports.iter().find(|port| port.name == "m.mode" && port.input).and_then(|port| port.constant).unwrap());
    double_click(&mut harness, hole);
    shot(&mut harness, "constants-enum-list");
    let row = harness
        .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == "Mode.Slow"))
        .map(|node| node.rect().center())
        .next()
        .expect("the row `Mode.Slow` in the list of `Mode`");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(body(&harness).contains("    m = pick(Mode.Slow)\n"), "{}", body(&harness));
}

/// Notation 2.7, "Size": a double-click on the column of the places of an enlarged array, on its left, opens the field of
/// the whole array, its forty elements, which a value typed replaces (`constant.set`), one step (decision of the owner,
/// 2026-12-17). The column: the bracket and the padding, 8, then `39`, 10.84, then 8; 4 in, on the place.
#[test]
fn the_column_of_the_places_opens_the_whole_array() {
    let text = forty();
    let mut harness = on(&text);
    let (area, zoom) = box_of_k(&harness);
    double_click(&mut harness, egui::pos2(area.min.x + 12.0 * zoom, area.min.y + 24.0 * zoom));
    type_then_enter(&mut harness, "[1.0, 2.0]");
    let all = (0..40).map(|index| format!("{index}.5")).collect::<Vec<_>>().join(", ");
    assert_eq!(text_of(&harness, path()), text.replace(&all, "1.0, 2.0"));
}

/// Notation 2.7, "Size": the corner of a box of one line whose lines scroll takes a press on either of its two strokes,
/// drawn over the scroll bar, which would take it otherwise: on the outer one, from 8 in from the corner along each edge
/// (`paint_corner`), a drag of 48 down enlarges the box from 16 to 64, one step of `layout`.
#[test]
fn the_corner_of_a_box_of_one_line_that_scrolls_enlarges_it() {
    let text = forty().replace("size (80, 80)", "size (80, 16)");
    let mut harness = on(&text);
    let (area, zoom) = box_of_k(&harness);
    // On the outer stroke, from (-8, -2) to (-2, -8): its middle.
    let from = area.max - egui::vec2(5.0, 5.0) * zoom;
    drag_from(&mut harness, from, from + egui::vec2(0.0, 48.0 * zoom));
    assert_eq!(text_of(&harness, path()), text.replace("size (80, 16)", "size (80, 64)"));
}

/// Notation 2.7, "Size": the left edge of a box dragged 16 left makes it 16 wider, its right edge where it was, so the
/// constant goes 16 left: its line of `layout` changes in one step, which undo takes back byte for byte.
#[test]
fn the_left_edge_of_a_box_changes_its_width() {
    let mut harness = on(ARRAY);
    let (area, zoom) = box_of_k(&harness);
    let from = area.left_center() + egui::vec2(2.0, 0.0) * zoom;
    drag_from(&mut harness, from, from - egui::vec2(16.0 * zoom, 0.0));
    let line = |text: &str| text.lines().find(|line| line.trim_start().starts_with("node k at")).unwrap().trim().to_owned();
    let place = |line: &str| line.split(['(', ',', ')']).filter_map(|part| part.trim().parse::<i64>().ok()).collect::<Vec<_>>();
    let before = place(&line(ARRAY));
    let after = place(&line(&text_of(&harness, path())));
    assert_eq!(after, [before[0] - 16, before[1], before[2] + 16, before[3]]);
    harness.state().host.session.borrow_mut().execute("history.undo", &json!({})).unwrap();
    steps(&mut harness, 2);
    assert_eq!(text_of(&harness, path()), ARRAY);
}

const TWO_NODES: &str =
    "labcraft 1\n\nuse core\n\nfn main(x: bool) -> (y: bool, b: bool) {\n    b = core.not(x)\n    txt = \"test1\"\n    y = core.and(x, true)\n}\n";

/// What a line calls or holds, without the arguments of a call: a copy leaves out an input wired from outside.
fn value(line: &str) -> &str {
    line.split_once(" = ").map_or(line, |(_, value)| value.split('(').next().unwrap_or(value))
}

/// What the window put on the clipboard in the next frames.
fn copied(harness: &mut Harness<'_, State>) -> Option<String> {
    let mut found = None;
    for _ in 0..6 {
        steps(harness, 1);
        for command in &harness.output().platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                found = Some(text.clone());
            }
        }
    }
    found
}

/// The copy, the paste and the cut of the platform, which come as events of their own and not as keys, reach the canvas
/// (notation 2.6): a constant and a call, each clicked then copied, pasted, then cut.
#[test]
fn the_clipboard_keys_reach_the_canvas() {
    for (name, line) in [("txt", "txt = \"test1\""), ("b", "b = core.not(x)")] {
        let mut harness = on(TWO_NODES);
        let at = area(&harness, |drawing| {
            let node = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
            (node.x, node.y, node.width, node.height)
        });
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
        harness.input_mut().events.push(egui::Event::Copy);
        let text = copied(&mut harness).unwrap_or_else(|| panic!("{name}: nothing copied"));
        assert!(text.starts_with("labcraft 1\n") && text.contains(&format!("= {}", value(line))), "{text}");
        assert_eq!(body(&harness), TWO_NODES, "{name}: a copy writes nothing");
        harness.input_mut().events.push(egui::Event::Paste(text));
        steps(&mut harness, 6);
        let pasted = body(&harness);
        assert_eq!(pasted.matches(&format!("= {}", value(line))).count(), 2, "{pasted}");
        // What was pasted is selected: the cut takes it away, and only it.
        harness.input_mut().events.push(egui::Event::Cut);
        assert!(copied(&mut harness).is_some(), "{name}: the cut copies");
        assert_eq!(body(&harness), TWO_NODES, "{name}: the cut");
    }
}

/// Clicks `row` of the menu `menu`, and gives what the window put on the clipboard meanwhile, and whether it asked the
/// platform for a paste, which gets `clipboard`.
fn choose(harness: &mut Harness<'_, State>, menu: &str, row: &str, clipboard: &str) -> (Option<String>, bool) {
    let (mut copied, mut asked) = (None, false);
    for label in [menu, row] {
        let at = harness
            .query_all_by(|node| node.label().is_some_and(|found| found == label) && node.role() == egui::accesskit::Role::MenuItem)
            .map(|node| egui::pos2(node.rect().min.x + 12.0, node.rect().center().y))
            .next()
            .unwrap_or_else(|| panic!("no row {label}"));
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for frame in 0..14 {
            let events = &mut harness.input_mut().events;
            match frame {
                0 => events.push(egui::Event::PointerMoved(at)),
                2 => events.push(button(true)),
                3 => events.push(button(false)),
                _ => {}
            }
            steps(harness, 1);
            let output = harness.output();
            for command in &output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    copied = Some(text.clone());
                }
            }
            let commands = || output.viewport_output.values().flat_map(|viewport| &viewport.commands);
            if commands().any(|command| matches!(command, egui::ViewportCommand::RequestPaste)) {
                asked = true;
                harness.input_mut().events.push(egui::Event::Paste(clipboard.to_owned()));
            }
        }
    }
    (copied, asked)
}

/// The rows of `Edit` whose key is the canvas's act on the node selected, as that key does: the Craft runtime gives them
/// to the canvas as the key it claims, not as a command.
#[test]
fn the_rows_of_edit_act_on_the_selection() {
    let text_of_copy = "labcraft 1\n\nfn clipboard() -> () {\n    txt = \"test1\"\n}\n";
    let on_txt = || {
        let mut harness = on(TWO_NODES);
        harness.set_size(egui::vec2(1280.0, 1200.0));
        steps(&mut harness, 6);
        let at = area(&harness, |drawing| {
            let node = drawing.placed.iter().find(|placed| placed.name == "txt").unwrap();
            (node.x, node.y, node.width, node.height)
        });
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
        harness
    };
    let count = |harness: &Harness<'_, State>| body(harness).matches("\"test1\"").count();
    let mut harness = on_txt();
    let (copied, _) = choose(&mut harness, "Edit", "Copy", "");
    assert!(copied.is_some_and(|text| text.contains("txt = \"test1\"")), "Copy");
    let (_, asked) = choose(&mut harness, "Edit", "Paste", text_of_copy);
    assert!(asked, "Paste asks the platform for its text");
    assert_eq!(count(&harness), 2, "Paste: {}", body(&harness));
    for (row, left) in [("Cut", 0), ("Delete", 0), ("Duplicate", 2)] {
        let mut harness = on_txt();
        choose(&mut harness, "Edit", row, "");
        assert_eq!(count(&harness), left, "{row}: {}", body(&harness));
    }
    let mut harness = on_txt();
    choose(&mut harness, "Edit", "Select all", "");
    let mut nodes = harness.state().host.session.borrow().view().main.selection.nodes.clone();
    nodes.sort();
    assert_eq!(nodes, ["b", "txt", "y"], "Select all");
}

/// A row of `Edit` is its own command, not its key: with the diagram beside its text, `Format file` has the key of
/// `Arrange`, and arranges nothing. With the panel alone, `Delete` leaves the node selected on the diagram, which does not
/// show (ide.md 3).
#[test]
fn a_row_of_edit_is_not_the_command_of_the_same_key() {
    let fixed = format!("{TWO_NODES}\nlayout {{\n    node txt at (40, 120)\n}}\n");
    for (view, row) in [
        (json!({ "function": "main", "view": "diagram", "split": "text" }), "Format file"),
        (json!({ "function": "main", "view": "panel" }), "Delete"),
    ] {
        // Not in canonical form, so that the format shows.
        let written = if row == "Format file" { fixed.replace("core.not(x)", "core.not( x )") } else { fixed.clone() };
        let mut harness = on(&written);
        harness.set_size(egui::vec2(1280.0, 1200.0));
        harness.state().host.send("view.select", json!({ "function": "main", "nodes": ["txt"] })).take().unwrap().unwrap();
        harness.state().host.send("view.set_view", view).take().unwrap().unwrap();
        steps(&mut harness, 8);
        if row == "Format file" {
            // The canvas has the keyboard.
            let at = area(&harness, |drawing| {
                let node = drawing.placed.iter().find(|placed| placed.name == "txt").unwrap();
                (node.x, node.y, node.width, node.height)
            });
            click_at(&mut harness, at, Modifiers::NONE);
            steps(&mut harness, 3);
        }
        choose(&mut harness, "Edit", row, "");
        assert_eq!(text_of(&harness, path()), fixed, "{row}");
    }
}
