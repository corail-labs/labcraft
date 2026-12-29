//! The lines of `Project`: a click anywhere on one, the keys from one, and the line under the header of the view that has the
//! keyboard (ide.md 2 and 4). What is expected is written by hand from ide.md: the order of the lines is the root, its functions
//! by file, its types, its folders, then the shipped libraries.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::*;

const READ: &str = "labcraft 1\n\nfn read_dc_volts(x: f64) -> (y: f64) {\n    y = x\n}\n";
const WAIT: &str = "labcraft 1\n\nfn wait_until_the_output_is_stable(x: f64) -> (y: f64) {\n    y = x\n}\n";
pub(super) const SESSION: &str = "labcraft 1\n\ntype Session = struct { x: f64 }\n";

/// `broken`, `helper` and `main` at the root, and two folders.
const FOLDERS: [(&str, &str); 3] =
    [("/p/dmm_driver/read_dc_volts.lcf", READ), ("/p/psu/wait_until_the_output_is_stable.lcf", WAIT), ("/p/psu/Session.lct", SESSION)];

/// The place of a line of the tree, told from a tab of the same name by its role.
pub(super) fn line(harness: &Harness<'_, State>, name: &str) -> Option<egui::Rect> {
    with_role(harness, name, Role::TreeItem).map(|node| node.rect())
}

fn right_end(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    let rect = line(harness, name).unwrap_or_else(|| panic!("no line {name}"));
    rect.right_center() - egui::vec2(4.0, 0.0)
}

pub(super) fn click_line(harness: &mut Harness<'_, State>, name: &str) {
    let at = right_end(harness, name);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 4);
}

pub(super) fn press(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press(key);
    steps(harness, 4);
}

/// The name of the line that has the keyboard.
pub(super) fn keyed(harness: &Harness<'_, State>) -> Option<String> {
    harness.query_all_by_role(Role::TreeItem).find(|node| node.accesskit_node().is_focused()).and_then(|node| node.accesskit_node().label())
}

fn unfolded(harness: &Harness<'_, State>, name: &str) -> Option<bool> {
    with_role(harness, name, Role::TreeItem).and_then(|node| node.accesskit_node().data().is_expanded())
}

fn shown(harness: &Harness<'_, State>) -> (Option<String>, Option<Opened>) {
    let view = harness.state().host.snapshot().view;
    (view.main.function.clone(), view.preview.clone())
}

/// Lines of 24 with no space between them, as wide as the panel. A click at the right end of one opens its function in preview,
/// and leaves the keyboard on the line; a function of a folder has its own name alone.
#[test]
fn a_click_at_the_right_end_of_a_line_opens_its_function() {
    let mut harness = harness(fake_with(&FOLDERS));
    let (helper, main) = (line(&harness, "helper").unwrap(), line(&harness, "main").unwrap());
    assert_eq!((helper.height(), main.top() - helper.top()), (24.0, 24.0));
    assert!(main.width() > 200.0 && line(&harness, "p").unwrap().width() == main.width(), "{main:?}");
    assert!(line(&harness, "dmm_driver.read_dc_volts").is_none());
    click_line(&mut harness, "read_dc_volts");
    let name = "dmm_driver.read_dc_volts".to_owned();
    assert_eq!(shown(&harness), (Some(name.clone()), Some(Opened::Function(name))));
    assert_eq!(keyed(&harness).as_deref(), Some("read_dc_volts"));
    // The whole name and the file on hover.
    let at = right_end(&harness, "wait_until_the_output_is_stable");
    harness.hover_at(at);
    steps(&mut harness, 60);
    let hover = "psu.wait_until_the_output_is_stable\npsu/wait_until_the_output_is_stable.lcf";
    assert!(harness.query_by_label(hover).is_some());
}

