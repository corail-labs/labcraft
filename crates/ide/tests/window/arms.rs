//! The arms of an `events` from a list (notation 2.7; scenario 9 of acceptance-0.8.0.md). Each text expected is written by
//! hand from commands.md 6.7 and 9.1 and spec 5.2 and 6.5.

use egui_kittest::kittest::NodeT as _;

use super::*;

/// A notifier, an element parameter, a panel with two numbers and a button, and an `events` that hears one number.
const BENCH: &str = "labcraft 1\n\nuse core\nuse notifier\n\nfn bench(level: element f64) -> (seen: f64) {\n    quit = notifier.new<bool>(false)\n    seen = events {\n        voltage(v) => {\n            twice = core.mul(v, 2.0)\n            yield twice\n        }\n    }\n}\n\npanel {\n    control gain: numeric(default: 0.0)\n    control stop: button\n    control voltage: numeric(default: 0.0)\n}\n";

fn path() -> &'static str {
    "/p/bench.lcf"
}

fn on(text: &str, prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(path(), text)]), prefs);
    harness.state().host.send("view.show_function", json!({ "function": "bench" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// [`BENCH`] with `arm` after the first one.
fn with_arm(arm: &str) -> String {
    BENCH.replace("            yield twice\n        }\n", &format!("            yield twice\n        }}\n        {arm}\n"))
}

fn body(harness: &Harness<'_, State>) -> String {
    text_of(harness, path()).split("\nlayout {").next().unwrap_or_default().to_owned()
}

/// The last tab of the `events`, and the `+` after it (notation 2.6), on the screen: from the centres of `quit` and of the
/// structure, which the canvas names.
fn tabs(harness: &Harness<'_, State>) -> (egui::Pos2, egui::Pos2) {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let placed = |name: &str| drawing.placed.iter().position(|placed| placed.name == name).unwrap();
    let centre = |at: usize| {
        let node = &drawing.placed[at];
        egui::pos2((node.x + node.width / 2) as f32, (node.y + node.height / 2) as f32) / 100.0
    };
    let seen = placed("seen");
    let (a, b) = (centre(placed("quit")), centre(seen));
    let shown = |start: &str| {
        let node = harness
            .query_all_by(|node| node.role() == egui::accesskit::Role::ListBoxOption && node.label().is_some_and(|label| label.starts_with(start)));
        node.map(|node| node.rect().center()).next().unwrap_or_else(|| panic!("no `{start}` on the canvas"))
    };
    let (on_a, on_b) = (shown("quit, "), shown("seen, "));
    let zoom = (on_b.x - on_a.x) / (b.x - a.x);
    let last = drawing.tabs.iter().filter(|tab| tab.structure == seen).max_by_key(|tab| tab.x + tab.width).unwrap();
    let units = |x: i64, y: i64| egui::pos2(x as f32, y as f32) / 100.0;
    let tab = units(last.x + last.width / 2, last.y + last.height / 2);
    let plus = units(last.x + last.width, last.y) + egui::vec2(4.0, 0.0) + egui::Vec2::splat(last.height as f32 / 200.0);
    (on_a + (tab - a) * zoom, on_a + (plus - a) * zoom)
}

fn click_plus(harness: &mut Harness<'_, State>) {
    let (_, plus) = tabs(harness);
    click_at(harness, plus, Modifiers::NONE);
    steps(harness, 2);
}

fn shows(harness: &Harness<'_, State>, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

fn click_on(harness: &mut Harness<'_, State>, label: &str) {
    let at = harness.get_by_label(label).rect().center();
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 4);
}

fn key(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press(key);
    steps(harness, 3);
}

fn redrawn(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 40);
}

/// The rows of the list, as a screen reader names them, in the order of the screen.
fn rows(harness: &Harness<'_, State>) -> Vec<String> {
    let arms = ["gain(x)", "stop", "level(x)", "quit(x)", "timeout 1 s", "Type it…"];
    let mut found: Vec<(f32, String)> = harness
        .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| arms.contains(&label.as_ref())))
        .map(|node| (node.rect().min.y, node.accesskit_node().label().unwrap_or_default()))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

/// The arm of the `events` `seen` shown in tabs, as the view state of the session holds it.
fn arm_shown(harness: &Harness<'_, State>) -> Option<usize> {
    let session = harness.state().host.session.borrow();
    let shown = &session.view().main;
    let key = shown.drawing.as_ref()?.placed.iter().find(|placed| placed.name == "seen")?.key.clone();
    shown.arms.get(&key).copied()
}

/// Scenario 9: the list of the `+`, in its order, and the arm that each line writes, with a hole for the output, in one
/// step; the arm chosen, second of the `events`, is the one shown (decision of the owner, 2026-12-17).
#[test]
fn the_plus_lists_the_arms_and_one_chosen_is_written() {
    let mut harness = on(BENCH, Prefs::default());
    click_plus(&mut harness);
    assert_eq!(rows(&harness), ["gain(x)", "stop", "level(x)", "quit(x)", "timeout 1 s", "Type it…"]);
    assert!(shows(&harness, "Controls") && shows(&harness, "Element parameters") && shows(&harness, "Notifiers"));
    shot(&mut harness, "arms_list");
    key(&mut harness, Key::Escape);
    assert!(rows(&harness).is_empty());
    assert_eq!(body(&harness), BENCH, "Escape writes nothing");
    // By a click, each in turn.
    for arm in ["gain(x)", "stop", "level(x)", "quit(x)", "timeout 1 s"] {
        click_plus(&mut harness);
        click_on(&mut harness, arm);
        assert_eq!(body(&harness), with_arm(&format!("{arm} => yield ?")));
        steps(&mut harness, 2);
        assert_eq!(arm_shown(&harness), Some(1), "{arm} is shown");
        if arm == "gain(x)" {
            redrawn(&mut harness);
            shot(&mut harness, "arms_picked");
        }
        undo(&mut harness);
        assert_eq!(body(&harness), BENCH, "one step");
        redrawn(&mut harness);
    }
    // A click elsewhere closes it.
    click_plus(&mut harness);
    let away = harness.get_by_label("Controls").rect().left_top() + egui::vec2(20.0, 420.0);
    click_at(&mut harness, away, Modifiers::NONE);
    assert!(rows(&harness).is_empty());
    assert_eq!(body(&harness), BENCH);
}

/// The keys of the list, as those of quick insertion: the arrows go round, Enter writes, a search narrows, and "Type it…"
/// opens the field of notation 2.6 on what was searched.
#[test]
fn the_keys_choose_an_arm_and_type_it_opens_the_field() {
    let mut harness = on(BENCH, Prefs::default());
    click_plus(&mut harness);
    key(&mut harness, Key::ArrowDown);
    key(&mut harness, Key::Enter);
    assert_eq!(body(&harness), with_arm("stop => yield ?"));
    redrawn(&mut harness);
    // Up from the first line is "Type it…", then the last arm.
    click_plus(&mut harness);
    key(&mut harness, Key::ArrowUp);
    key(&mut harness, Key::ArrowUp);
    key(&mut harness, Key::Enter);
    assert_eq!(body(&harness), with_arm("stop => yield ?\n        timeout 1 s => yield ?"));
    redrawn(&mut harness);
    // Without a `stop` or a `timeout` left; a search keeps `quit(x)`, then chooses "Type it…" for another name of its value.
    click_plus(&mut harness);
    assert_eq!(rows(&harness), ["gain(x)", "level(x)", "quit(x)", "Type it…"]);
    harness.input_mut().events.push(egui::Event::Text("QU".to_owned()));
    steps(&mut harness, 3);
    assert_eq!(rows(&harness), ["quit(x)", "Type it…"]);
    assert!(!shows(&harness, "Notifiers"), "the titles go once something is typed");
    harness.input_mut().events.push(egui::Event::Text("it(asked)".to_owned()));
    steps(&mut harness, 3);
    assert_eq!(rows(&harness), ["quit(x)", "Type it…"]);
    key(&mut harness, Key::Enter);
    let typed =
        harness.query_all_by_role(egui::accesskit::Role::TextInput).any(|node| node.accesskit_node().value().as_deref() == Some("QUit(asked)"));
    assert!(typed, "the field opens on what was searched");
    key(&mut harness, Key::Escape);
    assert_eq!(body(&harness), with_arm("stop => yield ?\n        timeout 1 s => yield ?"));
    // Straight from the line, the field is empty, and Enter writes what is typed in it.
    click_plus(&mut harness);
    click_on(&mut harness, "Type it…");
    type_then_enter(&mut harness, "quit(asked)");
    assert_eq!(body(&harness), with_arm("stop => yield ?\n        timeout 1 s => yield ?\n        quit(asked) => yield ?"));
}

/// "With its value" in the context menu of a tab: `voltage(v)` becomes `voltage`, and what read `v` gets a hole; then
/// checked again, under a free name; a `timeout` has no such entry. "Add arm…" of the same menu opens the list.
#[test]
fn with_its_value_takes_the_value_away_and_leaves_a_hole() {
    let mut harness = on(BENCH, Prefs::default());
    let menu = |harness: &mut Harness<'_, State>| {
        let (tab, _) = tabs(harness);
        click_with(harness, tab, egui::PointerButton::Secondary, Modifiers::NONE);
        steps(harness, 3);
    };
    let checked = |harness: &Harness<'_, State>| harness.get_by_label("With its value").accesskit_node().toggled();
    menu(&mut harness);
    assert_eq!(checked(&harness), Some(egui::accesskit::Toggled::True));
    shot(&mut harness, "arms_menu");
    click_on(&mut harness, "With its value");
    let without = BENCH.replace("voltage(v)", "voltage").replace("core.mul(v, 2.0)", "core.mul(?, 2.0)");
    assert_eq!(body(&harness), without);
    redrawn(&mut harness);
    menu(&mut harness);
    assert_eq!(checked(&harness), Some(egui::accesskit::Toggled::False));
    click_on(&mut harness, "With its value");
    assert_eq!(body(&harness), without.replace("voltage =>", "voltage(x) =>"), "the hole stays");
    undo(&mut harness);
    undo(&mut harness);
    assert_eq!(body(&harness), BENCH, "one step each");
    redrawn(&mut harness);
    menu(&mut harness);
    click_on(&mut harness, "Add arm…");
    assert!(shows(&harness, "Notifiers"));
    click_on(&mut harness, "timeout 1 s");
    redrawn(&mut harness);
    // The tab of the `timeout`, the last.
    menu(&mut harness);
    assert!(shows(&harness, "Remove arm `timeout 1 s`") && !shows(&harness, "With its value"));
}

