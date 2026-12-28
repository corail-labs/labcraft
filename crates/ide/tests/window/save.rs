//! Ctrl+S while a field in place holds a text not entered (ide.md 2, #888): the field is entered as Enter enters it, one
//! command and one step, and the status bar answers only once it is written. A name refused keeps its field open and gets no
//! answer. Each text expected is written by hand from the renames of commands.md 6.7 and 9.9.

use super::*;

/// The field in place of the diagram of `main` is open: the `Inspector` shows the name of the node in a field of its own.
fn field_open(harness: &mut Harness<'_, State>) -> bool {
    harness.state_mut().ide.shown_canvas("main").unwrap().0.field_open()
}

fn typed(text: &str) -> egui::Event {
    egui::Event::Text(text.to_owned())
}

/// The diagram of `main`, in the views asked, the field of the name of `a` open.
fn naming_a(views: &Value) -> Harness<'static, State> {
    let mut harness = harness(fake());
    harness.state().host.session.borrow_mut().execute("view.set_view", views).unwrap();
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::F2);
    steps(&mut harness, 3);
    assert!(field_open(&mut harness), "F2 opens the field of the name");
    harness
}

/// #888, acceptance 1: the name of an element is written with its input (`panel.rename`), whether it was typed a frame
/// before the key or in the same one.
#[test]
fn ctrl_s_writes_the_name_typed_on_the_panel() {
    for same_frame in [false, true] {
        let mut harness = naming_x();
        if same_frame {
            ctrl_s_after(&mut harness, [typed("volts")]);
        } else {
            harness.event(typed("volts"));
            steps(&mut harness, 1);
            ctrl_s_after(&mut harness, []);
        }
        steps(&mut harness, 3);
        let renamed = "labcraft 1\n\nfn panelled(volts: f64) -> (y: f64) {\n    y = volts\n}\n\npanel {\n    control volts: numeric\n    indicator y: numeric\n}\n";
        assert_eq!(text_of(&harness, "/p/panelled.lcf"), renamed, "same frame: {same_frame}");
        assert_eq!(history_labels(&harness).len(), 1, "one step, same frame: {same_frame}");
        assert!(already_written(&harness), "the status bar answers, same frame: {same_frame}");
        assert!(!field_holds(&harness, "volts"), "the field is closed, same frame: {same_frame}");
        // The app reads the files again by itself once they change (architecture 12).
        harness.state().host.session.borrow_mut().files_changed();
        steps(&mut harness, 8);
        shot(&mut harness, "save-panel-name");
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        steps(&mut harness, 3);
        assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED, "one Ctrl+Z puts it back");
    }
}

/// #888, acceptance 2: `y` is taken. The field stays open with its text, the window says why, the file is unchanged, and
/// nothing says that all is written, then or later.
#[test]
fn ctrl_s_on_a_name_refused_leaves_the_field_open_and_does_not_answer() {
    let mut harness = naming_x();
    ctrl_s_after(&mut harness, [typed("y")]);
    for _ in 0..8 {
        steps(&mut harness, 1);
        assert!(!already_written(&harness), "the name is not written");
    }
    assert_eq!(sent(&harness, "panel.rename"), 1, "asked once");
    assert!(field_holds(&harness, "y"), "the field is open with the text typed");
    assert!(harness.query_by_label_contains("panelled: ").is_some(), "the message of the refusal");
    assert_eq!(text_of(&harness, "/p/panelled.lcf"), PANELLED);
    assert!(history_labels(&harness).is_empty());
    shot(&mut harness, "save-panel-refused");
}

/// #888, acceptance 3: the name of a node, with the diagram alone and beside the view `Text`, which takes Ctrl+S only when
/// it has the keyboard.
#[test]
fn ctrl_s_writes_the_name_typed_on_the_diagram() {
    for views in [json!({ "function": "main", "view": "diagram" }), json!({ "function": "main", "view": "text", "split": "diagram" })] {
        let mut harness = naming_a(&views);
        ctrl_s_after(&mut harness, [typed("volts")]);
        steps(&mut harness, 3);
        let renamed = MAIN.replace("a = core.mul", "volts = core.mul").replace("core.add(a,", "core.add(volts,");
        assert_eq!(file(&harness, "/p/main.lcf"), Some(renamed), "{views}");
        assert_eq!(history_labels(&harness).len(), 1, "one step, {views}");
        assert!(already_written(&harness), "the status bar answers, {views}");
        assert!(!field_open(&mut harness), "the field is closed, {views}");
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        steps(&mut harness, 3);
        assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN), "one Ctrl+Z puts it back, {views}");
    }
}

