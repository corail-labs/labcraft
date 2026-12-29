//! `Find every use` and the list of `Search` (ide.md 4). What is expected is written by hand from ide.md 3, 4 and 7, notation 2.6
//! and commands.md 6.2: each use is counted in the texts below, their lines from 1.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::bars;
use super::canvas_menus::{self, greyed};
use super::project_lines::{self, keyed, line, press};
use super::project_menu::{choose_entry, open_menu};
use super::types::settle;
use super::*;

const SETTLE: &str = "labcraft 1\n\nfn settle(x: f64) -> (y: f64) {\n    y = x\n}\n";
/// It calls the `settle` of `bench` twice, and names it in a comment.
const MAIN: &str = "labcraft 1

use bench
use core

fn main(x: f64) -> (y: f64) {
    // bench.settle(x)
    a = bench.settle(x)
    b = core.add(a, 1.0)
    y = bench.settle(b)
}
";
/// It calls that of the root, which is another function.
const TWIN: &str = "labcraft 1\n\nfn twin(x: f64) -> (y: f64) {\n    y = settle(x)\n}\n";
const RAMP: &str = "labcraft 1\n\nfn ramp(step: Step) -> (y: f64) {\n    y = settle(step.volts)\n}\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { volts: f64 }\n";
const PANELLED: &str = "labcraft 1

use ui

fn panelled() -> () {
    a = ui.get(level)
    #out: ui.set(shown, a)
}

panel {
    control level: numeric(default: 0.0)
    indicator shown: numeric()
}
";
const FILES: [(&str, &str); 7] = [
    ("/p/main.lcf", MAIN),
    ("/p/settle.lcf", SETTLE),
    ("/p/twin.lcf", TWIN),
    ("/p/panelled.lcf", PANELLED),
    ("/p/bench/settle.lcf", SETTLE),
    ("/p/bench/ramp.lcf", RAMP),
    ("/p/bench/Step.lct", STEP),
];

const ENTRY: &str = "Find every use Shift+F12";
/// The uses of `bench.settle`: the functions by their name, the nodes by their line.
const OF_SETTLE: [&str; 5] = ["bench.ramp  1", "y = settle(step.volts)  4", "main  2", "a = bench.settle(x)  8", "y = bench.settle(b)  10"];

fn project() -> Harness<'static, State> {
    harness(fake_with(&FILES))
}

/// The lines of the list, from the top: `Search` is in the area of `Project`, which it hides, and those of `Problems` are on its right.
fn list(harness: &Harness<'_, State>) -> Vec<String> {
    let right = header(harness, "Search").expect("the panel").rect().right();
    let lines = harness.query_all_by_role(Role::TreeItem).filter(|node| node.rect().left() < right);
    let mut found: Vec<(f32, String)> = lines.filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?))).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// The uses of `bench.settle`, by the key on its call in `main`.
fn find(harness: &mut Harness<'_, State>) {
    show_function(harness, "main");
    let (at, _) = canvas_element(harness, "a, bench.settle");
    click_at(harness, at, Modifiers::NONE);
    shift_f12(harness);
}

fn shift_f12(harness: &mut Harness<'_, State>) {
    bars::press(harness, Modifiers::SHIFT, Key::F12);
    steps(harness, 3);
}

/// What the last `project.uses` sent asks for, without its limit.
fn asked(harness: &Harness<'_, State>) -> Value {
    let sent = harness.state().host.sent.borrow();
    let mut params = sent.iter().rfind(|(id, _)| id == "project.uses").map(|(_, params)| params.clone()).unwrap_or_default();
    params.as_object_mut().map(|params| params.remove("limit"));
    params
}

/// The function shown, and the tab in preview.
fn shown(harness: &Harness<'_, State>) -> (Option<String>, Option<Opened>) {
    let view = harness.state().host.snapshot().view;
    (view.main.function.clone(), view.preview.clone())
}

