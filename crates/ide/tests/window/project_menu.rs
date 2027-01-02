//! The right click of a line of `Project`, its keys, the `+` of its header and the mark of what has a window of its own
//! (ide.md 4). What is expected is written by hand from ide.md; a file that comes back is compared with the text given here.

use std::path::Path;

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_engine::Workspace as _;

use super::messages::{announced, undo, written};
use super::project_lines::{SESSION, keyed, line, press};
use super::*;

const SET: &str = "labcraft 1\n\nfn set_voltage() -> (y: f64) {\n    y = 1.0\n}\n";
/// Two spaces before `=`: a text that is not canonical, which undo gives back as it was.
const LEVEL: &str = "labcraft 1\n\nfn level() -> (y: f64) {\n    y  = 2.0\n}\n";
const CALLER: &str = "labcraft 1\n\nuse psu\n\nfn caller() -> (y: f64) {\n    y = psu.level()\n}\n";
/// The lines: `p`, `broken`, `caller`, `helper`, `main`, `psu`, `level`, `set_voltage`, `type Session`.
const BENCH: [(&str, &str); 4] =
    [("/p/caller.lcf", CALLER), ("/p/psu/level.lcf", LEVEL), ("/p/psu/set_voltage.lcf", SET), ("/p/psu/Session.lct", SESSION)];

const USES: &str = "Find every use Shift+F12";

fn bench() -> Harness<'static, State> {
    harness(fake_with(&BENCH))
}

/// A click on a line, where the first detached window does not cover it: its function in preview, and the keyboard on the line.
fn choose(harness: &mut Harness<'_, State>, name: &str) {
    let at = line(harness, name).unwrap_or_else(|| panic!("no line {name}")).left_center() + egui::vec2(50.0, 0.0);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 4);
}

pub(super) fn open_menu(harness: &mut Harness<'_, State>, name: &str) {
    let at = line(harness, name).unwrap_or_else(|| panic!("no line {name}")).left_center() + egui::vec2(60.0, 0.0);
    right_click(harness, at);
}

/// The entries of the menu open, from the top: the name with its key, and whether it can be chosen.
fn entries(harness: &Harness<'_, State>) -> Vec<(String, bool)> {
    const NAMES: [&str; 11] =
        ["Run", "Open", "Rename…", "Move to", "Delete", "New function…", "New type", "Open in a window", "Dock", "Find every use", "Help"];
    let last = harness.query_all_by_label("New type").last().map(|node| node.rect()).expect("no menu is open");
    let mut found: Vec<(f32, String, bool)> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| (node.rect().left() - last.left()).abs() < 1.0)
        .filter_map(|node| {
            let label = node.accesskit_node().label()?;
            let known = NAMES.iter().any(|name| label == *name || label.strip_prefix(name).is_some_and(|key| key.starts_with(' ')));
            known.then(|| (node.rect().top(), label, !node.accesskit_node().is_disabled()))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label, enabled)| (label, enabled)).collect()
}

pub(super) fn choose_entry(harness: &mut Harness<'_, State>, name: &str) {
    let at = menu_entry(harness, name).rect().center();
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 5);
}

/// `Open in a window` on the line `name`.
pub(super) fn open_in_a_window(harness: &mut Harness<'_, State>, name: &str) {
    open_menu(harness, name);
    // The button of the toolbar has the same name: the entry is the one over the others of the menu.
    let left = menu_entry(harness, "Delete Delete").rect().left();
    let at = harness.query_all_by_label("Open in a window").map(|node| node.rect()).find(|rect| (rect.left() - left).abs() < 1.0);
    click_at(harness, at.expect("the entry").center(), Modifiers::NONE);
    steps(harness, 5);
}

/// The parameters of each command `id` sent.
pub(super) fn sent_params(harness: &Harness<'_, State>, id: &str) -> Vec<Value> {
    harness.state().host.sent.borrow().iter().filter(|(sent, _)| sent == id).map(|(_, params)| params.clone()).collect()
}

pub(super) fn there(harness: &Harness<'_, State>, path: &str) -> bool {
    harness.state().host.memory.get(path).is_some()
}

