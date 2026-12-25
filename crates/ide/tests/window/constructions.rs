//! A construction on the canvas (notation 3.1, #963): dropped from the list it is a block whose fields take wires, and one of
//! constants is unfolded and folded from its menu. Each text expected is written by hand from spec 5.1: a field that nothing
//! feeds is `?`, and a wire writes the name of its value there.

use super::*;

const SETTINGS: &str = "labcraft 1\n\ntype Settings = struct { name: string, gain: f64, limits: [f64], enabled: bool }\n";
const MAIN: &str = "labcraft 1\n\nuse core\n\nfn main(gain: f64) -> (y: f64) {\n    y = core.mul(gain, 2.0)\n}\n";
const OF_CONSTANTS: &str = "labcraft 1\n\nuse core\n\nfn main(gain: f64) -> (s: Settings, y: f64) {\n    s = Settings { name: \"a\", gain: 1.0, limits: [0.0, 5.0], enabled: true }\n    y = core.mul(gain, 2.0)\n}\n";
const PATH: &str = "/p/main.lcf";

fn on(text: &str) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[(PATH, text), ("/p/Settings.lct", SETTINGS)]), Prefs::default());
    harness.state().host.send("view.show_function", json!({ "function": "main" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness
}

/// The ports of the drawing shown that `of` keeps: the name of each, and where it is on the screen.
fn ports(harness: &Harness<'_, State>, of: impl Fn(&labcraft_diagram::Port) -> bool) -> Vec<(String, egui::Pos2)> {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let on_screen = screen_of(harness, "y", "y, core.mul");
    let found = drawing.ports.iter().filter(|port| of(port));
    found.map(|port| (port.name.clone(), on_screen(egui::pos2(port.x as f32, port.y as f32) / 100.0))).collect()
}

/// The title of the node `node` on the screen, away from its terminals.
fn on_title(harness: &Harness<'_, State>, node: &str) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let placed = drawing.placed.iter().find(|placed| placed.name == node).unwrap();
    screen_of(harness, "y", "y, core.mul")(egui::pos2((placed.x + placed.width / 2) as f32, (placed.y + 600) as f32) / 100.0)
}

/// The inputs of the node `node`.
fn inputs(harness: &Harness<'_, State>, node: &str) -> Vec<(String, egui::Pos2)> {
    let fields = format!("{node}.");
    ports(harness, |port| port.input && port.name.starts_with(&fields))
}

fn names(ports: &[(String, egui::Pos2)]) -> Vec<&str> {
    ports.iter().map(|(name, _)| name.as_str()).collect()
}

/// The session draws the file again, as the watcher of the app asks it to, and its nodes glide there.
fn redrawn(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 40);
}

/// `Settings` dropped on the empty canvas shows its four fields, and a wire from the input `gain` goes on its `gain`.
#[test]
fn a_struct_dropped_takes_a_wire_on_a_field() {
    let mut harness = on(MAIN);
    let (on_y, _) = canvas_element(&harness, "y, core.mul");
    click_at(&mut harness, on_y + egui::vec2(40.0, 200.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "Settings");
    let dropped = "    settings = Settings { name: ?, gain: ?, limits: ?, enabled: ? }\n";
    assert!(text_of(&harness, PATH).contains(dropped), "{}", text_of(&harness, PATH));
    redrawn(&mut harness);
    let fields = inputs(&harness, "settings");
    assert_eq!(names(&fields), ["settings.name", "settings.gain", "settings.limits", "settings.enabled"]);
    let from = ports(&harness, |port| port.frame && !port.input && port.value == "gain");
    drag_from(&mut harness, from[0].1, fields[1].1);
    let wired = "    settings = Settings { name: ?, gain: gain, limits: ?, enabled: ? }\n";
    assert!(text_of(&harness, PATH).contains(wired), "{}", text_of(&harness, PATH));
}

/// A struct with one hole left stays its block when a constant is typed there, the last one, and after an undo and a redo;
/// only "Fold" folds it. The same text in a project just opened is folded.
#[test]
fn a_struct_stays_open_when_its_last_hole_is_filled() {
    let holed = OF_CONSTANTS.replace("gain: 1.0", "gain: ?");
    let all = ["s.name", "s.gain", "s.limits", "s.enabled"];
    let mut harness = on(&holed);
    let fields = inputs(&harness, "s");
    assert_eq!(names(&fields), all);
    click_at(&mut harness, fields[1].1, Modifiers::NONE);
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    type_then_enter(&mut harness, "1.0");
    assert_eq!(text_of(&harness, PATH), OF_CONSTANTS);
    redrawn(&mut harness);
    assert_eq!(names(&inputs(&harness, "s")), all, "the last hole filled");
    for (command, text) in [("history.undo", holed.as_str()), ("history.redo", OF_CONSTANTS)] {
        harness.state().host.session.borrow_mut().execute(command, &json!({})).unwrap();
        assert_eq!(text_of(&harness, PATH), text);
        redrawn(&mut harness);
        assert_eq!(names(&inputs(&harness, "s")), all, "{command}");
    }
    let at = on_title(&harness, "s");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    menu_entry(&harness, "Fold").click();
    steps(&mut harness, 40);
    redrawn(&mut harness);
    assert_eq!(names(&inputs(&harness, "s")), Vec::<&str>::new(), "folded, and drawn again so");
    assert_eq!(names(&inputs(&on(OF_CONSTANTS), "s")), Vec::<&str>::new(), "opened again");
}

/// "Unfold" shows the block of a construction of constants and "Fold" folds it again, one entry at a time; the file and the
/// history do not change. Another node has neither.
#[test]
fn a_construction_of_constants_unfolds_and_folds_from_its_menu() {
    let mut harness = on(OF_CONSTANTS);
    let history = history_labels(&harness);
    assert_eq!(names(&inputs(&harness, "s")), Vec::<&str>::new(), "folded by default");
    for (entry, other, fields) in [
        ("Unfold", "Fold", vec!["s.name", "s.gain", "s.limits", "s.enabled"]),
        ("Fold", "Unfold", Vec::new()),
        ("Unfold", "Fold", vec!["s.name", "s.gain", "s.limits", "s.enabled"]),
    ] {
        let at = on_title(&harness, "s");
        click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        assert!(find_entry(&harness, other).is_none(), "{other} beside {entry}");
        menu_entry(&harness, entry).click();
        steps(&mut harness, 40);
        assert_eq!(names(&inputs(&harness, "s")), fields, "{entry}");
    }
    assert_eq!(text_of(&harness, PATH), OF_CONSTANTS);
    assert_eq!(history_labels(&harness), history);
    let (on_y, _) = canvas_element(&harness, "y, core.mul");
    click_with(&mut harness, on_y, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(find_entry(&harness, "Label…").is_some(), "the menu of `y` is open");
    assert!(find_entry(&harness, "Unfold").is_none() && find_entry(&harness, "Fold").is_none());
}

/// A function of a shipped library is read only (ide.md 4), but "Unfold" changes the view alone: it shows the block there too.
#[test]
fn a_construction_of_a_shipped_library_unfolds_too() {
    let file = |name, bytes| labcraft_engine::ShippedFile { name, bytes };
    let made = b"labcraft 1\n\nuse core\n\nfn made(x: f64) -> (u: Unit, y: f64) {\n    u = Unit { x: 1.0 }\n    y = core.mul(x, 2.0)\n}\n";
    let shipped = Shipped::new(vec![labcraft_engine::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\n",
        files: vec![file("made.lcf", made), file("Unit.lct", b"labcraft 1\n\ntype Unit = struct { x: f64 }\n")],
        simulations: Vec::new(),
    }]);
    let mut harness = harness(fake_in(&[], Arc::new(Still), shipped));
    harness.state().host.send("view.show_function", json!({ "function": "tool.made" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label("A function of a shipped library: read only").is_some());
    assert_eq!(names(&inputs(&harness, "u")), Vec::<&str>::new(), "folded by default");
    let at = on_title(&harness, "u");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    menu_entry(&harness, "Unfold").click();
    steps(&mut harness, 40);
    assert_eq!(names(&inputs(&harness, "u")), ["u.x"]);
}
