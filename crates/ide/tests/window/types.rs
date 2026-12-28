//! The view `Type` (ide.md 3, #277; scenario 8 of acceptance-0.8.0.md): a `.lct` opens on its form; a field is added, its
//! type and its unit chosen in lists, moved and renamed, a variant added, each one command and one step; a rename follows
//! every use; a removal is done at once, counted in the status bar, and undone byte for byte; `Used` counts the uses and
//! lists them. Each text expected is written by hand from commands.md 6.7 (`type.*`) and the canonical form of spec 5.2: a
//! struct or an enum on one line while it fits in 100 characters and holds no comment.

use super::*;

const STEP: &str = "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V], high: f64[V] }\n";
const VERDICT: &str = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
/// `low` is read on line 6 of both functions, `high` on line 6 of `width`.
const JUDGE: &str = "labcraft 1\n\nuse core\n\nfn judge(step: Step, v: f64[V]) -> (verdict: Verdict) {\n    ok = core.ge(v, step.low)\n    verdict = match ok {\n        true => yield Verdict.Pass\n        false => yield Verdict.Fail\n    }\n}\n";
const WIDTH: &str = "labcraft 1\n\nuse core\n\nfn width(step: Step) -> (width: f64[V]) {\n    width = core.sub(step.high, step.low)\n}\n";

const FILES: [&str; 4] = ["/p/Step.lct", "/p/Verdict.lct", "/p/judge.lcf", "/p/width.lcf"];

/// The project of scenario 8, the tab of `file` shown.
fn bench(file: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/Step.lct", STEP), ("/p/Verdict.lct", VERDICT), ("/p/judge.lcf", JUDGE), ("/p/width.lcf", WIDTH)]));
    show(&mut harness, file);
    harness
}

pub(super) fn show(harness: &mut Harness<'_, State>, file: &str) {
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": file })).unwrap();
    settle(harness);
}

/// The frames that a command takes, then those of its check, which the watcher of the files starts, and of the answers of
/// `type.uses`.
pub(super) fn settle(harness: &mut Harness<'_, State>) {
    steps(harness, 3);
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 8);
}

