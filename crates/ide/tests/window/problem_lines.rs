//! The lines of `Problems`: a file and its problems, a click and the keys on them, and what the filters leave (ide.md 4). What is
//! expected is written by hand: each unknown name stands after four spaces and `y = core.add(`, so at column 18.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::bars;
use super::messages::written;
use super::project_lines::{keyed, press};
use super::*;
use labcraft_engine::view::ViewKind;

/// Two errors and a warning, the library imported twice: after `broken.lcf`, which has one error.
const LIMITS: &str =
    "labcraft 1\n\nuse core\nuse core\n\nfn limits(x: f64) -> (y: f64, z: f64) {\n    y = core.add(low, 1.0)\n    z = core.add(high, 1.0)\n}\n";
const FILE: &str = "limits.lcf  (3 problems)";
const LOW: &str = "error LC2001:7:18  unknown value `low`";
const HIGH: &str = "error LC2001:8:18  unknown value `high`";
const TWICE: &str = "warning LC2020:4:";
const OF_BROKEN: &str = "broken.lcf  (1 problem)";
const NOWHERE: &str = "error LC2001:6:18  unknown value `nowhere`";

fn two_files() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/limits.lcf", LIMITS)]));
    steps(&mut harness, 4);
    harness
}

/// The place of the line whose name starts with `text`.
pub(super) fn line(harness: &Harness<'_, State>, text: &str) -> Option<egui::Rect> {
    let mut lines = harness.query_all_by_role(Role::TreeItem);
    lines.find(|node| node.accesskit_node().label().is_some_and(|label| label.starts_with(text))).map(|node| node.rect())
}

fn click_line(harness: &mut Harness<'_, State>, text: &str) {
    let rect = line(harness, text).unwrap_or_else(|| panic!("no line {text}"));
    click_at(harness, rect.center(), Modifiers::NONE);
    steps(harness, 4);
}

fn has_keys(harness: &Harness<'_, State>, text: &str) -> bool {
    keyed(harness).is_some_and(|label| label.starts_with(text))
}

pub(super) fn function_shown(harness: &Harness<'_, State>) -> Option<String> {
    harness.state().host.snapshot().view.main.function.clone()
}

fn write_limits(harness: &mut Harness<'_, State>, text: &str) {
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "limits.lcf", "text": text })).unwrap();
    written(harness);
}

/// Lines of 24, one under the other: a file with its folder, then its problems, errors first. A click on the file folds it, a second one
/// unfolds it, and neither opens anything.
#[test]
fn a_file_folds_and_unfolds() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&[("/p/psu/limits.lcf", LIMITS)]), prefs_with("appearance.theme", json!(theme)));
        steps(&mut harness, 4);
        let of_limits = "limits.lcf  psu  (3 problems)";
        let top = |harness: &Harness<'_, State>, text: &str| line(harness, text).map(|rect| rect.top());
        let first = top(&harness, OF_BROKEN).expect("the first file");
        assert_eq!((top(&harness, NOWHERE), top(&harness, of_limits)), (Some(first + 24.0), Some(first + 48.0)));
        click_line(&mut harness, OF_BROKEN);
        assert_eq!((top(&harness, NOWHERE), top(&harness, of_limits)), (None, Some(first + 24.0)), "folded");
        let under_it = [LOW, HIGH, TWICE].map(|text| top(&harness, text));
        assert_eq!(under_it, [Some(first + 48.0), Some(first + 72.0), Some(first + 96.0)]);
        shot(&mut harness, &format!("problem-lines-{theme}"));
        click_line(&mut harness, OF_BROKEN);
        assert_eq!((top(&harness, NOWHERE), top(&harness, of_limits)), (Some(first + 24.0), Some(first + 48.0)));
        shot(&mut harness, &format!("problem-lines-unfolded-{theme}"));
        assert_eq!(function_shown(&harness).as_deref(), Some("main"));
    }
}

/// A click opens the function of a problem and leaves the keyboard on its line; Enter does the same from the line.
#[test]
fn a_click_and_enter_go_to_the_same_place() {
    let mut harness = two_files();
    click_line(&mut harness, NOWHERE);
    assert_eq!(function_shown(&harness).as_deref(), Some("broken"));
    assert!(has_keys(&harness, NOWHERE), "{:?}", keyed(&harness));
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert!(has_keys(&harness, LOW), "{:?}", keyed(&harness));
    assert_eq!(function_shown(&harness).as_deref(), Some("broken"), "an arrow opens nothing");
    press(&mut harness, Key::Enter);
    assert_eq!(function_shown(&harness).as_deref(), Some("limits"));
}