fn show_function(harness: &mut Harness<'_, State>, function: &str) {
    run_in_palette(harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
    steps(harness, 4);
}

/// The header, a line for each function, then its nodes with their text and their line; the `settle` of the root, which `twin`
/// calls, and the comment are not among them. A function folds.
#[test]
fn the_uses_of_a_function_are_listed_by_function_then_by_node() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&FILES), prefs_with("appearance.theme", json!(theme)));
        find(&mut harness);
        assert!(says(&harness, "3 uses in 2 functions"));
        assert!(harness.query_all_by_label("bench.settle").next().is_some(), "what is looked for");
        assert_eq!(list(&harness), OF_SETTLE);
        project_lines::click_line(&mut harness, "a = bench.settle(x)  8");
        shot(&mut harness, &format!("search-{theme}"));
        project_lines::click_line(&mut harness, "bench.ramp  1");
        assert_eq!(list(&harness), [OF_SETTLE[0], OF_SETTLE[2], OF_SETTLE[3], OF_SETTLE[4]], "folded");
    }
}

/// `Find every use` with its key in each menu that ide.md 4 names, and what each looks for.
#[test]
fn each_menu_finds_the_uses_of_what_it_is_on() {
    let of_step = json!({ "type": "bench.Step" });
    // The lines of `Project`: `settle` is first that of the root, then that of `bench`.
    let mut harness = project();
    open_menu(&mut harness, "ramp");
    choose_entry(&mut harness, ENTRY);
    assert_eq!(asked(&harness), json!({ "function": "bench.ramp" }));
    assert!(says(&harness, "No use in the project") && list(&harness).is_empty());
    let mut harness = project();
    open_menu(&mut harness, "type Step");
    choose_entry(&mut harness, ENTRY);
    assert_eq!(asked(&harness), of_step);
    assert!(says(&harness, "2 uses in 1 function"));
    assert_eq!(list(&harness), ["bench.ramp  2", "input step: Step  3", "y = settle(step.volts)  4"]);
    // The title of a tab.
    let mut harness = project();
    let at = tab_centre(&harness, "main");
    right_click(&mut harness, at);
    let entry = harness.get_by_label("Find every use").rect().center();
    click_at(&mut harness, entry, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(asked(&harness), json!({ "function": "main" }));
    // A node, a primitive too.
    let mut harness = project();
    for (node, function) in [("a, bench.settle", "bench.settle"), ("b, core.add", "core.add")] {
        let (at, _) = canvas_element(&harness, node);
        right_click(&mut harness, at);
        canvas_menus::choose(&mut harness, "Find every use");
        assert_eq!(asked(&harness), json!({ "function": function }));
    }
    // The header of a type, in its view.
    let mut harness = project();
    types::show(&mut harness, "bench/Step.lct");
    let at = harness.query_all_by_label("Step").map(|node| node.rect()).find(|rect| rect.top() > 100.0 && rect.left() > 300.0);
    right_click(&mut harness, at.expect("the header").center());
    canvas_menus::choose(&mut harness, "Find every use");
    assert_eq!(asked(&harness), of_step);
    // An element of the panel.
    let mut harness = panel_of("panelled", PANELLED);
    let at = element_rect(&harness, "level").center();
    right_click(&mut harness, at);
    canvas_menus::choose(&mut harness, "Find every use");
    assert_eq!(asked(&harness), json!({ "function": "panelled", "element": "level" }));
    assert_eq!(list(&harness), ["panelled  1", "a = ui.get(level)  6"]);
}

/// A function of the Palette has the entry; so has that of a shipped library in `Project`, whose uses are those of the project.
#[test]
fn a_function_shipped_has_the_uses_of_the_project() {
    let caller = "labcraft 1\n\nuse tool\n\nfn caller(x: f64) -> (y: f64) {\n    y = tool.probe(x)\n}\n";
    let mut harness = harness(fake_shipped(&[("/p/caller.lcf", caller)]));
    for name in ["Shipped libraries", "tool"] {
        project_lines::click_line(&mut harness, name);
    }
    open_menu(&mut harness, "probe");
    choose_entry(&mut harness, ENTRY);
    assert_eq!(asked(&harness), json!({ "function": "tool.probe" }));
    assert_eq!(list(&harness), ["caller  1", "y = tool.probe(x)  6"]);
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"palette\", \"on\": true}");
    let of_palette = |node: &egui_kittest::Node<'_>| node.accesskit_node().placeholder() == Some("Search a function");
    let field = harness.query_all_by_role(Role::TextInput).find(of_palette).expect("its field").rect().center();
    click_at(&mut harness, field, Modifiers::NONE);
    harness.input_mut().events.push(egui::Event::Text("tool.probe".to_owned()));
    steps(&mut harness, 4);
    let cell = harness.query_all_by_label("tool.probe").map(|node| node.rect()).next().expect("the cell");
    right_click(&mut harness, cell.center());
    canvas_menus::choose(&mut harness, "Find every use");
    assert!(header(&harness, "Search").is_some());
    assert_eq!(harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "project.uses").count(), 2);
}