fn all(harness: &Harness<'_, State>) -> Vec<String> {
    FILES.iter().map(|path| text_of(harness, path)).collect()
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

pub(super) fn click(harness: &mut Harness<'_, State>, label: &str) {
    harness.get_by_label(label).click();
    steps(harness, 3);
}

/// Text typed in the field that has the keyboard, then Enter.
pub(super) fn type_in(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
    harness.key_press(Key::Enter);
    settle(harness);
}

/// Scenario 8, point 1: a field added with its type, given a unit, moved and renamed, a variant added; each is one step,
/// and undo walks them back, byte for byte.
#[test]
fn a_field_and_a_variant_are_made_with_lists_each_one_step() {
    let mut harness = bench("Step.lct");
    let state = harness.state().host.session.borrow_mut().execute("view.get_state", &json!({})).unwrap();
    assert_eq!(state["windows"][0]["tabs"][1]["view"], "type", "a type opens on its form");
    assert!(says(&harness, "Name of voltage") && says(&harness, "Type of low: f64[V]") && says(&harness, "Unit of high: V"));
    shot(&mut harness, "type_struct");
    let mut texts = vec![STEP.to_owned()];
    // "Add field": its name, then its type from the list.
    click(&mut harness, "Add field");
    type_in(&mut harness, "mid");
    assert!(says(&harness, "The type of mid"), "the list of types is open");
    type_in(&mut harness, "f64");
    texts.push("labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V], high: f64[V], mid: f64 }\n".to_owned());
    assert_eq!(text_of(&harness, "/p/Step.lct"), texts[1]);
    // Its unit, from the list of the units.
    click(&mut harness, "Unit of mid: none");
    assert!(says(&harness, "The unit of mid"), "the list of the units is open");
    type_in(&mut harness, "mV");
    texts.push(texts[1].replace("mid: f64 }", "mid: f64[mV] }"));
    assert_eq!(text_of(&harness, "/p/Step.lct"), texts[2]);
    // Moved up by its key, the line selected by its grip.
    click(&mut harness, "Move mid");
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    settle(&mut harness);
    texts.push("labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V], mid: f64[mV], high: f64[V] }\n".to_owned());
    assert_eq!(text_of(&harness, "/p/Step.lct"), texts[3]);
    // Renamed in place: the field opens with the name selected.
    click(&mut harness, "Name of mid");
    type_in(&mut harness, "middle");
    texts.push(texts[3].replace("mid:", "middle:"));
    assert_eq!(text_of(&harness, "/p/Step.lct"), texts[4]);
    // A variant, in the tab of `Verdict`.
    show(&mut harness, "Verdict.lct");
    shot(&mut harness, "type_enum");
    click(&mut harness, "Add variant");
    type_in(&mut harness, "Unknown");
    assert_eq!(text_of(&harness, "/p/Verdict.lct"), "labcraft 1\n\ntype Verdict = enum { Pass, Fail, Unknown }\n");
    // Each was one step: undo gives each text back in turn.
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/Verdict.lct"), VERDICT);
    for text in texts.iter().rev().skip(1) {
        undo(&mut harness);
        assert_eq!(text_of(&harness, "/p/Step.lct"), *text);
    }
    assert_eq!(all(&harness), [STEP, VERDICT, JUDGE, WIDTH]);
}

/// "Type" and "Unit" are columns of their own: a type picked for a field keeps its unit, and "no unit", first in the list of
/// the units, takes it away. The keys typed in the list are the list's: Backspace there removes no field, though the line
/// of the field is selected. Each command is made against the revision of the file the form shows (commands.md 9.1).
#[test]
fn a_new_type_keeps_the_unit_and_the_keys_of_the_list_stay_in_it() {
    let mut harness = bench("Step.lct");
    click(&mut harness, "Move low");
    click(&mut harness, "Type of low: f64[V]");
    assert!(says(&harness, "A new type for low"), "the list of types is open");
    harness.input_mut().events.push(egui::Event::Text("f3".to_owned()));
    steps(&mut harness, 2);
    harness.key_press(Key::Backspace);
    steps(&mut harness, 2);
    assert_eq!(text_of(&harness, "/p/Step.lct"), STEP, "Backspace went to the search of the list");
    type_in(&mut harness, "32");
    let kept = "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f32[V], high: f64[V] }\n";
    assert_eq!(text_of(&harness, "/p/Step.lct"), kept);
    let sent = harness.state().host.sent.borrow().iter().rev().find(|(id, _)| id == "type.set_member").map(|(_, params)| params.clone());
    assert!(sent.is_some_and(|params| params["expected_revision"]["Step.lct"].is_string()), "made against the revision shown");
    click(&mut harness, "Unit of low: V");
    assert!(says(&harness, "The unit of low"), "the list of the units is open");
    type_in(&mut harness, "no unit");
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f32, high: f64[V] }\n");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/Step.lct"), kept);
    undo(&mut harness);
    assert_eq!(all(&harness), [STEP, VERDICT, JUDGE, WIDTH]);
}

/// Scenario 8, point 2: a field renamed in the form rewrites its uses in both functions, in that step, and the check gives
/// no new error.
#[test]
fn a_field_renamed_rewrites_its_uses_in_one_step() {
    let mut harness = bench("Step.lct");
    // The problems of the project before: that of `broken.lcf`, which every bench of these tests holds (`fake_on`).
    let problems = |harness: &Harness<'_, State>| -> Vec<(String, String)> {
        let view = harness.state().host.snapshot().view;
        view.report.iter().flat_map(|report| report.diagnostics()).map(|found| (found.code().as_str().to_owned(), found.file.clone())).collect()
    };
    let before = problems(&harness);
    click(&mut harness, "Name of low");
    type_in(&mut harness, "least");
    assert_eq!(
        all(&harness),
        [STEP.replace("low:", "least:"), VERDICT.to_owned(), JUDGE.replace("step.low", "step.least"), WIDTH.replace("step.low", "step.least")]
    );
    assert_eq!(problems(&harness), before, "no new problem");
    undo(&mut harness);
    assert_eq!(all(&harness), [STEP, VERDICT, JUDGE, WIDTH]);
}