/// The arrows, Home and End go from line to line, one out of sight included; Left and Right fold and unfold a file, and so does Enter.
#[test]
fn the_keys_go_through_the_problems() {
    let mut harness = two_files();
    click_line(&mut harness, NOWHERE);
    for (key, expected) in [
        (Key::ArrowUp, OF_BROKEN),
        (Key::ArrowRight, NOWHERE),
        (Key::ArrowDown, FILE),
        (Key::ArrowRight, LOW),
        (Key::ArrowDown, HIGH),
        (Key::ArrowDown, TWICE),
        (Key::ArrowDown, TWICE),
        (Key::ArrowLeft, FILE),
        (Key::Home, OF_BROKEN),
        (Key::End, TWICE),
        (Key::ArrowLeft, FILE),
    ] {
        press(&mut harness, key);
        assert!(has_keys(&harness, expected), "{key:?}: {:?}", keyed(&harness));
    }
    for (key, open) in [(Key::ArrowLeft, false), (Key::ArrowRight, true), (Key::Enter, false), (Key::Enter, true)] {
        press(&mut harness, key);
        assert_eq!((has_keys(&harness, FILE), line(&harness, LOW).is_some()), (true, open), "{key:?}");
    }
}

/// The two filters, and the number of problems that a file has left.
#[test]
fn the_filters_leave_the_errors_or_the_file_shown() {
    let mut harness = two_files();
    click_line(&mut harness, OF_BROKEN);
    let filter = |harness: &mut Harness<'_, State>, name: &str| {
        harness.get_by_label(name).click();
        steps(harness, 3);
    };
    filter(&mut harness, "Errors only");
    assert!(line(&harness, TWICE).is_none() && line(&harness, HIGH).is_some());
    assert!(line(&harness, "limits.lcf  (2 problems)").is_some());
    filter(&mut harness, "Errors only");
    assert!(line(&harness, TWICE).is_some());
    click_line(&mut harness, LOW);
    filter(&mut harness, "Function shown only");
    assert!(line(&harness, FILE).is_some() && line(&harness, "broken.lcf").is_none());
}

/// A problem solved leaves the keyboard on the one that takes its place; with its file, on the list still.
#[test]
fn the_keyboard_stays_in_the_list_when_a_problem_is_solved() {
    let mut harness = two_files();
    click_line(&mut harness, LOW);
    let solved = LIMITS.replace("low", "x");
    write_limits(&mut harness, &solved);
    assert!(line(&harness, LOW).is_none() && has_keys(&harness, HIGH), "{:?}", keyed(&harness));
    write_limits(&mut harness, &solved.replace("high", "x").replacen("use core\n", "", 1));
    assert!(line(&harness, "limits.lcf").is_none() && has_keys(&harness, NOWHERE), "{:?}", keyed(&harness));
}

/// F1 is on the line that has the keyboard, which takes no text.
#[test]
fn f1_is_on_the_line_that_has_the_keyboard() {
    let mut harness = two_files();
    click_line(&mut harness, NOWHERE);
    press(&mut harness, Key::End);
    press(&mut harness, Key::F1);
    assert!(harness.query_by_label("Help LC2020").is_some());
}

/// The whole message on hover, with its place and its code, on one line.
#[test]
fn a_line_says_its_whole_message_on_hover() {
    let mut harness = two_files();
    let at = line(&harness, NOWHERE).unwrap().center();
    harness.hover_at(at);
    steps(&mut harness, 60);
    assert!(harness.query_by_label_contains("broken.lcf:6:18: error[LC2001]: unknown value `nowhere`").is_some());
}

