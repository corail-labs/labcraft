//! The context menus of the canvas in the window (notation 2.6, "The context menus"; scenario 4 of acceptance-0.9.0.md):
//! their names and their keys, and what each entry of the common group does. The texts are worked out by hand from
//! commands.md 6.7 and 9.1.

use super::*;

/// `a` feeds `b`, and `c` is beside them.
const THREE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    c = core.abs(x)\n    y = b\n    z = c\n}\n";

/// Chooses the entry `name` of the menu that is open.
pub(super) fn choose(harness: &mut Harness<'_, State>, name: &str) {
    let at = menu_entry(harness, name).rect();
    click_at(harness, egui::pos2(at.min.x + 12.0, at.center().y), Modifiers::NONE);
    steps(harness, 4);
}

/// Chooses `Copy` in the menu that is open: the text on the clipboard, read from the frame of the click on.
fn copy(harness: &mut Harness<'_, State>) -> String {
    let at = menu_entry(harness, "Copy").rect().center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false)]);
    copied(harness).expect("the text of the copy")
}

pub(super) fn greyed(harness: &Harness<'_, State>, name: &str) -> bool {
    use egui_kittest::kittest::NodeT as _;
    menu_entry(harness, name).accesskit_node().is_disabled()
}

/// The parameters of the last command `id` sent.
fn last(harness: &Harness<'_, State>, id: &str) -> Value {
    let sent = harness.state().host.sent.borrow();
    sent.iter().rfind(|(found, _)| found == id).unwrap_or_else(|| panic!("no {id} sent")).1.clone()
}

/// Of three nodes selected, a right click on one keeps the three, and `Delete` takes them away in one step.
#[test]
fn delete_from_the_menu_of_three_nodes_is_one_step() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", THREE)]));
    steps(&mut harness, 4);
    let nodes = [canvas_element(&harness, "a, core.add").0, canvas_element(&harness, "b, core.mul").0, canvas_element(&harness, "c, core.abs").0];
    click_at(&mut harness, nodes[0], Modifiers::NONE);
    for at in &nodes[1..] {
        click_at(&mut harness, *at, Modifiers::SHIFT);
    }
    steps(&mut harness, 2);
    assert_eq!(selection(&harness).nodes.len(), 3);
    right_click(&mut harness, nodes[1]);
    assert_eq!(selection(&harness).nodes.len(), 3, "the three stay selected");
    assert!(find_entry(&harness, "Rename…").is_none(), "nothing that acts on one node alone");
    choose(&mut harness, "Delete");
    let text = text_of(&harness, "/p/main.lcf");
    assert!(!text.contains("core."), "the three nodes are gone:\n{text}");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/main.lcf"), THREE, "one step");
}

/// On an input that holds a constant, `Remove the constant` empties it, and `Node core.add ▸`, then `Delete`, deletes the node.
#[test]
fn the_menu_of_a_terminal_acts_on_it_and_its_submenu_on_the_node() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", THREE)]));
    steps(&mut harness, 4);
    let on_b = |harness: &Harness<'_, State>| {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let port = drawing.ports.iter().find(|port| port.input && port.name == "a.b").unwrap();
        screen_of(harness, "a", "a, core.add")(egui::pos2(port.x as f32, port.y as f32) / 100.0)
    };
    let at = on_b(&harness);
    right_click(&mut harness, at);
    choose(&mut harness, "Remove the constant");
    // The last argument is left out: that moves no other (commands.md 9.1).
    assert_eq!(text_of(&harness, "/p/main.lcf"), THREE.replace("core.add(x, 1.0)", "core.add(x)"));
    undo(&mut harness);
    steps(&mut harness, 4);
    let at = on_b(&harness);
    right_click(&mut harness, at);
    choose(&mut harness, "Node core.add");
    choose(&mut harness, "Delete");
    assert_eq!(last(&harness, "commands.batch")["commands"][0]["params"]["nodes"], json!(["a"]));
    assert!(!text_of(&harness, "/p/main.lcf").contains("core.add"));
}

/// `Copy` and `Duplicate` act on the node right-clicked though another was selected, before the session answers.
#[test]
fn copy_and_duplicate_take_the_node_right_clicked() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", THREE)]));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.add");
    let (on_c, _) = canvas_element(&harness, "c, core.abs");
    click_at(&mut harness, on_a, Modifiers::NONE);
    right_click(&mut harness, on_c);
    let text = copy(&mut harness);
    assert!(text.contains("c = core.abs()") && !text.contains("core.add"), "{text}");
    right_click(&mut harness, on_c);
    choose(&mut harness, "Duplicate");
    assert!(text_of(&harness, "/p/main.lcf").contains("c2 = core.abs()"), "{}", text_of(&harness, "/p/main.lcf"));
}

