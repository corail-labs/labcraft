//! The lines of `Problems`: a file and its problems, a click and the keys on them, and what the filters leave (ide.md 4). What is
//! expected is written by hand: each unknown name stands after four spaces and `y = core.add(`, so at column 18.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::messages::written;
use super::project_lines::{keyed, press};
use super::*;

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

fn function_shown(harness: &Harness<'_, State>) -> Option<String> {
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
