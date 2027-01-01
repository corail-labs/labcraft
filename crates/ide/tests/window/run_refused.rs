//! `Run` of a function that has an error of the program (ide.md 3 and 4; #1357): greyed with a mark, its hover says the error and its
//! node, and a click, as every other way to run, starts nothing and leads to the node, `Problems` in front. The texts expected are
//! written by hand from the issue: `core.add` has the inputs `a` and `b`, so the call with one argument leaves `b`.

use egui::accesskit::Role;
use labcraft_ide::{Pane, areas::Area};

use super::messages::{announced, in_front, shown_in_bar, written};
use super::problem_lines::{function_shown, line, lit};
use super::project_menu::{choose_entry, open_menu};
use super::*;

/// `b` of `total` empty, at line 6, after four spaces and `total = `, column 13; then `rest`, which has the same mistake, after four and `rest = `.
const SUMS: &str =
    "labcraft 1\n\nuse core\n\nfn sums(x: f64 = 1.0) -> (total: f64, rest: f64) {\n    total = core.add(x)\n    rest = core.sub(x)\n}\n";
const SAID: &str = "the required input `b` of `core.add` is not wired";
const OF_TOTAL: &str = "error LC2101:6:13";
const OF_REST: &str = "error LC2101:7:12";
/// It calls `sums`, and has no error of its own.
const CALLS: &str = "labcraft 1\n\nuse core\n\nfn calls() -> (y: f64) {\n    y, _ = sums(2.0)\n}\n";
/// It calls nothing that has an error.
const ALONE: &str = "labcraft 1\n\nuse core\n\nfn alone() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n";

fn on_in(function: &str, prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake_with(&[("/p/sums.lcf", SUMS), ("/p/calls.lcf", CALLS), ("/p/alone.lcf", ALONE)]), simulated(prefs));
    show(&mut harness, function);
    harness
}

fn on(function: &str) -> Harness<'static, State> {
    on_in(function, Prefs::default())
}

fn show(harness: &mut Harness<'_, State>, function: &str) {
    run_in_palette(harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
    steps(harness, 4);
}

pub(super) fn runs(harness: &Harness<'_, State>) -> usize {
    harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "run.start").count()
}

fn button(harness: &Harness<'_, State>, function: &str) -> egui::Rect {
    with_role(harness, &format!("Run {function}"), Role::Button).expect("the button Run").rect()
}

fn click_run(harness: &mut Harness<'_, State>, function: &str) {
    let at = button(harness, function).center();
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 8);
}

fn hover_of_run(harness: &mut Harness<'_, State>, function: &str, text: &str) -> bool {
    let at = button(harness, function).center();
    harness.hover_at(at);
    steps(harness, 60);
    harness.query_by_label(text).is_some()
}

/// Nothing ran, and the window is on the first error of `sums`: its node selected, its line lit, the status bar says it.
fn leads(harness: &Harness<'_, State>, how: &str) {
    assert_eq!(runs(harness), 0, "{how}: nothing starts");
    assert_eq!(function_shown(harness).as_deref(), Some("sums"), "{how}");
    assert_eq!(selection(harness).nodes, ["total"], "{how}");
    assert!(lit(harness).is_some_and(|label| label.starts_with(OF_TOTAL)), "{how}: {:?}", lit(harness));
    assert!(in_front(harness, &Pane::Problems), "{how}");
}