fn detach(harness: &mut Harness<'_, State>, function: &str) {
    run_in_palette(harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
    run_in_palette(harness, &format!("view.detach {{\"function\": \"{function}\"}}"));
    steps(harness, 4);
}

/// The texts that the window shows.
pub(super) fn texts(harness: &Harness<'_, State>) -> Vec<String> {
    harness.query_all_by_role(Role::Label).filter_map(|node| node.accesskit_node().value()).collect()
}

/// Where the field open in `Project` is.
fn field_top(harness: &Harness<'_, State>) -> Option<f32> {
    let tree = line(harness, "p")?;
    let of = |node: &egui_kittest::Node<'_>| tree.x_range().contains(node.rect().center().x);
    harness.query_all_by_role(Role::TextInput).find(of).map(|node| node.rect().center().y)
}

/// The entries and their order (ide.md 4): a type has no `Run`.
#[test]
fn the_menu_of_a_function_and_of_a_type() {
    for theme in ["light", "dark"] {
        // The window of `level` is beside `Project`, for the picture.
        let place = labcraft_ide::Place { rect: [420.0, 130.0, 840.0, 560.0], placement: None };
        let beside = Prefs { detached: Some(place), ..prefs_with("appearance.theme", json!(theme)) };
        let mut harness = harness_with(fake_with(&BENCH), beside);
        detach(&mut harness, "psu.level");
        open_menu(&mut harness, "set_voltage");
        let expected = ["Run F5", "Open in a window", "Rename… F2", "Move to", "Delete Delete", "New function…", "New type", USES, "Help F1"];
        let expected: Vec<(String, bool)> = expected.into_iter().map(|name| (name.to_owned(), true)).collect();
        assert_eq!(entries(&harness), expected);
        shot(&mut harness, &format!("project-menu-{theme}"));
        press(&mut harness, Key::Escape);
        open_menu(&mut harness, "type Session");
        assert_eq!(entries(&harness), expected[1..]);
    }
}

/// What has a window of its own has `Dock` in the place of `Open in a window`: it is a tab again.
#[test]
fn the_menu_docks_what_has_its_window() {
    let mut harness = bench();
    detach(&mut harness, "psu.level");
    open_menu(&mut harness, "level");
    let names: Vec<String> = entries(&harness).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Run F5", "Dock", "Rename… F2", "Move to", "Delete Delete", "New function…", "New type", USES, "Help F1"]);
    choose_entry(&mut harness, "Dock");
    let view = harness.state().host.snapshot().view;
    assert_eq!((view.detached.len(), view.main.function.as_deref()), (0, Some("psu.level")));
    open_menu(&mut harness, "level");
    assert!(entries(&harness).contains(&("Open in a window".to_owned(), true)));
}

/// `Run`, by the menu and by F5 on the line, opens the function and runs it; the keyboard stays on the line.
#[test]
fn run_opens_the_function_and_runs_it() {
    for by_key in [false, true] {
        let mut harness = harness_with(fake_with(&BENCH), simulated(Prefs::default()));
        choose(&mut harness, "level");
        if by_key {
            press(&mut harness, Key::ArrowDown);
            assert_eq!(keyed(&harness).as_deref(), Some("set_voltage"));
            press(&mut harness, Key::F5);
        } else {
            open_menu(&mut harness, "set_voltage");
            choose_entry(&mut harness, "Run F5");
        }
        let runs = sent_params(&harness, "run.start");
        assert!(matches!(&runs[..], [run] if run["function"] == "psu.set_voltage"), "{runs:?}");
        let view = harness.state().host.snapshot().view;
        assert_eq!(view.main.function.as_deref(), Some("psu.set_voltage"));
        assert_ne!(view.preview, Some(Opened::Function("psu.set_voltage".to_owned())), "a tab that stays");
        assert_eq!(keyed(&harness).as_deref(), Some("set_voltage"), "by the key: {by_key}");
    }
}

/// `Run` is greyed as that of the tab is, with its reason on hover; F5 says the reason and opens nothing.
#[test]
fn run_is_greyed_with_its_reason() {
    let mut harness = bench();
    choose(&mut harness, "main");
    open_menu(&mut harness, "helper");
    assert_eq!(entries(&harness)[0], ("Run F5".to_owned(), false));
    let at = menu_entry(&harness, "Run F5").rect().center();
    harness.hover_at(at);
    steps(&mut harness, 60);
    let why = "Run: `x` has no default value; the operator window gives them from its controls";
    assert!(harness.query_by_label(why).is_some(), "on hover");
    press(&mut harness, Key::Escape);
    assert_eq!(keyed(&harness).as_deref(), Some("helper"), "the line of the menu has the keyboard");
    press(&mut harness, Key::F5);
    assert_eq!(announced(&harness), [why]);
    assert_eq!(sent(&harness, "run.start"), 0);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("main"));
}

