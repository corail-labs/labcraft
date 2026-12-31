//! One list to add a node, a structure drawn by its two corners, and one that gives nothing (notation 2.7; scenarios 2, 3
//! and 6 of acceptance-0.8.0.md). Each text expected is written by hand from commands.md 9.6 and 9.11 and spec 5.2; what
//! `layout` holds is read where a scenario says it.

use egui_kittest::kittest::NodeT as _;

use super::*;

/// The program of scenario 3, with a boolean, an enumeration, an error, an array and a notifier to wire.
pub(super) const H: &str = "labcraft 1\n\nuse core\n\nfn h(\n    raw: f64,\n    offset: f64,\n    on: bool,\n    mode: Mode,\n    fault: error,\n    all: [f64],\n    level: notifier<f64>,\n) -> (high: bool) {\n    gained = core.mul(raw, 2.0)\n    value = core.add(gained, offset)\n    high = core.gt(value, 5.0)\n}\n";
pub(super) const LAYOUT: &str = "\nlayout {\n    node gained at (160, 160)\n    node high at (520, 160)\n    node value at (320, 168)\n}\n";
const MODE: &str = "labcraft 1\n\ntype Mode = enum {\n    Fast,\n    Slow,\n}\n";

pub(super) fn path() -> &'static str {
    "/p/h.lcf"
}

/// A window on the function `h` of `text`.
fn on(text: &str, prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text), ("/p/Mode.lct", MODE)]), prefs);
    harness.state().host.send("view.show_function", json!({ "function": "h" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

pub(super) fn on_h() -> Harness<'static, State> {
    on(&format!("{H}{LAYOUT}"), Prefs::default())
}

/// A point of the frame of the function, in units, on the screen: from the centres of two nodes on one line.
pub(super) fn unit(harness: &Harness<'_, State>, (x, y): (f32, f32)) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let origin = drawing.bodies[0].origin;
    let centre = |name: &str| {
        let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
        let of = |start: i64, size: i64, origin: i64| (start + size / 2 - origin) as f32 / 100.0;
        egui::pos2(of(placed.x, placed.width, origin.0), of(placed.y, placed.height, origin.1))
    };
    let shown = |name: &str, call: &str| canvas_element(harness, &format!("{name}, {call}")).0;
    let (a, b) = (centre("gained"), centre("high"));
    let (on_a, on_b) = (shown("gained", "core.mul"), shown("high", "core.gt"));
    let zoom = (on_b.x - on_a.x) / (b.x - a.x);
    on_a + (egui::pos2(x, y) - a) * zoom
}

/// An input on the screen, as `wire.connect` names it.
fn input_at(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let origin = drawing.bodies[0].origin;
    let names: Vec<&str> = drawing.ports.iter().filter(|port| port.input).map(|port| port.name.as_str()).collect();
    let port = drawing.ports.iter().find(|port| port.input && !port.frame && port.name == name).unwrap_or_else(|| panic!("no `{name}`: {names:?}"));
    unit(harness, ((port.x - origin.0) as f32 / 100.0, (port.y - origin.1) as f32 / 100.0))
}

/// The session draws the file again, as the watcher of the app asks it to, and its nodes glide there.
pub(super) fn redrawn(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 40);
}

fn key(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press(key);
    steps(harness, 3);
}

/// The button of the structure `word` in the list: whether it can be chosen.
fn offered(harness: &Harness<'_, State>, word: &str) -> bool {
    let node = harness.query_all_by_label(word).find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button);
    !node.unwrap_or_else(|| panic!("no button `{word}`")).accesskit_node().is_disabled()
}