/// A `handle` whose last arm gives its error out; a notifier `quit`, which [`tabs`] places it from.
const HANDLE: &str = "labcraft 1\n\nuse notifier\n\nfn bench(e: error) -> (seen: error) {\n    quit = notifier.new<bool>(false)\n    seen = handle e {\n        ok => yield none\n        _(other) => yield other\n    }\n}\n";

/// "With its value" in the context menu of the last tab of a `handle` (notation 2.6, #828), which the menu names `other`
/// as its tab does: `_(other)` becomes `_`, and what read `other` gets a hole; checked again, `_(other)`. One step each.
#[test]
fn with_its_value_on_the_last_arm_of_a_handle() {
    let mut harness = on(HANDLE, Prefs::default());
    let menu = |harness: &mut Harness<'_, State>| {
        let (tab, _) = tabs(harness);
        click_with(harness, tab, egui::PointerButton::Secondary, Modifiers::NONE);
        steps(harness, 3);
    };
    let checked = |harness: &Harness<'_, State>| harness.get_by_label("With its value").accesskit_node().toggled();
    menu(&mut harness);
    assert_eq!(checked(&harness), Some(egui::accesskit::Toggled::True));
    assert!(shows(&harness, "Edit patterns of `other`…"), "the tab says `other` once");
    shot(&mut harness, "handle_menu-light");
    if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() {
        let mut dark = on(HANDLE, prefs_with("appearance.theme", json!("dark")));
        menu(&mut dark);
        shot(&mut dark, "handle_menu-dark");
    }
    click_on(&mut harness, "With its value");
    let without = HANDLE.replace("_(other) => yield other", "_ => yield ?");
    assert_eq!(body(&harness), without);
    redrawn(&mut harness);
    menu(&mut harness);
    assert_eq!(checked(&harness), Some(egui::accesskit::Toggled::False));
    click_on(&mut harness, "With its value");
    assert_eq!(body(&harness), HANDLE.replace("yield other", "yield ?"), "the hole stays");
    undo(&mut harness);
    undo(&mut harness);
    assert_eq!(body(&harness), HANDLE, "one step each");
}