/// Scenario 8, point 3: Delete removes the line selected at once, without a dialog; the status bar counts the uses now
/// unknown, and Ctrl+Z puts everything back, byte for byte.
#[test]
fn a_field_used_is_removed_at_once_and_ctrl_z_puts_it_back() {
    let mut harness = bench("Step.lct");
    assert!(says(&harness, "Used of low: 2"), "two uses before the removal");
    click(&mut harness, "Move low");
    harness.key_press(Key::Delete);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { voltage: f64[V], high: f64[V] }\n");
    assert_eq!((text_of(&harness, "/p/judge.lcf"), text_of(&harness, "/p/width.lcf")), (JUDGE.to_owned(), WIDTH.to_owned()), "the uses stay");
    let ctrl = labcraft_editor::CTRL;
    assert!(says(&harness, &format!("Removed `low`: 2 uses are now unknown. {ctrl}+Z puts it back.")), "the status bar says it");
    // `step.low` of `judge` and of `width`: two unknown fields (`LC2006`), which `Problems` lists.
    let report = harness.state().host.snapshot().view.report.clone().unwrap();
    let mut unknown: Vec<&str> =
        report.diagnostics().iter().filter(|found| found.code().as_str() == "LC2006").map(|found| found.file.as_str()).collect();
    unknown.sort_unstable();
    let listed: Vec<(&str, &str, &str)> =
        report.diagnostics().iter().map(|found| (found.code().as_str(), found.file.as_str(), found.message.as_str())).collect();
    assert_eq!(unknown, ["judge.lcf", "width.lcf"], "{listed:?}");
    shot(&mut harness, "type_removed");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut harness);
    assert_eq!(all(&harness), [STEP, VERDICT, JUDGE, WIDTH]);
}

/// Scenario 8, point 4: `Used` counts the uses of each member, `new` for none; a click lists them, and a click on one opens
/// its function and selects its node.
#[test]
fn used_counts_and_lists_the_nodes_of_a_member() {
    let mut harness = bench("Step.lct");
    for (member, used) in [("voltage", "new"), ("low", "2"), ("high", "1")] {
        assert!(says(&harness, &format!("Used of {member}: {used}")), "{member}: {used}");
    }
    click(&mut harness, "Used of low: 2");
    assert!(says(&harness, "The uses of low"), "the list is open");
    shot(&mut harness, "type_uses");
    harness.get_by_label_contains("judge · ok, line 6").click();
    settle(&mut harness);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("judge"));
    assert_eq!(view.main.selection.nodes, ["ok"]);
}

/// The toggle `Type | Text` of the tab (ide.md 3): the text shows, and the form comes back.
#[test]
fn the_toggle_shows_the_text_and_the_form_again() {
    let mut harness = bench("Step.lct");
    harness.get_by_label("Text").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Text of Step.lct").is_some() && !says(&harness, "Name of voltage"));
    harness.get_by_label("Type").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Text of Step.lct").is_none() && says(&harness, "Name of voltage"));
}

/// A type of a shipped library shows in the same view, read only (ide.md 3): no "Add field", and its cells open no list.
#[test]
fn a_type_of_a_shipped_library_shows_read_only() {
    let mut harness = harness(fake_shipped(&[]));
    show(&mut harness, "<labcraft>/tool/Unit.lct");
    assert!(says(&harness, "A type of a shipped library: read only") && says(&harness, "Name of x"));
    assert!(harness.query_by_label("Add field").is_none());
    click(&mut harness, "Type of x: f64");
    assert!(!says(&harness, "A new type for x"), "no list of types");
}