fn shows(harness: &Harness<'_, State>, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

/// The body of the text, without its `layout`.
fn body(harness: &Harness<'_, State>) -> String {
    text_of(harness, path()).split("\nlayout {").next().unwrap_or_default().to_owned()
}

/// The body of the text without `line`, which it holds: its place among the others is that of spec 5.2.
pub(super) fn without(harness: &Harness<'_, State>, line: &str) -> String {
    let body = body(harness);
    assert!(body.contains(line), "{body}");
    body.replace(line, "")
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// The empty canvas under the nodes of [`H`], in units of its frame.
pub(super) const EMPTY: (f32, f32) = (240.0, 300.0);

/// Scenario 2, points 1 and 2.
#[test]
fn one_list_opens_from_space_a_right_click_and_a_wire() {
    let mut harness = on_h();
    let empty = unit(&harness, EMPTY);
    right_click(&mut harness, empty);
    shot(&mut harness, "list_at_rest");
    for word in ["match", "handle", "for", "loop", "events"] {
        assert!(offered(&harness, word), "{word}");
    }
    assert!(shows(&harness, "Functions") && shows(&harness, "core") && says(&harness, "Paste"));
    assert!(!shows(&harness, "core.abs") && !shows(&harness, "Recent"), "the libraries are folded, and nothing was inserted yet");

    // Down to `This project`, then `core`, which Right unfolds and Left folds.
    for _ in 0..12 {
        key(&mut harness, Key::ArrowDown);
        key(&mut harness, Key::ArrowRight);
        if shows(&harness, "core.abs") {
            break;
        }
        key(&mut harness, Key::ArrowLeft);
    }
    assert!(shows(&harness, "core.abs"), "Right unfolds a library");
    shot(&mut harness, "list_unfolded");
    key(&mut harness, Key::ArrowLeft);
    assert!(!shows(&harness, "core.abs"), "Left folds it");
    // A click unfolds it too: Enter then folds it, and what is typed still goes to the search.
    let core = harness.get_by_label("core").rect().center();
    click_at(&mut harness, core, Modifiers::NONE);
    assert!(shows(&harness, "core.abs"), "a click unfolds a library");
    key(&mut harness, Key::Enter);
    assert!(!shows(&harness, "core.abs") && shows(&harness, "core"), "the library clicked is the line chosen");
    click_at(&mut harness, core, Modifiers::NONE);
    // Typed: the answers alone, a structure among them by its name.
    harness.input_mut().events.push(egui::Event::Text("ma".to_owned()));
    steps(&mut harness, 3);
    assert!(shows(&harness, "match") && shows(&harness, "core.max") && !shows(&harness, "Functions"));
    shot(&mut harness, "list_typed");
    key(&mut harness, Key::Escape);
    assert!(!shows(&harness, "core.max"));
    // Space opens the same, without "Paste".
    let empty = unit(&harness, EMPTY);
    click_at(&mut harness, empty, Modifiers::NONE);
    key(&mut harness, Key::Space);
    assert!(offered(&harness, "loop") && shows(&harness, "Functions") && !says(&harness, "Paste"));
    type_then_enter(&mut harness, "abs");
    assert!(body(&harness).contains("    abs = core.abs()\n"));
    // What was inserted last is there at rest.
    key(&mut harness, Key::Space);
    assert!(shows(&harness, "Recent") && shows(&harness, "core.abs"));
    shot(&mut harness, "list_recent");
}

/// Notation 2.6: the operator typed puts its function first, in the list and in the list of `Palette`, and the row shows it.
#[test]
fn an_operator_finds_its_function_in_the_list_and_in_the_palette() {
    let mut harness = on(&format!("{H}{LAYOUT}"), Prefs { palette_list: true, ..Prefs::default() });
    let empty = unit(&harness, EMPTY);
    click_at(&mut harness, empty, Modifiers::NONE);
    key(&mut harness, Key::Space);
    harness.input_mut().events.push(egui::Event::Text("<=".to_owned()));
    steps(&mut harness, 3);
    assert!(shows(&harness, "core.le") && !shows(&harness, "core.lt"));
    // The search field holds the operator too, in a galley of its own.
    let painted = |harness: &Harness<'_, State>, text: &str| {
        harness.output().shapes.iter().filter(|found| matches!(&found.shape, egui::Shape::Text(shape) if shape.galley.text() == text)).count()
    };
    assert_eq!(painted(&harness, "<="), 2, "in the field and in the row");
    shot(&mut harness, "list_operator");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert!(body(&harness).contains("    le = core.le()\n"));
    palette_search(&mut harness, "*");
    assert!(shows(&harness, "core.mul") && !shows(&harness, "core.le"));
    assert_eq!(painted(&harness, "*"), 2, "in the field and in the row");
    shot(&mut harness, "palette_operator");
}

/// Scenario 2, point 1: ten rows at least, below the pointer near the top and above it near the bottom, and again once a
/// search cut the list short.
#[test]
fn the_list_shows_ten_rows_and_opens_upward_near_the_bottom() {
    let mut harness = on_h();
    for (y, name) in [(-30.0, "list_down"), (320.0, "list_up")] {
        let at = unit(&harness, (240.0, y));
        click_at(&mut harness, at, Modifiers::NONE);
        key(&mut harness, Key::Space);
        // A search of few answers, then none: the list is whole again.
        harness.input_mut().events.push(egui::Event::Text("abs".to_owned()));
        steps(&mut harness, 3);
        for _ in 0..3 {
            harness.key_press(Key::Backspace);
        }
        steps(&mut harness, 3);
        harness.input_mut().events.push(egui::Event::Text("co".to_owned()));
        steps(&mut harness, 4);
        let rows: Vec<egui::Rect> = harness
            .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label.starts_with("core.")))
            .map(|node| node.rect())
            .collect();
        assert!(rows.len() >= 10, "{name}: {} rows", rows.len());
        let field = harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .find(|node| node.accesskit_node().value().as_deref() == Some("co"))
            .unwrap()
            .rect();
        shot(&mut harness, name);
        let tenth = rows[9];
        assert!(tenth.max.y <= 800.0 && rows[0].min.y >= field.max.y, "{name}: {tenth:?}");
        assert_eq!(field.min.y > at.y, y < 0.0, "{name}: opened at {field:?} from {at:?}");
        key(&mut harness, Key::Escape);
    }
}

/// Scenario 2, point 3: what each wire keeps, the others greyed.
#[test]
fn a_wire_keeps_the_structures_that_take_it() {
    let mut harness = on_h();
    for (from, kept) in [
        ("input fault, error", &["handle"][..]),
        ("input all, [f64]", &["for"]),
        ("input on, bool", &["match"]),
        ("input mode, Mode", &["match"]),
        ("input level, notifier<f64>", &["events"]),
        ("input raw, f64", &[]),
    ] {
        let (start, _) = canvas_element(&harness, from);
        let to = unit(&harness, EMPTY);
        drag_from(&mut harness, start, to);
        let found: Vec<&str> = ["match", "handle", "for", "loop", "events"].into_iter().filter(|word| offered(&harness, word)).collect();
        assert_eq!(found, kept, "{from}");
        if from.contains("fault") {
            shot(&mut harness, "list_from_an_error");
        }
        key(&mut harness, Key::Escape);
    }
}

/// Scenario 2, point 4.
#[test]
fn the_setting_opens_a_menu_before_the_list() {
    let mut harness = on(&format!("{H}{LAYOUT}"), prefs_with(labcraft_engine::settings::RIGHT_CLICK, json!("menu")));
    let empty = unit(&harness, EMPTY);
    right_click(&mut harness, empty);
    assert!(!shows(&harness, "Functions") && says(&harness, "Paste"));
    let entry = harness.get_by_label_contains("Add a node…").rect().center();
    click_at(&mut harness, entry, Modifiers::NONE);
    assert!(shows(&harness, "Functions") && offered(&harness, "match"));
}

