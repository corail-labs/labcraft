//! The view `Type` (ide.md 3, #277; scenario 8 of acceptance-0.8.0.md): a `.lct` opens on its form; a field is added, its
//! type and its unit chosen in lists, moved and renamed, a variant added, each one command and one step; a rename follows
//! every use; a removal is done at once, counted in the status bar, and undone byte for byte; `Used` counts the uses and
//! lists them. Each text expected is written by hand from commands.md 6.7 (`type.*`) and the canonical form of spec 5.2: a
//! struct or an enum on one line while it fits in 100 characters and holds no comment.

use egui_kittest::kittest::NodeT as _;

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

/// The widget that has the keyboard, as a reader of the screen names it.
fn focused(harness: &Harness<'_, State>) -> Option<String> {
    let node = harness.root().children_recursive().find(|node| node.accesskit_node().is_focused())?;
    node.accesskit_node().label()
}

/// Where the thin lines are that say which view has the keyboard (ide.md 2).
fn accent_lines(harness: &Harness<'_, State>) -> Vec<egui::Rect> {
    let accent = kit_shell::theme::Tokens::of(&harness.ctx).accent;
    let line = |shape: &egui::Shape| match shape {
        egui::Shape::Rect(shape) if shape.fill == accent && shape.rect.height() == 1.0 => Some(shape.rect),
        _ => None,
    };
    harness.output().shapes.iter().filter_map(|clipped| line(&clipped.shape)).collect()
}

/// #1057: a click on a line of the form gives it the keyboard, which the accent line says under the tabs of the centre, and no
/// longer under the header of `Project`. Ctrl+Z is the window's still.
#[test]
fn a_line_clicked_has_the_keyboard_and_the_accent_line_says_so() {
    let mut harness = bench("Step.lct");
    click(&mut harness, "Move low");
    harness.key_press(Key::Delete);
    settle(&mut harness);
    assert_ne!(text_of(&harness, "/p/Step.lct"), STEP, "CONTROL: removed");
    project_lines::click_line(&mut harness, "p");
    let project = project_lines::line(&harness, "p").unwrap();
    assert!(matches!(accent_lines(&harness)[..], [line] if line.x_range().contains(project.center().x)), "CONTROL: `Project` has it");
    click(&mut harness, "Move high");
    let high = harness.get_by_label("Move high").rect();
    assert!(matches!(accent_lines(&harness)[..], [line] if line.x_range().contains(high.center().x) && line.bottom() < high.top()));
    assert_eq!(focused(&harness).as_deref(), Some("Field high"));
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/Step.lct"), STEP);
}

/// #1057: Enter on a type in `Project` gives the keyboard to the first line of its form; an alias has none, and leaves it to the
/// toggle of the view.
#[test]
fn enter_in_project_gives_the_keyboard_to_the_first_line_of_the_form() {
    let level = "labcraft 1\n\ntype Level = f64[V]\n";
    for (ty, line, name) in [("type Step", "Field voltage", "voltage"), ("type Verdict", "Variant Pass", "Pass")] {
        let mut harness = harness(fake_with(&[("/p/Step.lct", STEP), ("/p/Verdict.lct", VERDICT), ("/p/Level.lct", level)]));
        project_lines::click_line(&mut harness, ty);
        project_lines::press(&mut harness, Key::Enter);
        settle(&mut harness);
        assert_eq!(focused(&harness).as_deref(), Some(line));
        project_lines::press(&mut harness, Key::F2);
        assert!(field_holds(&harness, name), "{ty}: the name of its first line is open");
        project_lines::press(&mut harness, Key::Escape);
        project_lines::click_line(&mut harness, "type Level");
        project_lines::press(&mut harness, Key::Enter);
        settle(&mut harness);
        assert!(focused(&harness).is_some_and(|label| label.starts_with("Type")), "{:?}", focused(&harness));
    }
}

/// #1057: the keys of the form go with the keyboard: Delete after a click in `Project` removes no member.
#[test]
fn delete_after_a_click_in_project_removes_no_member() {
    let mut harness = bench("Step.lct");
    click(&mut harness, "Move low");
    project_lines::click_line(&mut harness, "p");
    project_lines::press(&mut harness, Key::Delete);
    settle(&mut harness);
    assert_eq!(all(&harness), [STEP, VERDICT, JUDGE, WIDTH]);
}