/// On the diagram, a name taken (`y`) leaves the field open with the message under it (notation 2.6), and gets no answer.
#[test]
fn ctrl_s_on_a_name_refused_on_the_diagram_does_not_answer() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    ctrl_s_after(&mut harness, [typed("y")]);
    for _ in 0..8 {
        steps(&mut harness, 1);
        assert!(!already_written(&harness), "the name is not written");
    }
    assert!(field_open(&mut harness) && field_holds(&harness, "y"), "the field is open with the text typed");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    assert!(history_labels(&harness).is_empty());
    shot(&mut harness, "save-diagram-refused");
}

/// The window does not answer before the session does: it cannot know yet whether the name is taken.
#[test]
fn ctrl_s_answers_only_once_the_field_is_written() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    *harness.state().host.hold.borrow_mut() = Some("value.rename");
    ctrl_s_after(&mut harness, [typed("volts")]);
    steps(&mut harness, 3);
    assert_eq!(sent(&harness, "value.rename"), 1, "sent, its answer held");
    assert!(!already_written(&harness), "no answer yet");
    // Pressed again meanwhile, it neither sends the name twice nor answers.
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 2);
    assert_eq!(sent(&harness, "value.rename"), 1);
    assert!(!already_written(&harness), "no answer yet, pressed twice");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 2);
    assert!(already_written(&harness), "the name is written");
}

/// A field left as it opened has nothing to write: Ctrl+S closes it, as Enter does, and answers.
#[test]
fn ctrl_s_on_a_field_unchanged_closes_it_and_answers() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 2);
    assert!(already_written(&harness));
    assert!(!field_open(&mut harness), "the field is closed");
    assert_eq!((sent(&harness, "value.rename"), history_labels(&harness).len()), (0, 0), "nothing written");
}

/// The fields in place of `Project` (ide.md 4): "Rename" of a function; then the name of a new struct, and that
/// of a new alias, which is not written while the list of types is open.
#[test]
fn ctrl_s_enters_the_fields_of_project() {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("function.rename");
    steps(&mut harness, 3);
    assert!(field_holds(&harness, "main"), "the field of the name of the function shown");
    // The cursor is after the name it opens with.
    ctrl_s_after(&mut harness, [typed("2")]);
    steps(&mut harness, 3);
    assert_eq!(file(&harness, "/p/main2.lcf"), Some(MAIN.replace("fn main(", "fn main2(")));
    assert_eq!(file(&harness, "/p/main.lcf"), None);
    assert!(already_written(&harness), "the function is renamed");

    harness.state_mut().ide.ask("ide.new_struct");
    steps(&mut harness, 3);
    ctrl_s_after(&mut harness, [typed("Volts")]);
    steps(&mut harness, 3);
    let volts = "labcraft 1\n\ntype Volts = struct { value: f64 }\n";
    assert_eq!(file(&harness, "/p/Volts.lct").as_deref(), Some(volts));
    assert!(already_written(&harness), "the type is written");
}

/// The name of a new alias: Ctrl+S opens the list of its type, as Enter does, and answers once the type chosen is written.
#[test]
fn ctrl_s_on_the_name_of_an_alias_answers_once_its_type_is_chosen() {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("ide.new_alias");
    steps(&mut harness, 3);
    ctrl_s_after(&mut harness, [typed("Volts")]);
    steps(&mut harness, 3);
    assert!(!already_written(&harness), "its type is still to choose");
    assert_eq!(file(&harness, "/p/Volts.lct"), None);
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "given up, and not written");
    harness.state_mut().ide.ask("ide.new_alias");
    steps(&mut harness, 3);
    ctrl_s_after(&mut harness, [typed("Volts")]);
    steps(&mut harness, 3);
    harness.event(typed("f64"));
    steps(&mut harness, 2);
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/Volts.lct").as_deref(), Some("labcraft 1\n\ntype Volts = f64\n"));
    assert!(already_written(&harness), "the type is written");
}

/// The name of a field of a struct, in the view `Type` (ide.md 3); a name taken is said, the field closed as on Enter, and
/// gets no answer.
#[test]
fn ctrl_s_enters_the_name_of_a_field_of_a_type() {
    let step = "labcraft 1\n\ntype Step = struct { low: f64[V], high: f64[V] }\n";
    let mut harness = harness(fake_with(&[("/p/Step.lct", step)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 4);
    for (name, written) in [("high", false), ("least", true)] {
        harness.get_by_label("Name of low").click();
        steps(&mut harness, 3);
        ctrl_s_after(&mut harness, [typed(name)]);
        steps(&mut harness, 4);
        let expected = if written { step.replace("low:", "least:") } else { step.to_owned() };
        assert_eq!(text_of(&harness, "/p/Step.lct"), expected, "`{name}`");
        assert_eq!(already_written(&harness), written, "`{name}`");
    }
}

/// A field that no frame shows, here under a view that hides the diagram, is not entered, then or when it shows again, and
/// the window does not say that all is written.
#[test]
fn ctrl_s_leaves_a_field_not_shown_as_it_was() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    harness.event(typed("volts"));
    steps(&mut harness, 1);
    let show = |harness: &mut Harness<'_, State>, view: &str| {
        harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": view })).unwrap();
        steps(harness, 4);
    };
    show(&mut harness, "block");
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 8);
    assert!(!already_written(&harness), "the name is not written");
    show(&mut harness, "diagram");
    assert!(field_open(&mut harness) && field_holds(&harness, "volts"), "the field is still open");
    assert_eq!(sent(&harness, "value.rename"), 0);
}