/// The hover says the error and its node; a click and F5 go there. The keyboard is on the canvas, and F8 goes to the next problem.
#[test]
fn run_greyed_by_an_error_leads_to_its_node() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    for theme in themes {
        for by_key in [false, true] {
            let mut harness = on_in("sums", prefs_with("appearance.theme", json!(theme)));
            click_role(&mut harness, "Run", Role::Tab);
            assert!(in_front(&harness, &Pane::Run));
            assert!(hover_of_run(&mut harness, "sums", &format!("Run: {SAID}")), "on hover");
            shot(&mut harness, &format!("run-refused-hover-{theme}"));
            if by_key {
                harness.key_press(Key::F5);
                steps(&mut harness, 8);
            } else {
                click_run(&mut harness, "sums");
            }
            leads(&harness, if by_key { "F5" } else { "the button" });
            assert!(shown_in_bar(&harness, &format!("Run: {SAID}")).is_some(), "{:?}", announced(&harness));
            shot(&mut harness, &format!("run-refused-led-{theme}"));
            harness.key_press(Key::F8);
            steps(&mut harness, 6);
            assert_eq!(selection(&harness).nodes, ["rest"]);
            assert!(lit(&harness).is_some_and(|label| label.starts_with(OF_REST)), "{:?}", lit(&harness));
        }
    }
}

/// The menu `Run`, the command palette and `Run` of a line of `Project` lead there too.
#[test]
fn every_way_to_run_leads_to_the_error() {
    let mut harness = on("sums");
    click_role(&mut harness, "Run", Role::Tab);
    run_in_palette(&mut harness, "ide.run");
    steps(&mut harness, 6);
    leads(&harness, "the command palette");

    let mut harness = on("alone");
    open_menu(&mut harness, "sums");
    choose_entry(&mut harness, "Run F5");
    steps(&mut harness, 6);
    leads(&harness, "a line of Project");

    let mut harness = on("sums");
    click_role(&mut harness, "Run", Role::Tab);
    choose_in_menu(&mut harness, &["Run", "Run"]);
    leads(&harness, "the menu Run");
}

/// Opens a menu of the top bar, then chooses its entry.
fn choose_in_menu(harness: &mut Harness<'_, State>, path: &[&str; 2]) {
    let at = harness.query_all_by_label(path[0]).map(|node| node.rect()).find(|rect| rect.top() < 40.0).expect("the menu");
    click_at(harness, at.center(), Modifiers::NONE);
    steps(harness, 4);
    let at = menu_item(harness, path[1]).expect("the entry").rect();
    click_at(harness, egui::pos2(at.left() + 12.0, at.center().y), Modifiers::NONE);
    steps(harness, 8);
}

/// The error of a function that it calls greys `Run`, says where it is, and the click opens that function.
#[test]
fn an_error_of_a_function_called_leads_to_it() {
    let mut harness = on("calls");
    assert!(hover_of_run(&mut harness, "calls", &format!("Run: {SAID}, in `sums`")));
    click_run(&mut harness, "calls");
    leads(&harness, "an error in what it calls");
    assert!(shown_in_bar(&harness, &format!("Run: {SAID}, in `sums`")).is_some(), "{:?}", announced(&harness));
}

/// An error in a function that it does not call refuses nothing: `sums` and `broken` have theirs, and `alone` runs.
#[test]
fn an_error_elsewhere_leaves_run_lit() {
    let mut harness = on("alone");
    assert!(harness.state().host.snapshot().view.errors >= 3);
    click_run(&mut harness, "alone");
    assert_eq!(runs(&harness), 1);
    assert_eq!(function_shown(&harness).as_deref(), Some("alone"));
}

/// The area at the bottom folded stays folded: the node is selected all the same.
#[test]
fn a_folded_area_stays_folded() {
    let mut harness = on("sums");
    run_in_palette(&mut harness, "view.toggle_area {\"area\": \"bottom\", \"on\": false}");
    steps(&mut harness, 3);
    click_run(&mut harness, "sums");
    assert!(folded(&harness).contains(&Area::Bottom));
    assert_eq!((runs(&harness), selection(&harness).nodes), (0, vec!["total".to_owned()]));
}