/// A click anywhere on a line that holds others folds it, then unfolds it: a folder, the root line, `Shipped libraries`.
#[test]
fn a_click_on_the_name_of_a_folder_folds_it() {
    let mut harness = harness(fake_shipped(&FOLDERS));
    for (folder, held, by_default) in [("psu", "type Session", true), ("p", "helper", true), ("Shipped libraries", "tool", false)] {
        for expected in [!by_default, by_default] {
            click_role(&mut harness, folder, Role::TreeItem);
            assert_eq!((unfolded(&harness, folder), line(&harness, held).is_some()), (Some(expected), expected), "{folder}");
        }
    }
    assert_eq!(shown(&harness).0.as_deref(), Some("main"), "nothing opened");
}

/// The arrows, Home, End, Page Up and Page Down move the keyboard, and open nothing.
#[test]
fn the_arrows_go_from_line_to_line() {
    let mut harness = harness(fake_with(&FOLDERS));
    click_line(&mut harness, "main");
    for (key, expected) in [
        (Key::ArrowUp, "helper"),
        (Key::ArrowDown, "main"),
        (Key::ArrowDown, "dmm_driver"),
        // Open: into it, then back to it.
        (Key::ArrowRight, "read_dc_volts"),
        (Key::ArrowRight, "read_dc_volts"),
        (Key::ArrowLeft, "dmm_driver"),
        (Key::Home, "p"),
        (Key::PageDown, "Shipped libraries"),
        (Key::PageUp, "p"),
        (Key::End, "Shipped libraries"),
        (Key::ArrowUp, "type Session"),
        (Key::ArrowLeft, "psu"),
        (Key::ArrowUp, "read_dc_volts"),
        (Key::ArrowLeft, "dmm_driver"),
    ] {
        press(&mut harness, key);
        assert_eq!(keyed(&harness).as_deref(), Some(expected), "{key:?}");
    }
    press(&mut harness, Key::ArrowLeft);
    assert_eq!((keyed(&harness).as_deref(), unfolded(&harness, "dmm_driver")), (Some("dmm_driver"), Some(false)), "Left folds");
    assert!(line(&harness, "read_dc_volts").is_none());
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(keyed(&harness).as_deref(), Some("p"), "then goes to the line that holds it");
    press(&mut harness, Key::Enter);
    assert_eq!((unfolded(&harness, "p"), line(&harness, "main")), (Some(false), None), "Enter turns a folder");
    press(&mut harness, Key::ArrowRight);
    assert_eq!((keyed(&harness).as_deref(), unfolded(&harness, "p")), (Some("p"), Some(true)), "Right unfolds");
    assert_eq!(unfolded(&harness, "dmm_driver"), Some(false), "a folder stays as it was left");
    let (function, _) = shown(&harness);
    assert_eq!(function.as_deref(), Some("main"), "no key but Enter opens a function");
}

/// Behind a dialog, which can come up by itself, the keys leave the lines as they are (ide.md 2, "Dialogs"); a line takes them
/// again once it is closed.
#[test]
fn no_key_moves_a_line_behind_a_dialog() {
    let mut harness = harness(fake_with(&FOLDERS));
    click_line(&mut harness, "psu");
    click_line(&mut harness, "psu");
    harness.state_mut().ide.set_connects_agents(true);
    harness.state_mut().ide.ask("ide.connect_agent");
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Close").is_some(), "the dialog is open");
    for key in [Key::ArrowLeft, Key::Home, Key::Enter] {
        press(&mut harness, key);
    }
    assert_eq!(unfolded(&harness, "psu"), Some(true));
    if let Some(close) = harness.query_by_label("Close") {
        close.click();
    }
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Close").is_none(), "the dialog is closed");
    click_line(&mut harness, "main");
    press(&mut harness, Key::ArrowUp);
    assert_eq!(keyed(&harness).as_deref(), Some("helper"));
}