/// A field left open in another tab holds a name that is not written: no answer there either.
#[test]
fn ctrl_s_does_not_answer_while_another_tab_holds_a_field_open() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    harness.event(typed("volts"));
    steps(&mut harness, 1);
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "helper" })).unwrap();
    steps(&mut harness, 4);
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 8);
    assert!(!already_written(&harness), "`volts` is not in the file");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
}

/// The tab closed before the answer comes: a name refused is said, since its field is gone, and gets no answer.
#[test]
fn ctrl_s_then_the_tab_closed_says_the_refusal() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    *harness.state().host.hold.borrow_mut() = Some("value.rename");
    ctrl_s_after(&mut harness, [typed("y")]);
    steps(&mut harness, 1);
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "main" })).unwrap();
    steps(&mut harness, 6);
    assert!(!already_written(&harness), "the answer has not come");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "the name is refused");
    assert!(harness.query_by_label_contains("main: ").is_some(), "and the window says so");
}

/// The function no longer draws while its field holds a name: nothing edits its diagram, and the name is not sent. Ctrl+S
/// gives up on it, with no answer, and still answers once the function draws again and the field is closed.
#[test]
fn ctrl_s_does_not_wait_for_a_field_that_nothing_can_write() {
    let mut harness = naming_a(&json!({ "function": "main", "view": "diagram" }));
    harness.event(typed("volts"));
    steps(&mut harness, 1);
    let write = |harness: &mut Harness<'_, State>, text: &str| {
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "main.lcf", "text": text })).unwrap();
        harness.state().host.session.borrow_mut().files_changed();
        steps(harness, 6);
    };
    // A value that nothing names: the diagram keeps its last drawing, read only.
    write(&mut harness, &MAIN.replace("core.mul(x, 2.0)", "core.mul(nowhere, 2.0)"));
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 8);
    assert!(!already_written(&harness), "the name is not written");
    assert_eq!(sent(&harness, "value.rename"), 0);
    // Nothing is left waiting: the window asks for no frame of its own.
    let causes = harness.ctx.repaint_causes();
    assert!(!causes.iter().any(|cause| std::path::Path::new(cause.file).ends_with("ide/src/lib.rs")), "asked by {causes:?}");
}

/// What the other fields hold, which write when they lose the keyboard: the documentation of a type, a name of the
/// `Inspector`. Ctrl+S leaves them the keyboard, and does not say that they are written.
#[test]
fn ctrl_s_does_not_answer_for_a_text_of_another_field() {
    let step = "labcraft 1\n\ntype Step = struct { low: f64[V], high: f64[V] }\n";
    let mut harness = harness(fake_with(&[("/p/Step.lct", step)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Documentation of Step").click();
    steps(&mut harness, 2);
    ctrl_s_after(&mut harness, [typed("A step.")]);
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "the documentation is not written");
    assert_eq!(text_of(&harness, "/p/Step.lct"), step);

    let mut harness = self::harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    let name = harness.query_all(By::new().role(egui::accesskit::Role::TextInput)).find(|node| node.value().as_deref() == Some("a"));
    let name = name.expect("the name of `a` in the inspector").rect().center();
    click_at(&mut harness, name, Modifiers::NONE);
    ctrl_s_after(&mut harness, [typed("2")]);
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "the name is not written");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 3);
    assert!(already_written(&harness), "once Enter wrote it");
}

/// A name of the `Inspector` on its way: the answer waits for that of its command, and a refusal takes it back.
#[test]
fn ctrl_s_waits_for_a_name_of_the_inspector_on_its_way() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    let name = harness.query_all(By::new().role(egui::accesskit::Role::TextInput)).find(|node| node.value().as_deref() == Some("a"));
    let name = name.expect("the name of `a` in the inspector").rect().center();
    click_at(&mut harness, name, Modifiers::NONE);
    *harness.state().host.hold.borrow_mut() = Some("value.rename");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(typed("y"));
    harness.key_press(Key::Enter);
    steps(&mut harness, 3);
    assert_eq!(sent(&harness, "value.rename"), 1);
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 6);
    assert!(!already_written(&harness), "the answer has not come");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 4);
    assert!(!already_written(&harness), "`y` is refused");
    assert_eq!(file(&harness, "/p/main.lcf").as_deref(), Some(MAIN));
    ctrl_s_after(&mut harness, []);
    steps(&mut harness, 3);
    assert!(already_written(&harness), "nothing waits any more");
}