/// On a line that is no function, F5 runs the function shown.
#[test]
fn f5_on_a_folder_runs_the_function_shown() {
    let mut harness = harness_with(fake_with(&BENCH), simulated(Prefs::default()));
    choose(&mut harness, "level");
    press(&mut harness, Key::ArrowUp);
    assert_eq!(keyed(&harness).as_deref(), Some("psu"));
    press(&mut harness, Key::F5);
    let runs = sent_params(&harness, "run.start");
    assert!(matches!(&runs[..], [run] if run["function"] == "psu.level"), "{runs:?}");
}

/// Scenario 4, point 6, of the acceptance of 0.9.0: no question, the callers in `Problems`, the file back byte for byte, and
/// the callers with it.
#[test]
fn a_function_deleted_leaves_its_callers_in_problems_and_undo_repairs_them() {
    for by_key in [false, true] {
        let mut harness = bench();
        let caller = |harness: &Harness<'_, State>| listed_in(harness, "caller").map(|listed| listed.errors);
        assert_eq!(caller(&harness), Some(0));
        choose(&mut harness, "level");
        if by_key {
            press(&mut harness, Key::Delete);
        } else {
            open_menu(&mut harness, "level");
            choose_entry(&mut harness, "Delete Delete");
        }
        written(&mut harness);
        assert!(!there(&harness, "/p/psu/level.lcf") && line(&harness, "level").is_none());
        assert!(announced(&harness).iter().any(|said| said == "Deleted psu/level.lcf. Ctrl+Z puts it back"), "{:?}", announced(&harness));
        assert!(caller(&harness).is_some_and(|errors| errors > 0));
        assert!(problem_lines::line(&harness, "caller.lcf").is_some(), "the caller is in Problems");
        assert!(!harness.state().host.snapshot().view.opened.contains(&Opened::Function("psu.level".to_owned())), "its tab is closed");
        assert_eq!(keyed(&harness).as_deref(), Some("set_voltage"), "the line after it");
        shot(&mut harness, "project-deleted");
        undo(&mut harness);
        assert_eq!(text_of(&harness, "/p/psu/level.lcf"), LEVEL);
        assert_eq!(caller(&harness), Some(0));
        assert!(line(&harness, "level").is_some());
    }
}