/// Chooses `word` in the list opened by Space on the empty canvas.
pub(super) fn choose(harness: &mut Harness<'_, State>, word: &str) {
    let empty = unit(harness, EMPTY);
    click_at(harness, empty, Modifiers::NONE);
    key(harness, Key::Space);
    let button = harness
        .query_all_by_label(word)
        .find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button)
        .unwrap_or_else(|| panic!("no button `{word}`"))
        .rect()
        .center();
    click_at(harness, button, Modifiers::NONE);
}

/// [`H`] with `gained` and `value` in a `match` on `selector`, the other arms after the first.
fn surrounded(selector: &str, first: &str, others: &str) -> String {
    H.replace(
        "    gained = core.mul(raw, 2.0)\n    value = core.add(gained, offset)\n",
        &format!(
            "    value = match {selector} {{\n        {first} => {{\n            gained = core.mul(raw, 2.0)\n            value2 = core.add(gained, offset)\n            yield value2\n        }}\n{others}    }}\n"
        ),
    )
}

/// Scenario 3, points 1 and 4: `match` drawn by two clicks around two nodes, then its first wire.
#[test]
fn a_match_is_drawn_around_two_nodes_and_its_first_wire_brings_its_arms() {
    let mut harness = on_h();
    let before = canvas_element(&harness, "gained, core.mul").0;
    choose(&mut harness, "match");
    assert!(says(&harness, "match: click the first corner"));
    let (from, to) = (unit(&harness, (80.0, 48.0)), unit(&harness, (456.0, 280.0)));
    click_at(&mut harness, from, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to));
    steps(&mut harness, 2);
    assert!(says(&harness, "match around 2 nodes: click the second corner"));
    shot(&mut harness, "structure_previewed");
    assert_eq!(body(&harness), H, "nothing is written before the second corner");
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 4);
    let drawn = surrounded("?", "_", "");
    assert_eq!(body(&harness), drawn);
    let text = text_of(&harness, path());
    assert!(text.contains("    node value at (80, 48)\n") && text.contains("    frame value size (376, 232)\n"), "{text}");
    // Where it was, but for the glide.
    redrawn(&mut harness);
    let after = canvas_element(&harness, "gained, core.mul").0;
    assert!(after.distance(before) < 2.0, "{before:?} {after:?}");
    shot(&mut harness, "structure_drawn");
    // A boolean, then an enumeration, on its hole: each one step.
    for (wire, selector, first, second) in [("input on, bool", "on", "true", "false"), ("input mode, Mode", "mode", "Mode.Fast", "Mode.Slow")] {
        let (start, _) = canvas_element(&harness, wire);
        let hole = input_at(&harness, "value");
        drag_from(&mut harness, start, hole);
        assert_eq!(body(&harness), surrounded(selector, first, &format!("        {second} => yield ?\n")));
        shot(&mut harness, &format!("first_wire_{selector}"));
        undo(&mut harness);
        assert_eq!(body(&harness), drawn, "one step");
        redrawn(&mut harness);
    }
}

