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

pub(super) fn double_click(harness: &mut Harness<'_, State>, at: egui::Pos2) {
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

/// A name that `check` does not know is taken away as a constant is, by Delete and by the menu (#1381; notation 3.4): one where a value
/// goes, and the argument that the function called no longer has, which takes no wire and no other constant. Then the call has neither.
#[test]
fn an_unknown_name_and_an_argument_that_the_function_lost_are_taken_away() {
    let half = "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n";
    for (call, input, left) in [
        ("half(x, wait: 30 s)", "y.wait", "half(x)"),
        ("half(bias)", "y.x", "half()"),
        ("core.add(x, bias)", "y.b", "core.add(x)"),
        ("core.add(x, 2 Vx)", "y.b", "core.add(x)"),
    ] {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, b: f64) {{\n    b = core.neg(x)\n    y = {call}\n}}\n");
        for by_menu in [false, true] {
            let mut harness = harness(fake_with(&[(path(), main.as_str()), ("/p/half.lcf", half)]));
            harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
            steps(&mut harness, 6);
            let of_the_input = |port: &&labcraft_diagram::Port| port.name == input && port.input;
            let pill = area(&harness, |drawing| drawing.ports.iter().find(of_the_input).and_then(|port| port.constant).unwrap());
            if by_menu {
                right_click(&mut harness, pill);
                click_role(&mut harness, "Remove the constant Delete", egui::accesskit::Role::Button);
            } else {
                click_at(&mut harness, pill, Modifiers::NONE);
                steps(&mut harness, 2);
                harness.key_press(Key::Delete);
            }
            steps(&mut harness, 4);
            assert_eq!(body(&harness), main.replace(call, left), "{call}, by the menu: {by_menu}");
            undo(&mut harness);
            assert_eq!(text_of(&harness, path()), main, "one step");
        }
    }
}

/// The argument that the function called no longer has has nothing to edit: the status bar says it, for Enter and for a double-click, and
/// the file stays as it is (notation 2.7, 3.4).
#[test]
fn an_argument_that_the_function_lost_says_that_it_has_nothing_to_edit() {
    let half = "labcraft 1\n\nuse core\n\nfn half(x: f64) -> (y: f64) {\n    y = core.mul(x, 0.5)\n}\n";
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, b: f64) {\n    b = core.neg(x)\n    y = half(x, wait: 30 s)\n}\n";
    let said = "`half` has no input `wait`: Delete takes it away";
    for by_enter in [false, true] {
        let mut harness = harness(fake_with(&[(path(), main), ("/p/half.lcf", half)]));
        harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
        steps(&mut harness, 6);
        let pill =
            area(&harness, |drawing| drawing.ports.iter().find(|port| port.name == "y.wait" && port.input).and_then(|port| port.constant).unwrap());
        if by_enter {
            click_at(&mut harness, pill, Modifiers::NONE);
            steps(&mut harness, 2);
            harness.key_press(Key::Enter);
            steps(&mut harness, 2);
        } else {
            double_click(&mut harness, pill);
        }
        assert!(messages::shown_in_bar(&harness, said).is_some(), "by Enter: {by_enter}");
        assert_eq!(text_of(&harness, path()), main);
    }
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

/// The errors that `check` finds in `main.lcf` (the project of the window tests holds a broken file of its own).
fn errors(harness: &Harness<'_, State>) -> Vec<String> {
    let report = harness.state().host.session.borrow_mut().execute("library.check", &json!({})).unwrap();
    let diagnostics = report["diagnostics"].as_array().cloned().unwrap_or_default();
    let in_main = |diagnostic: &&Value| diagnostic["severity"] == "error" && diagnostic["file"] == "main.lcf";
    diagnostics.iter().filter(in_main).map(ToString::to_string).collect()
}