/// "Add to the front panel" (notation 2.6): one click adds the usual element of the type, the diagram stays shown, and the
/// status bar says what was added. With an element of that name, the entry is greyed.
#[test]
fn a_terminal_of_the_frame_is_added_to_the_front_panel() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", THREE)]));
    steps(&mut harness, 4);
    let (on_x, _) = canvas_element(&harness, "input x, f64");
    right_click(&mut harness, on_x);
    choose(&mut harness, "Add to the front panel");
    assert_eq!(last(&harness, "panel.add"), json!({ "file": "main.lcf", "kind": "numeric", "direction": "control", "name": "x" }));
    assert!(text_of(&harness, "/p/main.lcf").contains("control x: numeric"), "{}", text_of(&harness, "/p/main.lcf"));
    assert!(harness.query_by_label("Added to the front panel: control `x: numeric`").is_some(), "the status bar says it");
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 8);
    let (on_x, _) = canvas_element(&harness, "input x, f64");
    right_click(&mut harness, on_x);
    assert!(greyed(&harness, "Add to the front panel"));
}

/// What a menu does once a gesture was refused takes the message of the refusal away (ide.md 2, "The messages").
#[test]
fn a_gesture_of_a_menu_takes_the_refusal_before_it_away() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", THREE)]));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.add");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::F12);
    steps(&mut harness, 3);
    let refused = |harness: &Harness<'_, State>| harness.query_by_label_contains("a primitive of the language").is_some();
    assert!(refused(&harness));
    right_click(&mut harness, on_a);
    choose(&mut harness, "Duplicate");
    harness.state().host.session.borrow_mut().files_changed();
    steps(&mut harness, 8);
    assert!(text_of(&harness, "/p/main.lcf").contains("a2 = "), "{}", text_of(&harness, "/p/main.lcf"));
    assert!(!refused(&harness));
}

/// The empty canvas, on `menu`: `Arrange` arranges the whole function, though a node was selected.
#[test]
fn arrange_from_the_empty_canvas_takes_the_whole_function() {
    let fixed = format!("{THREE}\nlayout {{\n    node a at (160, 40)\n    node c at (160, 200)\n}}\n");
    let mut harness = harness_with(fake_with(&[("/p/main.lcf", &fixed)]), prefs_with("editor.right_click", json!("menu")));
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.add");
    click_at(&mut harness, on_a, Modifiers::NONE);
    right_click(&mut harness, on_a + egui::vec2(0.0, 80.0));
    assert_eq!(selection(&harness).nodes, Vec::<String>::new(), "the selection goes");
    assert!(greyed(&harness, "Cut") && greyed(&harness, "Delete") && !greyed(&harness, "Paste"));
    choose(&mut harness, "Arrange");
    assert_eq!(text_of(&harness, "/p/main.lcf"), THREE);
}

/// A session with one shipped library, `tool`, whose function `pick` has a `match` named `seen` and a node named `quit`.
fn with_a_shipped_match() -> Fake {
    let shipped = Shipped::new(vec![labcraft_engine::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\n",
        files: vec![labcraft_engine::ShippedFile {
            name: "pick.lcf",
            bytes: b"labcraft 1\n\nuse core\n\nfn pick(x: f64, on: bool) -> (seen: f64) {\n    quit = core.abs(x)\n    seen = match on {\n        true => yield quit\n        false => {\n            other = core.add(x, 1.0)\n            yield other\n        }\n    }\n}\n",
        }],
        simulations: Vec::new(),
    }]);
    let main = "labcraft 1\n\nuse core\nuse tool\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    a = tool.pick(x, on)\n    y = core.add(a, 1.0)\n}\n";
    fake_in(&[("/p/main.lcf", main)], Arc::new(Still), shipped)
}