/// Enter and a double click open in a tab that stays, which takes the keyboard: Space there opens quick insertion, a key of the
/// canvas. A type opens on its form, and leaves `Project` too.
#[test]
fn enter_and_a_double_click_open_and_give_the_keyboard_to_the_tab() {
    for by_key in [true, false] {
        let mut harness = harness(fake_with(&FOLDERS));
        click_line(&mut harness, "main");
        if by_key {
            press(&mut harness, Key::ArrowUp);
            press(&mut harness, Key::Enter);
        } else {
            let at = right_end(&harness, "helper");
            open::double_click(&mut harness, at);
        }
        steps(&mut harness, 6);
        assert_eq!(shown(&harness), (Some("helper".to_owned()), None), "by key: {by_key}");
        assert_eq!(keyed(&harness), None);
        press(&mut harness, Key::Space);
        assert!(harness.query_all_by_label("core.abs").count() + harness.query_all_by_label("Functions").count() > 0, "quick insertion");
        press(&mut harness, Key::Escape);
        click_line(&mut harness, "psu");
        click_line(&mut harness, "psu");
        press(&mut harness, Key::End);
        press(&mut harness, Key::ArrowUp);
        assert_eq!(keyed(&harness).as_deref(), Some("type Session"));
        press(&mut harness, Key::Enter);
        steps(&mut harness, 4);
        assert_eq!(harness.state().host.snapshot().view.main.type_file.as_deref(), Some("psu/Session.lct"));
        assert_eq!(keyed(&harness), None, "the tab of the type has the keyboard");
    }
}

/// The keyboard goes to what the tab shows: its text, once it is read; the panel of a split, or its text; for a view that takes
/// no key as a whole, the button of that view.
#[test]
fn the_keyboard_goes_to_the_view_of_the_tab_opened() {
    let mut harness = harness(fake_with(&FOLDERS));
    click_line(&mut harness, "main");
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::Enter);
    for (view, split) in [("text", None), ("text", Some("diagram")), ("panel", Some("diagram")), ("block", None)] {
        let params = match split {
            Some(split) => json!({ "function": "helper", "view": view, "split": split }),
            None => json!({ "function": "helper", "view": view }),
        };
        harness.state().host.session.borrow_mut().execute("view.set_view", &params).unwrap();
        click_line(&mut harness, "main");
        press(&mut harness, Key::ArrowUp);
        assert_eq!(keyed(&harness).as_deref(), Some("helper"));
        press(&mut harness, Key::Enter);
        steps(&mut harness, 6);
        assert_eq!(shown(&harness).0.as_deref(), Some("helper"), "{view} {split:?}");
        let focused = harness.root().children_recursive().find(|node| node.accesskit_node().is_focused()).map(|node| {
            let node = node.accesskit_node();
            (node.role(), node.label().unwrap_or_default())
        });
        let (role, label) = focused.unwrap_or_else(|| panic!("nothing has the keyboard: {view} {split:?}"));
        match view {
            "text" => assert_eq!(role, Role::MultilineTextInput, "{label} {split:?}"),
            "block" => assert!(role == Role::Button && label.contains("Block"), "{role:?} {label}"),
            _ => assert!(role != Role::Button && role != Role::TreeItem, "{role:?} {label}"),
        }
    }
}

/// A click on another line enters the name typed, and opens that line too, above the field or under it. The field has the height
/// of its line, and its text is where the name was: nothing moves in the tree.
#[test]
fn a_click_on_another_line_enters_the_name_typed() {
    for other in ["broken  (1 error)", "main"] {
        let mut harness = harness(fake_with(&FOLDERS));
        click_line(&mut harness, "helper");
        let (before, under) = (line(&harness, "helper").unwrap(), line(&harness, "main").unwrap());
        press(&mut harness, Key::F2);
        let field = harness.query_all_by_role(Role::TextInput).find(|node| node.accesskit_node().value().as_deref() == Some("helper"));
        let field = field.expect("the field of the name").rect();
        assert_eq!(line(&harness, "main").unwrap(), under, "the line under the field stays");
        assert!(before.y_range().contains(field.top()) && before.y_range().contains(field.bottom()), "{field:?} in {before:?}");
        harness.event(egui::Event::Text("2".to_owned()));
        steps(&mut harness, 1);
        shot(&mut harness, "lines-rename");
        click_line(&mut harness, other);
        steps(&mut harness, 4);
        assert!(line(&harness, "helper2").is_some() && line(&harness, "helper").is_none(), "renamed, by a click on {other}");
        assert_eq!(shown(&harness).0.as_deref(), Some(if other == "main" { "main" } else { "broken" }));
    }
}