/// The window once the constant `name` of `function`, which `check` accepts, is dragged onto the place that its box would
/// have on the input `to` of the node `by`, given by its name and what the canvas calls it. The name of the constant is that
/// of the input, which nobody chose, and an entry of `layout` puts the constant away from there: `entry` is what that entry
/// calls the constant, its name or its label (spec 11), or empty to leave the constant where the automatic placement puts it.
fn dropped_on(function: &str, (name, entry): (&str, &str), to: &str, by: (&str, &str)) -> Harness<'static, State> {
    let layout = format!("\nlayout {{\n    node {entry} at (0, 120)\n}}\n");
    let text = if entry.is_empty() { function.to_owned() } else { format!("{function}{layout}") };
    let mut harness = on(&text);
    assert_eq!(errors(&harness), Vec::<String>::new(), "`check` accepts it");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == name).and_then(|node| node.constant).unwrap();
    let input = drawing.ports.iter().find(|port| port.input && port.name == to).unwrap();
    let unit = |x: i64, y: i64| egui::pos2(x as f32, y as f32) / 100.0;
    // The right edge of a box on a terminal is 8 before its dot, whose radius is 3 (3.2).
    let (from, home) = (unit(x + width / 2, y + height / 2), unit(input.x - 300 - 800 - width / 2, input.y));
    let to_screen = screen_of(&harness, by.0, by.1);
    drag(&mut harness, to_screen(from), to_screen(home), None);
    assert_ne!(text_of(&harness, path()), text, "the drag did something");
    harness
}

/// The drag of [`dropped_on`] for a constant that stays named (notation 2.7, "Moving"): the drop moves the node of the
/// constant, in `layout`, and no line of the body changes.
fn dragged_onto(function: &str, constant: (&str, &str), to: &str, by: (&str, &str)) {
    let harness = dropped_on(function, constant, to, by);
    let written = text_of(&harness, path());
    assert!(!written.contains('?'), "the drag wrote a hole:\n{written}");
    assert_eq!(body(&harness), function, "the drag changed a line of the body:\n{written}");
}

/// One call reads `duration`, another reads `d`, its second name (spec R-4): two readers.
#[test]
fn a_constant_read_under_a_second_name_is_not_put_back() {
    let function = waits("    duration = 200 ms\n    d = duration\n    e1 = time.wait(duration)\n    err = time.wait(d, err: e1)\n");
    dragged_onto(&function, ("duration", "duration"), "e1.duration", ERR);
}

/// Nothing reads `d`, the second name of `duration`; the line stays in the text, and reads `duration`.
#[test]
fn a_constant_with_a_second_name_that_nothing_reads_is_not_put_back() {
    let function = waits("    duration = 200 ms\n    d = duration\n    err = time.wait(duration)\n");
    dragged_onto(&function, ("duration", "duration"), "err.duration", ERR);
}

/// The input `item` of `array.repeat` takes any type (spec A.2), and holds an array with the constant and another element:
/// the constant alone is not what it holds.
#[test]
fn a_constant_inside_an_array_written_in_a_call_is_not_put_back() {
    let function = "labcraft 1\n\nuse array\n\nfn main() -> (n: i32, err: error) {\n    item = 1.5\n    r, err = array.repeat([item, 2.0], 3)\n    \
                    n = array.len(r)\n}\n";
    dragged_onto(function, ("item", "item"), "r.item", ("r", "r, array.repeat"));
}

/// A call waits for the line of the constant by its label (spec 5.3, R-15): without that line, it would wait for nothing.
#[test]
fn a_constant_whose_label_an_after_names_is_not_put_back() {
    let function = waits("    #pause: duration = 200 ms\n    e1 = time.wait(duration)\n    err = time.wait(1 s, err: e1, after: #pause)\n");
    dragged_onto(&function, ("duration", "#pause"), "e1.duration", ERR);
}