/// In a function of a shipped library, clicking the second tab of a `match` sends `view.set_state`, shows the other branch,
/// and sends no editing command (`history.list` is allowed).
#[test]
fn a_match_tab_in_a_shipped_function_switches_branch_without_editing() {
    let mut harness = harness(with_a_shipped_match());
    harness.state().host.send("view.show_function", json!({ "function": "tool.pick" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.state().host.sent.borrow_mut().clear();
    let (second, _) = arms::tabs(&harness);
    assert_eq!(harness.query_all_by_label("other, core.add").count(), 0, "the first branch is shown");
    click_at(&mut harness, second, Modifiers::NONE);
    steps(&mut harness, 6);
    let sent: Vec<String> = harness.state().host.sent.borrow().iter().map(|(id, _)| id.clone()).collect();
    assert!(sent.iter().any(|id| id == "view.set_state"), "expected view.set_state, got {sent:?}");
    assert!(sent.iter().all(|id| id == "view.set_state" || id == "history.list"), "unexpected command sent: {sent:?}");
    assert_eq!(harness.query_all_by_label("other, core.add").count(), 1, "the second branch is shown");
}

/// A session with one shipped library, `tool`, whose function `probe` has one node, and `main`, which calls it.
fn with_a_shipped_call() -> Fake {
    let shipped = Shipped::new(vec![labcraft_engine::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\n",
        files: vec![labcraft_engine::ShippedFile {
            name: "probe.lcf",
            bytes: b"labcraft 1\n\nuse core\n\nfn probe(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n",
        }],
        simulations: Vec::new(),
    }]);
    let main = "labcraft 1\n\nuse core\nuse tool\n\nfn main(x: f64) -> (y: f64) {\n    a = tool.probe(x)\n    y = core.add(a, 1.0)\n}\n";
    fake_in(&[("/p/main.lcf", main)], Arc::new(Still), shipped)
}

/// `Go to definition` by the menu and by F12 opens the function of a shipped library, read only: there, what edits is greyed,
/// and `Copy` copies. On a primitive the entry is greyed, and F12 says why.
#[test]
fn go_to_definition_opens_a_function_of_a_shipped_library_read_only() {
    for by_key in [false, true] {
        let mut harness = harness(with_a_shipped_call());
        steps(&mut harness, 4);
        let (on_y, _) = canvas_element(&harness, "y, core.add");
        right_click(&mut harness, on_y);
        assert!(greyed(&harness, "Go to definition"), "a primitive");
        harness.key_press(Key::Escape);
        steps(&mut harness, 3);
        let (on_a, _) = canvas_element(&harness, "a, tool.probe");
        if by_key {
            click_at(&mut harness, on_y, Modifiers::NONE);
            harness.key_press(Key::F12);
            steps(&mut harness, 3);
            assert!(harness.query_by_label_contains("a primitive of the language").is_some(), "the window says why");
            click_at(&mut harness, on_a, Modifiers::NONE);
            harness.key_press(Key::F12);
            steps(&mut harness, 6);
        } else {
            right_click(&mut harness, on_a);
            choose(&mut harness, "Go to definition");
            steps(&mut harness, 4);
        }
        let view = harness.state().host.snapshot().view;
        assert_eq!(view.main.function.as_deref(), Some("tool.probe"), "by the key: {by_key}");
        assert_eq!(view.preview, None);
        let (on_y, _) = canvas_element(&harness, "y, core.abs");
        right_click(&mut harness, on_y);
        assert!(greyed(&harness, "Cut") && greyed(&harness, "Delete") && greyed(&harness, "Label…"));
        let text = copy(&mut harness);
        assert!(text.contains("y = core.abs()"), "{text}");
    }
}

/// In a function of a shipped library, the session holds the node clicked, as in one of the project: Ctrl+C copies it, F12
/// answers for it, and Delete, which edits, is refused.
#[test]
fn the_keys_act_on_the_node_selected_in_a_shipped_function() {
    let mut harness = harness(with_a_shipped_call());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, tool.probe");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::F12);
    steps(&mut harness, 6);
    let (on_y, _) = canvas_element(&harness, "y, core.abs");
    click_at(&mut harness, on_y, Modifiers::NONE);
    let held = selection(&harness);
    assert_eq!((held.function.as_str(), held.nodes.as_slice()), ("tool.probe", ["y".to_owned()].as_slice()));
    harness.input_mut().events.push(egui::Event::Copy);
    let text = copied(&mut harness).expect("the text of the copy");
    assert!(text.contains("y = core.abs()"), "{text}");
    harness.key_press(Key::F12);
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains("a primitive of the language").is_some(), "F12 answers for the node selected");
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    let deletes = harness.state().host.sent.borrow().iter().any(|(id, _)| id == "commands.batch" || id == "node.delete");
    assert!(!deletes, "nothing is deleted there");
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("tool.probe"));
}

/// `a` calls `helper`, a function of the project.
const CALLS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = helper(x)\n    y = core.add(a, 1.0)\n}\n";

fn shown_function(harness: &Harness<'_, State>) -> Option<String> {
    harness.state().host.snapshot().view.main.function.clone()
}