/// Hundreds of problems: the lines in view are the only ones drawn, and End goes to the last one.
#[test]
fn only_the_lines_in_view_are_drawn() {
    let unknown: String = (0..400).map(|at| format!("    a{at} = core.add(none{at}, 1.0)\n")).collect();
    let many = format!("labcraft 1\n\nuse core\n\nfn many(x: f64) -> (y: f64) {{\n{unknown}    y = x\n}}\n");
    let mut harness = harness(fake_with(&[("/p/many.lcf", many.as_str())]));
    steps(&mut harness, 4);
    let report = harness.state().host.snapshot().view.report.clone().unwrap();
    let last = report.diagnostics().iter().rfind(|diagnostic| diagnostic.file == "many.lcf" && diagnostic.code().as_str() == "LC2001").unwrap();
    let last = format!("error LC2001:{}:", last.span.unwrap().start.line);
    assert!(report.diagnostics().len() > 100, "{}", report.diagnostics().len());
    click_line(&mut harness, NOWHERE);
    let drawn = |harness: &Harness<'_, State>| harness.query_all_by_label_contains("error LC2001").count();
    assert!((1..40).contains(&drawn(&harness)), "{}", drawn(&harness));
    assert!(line(&harness, &last).is_none());
    press(&mut harness, Key::End);
    assert!(has_keys(&harness, &last), "{:?} is not {last}", keyed(&harness));
    assert!((1..40).contains(&drawn(&harness)), "{}", drawn(&harness));
}

/// The function of #1270, whose `?` is on the only node.
const BAD: &str = "labcraft 1\n\nuse core\n\nfn bad(x: f64[V] = 5 V) -> (y: f64[V]) {\n    y = core.mul(x, ?)\n}\n";
/// A hole on each of three nodes, with one message, and a warning that names none: the library is imported twice.
const HOLES: &str = "labcraft 1

use core
use core

fn holes(x: f64) -> (y: f64) {
    a = core.add(x, ?)
    b = core.add(a, ?)
    c = core.add(b, ?)
    y = core.add(c, 1.0)
}
";
/// A warning that names no node, in a function of one node.
const TWO_USES: &str = "labcraft 1\n\nuse core\nuse core\n\nfn two_uses(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
const OF_A: &str = "error LC2101:7:21";
const OF_B: &str = "error LC2101:8:21";
const OF_C: &str = "error LC2101:9:21";

/// `holes` shown, with nothing selected. The panel has room for four lines: `broken.lcf` is folded, so those of `a` and `b` are among them.
fn holes() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/holes.lcf", HOLES)]));
    steps(&mut harness, 4);
    click_line(&mut harness, OF_BROKEN);
    show(&mut harness, "holes");
    assert!(selection(&harness).is_empty());
    harness
}

fn show(harness: &mut Harness<'_, State>, function: &str) {
    run_in_palette(harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
    steps(harness, 4);
}

/// Clicks a line, and waits for the node that it names.
fn click_problem(harness: &mut Harness<'_, State>, text: &str) {
    click_line(harness, text);
    steps(harness, 6);
}

fn f8(harness: &mut Harness<'_, State>, modifiers: Modifiers) {
    bars::press(harness, modifiers, Key::F8);
    steps(harness, 6);
}

/// Whether Delete takes this node away: the canvas has the keyboard.
fn deletes(harness: &mut Harness<'_, State>, node: &str) -> bool {
    press(harness, Key::Delete);
    let sent = harness.state().host.sent.borrow().iter().rfind(|(id, _)| id == "commands.batch").map(|(_, params)| params.to_string());
    sent.is_some_and(|sent| sent.contains("node.delete") && sent.contains(&format!("\"{node}\"")))
}

/// The problem that is lit in the list.
pub(super) fn lit(harness: &Harness<'_, State>) -> Option<String> {
    let mut lines = harness.query_all_by_role(Role::TreeItem);
    let of_problems = |label: &String| label.starts_with("error") || label.starts_with("warning");
    lines.find_map(|node| node.accesskit_node().label().filter(|label| of_problems(label) && node.accesskit_node().is_selected() == Some(true)))
}

fn lit_is(harness: &Harness<'_, State>, text: &str) -> bool {
    lit(harness).is_some_and(|label| label.starts_with(text))
}

/// #1270: a click, or Enter, selects the node that the problem names; one that names none only opens the function. A node in view
/// stays where it is.
#[test]
fn a_problem_selects_the_node_that_it_names() {
    let mut harness = harness(fake_with(&[("/p/bad.lcf", BAD), ("/p/two_uses.lcf", TWO_USES)]));
    steps(&mut harness, 4);
    click_problem(&mut harness, "error LC2101:6:21");
    assert_eq!((function_shown(&harness).as_deref(), selection(&harness).nodes.as_slice()), (Some("bad"), ["y".to_owned()].as_slice()));
    assert!(canvas_element(&harness, "y, core.mul").1);
    shot(&mut harness, "problem-selects-its-node");

    // Folded, the other two files leave its line in view.
    click_line(&mut harness, "bad.lcf  (1 problem)");
    click_line(&mut harness, OF_BROKEN);
    click_problem(&mut harness, TWICE);
    assert_eq!(function_shown(&harness).as_deref(), Some("two_uses"));
    assert!(!canvas_element(&harness, "y, core.add").1, "it names no node");

    let mut harness = holes();
    let (before, _) = canvas_element(&harness, "a, core.add");
    click_problem(&mut harness, OF_B);
    assert_eq!(selection(&harness).nodes, ["b"]);
    assert!(has_keys(&harness, OF_B), "{:?}", keyed(&harness));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selection(&harness).nodes, ["b"], "an arrow selects nothing");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 6);
    assert_eq!(selection(&harness).nodes, ["c"]);
    assert_eq!(canvas_element(&harness, "a, core.add").0, before, "every node was in view");
}