/// A loop binds the name of the constant again (R-3), so that `e1` alone reads the constant: the drop writes its value there,
/// and the call in the loop still reads the `duration` of the loop.
#[test]
fn a_constant_whose_name_a_loop_binds_again_is_put_back() {
    let text = |line: &str, read: &str| {
        format!(
            "labcraft 1\n\nuse time\n\nfn main(delays: [duration]) -> (err: error) {{\n{line}    e1 = time.wait({read})\n    \
             err = for duration in delays, carry e = e1 {{\n        e2 = time.wait(duration, err: e)\n        next e = e2\n    }}\n}}\n"
        )
    };
    let named = text("    duration = 200 ms\n", "duration");
    let harness = dropped_on(&named, ("duration", "duration"), "e1.duration", ("e1", "e1, time.wait"));
    assert_eq!(body(&harness), text("", "200 ms"));
}

/// Two constants of one name, one in an arm where it hides the other (R-3): a command names each by its line, `@6` and `@10`
/// (commands.md 9.2), and the drop writes the value of each on the input that reads it.
#[test]
fn a_constant_that_hides_another_is_put_back_on_its_own_input() {
    let text = |outer: (&str, &str), inner: (&str, &str)| {
        format!(
            "labcraft 1\n\nuse time\n\nfn main(armed: bool) -> (err: error) {{\n{}    e1 = time.wait({})\n    err = match armed {{\n        \
             true => {{\n{}            e2 = time.wait({}, err: e1)\n            yield e2\n        }}\n        false => yield e1\n    }}\n}}\n",
            outer.0, outer.1, inner.0, inner.1
        )
    };
    let (outer, inner) = (("    duration = 1 s\n", "duration"), ("            duration = 200 ms\n", "duration"));
    let both = text(outer, inner);
    for (name, to, written) in [("@6", "e1.duration", text(("", "1 s"), inner)), ("@10", "e2.duration", text(outer, ("", "200 ms")))] {
        let harness = dropped_on(&both, (name, ""), to, ("e1", "e1, time.wait"));
        assert_eq!(text_of(&harness, path()), written, "{name}");
    }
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

pub(super) const ARRAY: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: bool) -> (y: bool, b: error, z: [f64]) {\n    \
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

/// [`ARRAY`] with two booleans.
pub(super) fn flags() -> String {
    ARRAY.replace("z: [f64]", "z: [bool]").replace("[1.0, 2.0, 3.0]", "[true, false]")
}

/// A window on [`flags`], the list that the `+` of its array opens.
pub(super) fn plus_of_flags() -> Harness<'static, State> {
    plus_of(&flags())
}

/// A window on `text`, [`ARRAY`] or the like, once the `+` of its array is clicked.
pub(super) fn plus_of(text: &str) -> Harness<'static, State> {
    let mut harness = on(text);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, _, height) = drawing.placed.iter().find(|node| node.name == "k").and_then(|node| node.constant).unwrap();
    let plus = on_screen(&harness, egui::pos2(x as f32 / 100.0 + 5.0, (y + height) as f32 / 100.0 + 7.0));
    click_at(&mut harness, plus, Modifiers::NONE);
    steps(&mut harness, 4);
    harness
}