/// The arms come whichever gesture draws the first wire (architecture 15.4), from a type of the project that is a boolean,
/// and with a wire from the dot of a constant (3 right of its box, 8 left of its terminal; notation 2.7) dropped on the hole.
#[test]
fn the_arms_come_with_a_boolean_of_the_project_and_with_a_pill() {
    let inside = "    both = core.and(on, true)\n    #m: _ = match ? {\n        _ => {}\n    }\n";
    let text = H.replace("    on: bool,\n", "    on: Flag,\n").replace("}\n", &format!("{inside}}}\n"));
    let layout = LAYOUT.replace("layout {\n", "layout {\n    node #m at (320, 300)\n    node both at (160, 300)\n");
    let files = [(path(), &*format!("{text}{layout}")), ("/p/Mode.lct", MODE), ("/p/Flag.lct", "labcraft 1\n\ntype Flag = bool\n")];
    let mut harness = harness_with(fake_with(&files), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "h" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    let hole = input_at(&harness, "#m");
    let (flag, _) = canvas_element(&harness, "input on, bool");
    let (pill, _) = canvas_element(&harness, "input b of both, bool, constant true");
    for (from, selector) in [(flag, "on"), (pill - egui::vec2(8.0, 0.0), "constant")] {
        drag_from(&mut harness, from, hole);
        steps(&mut harness, 3);
        let found = body(&harness);
        let head = format!("match {selector} {{\n        true => {{");
        assert!(found.contains(&head) && found.contains("\n        false => {"), "{selector}:\n{found}");
        undo(&mut harness);
        assert_eq!(body(&harness), text, "one step");
        redrawn(&mut harness);
    }
}

/// Scenario 3, points 2 and 3: a press, a drag and a release draw it too, a node half inside is taken, and Escape writes
/// nothing; a double-click, and Enter a second time, place it at its default size.
#[test]
fn a_structure_is_drawn_by_a_drag_and_placed_by_a_double_click_or_enter() {
    let mut harness = on_h();
    choose(&mut harness, "loop");
    key(&mut harness, Key::Escape);
    let (from, to) = (unit(&harness, (96.0, 48.0)), unit(&harness, (328.0, 180.0)));
    drag_from(&mut harness, from, to);
    assert_eq!(body(&harness), H, "Escape gave the tool up");
    choose(&mut harness, "match");
    let (from, to) = (unit(&harness, (96.0, 48.0)), unit(&harness, (328.0, 180.0)));
    drag_from(&mut harness, from, to);
    assert_eq!(body(&harness), surrounded("?", "_", ""), "the corner in the middle of `value` takes it");
    undo(&mut harness);
    redrawn(&mut harness);
    let empty = [
        ("match", "    #match_node: _ = match ? {\n        _ => {\n        }\n    }\n"),
        ("handle", "    #handle_node: _ = handle ? {\n        ok => {\n        }\n        _(other) => {\n        }\n    }\n"),
        ("for", "    #for_node: _ = for item in ? {}\n"),
        ("loop", "    #loop_node: _ = loop {\n        until ?\n    }\n"),
        ("events", "    #events_node: _ = events {\n        timeout 1 s => {\n        }\n    }\n"),
    ];
    for (word, line) in empty {
        choose(&mut harness, word);
        let at = unit(&harness, EMPTY);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for events in [vec![egui::Event::PointerMoved(at), button(true), button(false)], vec![button(true), button(false)]] {
            harness.input_mut().events.extend(events);
            steps(&mut harness, 1);
        }
        steps(&mut harness, 4);
        let text = text_of(&harness, path());
        assert_eq!(without(&harness, line), H, "{word}");
        assert!(
            text.contains(&format!("    frame #{word}_node size (")) && text.contains(&format!("    node #{word}_node at (240, 304)\n")),
            "{text}"
        );
        undo(&mut harness);
        redrawn(&mut harness);
    }
    // Space, Enter on the first structure, Enter again: at the pointer.
    let at = unit(&harness, EMPTY);
    click_at(&mut harness, at, Modifiers::NONE);
    key(&mut harness, Key::Space);
    key(&mut harness, Key::Enter);
    assert!(says(&harness, "match: click the first corner"));
    key(&mut harness, Key::Enter);
    steps(&mut harness, 3);
    assert!(text_of(&harness, path()).contains("    node #match_node at (240, 304)\n"), "{}", text_of(&harness, path()));
}

/// Scenario 3, point 5: a value that would close a cycle; nothing is written, and the status bar says why.
#[test]
fn a_structure_that_cannot_hold_its_nodes_says_why() {
    // `high`, moved beside `gained`, reads `value`, which stays outside.
    let layout = LAYOUT.replace("(520, 160)", "(160, 260)").replace("(320, 168)", "(520, 160)");
    let mut harness = on(&format!("{H}{layout}"), Prefs::default());
    let (gained, _) = canvas_element(&harness, "gained, core.mul");
    let (high, _) = canvas_element(&harness, "high, core.gt");
    click_at(&mut harness, high + egui::vec2(0.0, 60.0), Modifiers::NONE);
    key(&mut harness, Key::Space);
    key(&mut harness, Key::Enter);
    click_at(&mut harness, gained - egui::vec2(20.0, 20.0), Modifiers::NONE);
    click_at(&mut harness, high + egui::vec2(20.0, 20.0), Modifiers::NONE);
    steps(&mut harness, 4);
    assert_eq!(body(&harness), H);
    shot(&mut harness, "structure_refused");
    assert!(says(&harness, "the structure would read its own output"), "it says why");
}

/// A structure chosen from a wire takes it in place of its hole: an error, whose output has no name yet, and an array. The
/// arms of an enumeration come complete.
#[test]
fn a_structure_chosen_from_a_wire_reads_it() {
    let timed = H.replace("use core\n", "use core\nuse time\n").replace("    gained =", "    #wait: _ = time.wait(1 s)\n    gained =");
    let layout = LAYOUT.replace("layout {\n", "layout {\n    node #wait at (400, 260)\n");
    let mut harness = on(&format!("{timed}{layout}"), Prefs::default());
    let cases = [
        (
            "output err of #wait, error",
            "handle",
            "err",
            "    #handle_node: _ = handle err {\n        ok => {\n        }\n        _(other) => {\n        }\n    }\n",
        ),
        ("input all, [f64]", "for", "", "    #for_node: _ = for item in all {}\n"),
        (
            "input mode, Mode",
            "match",
            "",
            "    #match_node: _ = match mode {\n        Mode.Fast => {\n        }\n        Mode.Slow => {\n        }\n    }\n",
        ),
        ("input level, notifier<f64>", "events", "", "    #events_node: _ = events {\n        level(x) => {\n        }\n    }\n"),
    ];
    for (from, word, named, line) in cases {
        let (start, _) = canvas_element(&harness, from);
        let to = unit(&harness, (240.0, 320.0));
        drag_from(&mut harness, start, to);
        // The one it keeps is chosen.
        key(&mut harness, Key::Enter);
        shot(&mut harness, &format!("from_a_wire_{word}"));
        assert!(says(&harness, &format!("{word}: click the first corner")), "{word}");
        key(&mut harness, Key::Enter);
        steps(&mut harness, 4);
        let found = body(&harness);
        let wait = if named.is_empty() { "#wait: _ = time.wait(1 s)".to_owned() } else { format!("{named} = time.wait(1 s)") };
        assert!(found.contains(line) && found.contains(&wait), "{word}:\n{found}");
        undo(&mut harness);
        assert_eq!(body(&harness), timed, "one step");
        redrawn(&mut harness);
    }
}

/// Scenario 6: a wire from a value of an arm lights its inner right edge, and the drop there adds the output.
#[test]
fn a_wire_to_the_edge_of_an_arm_adds_its_output() {
    let inside = "    #m: _ = match on {\n        true => {\n            a = core.neg(raw)\n        }\n        false => {}\n    }\n";
    let text = H.replace("}\n", &format!("{inside}}}\n"));
    let layout = LAYOUT.replace("layout {\n", "layout {\n    frame #m size (240, 160)\n    node #m at (160, 280)\n");
    let mut harness = on(&format!("{text}{layout}"), Prefs::default());
    let from = harness
        .query_all_by(|node| node.label().is_some_and(|label| label.starts_with("output result of a,")))
        .map(|node| node.rect().center())
        .next()
        .expect("the output of `a`");
    let edge = unit(&harness, (400.0, 360.0));
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(from), button(from, true)]);
    steps(&mut harness, 1);
    for at in [from + (edge - from) / 2.0, edge] {
        harness.input_mut().events.push(egui::Event::PointerMoved(at));
        steps(&mut harness, 1);
    }
    shot(&mut harness, "new_output");
    harness.input_mut().events.push(button(edge, false));
    steps(&mut harness, 5);
    let after = "    #m: a2 = match on {\n        true => {\n            a = core.neg(raw)\n            yield a\n        }\n        false => yield ?\n    }\n";
    assert_eq!(without(&harness, after), H);
}