/// Of a chain longer than the canvas at 100 %, the last node comes into view.
#[test]
fn a_node_out_of_view_comes_into_view() {
    let chain: String = (1..60).map(|n| format!("    n{n} = core.add(n{}, 1.0)\n", n - 1)).collect();
    let long = format!("labcraft 1\n\nuse core\n\nfn long(x: f64) -> (y: f64) {{\n    n0 = core.add(x, 1.0)\n{chain}    y = core.add(n59, ?)\n}}\n");
    let mut harness = harness(fake_with(&[("/p/long.lcf", long.as_str())]));
    show(&mut harness, "long");
    bars::press(&mut harness, Modifiers::COMMAND, Key::Num1);
    steps(&mut harness, 4);
    let in_view = |harness: &Harness<'_, State>| {
        let left = header(harness, "Project").expect("the tree").rect().right();
        let right = header(harness, "Inspector").expect("the inspector").rect().left();
        let mut nodes = harness.query_all_by_label("y, core.add").filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
        nodes.any(|node| (left..right).contains(&node.rect().center().x))
    };
    assert!(!in_view(&harness));
    // 6 lines before `n0`, then 60 of `n`; `?` is after `    y = core.add(n59, `.
    click_problem(&mut harness, "error LC2101:66:23");
    assert_eq!(selection(&harness).nodes, ["y"]);
    assert!(in_view(&harness));
}

/// A node with a name that another line has is found by its line, and in tabs its arm shows.
#[test]
fn a_problem_finds_its_node_by_its_line_and_shows_its_arm() {
    let pick = "labcraft 1

use core

fn pick(n: i64, x: f64) -> (y: f64) {
    y = match n {
        0 => {
            up = core.add(x, ?)
            yield up
        }
        _ => {
            up = core.add(?, x)
            yield up
        }
    }
}
";
    let mut harness = harness(fake_with(&[("/p/pick.lcf", pick)]));
    steps(&mut harness, 4);
    click_line(&mut harness, OF_BROKEN);
    show(&mut harness, "pick");
    run_in_palette(&mut harness, "view.set_state {\"function\": \"pick\", \"state\": {\"tabs\": true}}");
    let arm = |harness: &Harness<'_, State>| harness.state().host.session.borrow().view().main.arms.values().copied().next().unwrap_or_default();
    for (problem, node, rank) in [("error LC2101:12:27", "@12", 1), ("error LC2101:8:30", "@8", 0)] {
        click_problem(&mut harness, problem);
        let sent = harness.state().host.sent.borrow().iter().filter(|(id, _)| id.starts_with("view.")).cloned().collect::<Vec<_>>();
        assert_eq!((selection(&harness).nodes, arm(&harness)), (vec![node.to_owned()], rank), "{sent:?}");
    }
}

fn set_view(harness: &mut Harness<'_, State>, view: &str) {
    run_in_palette(harness, &format!("view.set_view {{\"function\": \"holes\", \"view\": \"{view}\"}}"));
    steps(harness, 4);
}

fn view_of_holes(harness: &Harness<'_, State>) -> ViewKind {
    harness.state().host.snapshot().view.tabs.get("holes").map(|tab| tab.view).unwrap_or_default()
}