/// Shift+F12: the call selected on the canvas; the function shown with nothing selected; what is no call says why; the line of
/// `Project` that has the keyboard; the name at the cursor of the view `Text`; the element selected on the panel.
#[test]
fn the_key_finds_the_uses_of_what_is_selected() {
    let mut harness = project();
    shift_f12(&mut harness);
    assert_eq!(asked(&harness), json!({ "function": "main" }), "the function shown");
    let (at, _) = canvas_element(&harness, "a, bench.settle");
    click_at(&mut harness, at, Modifiers::NONE);
    shift_f12(&mut harness);
    assert_eq!(asked(&harness), json!({ "function": "bench.settle" }));

    let mut harness = project();
    for node in ["a, bench.settle", "b, core.add"] {
        let (at, _) = canvas_element(&harness, node);
        click_at(&mut harness, at, Modifiers::SHIFT);
    }
    shift_f12(&mut harness);
    assert!(says(&harness, "select one call on the diagram") && header(&harness, "Search").is_none());

    let mut harness = project();
    project_lines::click_line(&mut harness, "helper");
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(keyed(&harness).as_deref(), Some("panelled"));
    shift_f12(&mut harness);
    assert_eq!(asked(&harness), json!({ "function": "panelled" }), "the line, not the function shown");

    let mut harness = project();
    show_function(&mut harness, "bench.ramp");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"bench.ramp\", \"view\": \"text\"}");
    steps(&mut harness, 4);
    harness.get_by_label("Text of bench/ramp.lcf").click();
    steps(&mut harness, 2);
    // In `settle`, then in the type `Step` of the signature, then on a word that names neither.
    for (line, column, params) in
        [(3, 10, json!({ "function": "bench.settle" })), (2, 15, json!({ "type": "bench.Step" })), (0, 2, json!({ "function": "bench.ramp" }))]
    {
        harness.get_by_label("Text of bench/ramp.lcf").click();
        steps(&mut harness, 2);
        cursor_to(&mut harness, line, column);
        shift_f12(&mut harness);
        assert_eq!(asked(&harness), params);
    }

    let mut harness = panel_of("panelled", PANELLED);
    let at = element_rect(&harness, "shown").center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 2);
    shift_f12(&mut harness);
    assert_eq!(asked(&harness), json!({ "function": "panelled", "element": "shown" }));
}

/// A chain of calls longer than the canvas, with the use at its end.
fn long() -> String {
    let mut text = "labcraft 1\n\nuse bench\nuse core\n\nfn long(x: f64) -> (y: f64) {\n    n0 = core.add(x, 1.0)\n".to_owned();
    for n in 1..60 {
        text += &format!("    n{n} = core.add(n{}, 1.0)\n", n - 1);
    }
    text + "    y = bench.settle(n59)\n}\n"
}

/// A click shows the function in preview, selects the node alone and brings it to the middle of the canvas, at the zoom that it
/// had; the keyboard stays on the line. A double click keeps the tab and gives it the keyboard.
#[test]
fn a_click_on_a_use_shows_its_node_in_the_middle_of_the_canvas() {
    let mut harness = harness(fake_with(&[&FILES[..], &[("/p/long.lcf", &long())]].concat()));
    find(&mut harness);
    // 6 lines before `n0`, then 60 of `n`.
    let of_long = "y = bench.settle(n59)  67";
    project_lines::click_line(&mut harness, of_long);
    steps(&mut harness, 30);
    assert_eq!(shown(&harness), (Some("long".to_owned()), Some(Opened::Function("long".to_owned()))));
    assert_eq!(selection(&harness).nodes, ["y"]);
    assert_eq!(keyed(&harness).as_deref(), Some(of_long));
    let (at, selected) = canvas_element(&harness, "y, bench.settle");
    assert!(selected);
    let middle = |harness: &Harness<'_, State>| {
        let left = line(harness, "main  2").expect("the list").right();
        let right = header(harness, "Inspector").expect("the inspector").rect().left();
        (left + right) / 2.0
    };
    assert!((at.x - middle(&harness)).abs() < 40.0, "{at:?}, {}", middle(&harness));
    // Another use, in a function whose tab stays: the preview is still there.
    project_lines::click_line(&mut harness, "a = bench.settle(x)  8");
    assert_eq!(shown(&harness), (Some("main".to_owned()), Some(Opened::Function("long".to_owned()))), "its tab was open");
    assert_eq!(selection(&harness).nodes, ["a"]);
    let at = line(&harness, "y = settle(step.volts)  4").expect("its line").center();
    open::double_click(&mut harness, at);
    steps(&mut harness, 8);
    assert_eq!(shown(&harness), (Some("bench.ramp".to_owned()), None), "the tab stays");
    assert_eq!((selection(&harness).nodes.as_slice(), keyed(&harness)), (["y".to_owned()].as_slice(), None));
}