/// #1057: after F2, then Enter or Escape, the keyboard is back on the line, as in `Project`, and so it is once a list opened from the
/// line is closed. The arrows leave it there.
#[test]
fn the_keyboard_is_back_on_the_line_once_its_field_or_its_list_is_closed() {
    let mut harness = bench("Step.lct");
    click(&mut harness, "Move low");
    project_lines::press(&mut harness, Key::F2);
    assert!(field_holds(&harness, "low"));
    project_lines::press(&mut harness, Key::Escape);
    assert_eq!(focused(&harness).as_deref(), Some("Field low"), "after Escape");
    project_lines::press(&mut harness, Key::F2);
    type_in(&mut harness, "least");
    assert_eq!(focused(&harness).as_deref(), Some("Field least"), "after Enter, under its new name");
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowUp);
    settle(&mut harness);
    assert!(text_of(&harness, "/p/Step.lct").contains("{ least: f64[V], voltage"), "moved by its key");
    assert_eq!(focused(&harness).as_deref(), Some("Field least"), "after a move");
    click(&mut harness, "Type of least: f64[V]");
    type_in(&mut harness, "f32");
    assert_eq!(focused(&harness).as_deref(), Some("Field least"), "after the list");
    harness.key_press(Key::Delete);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { voltage: f64[V], high: f64[V] }\n");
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

/// `New type ▸` of the menu that is open, then its entry `kind`: the field of the name is open.
pub(super) fn new_type(harness: &mut Harness<'_, State>, kind: &str) {
    for entry in ["New type", kind] {
        let at = menu_entry(harness, entry).rect().center();
        click_at(harness, at, Modifiers::NONE);
        steps(harness, 4);
    }
}

/// The project of `Step`, the field of the name of a new type open from the menu of its root line.
fn naming(kind: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/Step.lct", STEP)]));
    let root = harness.get_by_label("p").rect();
    click_with(&mut harness, root.center(), egui::PointerButton::Secondary, Modifiers::NONE);
    new_type(&mut harness, kind);
    harness
}

fn reading(definition: &str) -> String {
    format!("labcraft 1\n\ntype Reading = {definition}\n")
}

const LIST: &str = "The type that Reading.lct stands for";

/// #1090: `New type ▸ Struct…` and `Enum…` ask for the name alone, write the type (ide.md 4), and open it on its form.
#[test]
fn a_struct_and_an_enum_are_made_from_their_name_alone() {
    for (kind, definition, member) in [("Struct…", "struct { value: f64 }", "Name of value"), ("Enum…", "enum { Pass, Fail }", "Name of Pass")] {
        let mut harness = naming(kind);
        type_in(&mut harness, "Reading");
        assert_eq!(text_of(&harness, "/p/Reading.lct"), reading(definition));
        assert_eq!(history_labels(&harness).len(), 1, "one step");
        assert!(harness.query_by_label(member).is_some(), "{kind}: the form shows its members");
    }
}

/// #1090: the same with no menu and no pointer, from the command palette.
#[test]
fn an_enum_is_made_with_the_keyboard_alone() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "New enum type");
    type_in(&mut harness, "Reading");
    assert_eq!(text_of(&harness, "/p/Reading.lct"), reading("enum { Pass, Fail }"));
}

/// #1090: the name of an alias, then its type in the list. Escape in the list gives the alias up.
#[test]
fn an_alias_is_made_from_its_name_and_the_list() {
    let mut harness = naming("Alias…");
    type_in(&mut harness, "Reading");
    assert!(says(&harness, LIST), "the Enter of the name chooses no type");
    type_in(&mut harness, "f64");
    assert_eq!(text_of(&harness, "/p/Reading.lct"), reading("f64"));
    let mut harness = naming("Alias…");
    type_in(&mut harness, "Reading");
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!says(&harness, LIST) && !field_holds(&harness, "Reading"), "the list and the field are closed");
    assert_eq!((gesture(&harness), file(&harness, "/p/Reading.lct")), (None, None));
}