/// A tab that shows the text alone keeps it: the cursor goes to the place of the problem, and the node that it names is selected, so that
/// the band in the text and `Inspector` are on it too. After F8 the text has the keyboard. The diagram, shown again, has that node.
#[test]
fn a_problem_keeps_the_view_text() {
    let mut harness = holes();
    f8(&mut harness, Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"]);
    set_view(&mut harness, "text");
    click_problem(&mut harness, OF_B);
    assert_eq!((view_of_holes(&harness), selection(&harness).nodes), (ViewKind::Text, vec!["b".to_owned()]));
    assert!(harness.query_all_by_label_contains("Line 8, column 21").next().is_some());
    f8(&mut harness, Modifiers::NONE);
    assert_eq!((view_of_holes(&harness), selection(&harness).nodes), (ViewKind::Text, vec!["c".to_owned()]));
    assert!(harness.query_all_by_label_contains("Line 9, column 21").next().is_some());
    assert!(harness.get_by_label("Text of holes.lcf").accesskit_node().is_focused(), "{:?}", keyed(&harness));
    set_view(&mut harness, "diagram");
    assert!(canvas_element(&harness, "c, core.add").1);
}

/// A tab that shows neither the diagram nor the text goes to its diagram, whose canvas then has the keyboard.
#[test]
fn a_problem_goes_to_the_diagram_from_the_other_views() {
    for view in ["block", "panel"] {
        let mut harness = holes();
        set_view(&mut harness, view);
        click_problem(&mut harness, OF_B);
        assert_eq!((view_of_holes(&harness), selection(&harness).nodes), (ViewKind::Diagram, vec!["b".to_owned()]), "{view}");

        set_view(&mut harness, view);
        f8(&mut harness, Modifiers::NONE);
        assert_eq!((view_of_holes(&harness), selection(&harness).nodes), (ViewKind::Diagram, vec!["c".to_owned()]), "{view}");
        assert!(deletes(&mut harness, "c"), "{view}: the canvas has the keyboard");
    }
}

/// F8 and Shift+F8 (notation 2.6) go through the problems of the function shown alone, in the order of the list, around its ends,
/// and give the keyboard to the canvas.
#[test]
fn f8_goes_through_the_problems_of_the_function_shown() {
    let mut harness = holes();
    for (modifiers, node, line) in [
        (Modifiers::NONE, "a", OF_A),
        (Modifiers::NONE, "b", OF_B),
        (Modifiers::NONE, "c", OF_C),
        // It names no node: the one before stays selected.
        (Modifiers::NONE, "c", TWICE),
        (Modifiers::NONE, "a", OF_A),
        (Modifiers::SHIFT, "a", TWICE),
        (Modifiers::SHIFT, "c", OF_C),
        (Modifiers::SHIFT, "b", OF_B),
    ] {
        f8(&mut harness, modifiers);
        assert_eq!(selection(&harness).nodes, [node], "{line}");
        assert!(lit_is(&harness, line), "{:?} is not {line}", lit(&harness));
        assert_eq!(function_shown(&harness).as_deref(), Some("holes"));
    }
    assert!(deletes(&mut harness, "b"), "the canvas has the keyboard");
}

/// Shift+F8 starts from the last problem. From a line of the list, F8 goes on from it, unfolds the file and leaves the list.
#[test]
fn f8_goes_on_from_the_line_of_the_list() {
    let mut harness = holes();
    f8(&mut harness, Modifiers::SHIFT);
    assert!(lit_is(&harness, TWICE), "{:?}", lit(&harness));

    let mut harness = holes();
    click_problem(&mut harness, OF_A);
    assert!(has_keys(&harness, OF_A));
    f8(&mut harness, Modifiers::NONE);
    assert_eq!((selection(&harness).nodes, keyed(&harness)), (vec!["b".to_owned()], None));
    click_line(&mut harness, "holes.lcf  (4 problems)");
    assert!(line(&harness, OF_A).is_none());
    f8(&mut harness, Modifiers::NONE);
    assert!(lit_is(&harness, OF_A), "{:?}", lit(&harness));
}

/// A problem solved leaves its place to the next one, which F8 does not pass over although its message is the same.
#[test]
fn f8_passes_over_no_problem_once_one_is_solved() {
    let mut harness = holes();
    f8(&mut harness, Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"]);
    let text = HOLES.replace("core.add(x, ?)", "core.add(x, 1.0)");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "holes.lcf", "text": text })).unwrap();
    written(&mut harness);
    f8(&mut harness, Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["b"]);
}

/// With no problem in the function shown, the status bar says so; the other functions have some.
#[test]
fn f8_says_when_the_function_has_no_problem() {
    let mut harness = two_files();
    f8(&mut harness, Modifiers::NONE);
    assert_eq!(function_shown(&harness).as_deref(), Some("main"));
    assert!(harness.query_all_by_label_contains("`Problems` lists no problem of `main`").next().is_some());
}