/// Notation 2.4 and spec 11: an arm gives the name of the `for` to a wire, so the `for` dragged by its header takes a label
/// (commands.md 9.2). The size of its frame, set by hand, stays under that label, and one undo gives the text back.
#[test]
fn a_structure_dragged_beside_a_line_of_its_name_keeps_its_size() {
    let text = |label: &str, entries: &str| {
        let inside = "    #m: _ = match on {\n        true => {\n            ys = all\n        }\n        false => {\n        }\n    }\n    value =";
        let last = format!("5.0)\n    {label}ys = for item in all {{\n        collect item\n    }}\n}}\n");
        format!("{}\nlayout {{\n{entries}}}\n", H.replace("5.0)\n}\n", &last).replace("    value =", inside))
    };
    let nodes = "    node gained at (160, 160)\n    node high at (520, 160)\n    node value at (320, 168)\n";
    let before = text("", &format!("    frame ys size (240, 160)\n    node #m at (480, 280)\n{nodes}    node ys at (160, 280)\n"));
    let mut harness = on(&before, Prefs::default());
    // Its header: in the middle of the frame, 3 under its top.
    let (from, to) = (unit(&harness, (280.0, 283.0)), unit(&harness, (320.0, 307.0)));
    drag_from(&mut harness, from, to);
    let after = text("#ys: ", &format!("    frame #ys size (240, 160)\n    node #m at (480, 280)\n    node #ys at (200, 304)\n{nodes}"));
    assert_eq!(text_of(&harness, path()), after);
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), before);
}

/// Commands.md 9.6 and spec 11: an arm gives the name `n` to a wire, so the canvas names the node `n` by its line, and `node n` is
/// still its entry. "Surround with loop" puts the node in the corner of the loop with a label and the view of that entry, and one
/// undo gives the text back.
#[test]
fn a_node_surrounded_beside_a_line_of_its_name_keeps_its_view() {
    let lines = "    #m: _ = match on {\n        true => {\n            n = raw\n        }\n        false => {\n        }\n    }\n    n = core.mul(raw, 3.0)\n    value =";
    let layout = LAYOUT
        .replace("layout {\n", "layout {\n    node #m at (480, 280)\n")
        .replace("    node value", "    node n at (160, 280) view compact\n    node value");
    let before = format!("{}{layout}", H.replace("    value =", lines));
    let mut harness = on(&before, Prefs::default());
    let (node, _) = canvas_element(&harness, "@22, core.mul");
    click_at(&mut harness, node, Modifiers::NONE);
    harness.state_mut().ide.ask("ide.surround_loop");
    steps(&mut harness, 4);
    let after = text_of(&harness, path());
    assert!(after.contains("_ = loop {\n        #n: n = core.mul(raw, 3.0)\n        until ?\n    }\n"), "{after}");
    assert!(after.contains("    node #n at (0, 0) view compact\n"), "{after}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, path()), before);
}

/// The structures are the first group of `Palette` (notation 2.7, ide.md 4): a click takes the tool, a drag places the
/// structure at its default size where it is dropped.
#[test]
fn a_structure_of_the_palette_is_clicked_or_dragged() {
    let mut harness = on_h();
    let tab = harness.query_all_by_label("Palette").map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 3);
    shot(&mut harness, "palette_structures");
    let tile = |harness: &Harness<'_, State>| {
        let node = harness.query_all_by_label("loop").find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button);
        node.expect("the tile of `loop`").rect().center()
    };
    let start = tile(&harness);
    click_at(&mut harness, start, Modifiers::NONE);
    assert!(says(&harness, "loop: click the first corner"));
    key(&mut harness, Key::Escape);
    // Its first corner put, the keyboard goes to the search of `Palette`: the tool is given up, and the gesture with it.
    let start = tile(&harness);
    click_at(&mut harness, start, Modifiers::NONE);
    let corner = unit(&harness, EMPTY);
    click_at(&mut harness, corner, Modifiers::NONE);
    assert!(says(&harness, "loop: click the second corner"));
    let search = harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, search, Modifiers::NONE);
    assert!(!says(&harness, "second corner"));
    let (start, to) = (tile(&harness), unit(&harness, EMPTY));
    drag_from(&mut harness, start, to);
    let line = "    #loop_node: _ = loop {\n        until ?\n    }\n";
    assert_eq!(without(&harness, line), H);
    assert!(text_of(&harness, path()).contains("    node #loop_node at (240, 304)\n"));
}

/// Whether the canvas paints the title `title`: that of a preview is in the shapes alone, not in the tree of AccessKit.
fn paints(harness: &Harness<'_, State>, title: &str) -> bool {
    harness.output().shapes.iter().any(|found| matches!(&found.shape, egui::Shape::Text(text) if text.galley.text() == title))
}

/// The structure taken as the tool, drawn from one corner towards another on the empty canvas, is previewed under `title`;
/// then Escape gives the tool up.
fn previews(harness: &mut Harness<'_, State>, title: &str) {
    let word = title.split(' ').next().unwrap_or_default();
    let (from, to) = (unit(harness, EMPTY), unit(harness, (320.0, 340.0)));
    click_at(harness, from, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to));
    steps(harness, 2);
    assert!(says(harness, &format!("{word}: click the second corner")), "{title}: the first corner is put");
    assert!(paints(harness, title), "{title}: the title previewed");
    key(harness, Key::Escape);
}