/// The panel `Run` says "Not run" with the node and the code last, a click on it goes there, and what it says goes once the inputs
/// have their values: `Run` is lit, and runs.
#[test]
fn the_panel_says_not_run_until_the_input_has_its_value() {
    let mut harness = on("sums");
    click_run(&mut harness, "sums");
    click_role(&mut harness, "Run", Role::Tab);
    let not_run = format!("Not run: {SAID} (LC2101)");
    assert!(with_role(&harness, &not_run, Role::Button).is_some(), "the panel says it");
    shot(&mut harness, "run-refused-panel");
    harness.state().host.send("view.select", json!({ "function": "sums", "nodes": [] })).take().unwrap().unwrap();
    steps(&mut harness, 4);
    assert!(selection(&harness).nodes.is_empty());
    click_role(&mut harness, &not_run, Role::Button);
    steps(&mut harness, 6);
    assert_eq!(selection(&harness).nodes, ["total"]);
    assert!(in_front(&harness, &Pane::Run), "what was clicked stays in view");

    let whole = SUMS.replace("core.add(x)", "core.add(x, 1.0)").replace("core.sub(x)", "core.sub(x, 1.0)");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "sums.lcf", "text": whole })).unwrap();
    written(&mut harness);
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("Not run").is_none());
    click_run(&mut harness, "sums");
    assert_eq!(runs(&harness), 1);
}

/// An error in an arm that does not show: its arm shows, as for a click in `Problems`.
#[test]
fn an_error_in_a_hidden_arm_shows_its_arm() {
    let pick = "labcraft 1\n\nuse core\n\nfn pick(n: i64 = 0, x: f64 = 1.0) -> (y: f64) {\n    y = match n {\n        0 => yield x\n        _ => {\n            up = core.add(x)\n            yield up\n        }\n    }\n}\n";
    let mut harness = harness_with(fake_with(&[("/p/pick.lcf", pick)]), Prefs::default());
    show(&mut harness, "pick");
    run_in_palette(&mut harness, "view.set_state {\"function\": \"pick\", \"state\": {\"tabs\": true}}");
    steps(&mut harness, 4);
    let arm = |harness: &Harness<'_, State>| harness.state().host.session.borrow().view().main.arms.values().copied().next().unwrap_or_default();
    assert_eq!(arm(&harness), 0);
    click_run(&mut harness, "pick");
    assert_eq!((arm(&harness), runs(&harness)), (1, 0));
    assert_eq!(selection(&harness).nodes, ["up"]);
    assert!(line(&harness, "error LC2101:9:18").is_some());
}

/// The operator window: its `Run` leads to the error in the window of the project.
#[test]
fn run_of_the_operator_window_leads_to_the_error() {
    let mut harness = on("alone");
    harness.state().host.session.borrow_mut().execute("view.operator_window", &json!({ "function": "sums" })).unwrap();
    steps(&mut harness, 6);
    let at = button(&harness, "sums").center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 8);
    leads(&harness, "the operator window");
}

/// With `Function shown only`, the line of an error of another function is lit once that function shows.
#[test]
fn the_filter_by_function_loses_no_line() {
    let mut harness = on("calls");
    click_role(&mut harness, "Function shown only", Role::CheckBox);
    harness.key_press(Key::F5);
    steps(&mut harness, 8);
    leads(&harness, "filtered");
    harness.key_press(Key::F8);
    steps(&mut harness, 6);
    assert_eq!(selection(&harness).nodes, ["rest"]);
}

/// A file that does not read: what calls it says where the error is, not the first error of the project, in `broken`.
#[test]
fn an_error_of_a_file_that_does_not_read_is_named() {
    let unread = "labcraft 1\n\nfn unread() -> (y: f64) {\n    y = = 1.0\n}\n";
    let uses = "labcraft 1\n\nfn uses() -> (y: f64) {\n    y = unread()\n}\n";
    let mut harness = harness_with(fake_with(&[("/p/unread.lcf", unread), ("/p/uses.lcf", uses)]), Prefs::default());
    show(&mut harness, "uses");
    click_run(&mut harness, "uses");
    assert_eq!((runs(&harness), function_shown(&harness).as_deref()), (0, Some("unread")));
    let said = announced(&harness);
    assert!(said.iter().any(|text| text.starts_with("Run: ") && text.contains("unread.lcf")), "{said:?}");
}