/// #1090: another new type asked for while the list of an alias is open takes its place: the list closes, and the new field has the
/// keyboard and stays.
#[test]
fn another_new_type_takes_the_place_of_the_list_of_an_alias() {
    let mut harness = naming("Alias…");
    type_in(&mut harness, "Reading");
    assert!(says(&harness, LIST), "CONTROL: the list is open");
    harness.state_mut().ide.ask("ide.new_struct");
    steps(&mut harness, 4);
    assert!(!says(&harness, LIST), "the list is closed");
    type_in(&mut harness, "Other");
    assert_eq!(text_of(&harness, "/p/Other.lct"), "labcraft 1\n\ntype Other = struct { value: f64 }\n");
    assert_eq!(file(&harness, "/p/Reading.lct"), None);
}

/// #1090: the name of an alias not entered waits: neither a click elsewhere nor the command palette opens the list.
#[test]
fn the_name_of_an_alias_waits_for_enter() {
    for palette in [false, true] {
        let mut harness = naming("Alias…");
        harness.event(egui::Event::Text("Reading".to_owned()));
        steps(&mut harness, 1);
        if palette {
            palette_key(&mut harness);
        } else {
            let at = canvas_element(&harness, "a, core.mul").0 + egui::vec2(40.0, 200.0);
            click_at(&mut harness, at, Modifiers::NONE);
        }
        steps(&mut harness, 4);
        assert!(!says(&harness, LIST) && field_holds(&harness, "Reading"), "palette: {palette}");
    }
}

/// #1090: Escape on the name writes nothing.
#[test]
fn escape_on_the_name_of_a_new_type_writes_no_file() {
    let mut harness = naming("Struct…");
    harness.event(egui::Event::Text("Reading".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Escape);
    steps(&mut harness, 4);
    assert!(!field_holds(&harness, "Reading"));
    assert_eq!((sent(&harness, "type.create"), file(&harness, "/p/Reading.lct")), (0, None));
}

/// #1090: a name taken is said as soon as it is entered, under its field, before any type is chosen; the file is unchanged, and
/// the field has the keyboard for another name.
#[test]
fn a_name_taken_is_said_once_it_is_entered() {
    for kind in ["Struct…", "Enum…", "Alias…"] {
        let mut harness = naming(kind);
        type_in(&mut harness, "Step");
        assert!(says(&harness, "`Step.lct` exists already: open it, or choose another name"), "{kind}");
        assert!(field_holds(&harness, "Step"), "{kind}: the field is open");
        assert!(!says(&harness, "The type that Step.lct stands for"), "{kind}: no list");
        assert_eq!(text_of(&harness, "/p/Step.lct"), STEP, "{kind}");
        type_in(&mut harness, "2");
        if kind == "Alias…" {
            type_in(&mut harness, "f64");
        }
        assert!(file(&harness, "/p/Step2.lct").is_some(), "{kind}: the field had the keyboard");
    }
}

/// #1090: what else `type.create` refuses in a name (commands.md 6.7) is said for an alias before its list opens too.
#[test]
fn a_name_that_no_type_can_have_is_said_before_the_list() {
    for (name, why) in [("step", "differs from `Step.lct`"), ("2x", "is not a name for a type"), ("struct", "is not a name for a type")] {
        let mut harness = naming("Alias…");
        type_in(&mut harness, name);
        assert!(says(&harness, why), "{name}");
        assert!(field_holds(&harness, name) && !says(&harness, "stands for"), "{name}: the field, and no list");
    }
}

/// The picture of `New type ▸`, in the light and the dark theme.
#[test]
fn the_submenu_of_a_new_type_in_the_two_themes() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let root = harness.get_by_label("p").rect();
        click_with(&mut harness, root.center(), egui::PointerButton::Secondary, Modifiers::NONE);
        click(&mut harness, "New type");
        let tops = ["Struct…", "Enum…", "Alias…"].map(|kind| harness.get_by_label(kind).rect().top());
        assert!(tops.is_sorted(), "in this order: {tops:?}");
        shot(&mut harness, &format!("new-type-{theme}"));
    }
}