/// Every source with its arm: the list says so, and "Type it…" is its only line.
#[test]
fn with_no_arm_left_the_list_says_so() {
    let arms =
        "gain(a) => yield a\n        stop => yield 0.0\n        level(l) => yield l\n        quit => yield 0.0\n        timeout 1 s => yield 0.0";
    let mut harness = on(&with_arm(arms), Prefs::default());
    click_plus(&mut harness);
    assert_eq!(rows(&harness), ["Type it…"]);
    assert!(shows(&harness, "No control or notifier without an arm"));
    shot(&mut harness, "arms_none_left");
}

/// The list in the dark theme, whose colour of a notifier is that of its tab: for the picture.
#[test]
fn the_list_opens_in_the_dark_theme() {
    let mut harness = on(BENCH, prefs_with("appearance.theme", json!("dark")));
    click_plus(&mut harness);
    assert_eq!(rows(&harness).len(), 6);
    shot(&mut harness, "arms_list_dark");
}

/// Two `events` of one name, in two loops, as the two `halt` of `examples/soak_bench`: the name alone is `edit.ambiguous`, and
/// the window names each by its line (commands.md 9.2), so that each gets its own arm.
#[test]
fn two_events_of_one_name_get_each_their_arm() {
    let of = |label: &str, arms: &str| format!("    #{label}: _ = loop {{\n        halt = events {{\n{arms}        }}\n        until halt\n    }}\n");
    let text = |a: &str, b: &str| {
        format!(
            "labcraft 1\n\nfn bench() -> () {{\n{}{}}}\n\npanel {{\n    control gain: numeric(default: 0.0)\n    control stop: button\n}}\n",
            of("a", a),
            of("b", b)
        )
    };
    let stop = "            stop => yield true\n";
    let before = text(stop, stop);
    let mut harness = on(&before, Prefs::default());
    for (structure, expected) in
        [(0, text(&format!("{stop}            gain(x) => yield ?\n"), stop)), (1, text(stop, &format!("{stop}            gain(x) => yield ?\n")))]
    {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let mut names: Vec<(u32, String)> = drawing
            .placed
            .iter()
            .filter(|placed| placed.holds.iter().any(|&body| drawing.bodies[body].events))
            .map(|placed| (placed.line, placed.name.clone()))
            .collect();
        names.sort();
        assert!(names.len() == 2 && names.iter().all(|(line, name)| *name == format!("@{line}")), "{names:?}");
        harness.state().host.send("view.select", json!({ "function": "bench", "nodes": [names[structure].1] })).take().unwrap().unwrap();
        steps(&mut harness, 3);
        harness.state_mut().ide.ask("ide.add_arm");
        steps(&mut harness, 3);
        assert_eq!(rows(&harness), ["gain(x)", "timeout 1 s", "Type it…"]);
        key(&mut harness, Key::Enter);
        assert_eq!(body(&harness), expected);
        undo(&mut harness);
        assert_eq!(body(&harness), before);
        redrawn(&mut harness);
    }
}