/// Two libraries have a function of one name, both with an error, and a comment names a third: the one called is named.
#[test]
fn an_error_of_a_file_that_does_not_read_is_that_of_its_library() {
    let unread = "labcraft 1\n\nfn measure() -> (y: f64) {\n    y = = 1.0\n}\n";
    let uses = "labcraft 1\n\nuse a\n\n/// It measures, not as broken does.\nfn uses() -> (y: f64) {\n    y = a.measure()\n}\n";
    let files = [("/p/a/measure.lcf", unread), ("/p/b/measure.lcf", unread), ("/p/uses.lcf", uses)];
    let mut harness = harness_with(fake_with(&files), Prefs::default());
    show(&mut harness, "uses");
    click_run(&mut harness, "uses");
    assert_eq!((runs(&harness), function_shown(&harness).as_deref()), (0, Some("a.measure")));
}

/// In a folder whose manifest gives a `name`, the call writes the whole name of the library: `Run` finds the file all the same.
#[test]
fn an_error_of_a_file_that_does_not_read_is_found_in_a_folder_with_a_name() {
    let unread = "labcraft 1\n\nfn measure() -> (y: f64) {\n    y = = 1.0\n}\n";
    let uses = "labcraft 1\n\nuse bench.a\n\nfn uses() -> (y: f64) {\n    y = bench.a.measure()\n}\n";
    let whole = "labcraft 1\n\nfn whole() -> () {}\n";
    let manifest = "name = \"bench\"\nversion = \"1.0.0\"\n";
    let files = [("/p/labcraft.toml", manifest), ("/p/a/measure.lcf", unread), ("/p/a/whole.lcf", whole), ("/p/uses.lcf", uses)];
    let mut harness = harness_with(fake_with(&files), Prefs::default());
    show(&mut harness, "uses");
    click_run(&mut harness, "uses");
    assert_eq!((runs(&harness), function_shown(&harness).as_deref()), (0, Some("a.measure")), "{:?}", announced(&harness));
}

/// A type with an error, by a type made of it: `Run` leads to the type, on its text, where the error is.
#[test]
fn an_error_of_a_type_leads_to_it() {
    let place = "labcraft 1\n\ntype Place = struct { x: nowhere }\n";
    let point = "labcraft 1\n\ntype Point = struct { at: Place }\n";
    let uses = "labcraft 1\n\nfn uses(p: Point) -> (y: f64) {\n    y = 1.0\n}\n";
    let files = [("/p/Place.lct", place), ("/p/Point.lct", point), ("/p/uses.lcf", uses)];
    let mut harness = harness_with(fake_with(&files), Prefs::default());
    show(&mut harness, "uses");
    click_run(&mut harness, "uses");
    assert_eq!(runs(&harness), 0);
    assert_eq!(harness.state().host.snapshot().view.main.type_file.as_deref(), Some("Place.lct"), "{:?}", announced(&harness));
}

/// The type that does not read is that of an output of the function called: `Run` finds it through the call.
#[test]
fn an_error_of_a_type_is_found_through_a_call() {
    let place = "labcraft 1\n\ntype Place = struct {\n";
    let g = "labcraft 1\n\nfn g() -> (p: Place, y: f64) {\n    p = ?\n    y = 1.0\n}\n";
    let f = "labcraft 1\n\nfn f() -> (y: f64) {\n    p, y = g()\n}\n";
    let g = g.replace("    p = ?\n", "    p = Place { x: 1.0 }\n");
    let files = [("/p/Place.lct", place), ("/p/g.lcf", g.as_str()), ("/p/f.lcf", f)];
    let mut harness = harness_with(fake_with(&files), Prefs::default());
    show(&mut harness, "f");
    click_run(&mut harness, "f");
    assert_eq!(runs(&harness), 0);
    assert_eq!(harness.state().host.snapshot().view.main.type_file.as_deref(), Some("Place.lct"), "{:?}", announced(&harness));
}