/// A line that has the keyboard is no text field, nor is the button of the form of a type: Ctrl+Z undoes the last step from both
/// (ide.md 9). The text expected is that of the file before the edit.
#[test]
fn ctrl_z_undoes_from_a_line_and_from_the_tab_of_a_type() {
    for on_a_type in [false, true] {
        let mut harness = harness(fake_with(&FOLDERS));
        let set = json!({ "file": "main.lcf", "to": "y.b", "value": "2.0", "replace": true });
        harness.state().host.session.borrow_mut().execute("input.set_constant", &set).unwrap();
        steps(&mut harness, 4);
        assert_ne!(text_of(&harness, "/p/main.lcf"), MAIN, "edited");
        click_line(&mut harness, if on_a_type { "type Session" } else { "helper" });
        if on_a_type {
            press(&mut harness, Key::Enter);
            assert_eq!(keyed(&harness), None);
        }
        harness.key_press_modifiers(Modifiers::CTRL | Modifiers::COMMAND, Key::Z);
        steps(&mut harness, 4);
        assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "on a type: {on_a_type}");
    }
}

/// F2 on the line that has the keyboard, else on the one under the pointer, and the right click act on the whole line. F5 runs the
/// function of the line that has the keyboard.
#[test]
fn f2_and_the_right_click_act_on_the_whole_line() {
    let answer = "labcraft 1\n\nfn answer() -> (y: f64) {\n    y = 1.0\n}\n";
    let mut harness = harness(fake_with(&[&FOLDERS[..], &[("/p/answer.lcf", answer)]].concat()));
    let field = |harness: &Harness<'_, State>, name: &str| {
        harness.query_all_by_role(Role::TextInput).any(|node| node.accesskit_node().value().as_deref() == Some(name))
    };
    // Under the pointer, while no line has the keyboard.
    let at = right_end(&harness, "type Session");
    harness.hover_at(at);
    steps(&mut harness, 2);
    press(&mut harness, Key::F2);
    assert!(field(&harness, "Session"));
    press(&mut harness, Key::Escape);
    click_line(&mut harness, "main");
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::F2);
    assert!(field(&harness, "helper") && line(&harness, "helper").is_none(), "the field is in the place of the line");
    press(&mut harness, Key::Escape);
    assert!(!field(&harness, "helper"));
    assert_eq!(keyed(&harness).as_deref(), Some("helper"), "the keyboard is back on the line");
    press(&mut harness, Key::F2);
    harness.event(egui::Event::Text("2".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(keyed(&harness).as_deref(), Some("helper2"), "under its new name");
    let at = right_end(&harness, "read_dc_volts");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    steps(&mut harness, 2);
    harness.get_by_label("Rename… F2").click();
    steps(&mut harness, 3);
    assert!(field(&harness, "read_dc_volts"));
    press(&mut harness, Key::Escape);
    click_line(&mut harness, "answer");
    assert_eq!(keyed(&harness).as_deref(), Some("answer"));
    let before = harness.state().host.sent.borrow().len();
    press(&mut harness, Key::F5);
    assert!(harness.state().host.sent.borrow()[before..].iter().any(|(id, _)| id == "run.start"), "F5 runs");
}

/// A project of 2000 functions: the lines that show alone are drawn, and End goes to the last one, scrolled to.
#[test]
fn a_large_project_draws_the_lines_that_show() {
    let files: Vec<(String, String)> =
        (0..2000).map(|n| (format!("/p/f{n:04}.lcf"), format!("labcraft 1\n\nfn f{n:04}(x: f64) -> (y: f64) {{\n    y = x\n}}\n"))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let mut harness = harness(fake_with(&files));
    let drawn = |harness: &Harness<'_, State>| harness.query_all_by_role(Role::TreeItem).count();
    assert!((20..40).contains(&drawn(&harness)), "{}", drawn(&harness));
    // The bar that scrolls is at the right end.
    let at = line(&harness, "f0001").unwrap().center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 4);
    press(&mut harness, Key::End);
    press(&mut harness, Key::ArrowUp);
    // The scroll glides.
    steps(&mut harness, 60);
    assert_eq!(keyed(&harness).as_deref(), Some("main"));
    let last = line(&harness, "main").unwrap();
    assert!(last.top() > 60.0 && last.bottom() < 800.0, "{last:?}");
    assert!(drawn(&harness) < 40);
    // Out of sight, the line keeps the keyboard.
    harness.hover_at(last.center());
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 60_000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    steps(&mut harness, 30);
    assert!(line(&harness, "f0001").is_some(), "scrolled up");
    press(&mut harness, Key::ArrowUp);
    steps(&mut harness, 60);
    assert_eq!(keyed(&harness).as_deref(), Some("helper"));
}

/// The accent colour is at the top of the body of the view that has the keyboard, and of no other.
#[test]
fn a_line_under_its_header_says_which_view_has_the_keyboard() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&FOLDERS), prefs_with("appearance.theme", json!(theme)));
        let lines = |harness: &Harness<'_, State>| -> Vec<egui::Rect> {
            let accent = kit_shell::theme::Tokens::of(&harness.ctx).accent;
            let mut found = Vec::new();
            for clipped in &harness.output().shapes {
                if let egui::Shape::Rect(shape) = &clipped.shape
                    && shape.fill == accent
                    && shape.rect.height() == 1.0
                {
                    found.push(shape.rect);
                }
            }
            found
        };
        assert_eq!(lines(&harness), []);
        shot(&mut harness, &format!("lines-none-{theme}"));
        click_line(&mut harness, "main");
        let project = line(&harness, "p").unwrap();
        assert!(matches!(lines(&harness)[..], [line] if line.x_range().contains(project.center().x) && line.bottom() <= project.top()));
        press(&mut harness, Key::ArrowDown);
        shot(&mut harness, &format!("lines-project-{theme}"));
        harness.get_by_label_contains("LC2001").focus();
        steps(&mut harness, 3);
        let problem = harness.get_by_label_contains("LC2001").rect();
        assert!(
            matches!(lines(&harness)[..], [line] if line.x_range().contains(problem.left()) && (0.0..80.0).contains(&(problem.top() - line.top())))
        );
        shot(&mut harness, &format!("lines-problems-{theme}"));
        click_at(&mut harness, egui::pos2(640.0, 430.0), Modifiers::NONE);
        steps(&mut harness, 3);
        assert!(matches!(lines(&harness)[..], [line] if line.x_range().contains(640.0) && line.top() < 200.0));
        shot(&mut harness, &format!("lines-centre-{theme}"));
    }
}