/// Each way to a new `for` previews the title that `structure.surround` writes (notation 2.7, "The preview is the frame
/// itself"): the list on the empty canvas, a wire, a click on the tile of `Palette` and a drag of that tile. By hand from
/// commands.md 9.6 and N-14: the element is named `item`, from a hole and from `all`, a name without a final `s`; the
/// function has an input `item`, so `item2`.
#[test]
fn each_way_to_a_new_for_previews_its_element_numbered() {
    let text = H.replace("    raw: f64,\n", "    raw: f64,\n    item: f64,\n");
    let mut harness = on(&format!("{text}{LAYOUT}"), Prefs::default());
    choose(&mut harness, "for");
    previews(&mut harness, "for item2 in ?");
    let (start, _) = canvas_element(&harness, "input all, [f64]");
    let to = unit(&harness, EMPTY);
    drag_from(&mut harness, start, to);
    // The structure that the wire keeps is chosen.
    key(&mut harness, Key::Enter);
    previews(&mut harness, "for item2 in all");
    let tab = harness.query_all_by_label("Palette").map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 3);
    let tile = |harness: &Harness<'_, State>| {
        let node = harness.query_all_by_label("for").find(|node| node.accesskit_node().role() == egui::accesskit::Role::Button);
        node.expect("the tile of `for`").rect().center()
    };
    let start = tile(&harness);
    click_at(&mut harness, start, Modifiers::NONE);
    previews(&mut harness, "for item2 in ?");
    assert!(!paints(&harness, "for item2 in ?"), "Escape gave the tool up");
    // The drag, held over the canvas before its drop.
    let (start, to) = (tile(&harness), unit(&harness, EMPTY));
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(start), button(start, true)]);
    steps(&mut harness, 1);
    for at in [start + (to - start) / 2.0, to] {
        harness.input_mut().events.push(egui::Event::PointerMoved(at));
        steps(&mut harness, 2);
    }
    assert!(paints(&harness, "for item2 in ?"), "the title previewed by the drag");
    shot(&mut harness, "structure_dragged");
    harness.input_mut().events.push(button(to, false));
    steps(&mut harness, 5);
    assert_eq!(without(&harness, "    #for_node: _ = for item2 in ? {}\n"), text, "written under the title previewed");
}

/// A `handle` chosen from an output is previewed on the name that the command writes (commands.md 9.6). By hand from N-14: the
/// function has an input `err`, so the output `err` of `#wait`, which has no name, gets `err2`; that of the other node has the
/// name `err`, as the output of the function that it gives, and keeps it.
#[test]
fn a_handle_from_an_output_is_previewed_on_the_name_that_its_value_has_or_gets() {
    let text = H
        .replace("use core\n", "use core\nuse time\n")
        .replace("    fault: error,\n", "    err: error,\n")
        .replace("-> (high: bool) {", "-> (high: bool, err: error) {")
        .replace("    gained =", "    #wait: _ = time.wait(1 s)\n    err = time.wait(2 s)\n    gained =");
    let layout = LAYOUT.replace("layout {\n", "layout {\n    node #wait at (400, 260)\n    node err at (520, 260)\n");
    let mut harness = on(&format!("{text}{layout}"), Prefs::default());
    for (from, title) in [("output err of err, error", "handle err"), ("output err of #wait, error", "handle err2")] {
        let (start, _) = canvas_element(&harness, from);
        let to = unit(&harness, EMPTY);
        drag_from(&mut harness, start, to);
        // The structure that the wire keeps is chosen.
        key(&mut harness, Key::Enter);
        previews(&mut harness, title);
    }
}

/// The structure taken as the tool, drawn from the corner `from` to the corner `to`, is previewed under `title` before its second
/// corner. The body of the text that the second corner writes.
fn drawn_under(harness: &mut Harness<'_, State>, title: &str, from: egui::Pos2, to: egui::Pos2) -> String {
    click_at(harness, from, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::PointerMoved(to));
    steps(harness, 2);
    assert!(says(harness, "click the second corner"), "{title}: the first corner is put");
    assert!(paints(harness, title), "{title}: the title previewed");
    click_at(harness, to, Modifiers::NONE);
    steps(harness, 4);
    body(harness)
}

/// A `for` chosen from the wire of `readings` and drawn around `reading`, which `y` reads outside, is written under the title
/// previewed (notation 2.7, "The preview is the frame itself"). By hand from commands.md 9.6 and N-14: the element of `readings` is
/// `reading`, taken, so `reading2`; the value `reading` takes a suffix inside, and `reading2` is taken, so `reading3`.
#[test]
fn a_for_from_a_wire_around_a_value_named_as_its_element_is_written_under_the_title_previewed() {
    let text = "labcraft 1\n\nfn h(a: f64, readings: [f64]) -> (y: f64) {\n    reading = helper(a)\n    y = helper(reading)\n}\n";
    let layout = "\nlayout {\n    node reading at (160, 160)\n    node y at (400, 160)\n}\n";
    let mut harness = on(&format!("{text}{layout}"), Prefs::default());
    let (start, _) = canvas_element(&harness, "input readings, [f64]");
    let (node, _) = canvas_element(&harness, "reading, helper");
    drag_from(&mut harness, start, node + egui::vec2(40.0, 140.0));
    assert!(offered(&harness, "for"), "the list opened by the wire");
    // The structure that the wire keeps is chosen.
    key(&mut harness, Key::Enter);
    let title = "for reading2 in readings";
    let beside = egui::vec2(60.0, 60.0);
    let after = drawn_under(&mut harness, title, node - beside, node + beside);
    let written = format!("    reading = {title} {{\n        reading3 = helper(a)\n        collect reading3\n    }}\n");
    assert_eq!(after, text.replace("    reading = helper(a)\n", &written));
}