/// F5 while the edit that corrects the error is on its way: the run is asked, and the session, which takes the edit first, judges.
#[test]
fn f5_after_an_edit_on_its_way_asks_the_session() {
    let mut harness = on("sums");
    *harness.state().host.hold.borrow_mut() = Some("node.delete");
    run_in_palette(&mut harness, "node.delete {\"file\": \"sums.lcf\", \"nodes\": [\"total\"]}");
    steps(&mut harness, 2);
    harness.key_press(Key::F5);
    steps(&mut harness, 3);
    assert_eq!(runs(&harness), 1);
}

/// `Console` says that no run took place, before and after a click on `Run` greyed.
#[test]
fn a_run_that_did_not_start_is_no_run_for_console() {
    let mut harness = on("sums");
    click_run(&mut harness, "sums");
    click_role(&mut harness, "Console", Role::Tab);
    assert!(harness.query_by_label("No run of this function yet").is_some());
}

/// The outputs of the run before stay, under the error and apart from it, and come back alone once it is solved.
#[test]
fn the_outputs_of_the_last_run_stay_apart() {
    let whole = SUMS.replace("core.add(x)", "core.add(x, 1.0)").replace("core.sub(x)", "core.sub(x, 1.0)");
    let mut harness = harness_with(fake_with(&[("/p/sums.lcf", whole.as_str())]), simulated(Prefs::default()));
    show(&mut harness, "sums");
    let report =
        json!({ "status": "ok", "run": "r1", "function": "sums", "clock": { "real_ms": 9.0 }, "outputs": [{ "name": "total", "value": 2.0 }] });
    *harness.state().host.scripted.borrow_mut() = [report].into_iter().collect();
    click_run(&mut harness, "sums");
    let ended = "Ended in 9 ms\ntotal = 2.0";
    assert!(harness.query_by_label(ended).is_some());
    let write = |harness: &mut Harness<'_, State>, text: &str| {
        harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "sums.lcf", "text": text })).unwrap();
        written(harness);
        steps(harness, 4);
    };
    write(&mut harness, SUMS);
    click_run(&mut harness, "sums");
    click_role(&mut harness, "Run", Role::Tab);
    assert!(harness.query_by_label(&format!("Last run: {ended}")).is_some());
    assert!(harness.query_by_label(&format!("Not run: {SAID} (LC2101)")).is_some());
    write(&mut harness, &whole);
    assert!(harness.query_by_label(ended).is_some() && harness.query_by_label_contains("Not run").is_none());
}

/// In a detached window, F5 leads to the error in that window, which says it, and nothing starts.
#[cfg(feature = "native-windows")]
#[test]
fn run_of_a_detached_window_leads_to_the_error() {
    let mut harness = super::detached::detached();
    let helper = "labcraft 1\n\nuse core\n\nfn helper(x: f64 = 2.0) -> (y: f64) {\n    y = core.add(x)\n}\n";
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "helper.lcf", "text": helper })).unwrap();
    written(&mut harness);
    super::detached::told(&mut harness);
    let f5 = egui::Event::Key { key: Key::F5, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    super::detached::send(&mut harness, "helper", f5);
    steps(&mut harness, 8);
    assert_eq!(runs(&harness), 0);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.window_of("helper").map(|window| window.selection.nodes.clone()), Some(vec!["y".to_owned()]));
    assert_eq!(view.main.function.as_deref(), Some("main"), "the window of the project keeps its function");
    let said = format!("Run: {SAID}");
    assert!(super::detached::bar_of("helper").contains(&said), "{:?}", super::detached::bar_of("helper"));
}