/// Runs a command of `Project` by its icon in the header, by the menu ⋮, or from the command palette.
fn run_by(harness: &mut Harness<'_, State>, way: &str, id: &str, name: &str) {
    let at = header(harness, "Project").expect("the header").rect().center();
    harness.hover_at(at);
    steps(harness, 2);
    match way {
        "icon" => click_role(harness, name, Role::Button),
        "menu" => {
            click_role(harness, "Menu of Project", Role::Button);
            // Under the icon of the same name.
            let row = harness.query_all_by_label(name).map(|node| node.rect()).max_by(|a, b| a.top().total_cmp(&b.top()));
            click_at(harness, row.expect("the row").center(), Modifiers::NONE);
        }
        _ => run_in_palette(harness, id),
    }
    steps(harness, 4);
}

const WAYS: [&str; 3] = ["icon", "menu", "palette"];

/// `Collapse all` folds the folders of the project alone: the root line and the shipped libraries stay as they are.
#[test]
fn collapse_all_folds_every_folder_of_the_project() {
    for way in WAYS {
        let mut harness = harness(fake_shipped(&FOLDERS));
        click_line(&mut harness, "Shipped libraries");
        click_line(&mut harness, "read_dc_volts");
        run_by(&mut harness, way, "view.collapse_project", "Collapse all");
        let open = ["p", "dmm_driver", "psu", "Shipped libraries"].map(|name| unfolded(&harness, name));
        assert_eq!(open, [Some(true), Some(false), Some(false), Some(true)], "{way}");
        assert!(line(&harness, "main").is_some() && line(&harness, "read_dc_volts").is_none() && line(&harness, "type Session").is_none(), "{way}");
    }
}