/// Notation 2.7, "Size": the `+` of an enlarged array of booleans opens the list of `false` and `true`, never a field to
/// type in; `true` clicked adds it, one step.
#[test]
fn the_plus_of_an_array_of_booleans_picks_in_a_list() {
    let mut harness = plus_of_flags();
    shot(&mut harness, "constants-array-bool-list");
    let row = harness
        .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == "true"))
        .map(|node| node.rect().center())
        .next()
        .expect("the row `true` in the list of `bool`");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, path()), flags().replace("[true, false]", "[true, false, true]"));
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
pub(super) fn wheel_at(harness: &mut Harness<'_, State>, at: egui::Pos2, dy: f32, modifiers: Modifiers) {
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

/// Clicks each row of `path`, from the title of a menu down, and gives what the window put on the clipboard meanwhile, and
/// whether it asked the platform for a paste, which gets `clipboard`.
fn choose(harness: &mut Harness<'_, State>, path: &[&str], clipboard: &str) -> (Option<String>, bool) {
    let (mut copied, mut asked) = (None, false);
    for &label in path {
        let row = menu_item(harness, label).unwrap_or_else(|| panic!("no row {label}")).rect();
        let at = egui::pos2(row.min.x + 12.0, row.center().y);
        let (text, paste) = click_watching(harness, at, clipboard);
        copied = text.or(copied);
        asked |= paste;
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
    let (copied, _) = choose(&mut harness, &["Edit", "Copy"], "");
    assert!(copied.is_some_and(|text| text.contains("txt = \"test1\"")), "Copy");
    let (_, asked) = choose(&mut harness, &["Edit", "Paste"], text_of_copy);
    assert!(asked, "Paste asks the platform for its text");
    assert_eq!(count(&harness), 2, "Paste: {}", body(&harness));
    for (row, left) in [("Cut", 0), ("Delete", 0), ("Duplicate", 2)] {
        let mut harness = on_txt();
        choose(&mut harness, &["Edit", row], "");
        assert_eq!(count(&harness), left, "{row}: {}", body(&harness));
    }
    let mut harness = on_txt();
    choose(&mut harness, &["Edit", "Select", "Select all"], "");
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
        choose(&mut harness, &["Edit", row], "");
        assert_eq!(text_of(&harness, path()), fixed, "{row}");
    }
}

/// The middle of an area of the drawing, on the screen, from the node `by`: its name, and what the canvas calls it.
fn middle(harness: &Harness<'_, State>, by: (&str, &str), of: impl Fn(&labcraft_diagram::Drawing) -> Option<labcraft_diagram::Area>) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = of(&drawing).expect("an area of the drawing");
    screen_of(harness, by.0, by.1)(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

/// The middle of the box of the constant that the input `name` holds.
fn on_input(harness: &Harness<'_, State>, by: (&str, &str), name: &str) -> egui::Pos2 {
    middle(harness, by, |drawing| drawing.ports.iter().find(|port| port.input && port.name == name)?.constant)
}

/// The middle of the box of the named constant whose value is written `literal`.
fn on_constant(harness: &Harness<'_, State>, by: (&str, &str), literal: &str) -> egui::Pos2 {
    middle(harness, by, |drawing| drawing.placed.iter().find(|node| node.literal == literal)?.constant)
}

/// `entry` clicked in the menu of a right-click at `at`, which opened; with `shown`, a picture of that menu.
fn from_the_menu(harness: &mut Harness<'_, State>, at: egui::Pos2, entry: &str, shown: Option<&str>) {
    click_with(harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(find_entry(harness, "Copy").or(find_entry(harness, "Node ")).is_some(), "the menu is open");
    if let Some(name) = shown {
        shot(harness, name);
    }
    assert!(find_entry(harness, entry).is_some(), "`{entry}` is in the menu");
    menu_entry(harness, entry).click();
    steps(harness, 4);
}

/// The file is `written`, whole, so that no `layout` came; one undo gives `before` back byte for byte.
fn in_one_step(harness: &mut Harness<'_, State>, before: &str, written: &str) {
    assert_eq!(text_of(harness, path()), written);
    undo(harness);
    assert_eq!(text_of(harness, path()), before);
}

const DETACH: &str = "Detach the constant";
const ATTACH: &str = "Attach to its input";
const ERR: (&str, &str) = ("err", "err, time.wait");

/// A function of `body`, whose `err` is given by a `time.wait`.
fn waits(body: &str) -> String {
    format!("labcraft 1\n\nuse time\n\nfn main() -> (err: error) {{\n{body}}}\n")
}

/// Notation 2.6: "Detach the constant" names `200 ms` after its input, `duration`, on a line of its own before the call that
/// reads it (spec 5.2), as the drag does; "Attach to its input" gives the first text back.
#[test]
fn the_menu_detaches_a_constant_and_attaches_it_again() {
    let inline = waits("    err = time.wait(200 ms)\n");
    let named = waits("    duration = 200 ms\n    err = time.wait(duration)\n");
    let mut harness = on(&inline);
    let at = on_input(&harness, ERR, "err.duration");
    from_the_menu(&mut harness, at, DETACH, Some("constants-menu-detach"));
    in_one_step(&mut harness, &inline, &named);
    let mut harness = on(&named);
    let at = on_constant(&harness, ERR, "200 ms");
    from_the_menu(&mut harness, at, ATTACH, Some("constants-menu-attach"));
    in_one_step(&mut harness, &named, &inline);
}

/// The comments of a constant go above the line that reads it, under its own; an input has no label, so that of the constant goes and the
/// status bar says it (#911). The menu and the drag do the same.
#[test]
fn a_constant_attached_brings_its_comments_and_leaves_its_label() {
    let read = |label: &str, name: &str| {
        waits(&format!("    // From the manual.\n    {label}{name} = 200 ms // settling\n    // Twice.\n    err = time.wait({name}) // then read\n"))
    };
    let inline = waits("    // Twice.\n    // From the manual.\n    // settling\n    err = time.wait(200 ms) // then read\n");
    for (label, by_drag) in [("#settling: ", false), ("", false), ("", true)] {
        let named = read(label, "duration");
        let mut harness = on(&named);
        let at = on_constant(&harness, ERR, "200 ms");
        if by_drag {
            let home = at_home(&harness, ERR, "200 ms", "err.duration");
            drag(&mut harness, at, home, None);
        } else {
            from_the_menu(&mut harness, at, ATTACH, None);
        }
        let said = messages::announced(&harness);
        assert_eq!(said.iter().any(|said| said == "label `settling` removed"), !label.is_empty(), "{label:?}, {said:?}");
        in_one_step(&mut harness, &named, &inline);
    }
}

/// Nothing reads the line `duration = w`, so the drawing does not show its name, which is taken all the same (N-14). The
/// constant detached by the menu, or by the drag of its box, takes the next name, on the line that this name gives it (spec
/// 5.2); the drag alone gives the constant a place, in `layout`.
#[test]
fn a_constant_detached_leaves_the_name_of_a_line_that_nothing_reads() {
    let text = |line: &str, read: &str| {
        format!("labcraft 1\n\nuse time\n\nfn main(w: duration) -> (err: error) {{\n    duration = w\n{line}    err = time.wait({read})\n}}\n")
    };
    let (inline, named) = (text("", "200 ms"), text("    duration2 = 200 ms\n", "duration2"));
    let mut harness = on(&inline);
    let at = on_input(&harness, ERR, "err.duration");
    from_the_menu(&mut harness, at, DETACH, None);
    in_one_step(&mut harness, &inline, &named);
    let mut harness = on(&inline);
    let (from, to_screen) = (on_input(&harness, ERR, "err.duration"), screen_of(&harness, ERR.0, ERR.1));
    drag(&mut harness, from, from + (to_screen(egui::pos2(0.0, 48.0)) - to_screen(egui::pos2(0.0, 0.0))), None);
    let dropped = text_of(&harness, path());
    let layout = dropped.strip_prefix(named.as_str()).unwrap_or_else(|| panic!("the body:\n{dropped}"));
    assert!(layout.starts_with("\nlayout {\n    node duration2 at (") && layout.lines().count() == 4, "{dropped}");
}

/// The middle of the box that the named constant whose value is written `literal` would have on the input `to`: its right edge is
/// 8 before a dot of 3 (3.2).
fn at_home(harness: &Harness<'_, State>, by: (&str, &str), literal: &str, to: &str) -> egui::Pos2 {
    middle(harness, by, |drawing| {
        let (_, _, width, height) = drawing.placed.iter().find(|node| node.literal == literal)?.constant?;
        let port = drawing.ports.iter().find(|port| port.input && port.name == to)?;
        Some((port.x - 300 - 800 - width, port.y - height / 2, width, height))
    })
}

/// Notation 2.6 and 2.7, "Moving": a name chosen goes back by the menu; the drag to the place that the box would have on its
/// terminal only moves the constant: its entry of `layout` changes, no line does.
#[test]
fn a_name_chosen_goes_back_by_the_menu_and_not_by_the_drag() {
    let limit = waits("    limit = 1 s\n    err = time.wait(limit)\n");
    let mut harness = on(&limit);
    let at = on_constant(&harness, ERR, "1 s");
    from_the_menu(&mut harness, at, ATTACH, None);
    in_one_step(&mut harness, &limit, &waits("    err = time.wait(1 s)\n"));
    let placed = format!("{limit}\nlayout {{\n    node limit at (0, 80)\n}}\n");
    let mut harness = on(&placed);
    let (from, home) = (on_constant(&harness, ERR, "1 s"), at_home(&harness, ERR, "1 s", "err.duration"));
    drag(&mut harness, from, home, Some("constants-name-chosen-dragged"));
    let moved = text_of(&harness, path());
    assert_ne!(moved, placed, "the drag moved it");
    assert!(moved.strip_prefix(limit.as_str()).is_some_and(|layout| layout.starts_with("\nlayout {\n    node limit at (")), "{moved}");
}

const E1: (&str, &str) = ("e1", "e1, time.wait");

/// Notation 2.6 and 2.7, "Moving": in an arm, `duration = w` gives a wire the name of the constant, and hides the constant there
/// (R-3), whether the call of that arm reads the name or not. The menu and the drag write the value of the constant on the one
/// input that reads it, and a move gives the constant a label, since two lines have its name (commands.md 9.2). Each is one
/// step, and changes no other line.
#[test]
fn a_constant_whose_name_an_arm_gives_to_a_wire_goes_back_and_moves() {
    for inner in ["duration", "1 s"] {
        let text = |line: &str, read: &str| {
            format!(
                "labcraft 1\n\nuse time\n\nfn main(armed: bool, w: duration) -> (err: error) {{\n{line}    e1 = time.wait({read})\n    \
                 err = match armed {{\n        true => {{\n            duration = w\n            e2 = time.wait({inner}, err: e1)\n            \
                 yield e2\n        }}\n        false => yield e1\n    }}\n}}\n"
            )
        };
        let (named, inline) = (text("    duration = 200 ms\n", "duration"), text("", "200 ms"));
        let mut harness = on(&named);
        assert_eq!(errors(&harness), Vec::<String>::new(), "`check` accepts it");
        let at = on_constant(&harness, E1, "200 ms");
        from_the_menu(&mut harness, at, ATTACH, None);
        in_one_step(&mut harness, &named, &inline);
        let mut harness = on(&named);
        let (from, home) = (on_constant(&harness, E1, "200 ms"), at_home(&harness, E1, "200 ms", "e1.duration"));
        drag(&mut harness, from, home, None);
        in_one_step(&mut harness, &named, &inline);
        let mut harness = on(&named);
        let (from, to_screen) = (on_constant(&harness, E1, "200 ms"), screen_of(&harness, E1.0, E1.1));
        drag(&mut harness, from, from + (to_screen(egui::pos2(0.0, 48.0)) - to_screen(egui::pos2(0.0, 0.0))), None);
        let (moved, labelled) = (text_of(&harness, path()), text("    #duration: duration = 200 ms\n", "duration"));
        let layout = moved.strip_prefix(labelled.as_str()).unwrap_or_else(|| panic!("the body:\n{moved}"));
        assert!(layout.starts_with("\nlayout {\n    node #duration at (") && layout.lines().count() == 4, "{moved}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), named);
    }
}

/// Notation 2.7, "Moving": an open wire leaves the constant, so the drag to its terminal only moves the constant: the entry of
/// its place changes, and the open wire and every line of the function stay.
#[test]
fn a_constant_that_an_open_wire_leaves_is_not_put_back() {
    let function = waits("    duration = 200 ms\n    err = time.wait(duration)\n");
    let open = "    wire duration -> ? at (220, 96)\n";
    let placed = format!("{function}\nlayout {{\n    node duration at (0, 120)\n{open}}}\n");
    let mut harness = on(&placed);
    let found = errors(&harness);
    assert!(matches!(found.as_slice(), [one] if one.contains("LC5025")), "the open wire alone: {found:?}");
    let (from, home) = (on_constant(&harness, ERR, "200 ms"), at_home(&harness, ERR, "200 ms", "err.duration"));
    drag(&mut harness, from, home, None);
    let moved = text_of(&harness, path());
    assert_ne!(moved, placed, "the drag moved it");
    let layout = moved.strip_prefix(function.as_str()).unwrap_or_else(|| panic!("the body:\n{moved}"));
    assert!(layout.starts_with("\nlayout {\n    node duration at (") && layout.ends_with(&format!(")\n{open}}}\n")), "{moved}");
}

/// Notation 2.6: a constant whose box has a size goes back by the menu, its entry of `layout` with it (commands.md 6.7,
/// `node.delete`), and undo gives the size back.
#[test]
fn an_enlarged_constant_goes_back_by_the_menu() {
    let text = |body: &str| format!("labcraft 1\n\nuse string\n\nfn main() -> (line: string) {{\n{body}}}\n");
    let sized = text("    parts = \"MEAS:VOLT:DC?\"\n    line = string.concat(parts, \"A\")\n");
    let sized = format!("{sized}\nlayout {{\n    node parts at (40, 32) size (120, 32)\n}}\n");
    let mut harness = on(&sized);
    let at = on_constant(&harness, ("line", "line, string.concat"), "\"MEAS:VOLT:DC?\"");
    from_the_menu(&mut harness, at, ATTACH, None);
    in_one_step(&mut harness, &sized, &text("    line = string.concat(\"MEAS:VOLT:DC?\", \"A\")\n"));
}

/// A `match` whose arms are `arms`, and `rest`, the lines after it; `z` has a place that the canvas names.
fn arms(before: &str, arms: &str, rest: &str) -> String {
    format!("labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (a: f64, z: f64) {{\n{before}    a = match on {{\n{arms}    }}\n{rest}}}\n")
}

const Z: (&str, &str) = ("z", "z, core.mul");

/// Notation 2.6: a constant detached inside an arm stays in that arm, the frame of its node, named `constant` since `b` says
/// nothing (2.7, "Moving").
#[test]
fn a_constant_detached_in_an_arm_stays_there() {
    let text = |lines: &str| {
        let arm = format!("        true => {{\n{lines}            yield s\n        }}\n        false => yield x\n");
        arms("", &arm, "    z = core.mul(x, 3.0)\n")
    };
    let inline = text("            s = core.add(x, 1.5)\n");
    let mut harness = on(&inline);
    let at = on_input(&harness, Z, "s.b");
    from_the_menu(&mut harness, at, DETACH, None);
    in_one_step(&mut harness, &inline, &text("            constant = 1.5\n            s = core.add(x, constant)\n"));
}

/// Notation 2.6: a `yield` takes the constant that it alone reads, in its own arm, here the second one.
#[test]
fn a_constant_goes_back_on_the_yield_of_its_arm() {
    let rest = "    z = core.mul(x, 3.0)\n";
    let named = arms("    gain = 1.5\n", "        true => yield 2.5\n        false => yield gain\n", rest);
    let mut harness = on(&named);
    let at = on_constant(&harness, Z, "1.5");
    from_the_menu(&mut harness, at, ATTACH, None);
    in_one_step(&mut harness, &named, &arms("", "        true => yield 2.5\n        false => yield 1.5\n", rest));
}

/// Two constants of one name, one in an arm, which hides the other there (R-3): each goes back on the input that reads it.
#[test]
fn a_constant_that_hides_another_goes_back_on_its_own_input() {
    let text = |lines: &str, rest: &str| {
        let arm = format!("        true => {{\n{lines}            yield s\n        }}\n        false => yield x\n");
        arms("", &arm, rest)
    };
    let (inner, outer) = ("            gain = 2.5\n            s = core.add(x, gain)\n", "    gain = 1.5\n    z = core.mul(x, gain)\n");
    let both = text(inner, outer);
    for (literal, written) in [("2.5", text("            s = core.add(x, 2.5)\n", outer)), ("1.5", text(inner, "    z = core.mul(x, 1.5)\n"))] {
        let mut harness = on(&both);
        let at = on_constant(&harness, Z, literal);
        from_the_menu(&mut harness, at, ATTACH, None);
        in_one_step(&mut harness, &both, &written);
    }
}

/// The text of `super::MAIN` with a named constant added, of this value.
fn with_constant(value: &str) -> String {
    super::MAIN.replace("    y = ", &format!("    constant = {value}\n    y = "))
}

/// The window on `super::MAIN`, its panel `Palette` open.
fn palette() -> Harness<'static, State> {
    let mut harness = on(super::MAIN);
    let tab = harness.query_all_by_label("Palette").map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 3);
    harness
}

/// The tile `tile` of the group `Constants` dropped on the empty canvas.
fn drop_tile(harness: &mut Harness<'_, State>, tile: &str) {
    let (output, _) = canvas_element(harness, "output result of a, f64");
    let start = harness.query_all_by_label(tile).map(|node| node.rect().center()).next().expect(tile);
    let name = format!("constants-tile-{}", tile.split(' ').next().unwrap_or_default());
    drag(harness, start, output + egui::vec2(40.0, 120.0), Some(&name));
    // The new drawing, which the window takes on a later frame (architecture 12.7).
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(harness, 6);
    shot(harness, &format!("{name}-dropped"));
}

/// The group `Constants` of the panel `Palette` (ide.md 4): a tile dropped is a named constant where it falls, which
/// checks. Escape keeps its first value, and one undo takes it away.
#[test]
fn a_constant_dragged_from_the_palette_is_a_named_constant() {
    for (tile, first) in [("number", "0.0"), ("text", "\"\""), ("true / false", "false"), ("array", "[0.0]")] {
        let mut harness = palette();
        drop_tile(&mut harness, tile);
        harness.key_press(Key::Escape);
        steps(&mut harness, 4);
        assert_eq!(body(&harness), with_constant(first), "{tile}");
        let text = text_of(&harness, path());
        assert!(text.contains("\nlayout {\n    node constant at ("), "{text}");
        assert_eq!(errors(&harness), Vec::<String>::new(), "{tile}");
        undo(&mut harness);
        assert_eq!(text_of(&harness, path()), super::MAIN, "{tile}");
    }
}

/// The constant dropped has its field open: what is typed there is its value.
#[test]
fn a_constant_dragged_from_the_palette_has_its_field_open() {
    for (tile, typed, written) in [("number", "2.5", "2.5"), ("text", "hi", "\"hi\""), ("array", "[1.5, 2.5]", "[1.5, 2.5]")] {
        let mut harness = palette();
        drop_tile(&mut harness, tile);
        harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
        steps(&mut harness, 2);
        harness.key_press(Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(body(&harness), with_constant(written), "{tile}");
    }
}

/// The constant `true / false` dropped has the list of its two values open, and a row clicked writes it.
#[test]
fn a_boolean_dragged_from_the_palette_has_its_list_open() {
    let mut harness = palette();
    drop_tile(&mut harness, "true / false");
    let row = harness.query_all_by_label("true").map(|node| node.rect().center()).next().expect("the row `true`");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(body(&harness), with_constant("true"));
}

/// The search of the panel `Palette` finds the tiles of the group `Constants` by their name.
#[test]
fn the_search_of_the_palette_finds_a_constant() {
    use egui_kittest::kittest::NodeT as _;
    let mut harness = palette();
    let field = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .find(|node| node.accesskit_node().placeholder() == Some("Search a function"))
        .map(|node| node.rect().center())
        .expect("the field of the palette");
    click_at(&mut harness, field, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("number".to_owned()));
    steps(&mut harness, 3);
    shot(&mut harness, "constants-tiles-search");
    assert_eq!(harness.query_all_by_label("true / false").count(), 0);
    drop_tile(&mut harness, "number");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert_eq!(body(&harness), with_constant("0.0"));
}