/// A folder of the project with the name of a shipped library replaces it (cli.md 3, #1152):
/// the list of types does not offer the replaced shipped library's types.
#[test]
fn a_type_of_a_shipped_library_that_a_folder_replaces_is_not_offered() {
    let mut unreplaced = harness(fake_shipped(&[("/p/Step.lct", STEP)]));
    show(&mut unreplaced, "Step.lct");
    click(&mut unreplaced, "Type of low: f64[V]");
    unreplaced.input_mut().events.push(egui::Event::Text("unit".to_owned()));
    steps(&mut unreplaced, 2);
    assert!(says(&unreplaced, "tool"), "without the folder, the shipped type should be offered");

    let mut replaced = harness(fake_shipped(&[("/p/Step.lct", STEP), ("/p/tool/scale.lcf", "labcraft 1\n\nfn scale(x: f64) -> () {}\n")]));
    show(&mut replaced, "Step.lct");
    click(&mut replaced, "Type of low: f64[V]");
    replaced.input_mut().events.push(egui::Event::Text("unit".to_owned()));
    steps(&mut replaced, 2);
    assert!(!says(&replaced, "tool.Unit") && !says(&replaced, "tool.tool.Unit"), "the replaced shipped library's type must not be offered");
}

/// "New type…" at the root of the project that `harness` shows: the field of its name is open.
fn new_type(mut harness: Harness<'static, State>) -> Harness<'static, State> {
    harness.state_mut().ide.ask("type.create");
    steps(&mut harness, 3);
    harness
}

/// `name` is typed as that of a new type, beside `Step`: the choices are open.
fn new_named(name: &str) -> Harness<'static, State> {
    let mut harness = new_type(harness(fake_with(&[("/p/Step.lct", STEP)])));
    type_in(&mut harness, name);
    harness
}

/// The choice of a new type that has the keyboard, as a reader of the screen names it.
pub(super) fn choice_keyed(harness: &Harness<'_, State>) -> Option<&'static str> {
    let keyed = |name: &&str| with_role(harness, name, egui::accesskit::Role::Button).is_some_and(|node| node.is_focused());
    ["Struct", "Enum", "Alias…"].into_iter().find(keyed)
}

fn reading(definition: &str) -> String {
    format!("labcraft 1\n\ntype Reading = {definition}\n")
}

/// #1090: a click on a choice writes the type (ide.md 4), which opens in its tab, on the view `Type`.
#[test]
fn a_struct_and_an_enum_are_made_by_a_click() {
    for (choice, definition, member) in [("Struct", "struct { value: f64 }", "Name of value"), ("Enum", "enum { Pass, Fail }", "Name of Pass")] {
        let mut harness = new_named("Reading");
        assert_eq!(file(&harness, "/p/Reading.lct"), None, "the name alone writes nothing");
        click(&mut harness, choice);
        settle(&mut harness);
        assert_eq!(text_of(&harness, "/p/Reading.lct"), reading(definition));
        assert_eq!(history_labels(&harness).len(), 1, "one step");
        assert!(harness.query_by_label(member).is_some(), "{choice}: the form shows its members");
        assert!(harness.query_by_label("Alias…").is_none(), "{choice}: the choices are closed");
    }
}

/// #1090: Alias… opens the list of types. Escape there leaves the choices as they were, with the keyboard on Alias….
#[test]
fn an_alias_is_made_from_the_list() {
    let mut harness = new_named("Reading");
    click(&mut harness, "Alias…");
    steps(&mut harness, 3);
    let title = "The type that Reading.lct stands for";
    assert!(says(&harness, title));
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!says(&harness, title), "the list is closed");
    assert_eq!(choice_keyed(&harness), Some("Alias…"));
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    type_in(&mut harness, "f64");
    assert_eq!(text_of(&harness, "/p/Reading.lct"), reading("f64"));
}

/// #1090: Struct has the keyboard first; Up and Down go from one choice to the next and stop at the ends, and the lines of
/// `Project` stay as they were. The Enter that ends the name takes no choice, however long it is held.
#[test]
fn an_enum_is_made_with_the_keyboard_alone() {
    let mut harness = new_type(harness(fake_with(&[("/p/Step.lct", STEP)])));
    let held = |pressed: bool| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    harness.event(egui::Event::Text("Reading".to_owned()));
    steps(&mut harness, 1);
    for _ in 0..8 {
        harness.event(held(true));
        steps(&mut harness, 1);
    }
    harness.event(held(false));
    steps(&mut harness, 2);
    assert_eq!((sent(&harness, "type.create"), choice_keyed(&harness)), (0, Some("Struct")));
    let chosen = [(Key::ArrowUp, "Struct"), (Key::ArrowDown, "Enum"), (Key::ArrowDown, "Alias…"), (Key::ArrowDown, "Alias…"), (Key::ArrowUp, "Enum")];
    for (key, expected) in chosen {
        harness.key_press(key);
        steps(&mut harness, 2);
        assert_eq!(choice_keyed(&harness), Some(expected), "{key:?}");
        assert_eq!(super::project_lines::keyed(&harness), None, "no line of the tree has the keyboard");
    }
    harness.key_press(Key::Enter);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/Reading.lct"), reading("enum { Pass, Fail }"));
}