/// A `match` chosen from an output `result` without a name is written under the title previewed. By hand from commands.md 9.6 and
/// N-14: `result` says nothing, so the output is named after its function, `lt`, not after that of the node `b` before it, and the
/// node keeps its label; the arms of a boolean are `true` and `false`, each with empty braces (spec 6.1).
#[test]
fn a_match_from_an_output_named_after_its_function_is_written_under_the_title_previewed() {
    let text = "labcraft 1\n\nuse core\n\nfn h(a: f64) -> () {\n    b = core.neg(a)\n    #n: _ = core.lt(a, 1.0)\n}\n";
    let layout = "\nlayout {\n    node #n at (160, 120)\n    node b at (160, 40)\n}\n";
    let mut harness = on(&format!("{text}{layout}"), Prefs::default());
    let (start, _) = canvas_element(&harness, "output result of #n, bool");
    let under = start + egui::vec2(0.0, 100.0);
    drag_from(&mut harness, start, under);
    assert!(offered(&harness, "match"), "the list opened by the wire");
    // The structure that the wire keeps is chosen.
    key(&mut harness, Key::Enter);
    let title = "match lt";
    let after = drawn_under(&mut harness, title, under, under + egui::vec2(80.0, 40.0));
    let written = format!(
        "    #n: lt = core.lt(a, 1.0)\n    #match_node: _ = {title} {{\n        true => {{\n        }}\n        false => {{\n        }}\n    }}\n"
    );
    assert_eq!(after, text.replace("    #n: _ = core.lt(a, 1.0)\n", &written));
}

/// A structure held as the tool while another program writes the file is previewed, and written, under the names that the new text
/// leaves (notation 2.7, "The preview is the frame itself"). By hand from commands.md 9.6 and N-14: the write gives the function
/// an input of the name that the structure would give, which takes the suffix 2.
#[test]
fn a_structure_held_while_the_file_changes_takes_the_names_of_the_new_text() {
    // From a hole, and from the wire of a terminal: the title or the tab painted, the input that the write adds, and the line written.
    let cases = [
        ("for", None, "item: f64", "for item2 in ?", "for item2 in ? {}\n"),
        ("for", Some("input all, [f64]"), "item: f64", "for item2 in all", "for item2 in all {}\n"),
        ("handle", None, "other: f64", "other2", "_(other2) => "),
        ("events", Some("input level, notifier<f64>"), "x: f64", "level(x2)", "level(x2) => "),
    ];
    for (word, wire, input, title, written) in cases {
        let mut harness = on_h();
        match wire {
            None => choose(&mut harness, word),
            Some(terminal) => {
                let (start, _) = canvas_element(&harness, terminal);
                let to = unit(&harness, EMPTY);
                drag_from(&mut harness, start, to);
                // The structure that the wire keeps is chosen.
                key(&mut harness, Key::Enter);
            }
        }
        let first = format!("{word}: click the first corner");
        assert!(says(&harness, &first), "{word}: the tool is taken");
        let text = H.replace("    raw: f64,\n", &format!("    raw: f64,\n    {input},\n"));
        harness.state().host.memory.put(path(), format!("{text}{LAYOUT}"));
        redrawn(&mut harness);
        assert!(shows(&harness, &format!("input {}", input.replace(": ", ", "))), "the window shows the text of the other program");
        assert!(says(&harness, &first), "{word}: the tool is still held");
        let (from, to) = (unit(&harness, EMPTY), unit(&harness, (320.0, 340.0)));
        click_at(&mut harness, from, Modifiers::NONE);
        harness.input_mut().events.push(egui::Event::PointerMoved(to));
        steps(&mut harness, 2);
        assert!(paints(&harness, title), "{title}: previewed before the second corner");
        click_at(&mut harness, to, Modifiers::NONE);
        steps(&mut harness, 4);
        assert!(body(&harness).contains(written), "{written}: {}", body(&harness));
    }
}

/// "Make it a carry" of the context menu of the notch of `k` on a `for` (notation 2.6, #785), the example of the issue: the
/// text written by hand from spec 6.2, R-3 and N-14, in one step that undo takes back byte for byte.
#[test]
fn the_notch_of_a_loop_makes_its_value_a_carry() {
    let before = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, k)\n        last t\n    }\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", before)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let notch = drawing.ports.iter().find(|port| port.notch && port.caption == "k").unwrap();
    let at = screen_of(&harness, "t", "t, core.add")(egui::pos2(notch.x as f32, notch.y as f32) / 100.0);
    click_with(&mut harness, at, egui::PointerButton::Secondary, egui::Modifiers::NONE);
    steps(&mut harness, 2);
    shot(&mut harness, "make-a-carry-menu");
    click_role(&mut harness, "Make it a carry", egui::accesskit::Role::Button);
    steps(&mut harness, 2);
    redrawn(&mut harness);
    shot(&mut harness, "make-a-carry-done");
    let after = before.replace("y = for x in xs {", "k2, y = for x in xs, carry k = k {");
    assert_eq!(text_of(&harness, "/p/main.lcf"), after);
    // What is left to do shows: the `next` terminal of the carry, on the right edge, misses its value (`LC4003`).
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let next = drawing.ports.iter().find(|port| port.name == "k2.next.k").expect("the `next` terminal");
    assert_eq!((next.part.as_str(), next.holds.clone()), ("carry k", labcraft_diagram::Holds::Missing));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), before, "one step");
}

/// "Make it a notch" of the context menu of the terminal of the carry `k` on the left edge of its `for` (notation 2.6,
/// #808), the example of the issue: the text written by hand from spec 6.2 and R-3, in one step that undo takes back byte
/// for byte.
#[test]
fn the_terminal_of_a_carry_makes_it_a_notch() {
    let before = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    k2, y = for x in xs, carry k = k {\n        t = core.add(x, k)\n        next k = t\n        last t\n    }\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", before)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let carry = drawing.ports.iter().find(|port| port.frame && !port.input && port.part == "carry k").unwrap();
    let at = screen_of(&harness, "t", "t, core.add")(egui::pos2(carry.x as f32, carry.y as f32) / 100.0);
    click_with(&mut harness, at, egui::PointerButton::Secondary, egui::Modifiers::NONE);
    steps(&mut harness, 2);
    shot(&mut harness, "make-a-notch-menu");
    click_role(&mut harness, "Make it a notch", egui::accesskit::Role::Button);
    steps(&mut harness, 2);
    redrawn(&mut harness);
    shot(&mut harness, "make-a-notch-done");
    let after = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    y = for x in xs {\n        t = core.add(x, k)\n        last t\n    }\n}\n";
    assert_eq!(text_of(&harness, "/p/main.lcf"), after);
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), before, "one step");
}