/// The keyboard goes to the next line, to delete one after the other; from the last line of the project, to the one before it. Held,
/// the key deletes one file.
#[test]
fn delete_goes_on_from_line_to_line() {
    let mut harness = bench();
    choose(&mut harness, "level");
    let key = |pressed| egui::Event::Key { key: Key::Delete, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    for _ in 0..6 {
        harness.event(key(true));
        steps(&mut harness, 3);
    }
    harness.event(key(false));
    steps(&mut harness, 2);
    // Pressed again before its line is gone, it asks for nothing more.
    press(&mut harness, Key::Delete);
    assert_eq!(sent(&harness, "file.delete"), 1);
    written(&mut harness);
    assert!(!there(&harness, "/p/psu/level.lcf") && there(&harness, "/p/psu/set_voltage.lcf"), "held, one file");
    press(&mut harness, Key::Delete);
    written(&mut harness);
    assert!(!there(&harness, "/p/psu/set_voltage.lcf"));
    assert_eq!(keyed(&harness).as_deref(), Some("type Session"));
    // The last of its folder, which goes with it.
    press(&mut harness, Key::Delete);
    written(&mut harness);
    assert!(!there(&harness, "/p/psu/Session.lct") && line(&harness, "psu").is_none());
    assert_eq!(keyed(&harness).as_deref(), Some("main"));
    for path in ["/p/psu/Session.lct", "/p/psu/set_voltage.lcf", "/p/psu/level.lcf"] {
        undo(&mut harness);
        assert!(there(&harness, path), "{path}");
    }
}

/// Delete acts on what has the keyboard: on the canvas, the node; on a line, the file. Backspace deletes no file, nor does Delete on a
/// folder.
#[test]
fn delete_acts_on_what_has_the_keyboard() {
    let mut harness = bench();
    choose(&mut harness, "main");
    let node = canvas_element(&harness, "a, core.mul").0;
    click_at(&mut harness, node, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(keyed(&harness), None);
    press(&mut harness, Key::Delete);
    assert!(there(&harness, "/p/main.lcf") && !text_of(&harness, "/p/main.lcf").contains("core.mul"), "the node went");
    let text = text_of(&harness, "/p/main.lcf");
    choose(&mut harness, "helper");
    press(&mut harness, Key::Backspace);
    assert!(there(&harness, "/p/helper.lcf"));
    press(&mut harness, Key::Delete);
    written(&mut harness);
    assert!(!there(&harness, "/p/helper.lcf"));
    assert_eq!(text_of(&harness, "/p/main.lcf"), text, "the canvas took no key");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(keyed(&harness).as_deref(), Some("psu"));
    let before = sent(&harness, "file.delete");
    press(&mut harness, Key::Delete);
    assert_eq!(sent(&harness, "file.delete"), before);
}

/// The function that runs keeps its file until the run ends: its tab has `Abort`.
#[test]
fn the_function_that_runs_is_not_deleted() {
    let mut harness = harness_with(fake_with(&BENCH), simulated(Prefs::default()));
    let going = || json!({ "status": "running", "run": "r1", "function": "psu.level" });
    harness.state().host.scripted.borrow_mut().extend(std::iter::repeat_with(going).take(500));
    choose(&mut harness, "level");
    press(&mut harness, Key::F5);
    open_menu(&mut harness, "level");
    assert_eq!(entries(&harness)[4], ("Delete Delete".to_owned(), false));
    let at = menu_entry(&harness, "Delete Delete").rect().center();
    harness.hover_at(at);
    steps(&mut harness, 60);
    let why = "Delete: psu.level is running; delete it once the run has ended";
    assert!(harness.query_by_label(why).is_some(), "on hover");
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Delete);
    assert!(there(&harness, "/p/psu/level.lcf"));
    assert!(announced(&harness).iter().any(|said| said == why), "{:?}", announced(&harness));
    // Another one can go.
    open_menu(&mut harness, "set_voltage");
    choose_entry(&mut harness, "Delete Delete");
    assert!(!there(&harness, "/p/psu/set_voltage.lcf"));
}

/// A text typed that does not read is not in the file: undo gives back the file, and the view `Text` still has that text.
#[test]
fn a_text_that_does_not_read_is_there_after_the_undo() {
    let mut harness = bench();
    choose(&mut harness, "level");
    let text_view = json!({ "function": "psu.level", "view": "text" });
    harness.state().host.session.borrow_mut().execute("view.set_view", &text_view).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of psu/level.lcf").click();
    steps(&mut harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(&mut harness, 1);
    harness.get_by_label("Text of psu/level.lcf").type_text("fn (");
    steps(&mut harness, 5);
    open_menu(&mut harness, "level");
    choose_entry(&mut harness, "Delete Delete");
    written(&mut harness);
    steps(&mut harness, 40);
    assert!(!there(&harness, "/p/psu/level.lcf"), "deleted, and not written again");
    undo(&mut harness);
    assert_eq!(text_of(&harness, "/p/psu/level.lcf"), LEVEL);
    choose(&mut harness, "level");
    harness.state().host.session.borrow_mut().execute("view.set_view", &text_view).unwrap();
    steps(&mut harness, 6);
    assert!(harness.query_by_label("Text of psu/level.lcf").is_some());
    assert!(texts(&harness).iter().any(|text| text.starts_with("The text does not read (line 6)")), "{:?}", texts(&harness));
    assert_eq!(text_of(&harness, "/p/.labcraft/recovery/psu/level.lcf"), format!("{LEVEL}fn ("));
}

/// The `+` of the header writes in the folder of the line chosen, at the root when none is.
#[test]
fn the_plus_of_the_header_writes_in_the_folder_of_the_line_chosen() {
    let mut harness = bench();
    let add = |harness: &mut Harness<'_, State>, entry: &str| {
        harness.get_by_label("New function, type or library").click();
        steps(harness, 3);
        harness.get_by_label(entry).click();
        steps(harness, 3);
    };
    let top = |harness: &Harness<'_, State>, name: &str| line(harness, name).unwrap().center().y;
    add(&mut harness, "New function…");
    assert!(field_top(&harness).is_some_and(|field| field > top(&harness, "p") && field < top(&harness, "caller")), "at the root");
    press(&mut harness, Key::Escape);
    choose(&mut harness, "set_voltage");
    harness.get_by_label("New function, type or library").click();
    steps(&mut harness, 3);
    super::types::new_type(&mut harness, "Struct…");
    assert!(field_top(&harness).is_some_and(|field| field > top(&harness, "psu") && field < top(&harness, "level")), "in psu");
    press(&mut harness, Key::Escape);
    add(&mut harness, "New function…");
    harness.event(egui::Event::Text("fresh".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    assert!(there(&harness, "/p/psu/fresh.lcf"));
}

/// What has a window of its own has a mark. A click takes its line and leaves the window where it is; a double click and Enter bring
/// the window to the front.
#[test]
fn a_function_in_its_window_is_marked_and_a_double_click_brings_it() {
    let mut harness = bench();
    let marked = |harness: &Harness<'_, State>, name: &str| {
        with_role(harness, name, Role::TreeItem).and_then(|node| node.accesskit_node().description()).as_deref()
            == Some("Open in a window of its own")
    };
    assert!(!marked(&harness, "level"));
    detach(&mut harness, "psu.level");
    assert!(marked(&harness, "level") && !marked(&harness, "set_voltage"));
    let focused = |harness: &Harness<'_, State>| harness.state().ide.focused(&harness.state().host.snapshot().view);
    choose(&mut harness, "main");
    assert_eq!(focused(&harness), None, "the window of the project");
    choose(&mut harness, "level");
    assert_eq!((keyed(&harness).as_deref(), focused(&harness).as_deref()), (Some("level"), None), "a click takes the line alone");
    press(&mut harness, Key::Enter);
    assert_eq!(focused(&harness).as_deref(), Some("psu.level"));
    assert_eq!(keyed(&harness), None, "Delete would delete the file while the user looks at its window");
    choose(&mut harness, "main");
    let at = line(&harness, "level").unwrap().left_center() + egui::vec2(50.0, 0.0);
    super::constants::double_click(&mut harness, at);
    assert_eq!(focused(&harness).as_deref(), Some("psu.level"));
    steps(&mut harness, 3);
    assert_eq!(keyed(&harness), None);
    // Deleted, its window closes.
    choose(&mut harness, "level");
    press(&mut harness, Key::Delete);
    written(&mut harness);
    assert!(!there(&harness, "/p/psu/level.lcf"));
    assert!(harness.state().host.snapshot().view.detached.is_empty() && harness.state().ide.floating().is_empty());
}

/// `Open in a window`, `Rename…` and `New function…` of the menu.
#[test]
fn the_other_entries_of_the_menu() {
    let mut harness = bench();
    open_in_a_window(&mut harness, "level");
    assert!(harness.state().host.snapshot().view.is_detached("psu.level"));
    open_menu(&mut harness, "set_voltage");
    choose_entry(&mut harness, "Rename…");
    assert!(line(&harness, "set_voltage").is_none() && field_top(&harness).is_some(), "the field is in the place of the line");
    press(&mut harness, Key::Escape);
    open_menu(&mut harness, "type Session");
    choose_entry(&mut harness, "New function…");
    harness.event(egui::Event::Text("fresh".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    assert!(there(&harness, "/p/psu/fresh.lcf"), "in the folder of the line");
}

/// `New function…` of the command palette is the field in the tree too, at the root; a call typed there has its parameters.
#[test]
fn the_palette_opens_the_field_of_a_new_function() {
    let mut harness = bench();
    // A line of a folder has the keyboard: the field is at the root all the same.
    choose(&mut harness, "level");
    from_palette(&mut harness, "New function");
    assert_eq!(sent(&harness, "function.create"), 0);
    harness.event(egui::Event::Text("fresh".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    assert_eq!(file(&harness, "/p/fresh.lcf").as_deref(), Some("labcraft 1\n\nfn fresh() -> () {}\n"));
    from_palette(&mut harness, "function.create {\"path\": \"psu/station.lcf\"}");
    assert!(there(&harness, "/p/psu/station.lcf"));
}

/// The function of the line runs, though the place of each function changed in the frame of the key.
#[test]
fn f5_runs_the_function_of_the_line_when_the_folder_changes_under_it() {
    let mut harness = harness_with(fake_with(&BENCH), simulated(Prefs::default()));
    choose(&mut harness, "level");
    harness.state().host.memory.put("/p/aaa.lcf", "labcraft 1\n\nfn aaa() -> (y: f64) {\n    y = 1.0\n}\n");
    harness.state().host.session.borrow_mut().files_changed();
    press(&mut harness, Key::F5);
    assert!(line(&harness, "aaa").is_some());
    let runs = sent_params(&harness, "run.start");
    assert!(matches!(&runs[..], [run] if run["function"] == "psu.level"), "{runs:?}");
}

/// In a slow frame, the keys act in their order: Delete, on the line where the arrow went.
#[test]
fn keys_of_one_frame_act_in_their_order() {
    let mut harness = bench();
    choose(&mut harness, "caller");
    for key in [Key::ArrowDown, Key::ArrowDown, Key::Delete] {
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        harness.input_mut().events.push(event);
    }
    steps(&mut harness, 3);
    written(&mut harness);
    let left = ["caller", "helper", "main"].map(|name| there(&harness, &format!("/p/{name}.lcf")));
    assert_eq!(left, [true, true, false]);
}

/// Behind a dialog, neither Delete nor F5 acts on the line that had the keyboard.
#[test]
fn no_key_deletes_or_runs_behind_a_dialog() {
    let mut harness = harness_with(fake_with(&BENCH), simulated(Prefs::default()));
    choose(&mut harness, "level");
    harness.state_mut().ide.set_connects_agents(true);
    harness.state_mut().ide.ask("ide.connect_agent");
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Close").is_some(), "the dialog is open");
    press(&mut harness, Key::Delete);
    press(&mut harness, Key::F5);
    assert_eq!((sent(&harness, "file.delete"), sent(&harness, "run.start")), (0, 0));
}

/// A file over the size limit makes no step of undo (commands.md 6.2): it does not go without a question.
#[test]
fn a_file_that_undo_could_not_put_back_is_not_deleted() {
    let big = format!("labcraft 1\n\n# {}\nfn big() -> (y: f64) {{\n    y = 1.0\n}}\n", "x".repeat(4 << 20));
    let mut harness = harness(fake_with(&[("/p/big.lcf", &big)]));
    let big = "big  (1 error)";
    choose(&mut harness, big);
    press(&mut harness, Key::Delete);
    assert!(there(&harness, "/p/big.lcf"));
    let why = "Delete: big.lcf is over the size limit, so undo could not put it back; delete it outside LabCraft";
    assert_eq!(announced(&harness), [why]);
    open_menu(&mut harness, big);
    assert!(entries(&harness).contains(&("Delete Delete".to_owned(), false)));
}

/// A delete that the session refuses says why, and can be asked again.
#[test]
fn a_delete_refused_says_why() {
    let mut harness = bench();
    choose(&mut harness, "level");
    harness.state().host.memory.remove_file(Path::new("/p/psu/level.lcf")).unwrap();
    for asked in 1..=2 {
        press(&mut harness, Key::Delete);
        assert_eq!(sent(&harness, "file.delete"), asked);
        assert!(announced(&harness).iter().any(|said| said.starts_with("Delete psu/level.lcf: ")), "{:?}", announced(&harness));
    }
}

/// The answer of a delete that comes once another project is open says nothing there, and its files can be deleted.
#[test]
fn a_delete_does_not_follow_into_another_project() {
    let mut harness = bench();
    *harness.state().host.hold.borrow_mut() = Some("file.delete");
    choose(&mut harness, "level");
    press(&mut harness, Key::Delete);
    let before = std::mem::replace(&mut harness.state_mut().host, fake_with(&BENCH));
    steps(&mut harness, 3);
    before.release();
    steps(&mut harness, 3);
    assert!(!announced(&harness).iter().any(|said| said.starts_with("Deleted")), "{:?}", announced(&harness));
    choose(&mut harness, "level");
    press(&mut harness, Key::Delete);
    assert!(!there(&harness, "/p/psu/level.lcf"));
}