/// #1090: Escape closes the choices and writes nothing. While they show, no agent waits for a text typed (architecture 12.5).
#[test]
fn escape_on_the_choices_writes_no_file() {
    let mut harness = new_named("Reading");
    assert_eq!(gesture(&harness), None);
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    assert!(harness.query_by_label("Alias…").is_none(), "closed");
    assert_eq!((sent(&harness, "type.create"), file(&harness, "/p/Reading.lct")), (0, None));
}

/// #1090: the name of a type that exists: the refusal shows under the choices, with the keyboard on the one taken, and the file
/// is unchanged. The same from the list of Alias….
#[test]
fn a_name_taken_is_refused_under_the_choices() {
    for alias in [false, true] {
        let mut harness = new_named("Step");
        let choice = if alias { "Alias…" } else { "Enum" };
        click(&mut harness, choice);
        if alias {
            type_in(&mut harness, "f64");
        }
        settle(&mut harness);
        assert_eq!(sent(&harness, "type.create"), 1, "{choice}");
        assert_eq!(text_of(&harness, "/p/Step.lct"), STEP, "{choice}");
        let under = with_role(&harness, "Alias…", egui::accesskit::Role::Button).expect("the choices are open").rect().bottom();
        let refusal = harness.query_all_by_label_contains("exist").find(|node| node.rect().top() >= under);
        assert!(refusal.is_some(), "{choice}: why, under the choices");
        assert_eq!(choice_keyed(&harness), Some(choice));
    }
}

/// #1090: a click elsewhere ends the name for what was clicked, which keeps the keyboard: its Space and its Enter write no type. The
/// choices are open, and a click takes one.
#[test]
fn a_click_that_ends_the_name_gives_the_choices_no_keyboard() {
    for on_canvas in [true, false] {
        for key in [Key::Space, Key::Enter] {
            let mut harness = new_type(harness(fake()));
            harness.event(egui::Event::Text("Reading".to_owned()));
            steps(&mut harness, 1);
            let at = if on_canvas {
                canvas_element(&harness, "a, core.mul").0 + egui::vec2(40.0, 200.0)
            } else {
                super::project_lines::line(&harness, "helper").expect("a line of the tree").center()
            };
            click_at(&mut harness, at, Modifiers::NONE);
            steps(&mut harness, 3);
            assert!(harness.query_by_label("Alias…").is_some(), "the choices are open, canvas {on_canvas}");
            assert_eq!(choice_keyed(&harness), None, "canvas {on_canvas}");
            harness.key_press(key);
            steps(&mut harness, 4);
            assert_eq!(sent(&harness, "type.create"), 0, "{key:?}, canvas {on_canvas}");
            // Closes the list that Space opens over the canvas.
            harness.key_press(Key::Escape);
            steps(&mut harness, 3);
            click(&mut harness, "Struct");
            settle(&mut harness);
            assert_eq!(text_of(&harness, "/p/Reading.lct"), reading("struct { value: f64 }"), "{key:?}, canvas {on_canvas}");
        }
    }
}

/// The picture of the three choices, in the light and the dark theme.
#[test]
fn the_choices_of_a_new_type_in_the_two_themes() {
    for theme in ["light", "dark"] {
        let mut harness = new_type(harness_with(fake(), prefs_with("appearance.theme", json!(theme))));
        type_in(&mut harness, "Reading");
        assert_eq!(choice_keyed(&harness), Some("Struct"));
        shot(&mut harness, &format!("new-type-{theme}"));
    }
}