/// The menu of a terminal shows F12 beside "Go to definition": once it is closed, the key opens the function of its node.
#[test]
fn f12_opens_the_call_whose_terminal_has_the_focus() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", CALLS)]));
    steps(&mut harness, 4);
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let a = drawing.placed.iter().position(|node| node.name == "a").unwrap();
    let port = drawing.ports.iter().find(|port| port.input && port.placed == Some(a)).unwrap();
    let at = screen_of(&harness, "a", "a, helper")(egui::pos2(port.x as f32, port.y as f32) / 100.0);
    right_click(&mut harness, at);
    assert!(find_entry(&harness, "Go to definition").is_some());
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    harness.key_press(Key::F12);
    steps(&mut harness, 5);
    assert_eq!(shown_function(&harness).as_deref(), Some("helper"));
}

/// The command palette takes the keyboard: with the text beside the diagram, "Go to definition" is for the view that had it
/// last. A diagram that no view shows has no say.
#[test]
fn go_to_definition_of_the_palette_is_for_the_view_used_last() {
    let mut harness = harness(fake_with(&[("/p/main.lcf", CALLS)]));
    let view = |harness: &Harness<'_, State>, view: &str, split: Value| {
        harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": view, "split": split })).unwrap();
    };
    view(&harness, "text", json!("diagram"));
    steps(&mut harness, 6);
    let (on_a, _) = canvas_element(&harness, "a, helper");
    click_at(&mut harness, on_a, Modifiers::NONE);
    // The text had it last: its cursor is on the header line, which names nothing to open.
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 2);
    cursor_to(&mut harness, 0, 0);
    run_in_palette(&mut harness, "Go to definition");
    steps(&mut harness, 4);
    assert_eq!(shown_function(&harness).as_deref(), Some("main"), "not the call selected on the diagram");
    // The diagram had it last.
    let (on_a, _) = canvas_element(&harness, "a, helper");
    click_at(&mut harness, on_a, Modifiers::NONE);
    run_in_palette(&mut harness, "Go to definition");
    steps(&mut harness, 4);
    assert_eq!(shown_function(&harness).as_deref(), Some("helper"));
    // `a` stays selected on the diagram of `main`, which its tab does not show.
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "main" })).unwrap();
    view(&harness, "panel", Value::Null);
    steps(&mut harness, 4);
    harness.key_press(Key::F12);
    steps(&mut harness, 4);
    assert_eq!(shown_function(&harness).as_deref(), Some("main"));
}

/// The menus of a node, of a terminal and of a wire, as pictures (`LABCRAFT_IDE_SHOT`), and the names and the keys that they show.
#[test]
fn the_menus_show_the_names_and_the_keys_of_the_table() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        let open = |at: &dyn Fn(&Harness<'_, State>) -> egui::Pos2, name: &str| {
            let mut harness = harness_with(fake_with(&[("/p/main.lcf", THREE)]), prefs_with("appearance.theme", json!(theme)));
            steps(&mut harness, 4);
            let at = at(&harness);
            right_click(&mut harness, at);
            shot(&mut harness, &format!("canvas-menu-{name}-{theme}"));
            harness
        };
        let port = |harness: &Harness<'_, State>, name: &str| {
            let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
            let port = drawing.ports.iter().find(|port| port.input && port.name == name).unwrap();
            screen_of(harness, "a", "a, core.add")(egui::pos2(port.x as f32, port.y as f32) / 100.0)
        };
        let harness = open(&|harness| canvas_element(harness, "a, core.add").0, "node");
        let names = ["Rename…", "Label…", "Type…", "Arrange", "Surround with", "Make a function…", "Cut", "Copy", "Paste", "Duplicate", "Delete"];
        let heights: Vec<f32> = names.iter().map(|name| menu_entry(&harness, name).rect().top()).collect();
        assert!(heights.is_sorted(), "in the order of notation 2.6: {heights:?}");
        // AccessKit reads the key of a row after its name.
        for (name, key) in [("Rename…", "F2"), ("Copy", "Ctrl+C"), ("Go to definition", "F12")] {
            use egui_kittest::kittest::NodeT as _;
            let label = menu_entry(&harness, name).accesskit_node().label().unwrap_or_default();
            assert!(label.ends_with(key), "{name}: {label}");
        }
        let harness = open(&|harness| port(harness, "a.b"), "terminal");
        assert!(find_entry(&harness, "Constant…").is_some() && find_entry(&harness, "Node core.add").is_some());
        let harness = open(&|harness| port(harness, "b.a") - egui::vec2(10.0, 0.0), "wire");
        assert!(find_entry(&harness, "Arrange this wire").is_some());
    }
}