/// `Show the current function` opens what holds the line of the tab shown, gives it the keyboard and scrolls to it.
#[test]
fn the_current_function_is_found_in_its_folders() {
    let many: Vec<(String, String)> =
        (0..60).map(|nth| (format!("/p/f{nth:02}.lcf"), READ.replace("read_dc_volts", &format!("f{nth:02}")))).collect();
    let mut files: Vec<(&str, &str)> = many.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    files.push(("/p/psu/rails/wait_until_the_output_is_stable.lcf", WAIT));
    files.push(("/p/psu/rails/Session.lct", SESSION));
    for way in WAYS {
        let mut harness = harness(fake_with(&files));
        for (shows, name) in [
            ("view.show_function {\"function\": \"psu.rails.wait_until_the_output_is_stable\"}", "wait_until_the_output_is_stable"),
            ("view.show_file {\"file\": \"psu/rails/Session.lct\"}", "type Session"),
        ] {
            run_in_palette(&mut harness, shows);
            run_by(&mut harness, way, "view.collapse_project", "Collapse all");
            // In its middle: so many lines have a scroll bar at their right end.
            let root = line(&harness, "p").expect("the root line").center();
            click_at(&mut harness, root, Modifiers::NONE);
            steps(&mut harness, 4);
            assert_eq!((unfolded(&harness, "p"), line(&harness, "psu/rails")), (Some(false), None), "{way}: {name}");
            run_by(&mut harness, way, "view.show_in_project", "Show the current function");
            // The root line is open again, and far above what is in view.
            assert_eq!(keyed(&harness).as_deref(), Some(name), "{way}");
            let (found, top) = (line(&harness, name).unwrap(), header(&harness, "Project").unwrap().rect().bottom());
            assert!(found.top() >= top && found.bottom() < 780.0, "{way}: {found:?} is in view");
            // Back to the root line, for the next one.
            press(&mut harness, Key::Home);
        }
    }
}

/// With no tab shown there is nothing to find: greyed in the header, with the reason on hover, and the command says it.
#[test]
fn without_a_tab_there_is_no_current_function() {
    let mut harness = harness(fake_with(&FOLDERS));
    run_in_palette(&mut harness, "view.close_all");
    let at = header(&harness, "Project").unwrap().rect().center();
    harness.hover_at(at);
    steps(&mut harness, 2);
    let icon = with_role(&harness, "Show the current function", Role::Button).expect("the icon");
    assert!(icon.accesskit_node().is_disabled());
    let at = icon.rect().center();
    harness.hover_at(at);
    steps(&mut harness, 60);
    assert!(harness.query_by_label("Open a function or a type first").is_some(), "on hover");
    assert_eq!(keyed(&harness), None);
}

/// The icons of the header show while the pointer is on the panel, and `Fold` folds its area; for the picture, in both themes.
#[test]
fn the_icons_of_the_header_show_under_the_pointer() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&FOLDERS), prefs_with("appearance.theme", json!(theme)));
        let icons = |harness: &Harness<'_, State>| {
            ["Show the current function", "Collapse all", "Fold Project"].map(|name| with_role(harness, name, Role::Button).is_some())
        };
        harness.hover_at(egui::pos2(620.0, 300.0));
        steps(&mut harness, 4);
        assert_eq!(icons(&harness), [false; 3]);
        shot(&mut harness, &format!("header-at-rest-{theme}"));
        let at = header(&harness, "Project").unwrap().rect().center() + egui::vec2(0.0, 200.0);
        harness.hover_at(at);
        steps(&mut harness, 4);
        assert_eq!(icons(&harness), [true; 3]);
        shot(&mut harness, &format!("header-under-the-pointer-{theme}"));
        click_role(&mut harness, "Fold Project", Role::Button);
        assert_eq!(folded(&harness), [labcraft_ide::areas::Area::Left]);
    }
}