/// The list takes the keyboard on its first node; the keys are those of `Project`, and Enter opens as a double click.
#[test]
fn the_keyboard_goes_through_the_list() {
    let mut harness = project();
    find(&mut harness);
    assert_eq!(keyed(&harness).as_deref(), Some(OF_SETTLE[1]));
    for (key, expected) in [
        (Key::ArrowDown, OF_SETTLE[2]),
        (Key::End, OF_SETTLE[4]),
        (Key::ArrowLeft, OF_SETTLE[2]),
        (Key::Home, OF_SETTLE[0]),
        (Key::ArrowRight, OF_SETTLE[1]),
    ] {
        press(&mut harness, key);
        assert_eq!(keyed(&harness).as_deref(), Some(expected), "{key:?}");
    }
    assert_eq!(shown(&harness).0.as_deref(), Some("main"), "an arrow opens nothing");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 6);
    assert_eq!(shown(&harness), (Some("bench.ramp".to_owned()), None));
    assert_eq!(keyed(&harness), None, "the keyboard is in the tab");
}

/// After a change of the project, the list stays and says so, until it is asked again.
#[test]
fn a_list_of_an_earlier_state_says_so_and_is_asked_again() {
    const CHANGED: &str = "The project changed since this search.";
    let mut harness = project();
    find(&mut harness);
    assert!(!says(&harness, CHANGED));
    let text = MAIN.replace("    a = bench.settle(x)\n", "    a = core.neg(x)\n");
    run_in_palette(&mut harness, &format!("file.write {}", json!({ "path": "main.lcf", "text": text })));
    settle(&mut harness);
    assert!(says(&harness, CHANGED));
    assert_eq!(list(&harness), OF_SETTLE, "as it was found");
    shot(&mut harness, "search-changed");
    harness.get_by_label("Search again").click();
    steps(&mut harness, 6);
    assert!(!says(&harness, CHANGED) && says(&harness, "2 uses in 2 functions"));
    assert_eq!(list(&harness), ["bench.ramp  1", OF_SETTLE[1], "main  1", OF_SETTLE[4]]);
}

/// A file that does not read is listed at the end, and a click goes to its text.
#[test]
fn a_file_that_does_not_read_is_listed_at_the_end() {
    let torn = "labcraft 1\n\nuse bench\n\nfn torn(x: f64) -> (y: f64) {\n    y = bench.settle(x\n}\n";
    let mut harness = harness(fake_with(&[&FILES[..], &[("/p/torn.lcf", torn)]].concat()));
    find(&mut harness);
    assert!(says(&harness, "1 file does not read: its uses are missing"));
    assert_eq!(list(&harness), [&OF_SETTLE[..], &["torn.lcf"]].concat());
    project_lines::click_line(&mut harness, "torn.lcf");
    assert_eq!(shown(&harness).0.as_deref(), Some("torn"));
}

/// In tabs, a node of an arm that does not show: the click shows the arm.
#[test]
fn a_use_in_an_arm_that_does_not_show_brings_its_arm() {
    let pick = "labcraft 1

use bench

fn pick(n: i64, x: f64) -> (y: f64) {
    y = match n {
        0 => {
            up = bench.settle(x)
            yield up
        }
        _ => {
            down = bench.settle(x)
            yield down
        }
    }
}
";
    let mut harness = harness(fake_with(&[&FILES[..], &[("/p/pick.lcf", pick)]].concat()));
    show_function(&mut harness, "pick");
    run_in_palette(&mut harness, "view.set_state {\"function\": \"pick\", \"state\": {\"tabs\": true}}");
    find(&mut harness);
    let arm = |harness: &Harness<'_, State>| harness.state().host.session.borrow().view().main.arms.values().copied().next().unwrap_or_default();
    for (use_of, node, rank) in [("down = bench.settle(x)  12", "down", 1), ("up = bench.settle(x)  8", "up", 0)] {
        project_lines::click_line(&mut harness, use_of);
        steps(&mut harness, 10);
        assert_eq!((selection(&harness).nodes, arm(&harness)), (vec![node.to_owned()], rank));
        assert!(canvas_element(&harness, &format!("{node}, bench.settle")).1);
    }
}