/// "Type…" of the context menu of the terminal of the carry `acc` (notation 2.6, #829): the list of types opens on the
/// type the carry has, chosen; `mV` searched gives `f64[mV]`, which Enter writes on the line of the carry, the wires kept,
/// in one step that undo takes back byte for byte. Then "No type" is first and greyed: `0 V` is an `f64[V]`, and the carry
/// would take it without a word (decision of the owner, 2026-12-22). The texts written by hand from spec 6.2 and 3.4.
#[test]
fn the_terminal_of_a_carry_changes_its_type() {
    let before = "labcraft 1\n\nuse core\n\nfn main(xs: [f64[V]]) -> (y: f64[V]) {\n    acc, y = for x in xs, carry acc = 0 V {\n        t = core.add(x, acc)\n        next acc = t\n        last t\n    }\n}\n";
    let after = before.replace("carry acc = 0 V", "carry acc: f64[mV] = 0 V");
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&[("/p/main.lcf", before)]), prefs_with("appearance.theme", json!(theme)));
        steps(&mut harness, 4);
        let open = |harness: &mut Harness<'_, State>| {
            let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
            let carry = drawing.ports.iter().find(|port| port.frame && !port.input && port.part == "carry acc").unwrap();
            let at = screen_of(harness, "t", "t, core.add")(egui::pos2(carry.x as f32, carry.y as f32) / 100.0);
            click_with(harness, at, egui::PointerButton::Secondary, egui::Modifiers::NONE);
            steps(harness, 2);
        };
        open(&mut harness);
        shot(&mut harness, &format!("carry-type-menu-{theme}"));
        click_role(&mut harness, "Type…", egui::accesskit::Role::Button);
        steps(&mut harness, 3);
        assert!(harness.query_by_label_contains("A new type for the carry acc").is_some(), "the list of types is open");
        harness.input_mut().events.push(egui::Event::Text("mV".to_owned()));
        steps(&mut harness, 2);
        shot(&mut harness, &format!("carry-type-list-{theme}"));
        harness.key_press(Key::Enter);
        steps(&mut harness, 2);
        redrawn(&mut harness);
        shot(&mut harness, &format!("carry-type-done-{theme}"));
        assert_eq!(text_of(&harness, "/p/main.lcf"), after);
        // "No type" now: first, greyed; Enter keeps the type chosen, which the list opened on.
        open(&mut harness);
        click_role(&mut harness, "Type…", egui::accesskit::Role::Button);
        steps(&mut harness, 3);
        assert!(harness.query_by_label_contains("No type").is_some(), "\"No type\" is in the list");
        shot(&mut harness, &format!("carry-type-no-type-{theme}"));
        harness.key_press(Key::Enter);
        steps(&mut harness, 2);
        redrawn(&mut harness);
        assert_eq!(text_of(&harness, "/p/main.lcf"), after, "Enter keeps the type");
        undo(&mut harness);
        assert_eq!(text_of(&harness, "/p/main.lcf"), before, "one step");
    }
}

/// The middle on the screen of the square of a terminal of `main`, whose terminals `xs` and `y` give the scale.
pub(super) fn square_at(harness: &Harness<'_, State>, found: &dyn Fn(&labcraft_diagram::Port) -> bool) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    // From the units of the drawing to the screen, by the two terminals of the function that AccessKit names.
    let port = |found: &dyn Fn(&labcraft_diagram::Port) -> bool| {
        let port = drawing.ports.iter().find(|port| found(port)).unwrap();
        egui::vec2(port.x as f32, port.y as f32) / 100.0
    };
    let (xs, y) = (port(&|port| port.name == "xs" && port.placed.is_none()), port(&|port| port.name == "output y"));
    let (xs_shown, _) = canvas_element(harness, "input xs, [f64]");
    let (y_shown, _) = canvas_element(harness, "output y, f64");
    let zoom = (y_shown.x - xs_shown.x) / (y.x - xs.x);
    let square = drawing.ports.iter().find(|port| found(port)).unwrap().square.unwrap();
    let at = egui::vec2((square.0 + square.2 / 2) as f32, (square.1 + square.3 / 2) as f32) / 100.0;
    xs_shown + (at - xs) * zoom
}

/// A click on the square of a `collect`, then Delete, removes it with its output; on the square of an outer value, Delete removes nothing
/// and the status bar says why (notation 2.6, #1098).
#[test]
fn delete_on_a_square_removes_the_part_or_says_why() {
    const LOOP: &str = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], k: f64) -> (y: f64) {\n    all, y = for x in xs {\n        w = core.mul(x, k)\n        collect w\n        last w\n    }\n}\n";
    let mut harness = harness(fake_with(&[("/p/main.lcf", LOOP)]));
    steps(&mut harness, 4);
    let (outer, collect) = (square_at(&harness, &|port| port.notch && port.caption == "k"), square_at(&harness, &|port| port.part == "collect all"));
    click_at(&mut harness, outer, egui::Modifiers::NONE);
    steps(&mut harness, 2);
    harness.key_press(egui::Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), LOOP);
    assert!(harness.query_by_label_contains("`k` enters as it is").is_some(), "the status bar says why");
    click_at(&mut harness, collect, egui::Modifiers::NONE);
    steps(&mut harness, 2);
    harness.key_press(egui::Key::Delete);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(!text.contains("collect") && text.contains("        last w\n"), "{text}");
}