/// An `events` drawn from the wire of a notifier (notation 2.7) binds its value as its list does: `x2` beside a control named
/// `x`, whose name no value takes (R-1).
#[test]
fn an_events_drawn_from_a_wire_leaves_the_names_of_the_elements() {
    let head = "labcraft 1\n\nfn bench(level: notifier<f64>) -> () {\n";
    let tail = "}\n\npanel {\n    control x: numeric(default: 0.0)\n}\n";
    let layout = "\nlayout {\n    frame size (640, 400)\n}\n";
    let mut harness = on(&format!("{head}{tail}{layout}"), Prefs::default());
    let (start, _) = canvas_element(&harness, "input level, notifier<f64>");
    drag_from(&mut harness, start, start + egui::vec2(120.0, 60.0));
    key(&mut harness, Key::Enter);
    key(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(body(&harness), format!("{head}    #events_node: _ = events {{\n        level(x2) => {{\n        }}\n    }}\n{tail}"));
}

/// "Add arm…" of the command palette, on the `events` selected, opens the same list (notation 2.6).
#[test]
fn add_arm_of_the_palette_opens_the_list() {
    let mut harness = on(BENCH, Prefs::default());
    harness.state().host.send("view.select", json!({ "function": "bench", "nodes": ["seen"] })).take().unwrap().unwrap();
    steps(&mut harness, 3);
    harness.state_mut().ide.ask("ide.add_arm");
    steps(&mut harness, 3);
    assert_eq!(rows(&harness).len(), 6);
    key(&mut harness, Key::Enter);
    assert_eq!(body(&harness), with_arm("gain(x) => yield ?"));
}