/// A use of an element goes to the panel or the diagram that has it; in a tab that shows the text alone, to its line.
#[test]
fn a_use_keeps_the_view_that_shows_it() {
    let mut harness = project();
    show_function(&mut harness, "bench.ramp");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"bench.ramp\", \"view\": \"text\"}");
    find(&mut harness);
    run_in_palette(&mut harness, "view.set_view {\"function\": \"main\", \"view\": \"block\"}");
    // A tab that is not there shows the diagram alone.
    let view = |harness: &Harness<'_, State>| {
        let view = harness.state().host.snapshot().view;
        view.main.function.as_ref().and_then(|function| view.tabs.get(function).map(|tab| tab.view)).unwrap_or_default()
    };
    project_lines::click_line(&mut harness, OF_SETTLE[1]);
    assert_eq!(view(&harness), labcraft_engine::view::ViewKind::Text);
    steps(&mut harness, 4);
    assert!(says(&harness, "Line 4, column 1"), "the line of the use, in a text just read");
    project_lines::click_line(&mut harness, OF_SETTLE[3]);
    assert_eq!((view(&harness), selection(&harness).nodes), (labcraft_engine::view::ViewKind::Diagram, vec!["a".to_owned()]));
}

/// A node with no name is found by its line, which a change moves: its function shows, and nothing is selected.
#[test]
fn a_node_with_no_name_is_not_taken_for_another_after_a_change() {
    let main = "labcraft 1\n\nuse bench\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = bench.settle(x)\n    _ = bench.settle(a)\n    y = core.neg(a)\n}\n";
    let mut harness = harness(fake_with(&[&FILES[1..], &[("/p/main.lcf", main)]].concat()));
    find(&mut harness);
    let of_unnamed = "_ = bench.settle(a)  8";
    project_lines::click_line(&mut harness, of_unnamed);
    assert_eq!(selection(&harness).nodes, ["@8"]);
    let text = main.replace("    a = bench", "    b = core.neg(x)\n    a = bench");
    run_in_palette(&mut harness, &format!("file.write {}", json!({ "path": "main.lcf", "text": text })));
    settle(&mut harness);
    let (at, _) = canvas_element(&harness, "y, core.neg");
    click_at(&mut harness, at, Modifiers::NONE);
    project_lines::click_line(&mut harness, of_unnamed);
    assert_eq!(selection(&harness).nodes, ["y"], "not `a`, on line 8 now");
    assert!(says(&harness, "search again to find this node"));
}

/// Before any search, the panel says how to make one, and its link makes it; nothing in it is planned.
#[test]
fn before_any_search_the_panel_says_how_to_make_one() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&FILES), prefs_with("appearance.theme", json!(theme)));
        bars::press(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
        assert!(header(&harness, "Search").is_some());
        assert!(says(&harness, "Find every use of a function, a type or an element of the front panel."));
        assert!(says(&harness, "Searching for a text comes later."));
        assert!(harness.query_by_label("Planned").is_none());
        shot(&mut harness, &format!("search-empty-{theme}"));
        // Cut on two lines, its middle is on neither.
        harness.get_by_role_and_label(Role::Link, "Find every use").click_accesskit();
        steps(&mut harness, 5);
        assert_eq!(asked(&harness), json!({ "function": "main" }));
    }
}

/// Greyed on several elements of the panel, where the key says why.
#[test]
fn the_entry_is_greyed_where_it_names_nothing() {
    let mut harness = panel_of("panelled", PANELLED);
    for (element, modifiers) in [("level", Modifiers::NONE), ("shown", Modifiers::SHIFT)] {
        let at = element_rect(&harness, element).center();
        click_at(&mut harness, at, modifiers);
    }
    shift_f12(&mut harness);
    assert!(says(&harness, "select one element of the panel") && asked(&harness).is_null());
    let at = element_rect(&harness, "shown").center();
    right_click(&mut harness, at);
    assert!(greyed(&harness, "Find every use"));
}
