//! `Search` (ide.md 4): `Find every use`, the field that finds a text, and their list. What is expected is written by hand from ide.md 3, 4 and 7, notation 2.6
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
        assert!(says(&harness, "Or find every use of a function, a type or an element of the front panel."));
        assert!(says(&harness, "Type a text to find it in the names, the constants and the documentation of the project."));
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

/// `volts` is in its documentation, in a comment and in the name of a node, given on 9 and read on 10.
const METER: &str = "labcraft 1

use core

/// Reads the volts of a meter.
fn meter(x: f64[V]) -> (y: f64[V]) {
    // The volts now.
    limit = core.min(x, 240 V)
    volts = core.min(limit, 1 V)
    y = core.max(volts, limit)
}
";
const SCALE_VOLTS: &str = "labcraft 1\n\nfn scale_volts(x: f64) -> (y: f64) {\n    y = x\n}\n";
/// The results for `volts`, by function, then by line.
const OF_VOLTS: [&str; 6] = [
    "bench.scale_volts  1",
    "fn scale_volts(x: f64) -> (y: f64) {  3",
    "meter  3",
    "Reads the volts of a meter.  5",
    "The volts now.  7",
    "volts = core.min(limit, 1 V)  9",
];

const METERS: [(&str, &str); 2] = [("/p/meter.lcf", METER), ("/p/bench/scale_volts.lcf", SCALE_VOLTS)];

fn meters() -> Harness<'static, State> {
    harness(fake_with(&METERS))
}

/// Its key gives the keyboard to the field, with what it holds selected: `text` takes its place.
fn type_search(harness: &mut Harness<'_, State>, text: &str) {
    bars::press(harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    steps(harness, 2);
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    // Longer than the wait after the last letter.
    steps(harness, 20);
}

/// What each `project.search` sent asks for, without its limit.
fn searches(harness: &Harness<'_, State>) -> Vec<Value> {
    let sent = harness.state().host.sent.borrow();
    let mut found: Vec<Value> = sent.iter().filter(|(id, _)| id == "project.search").map(|(_, params)| params.clone()).collect();
    for params in &mut found {
        params.as_object_mut().map(|params| params.remove("limit"));
    }
    found
}

fn choose(harness: &mut Harness<'_, State>, option: &str) {
    harness.query_all_by_label(option).find(|node| node.rect().left() < 400.0).expect("the option").click();
    steps(harness, 8);
}

/// The field finds a text wherever the project says it; a click shows the function and selects what holds the result.
#[test]
fn a_text_typed_is_found_in_the_project() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&METERS), prefs_with("appearance.theme", json!(theme)));
        type_search(&mut harness, "volts");
        assert!(says(&harness, "4 results in 2 functions"));
        assert_eq!(list(&harness), OF_VOLTS);
        for (result, nodes) in [(OF_VOLTS[4], &["limit"][..]), (OF_VOLTS[5], &["volts"]), (OF_VOLTS[3], &[])] {
            project_lines::click_line(&mut harness, result);
            steps(&mut harness, 6);
            assert_eq!(shown(&harness).0.as_deref(), Some("meter"));
            assert_eq!(selection(&harness).nodes, nodes, "{result}");
            assert!(!says(&harness, "draws no node"));
        }
        project_lines::click_line(&mut harness, OF_VOLTS[5]);
        steps(&mut harness, 6);
        shot(&mut harness, &format!("search-text-{theme}"));
        // A constant, as the diagram shows it.
        type_search(&mut harness, "240 v");
        assert_eq!(list(&harness), ["meter  1", "240 V  8"]);
        project_lines::click_line(&mut harness, "240 V  8");
        assert_eq!(selection(&harness).nodes, ["limit"]);
    }
}

/// The case, the whole words, the kinds and the shipped libraries, each asked as soon as it is clicked.
#[test]
fn the_options_narrow_the_search() {
    let mut harness = meters();
    type_search(&mut harness, "volt");
    let all = json!(["name", "constant", "documentation"]);
    let asked = |harness: &Harness<'_, State>| searches(harness).pop().unwrap_or_default();
    assert_eq!(asked(&harness), json!({ "text": "volt", "match_case": false, "whole_word": false, "kinds": all, "libraries": false }));
    assert_eq!(list(&harness), OF_VOLTS);
    choose(&mut harness, "Whole word");
    assert_eq!(asked(&harness)["whole_word"], json!(true));
    assert!(says(&harness, "No result in the project") && list(&harness).is_empty());
    choose(&mut harness, "Whole word");
    choose(&mut harness, "Match case");
    assert_eq!((&asked(&harness)["match_case"], &asked(&harness)["whole_word"]), (&json!(true), &json!(false)));
    choose(&mut harness, "Documentation");
    assert_eq!(asked(&harness)["kinds"], json!(["name", "constant"]));
    assert_eq!(list(&harness), [OF_VOLTS[0], OF_VOLTS[1], "meter  1", OF_VOLTS[5]]);
    choose(&mut harness, "Libraries");
    assert_eq!(asked(&harness)["libraries"], json!(true));
    type_search(&mut harness, "nowhere to be found");
    assert!(says(&harness, "No result in the project or the shipped libraries"));
    let sent = searches(&harness).len();
    choose(&mut harness, "Names");
    choose(&mut harness, "Constants");
    assert_eq!(searches(&harness).len(), sent + 1, "nothing to look in is not asked");
    assert!(says(&harness, "Choose what to look in") && list(&harness).is_empty());
}

/// Enter goes to the first result, and the down arrow too; the key of the view goes back to the field, whose text a new one replaces.
#[test]
fn the_keyboard_goes_from_the_field_to_the_list() {
    let mut harness = meters();
    type_search(&mut harness, "volts");
    assert_eq!(keyed(&harness), None, "still in the field");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 3);
    assert_eq!(keyed(&harness).as_deref(), Some(OF_VOLTS[1]));
    type_search(&mut harness, "limit");
    assert_eq!(searches(&harness).pop().unwrap_or_default()["text"], json!("limit"));
    press(&mut harness, Key::ArrowDown);
    steps(&mut harness, 2);
    assert_eq!(keyed(&harness).as_deref(), Some("meter  1"));
}

/// While the session is slow, a single search waits for it; the answer to a text that is no longer that of the field is not shown.
#[test]
fn a_slow_session_is_asked_one_search_at_a_time() {
    let mut harness = meters();
    *harness.state().host.hold.borrow_mut() = Some("project.search");
    type_search(&mut harness, "volts");
    assert!(says(&harness, "Searching…"));
    for text in ["240", "240 V"] {
        type_search(&mut harness, text);
    }
    assert_eq!(searches(&harness).len(), 1);
    let release = |harness: &mut Harness<'_, State>| {
        let held = std::mem::take(&mut *harness.state().host.held.borrow_mut());
        for (sender, answer) in held {
            let _ = sender.send(answer);
        }
        steps(harness, 3);
    };
    release(&mut harness);
    assert!(list(&harness).is_empty(), "the answer to `volts`");
    let texts: Vec<Value> = searches(&harness).iter().map(|params| params["text"].clone()).collect();
    assert_eq!(texts, ["volts", "240 V"]);
    release(&mut harness);
    assert_eq!(list(&harness), ["meter  1", "240 V  8"]);
}

/// In tabs, a value that an arm yields: the click selects the structure and shows that arm.
#[test]
fn a_result_in_an_arm_shows_that_arm() {
    let pick = "labcraft 1\n\nfn pick(n: i64) -> (y: f64) {\n    y = match n {\n        0 => yield 11.5\n        _ => yield 12.5\n    }\n}\n";
    let mut harness = harness(fake_with(&[("/p/pick.lcf", pick)]));
    show_function(&mut harness, "pick");
    run_in_palette(&mut harness, "view.set_state {\"function\": \"pick\", \"state\": {\"tabs\": true}}");
    type_search(&mut harness, "2.5");
    let arm = |harness: &Harness<'_, State>| harness.state().host.session.borrow().view().main.arms.values().copied().next().unwrap_or_default();
    assert_eq!(arm(&harness), 0);
    for (text, result, rank) in [("12.5", "12.5  6", 1), ("11.5", "11.5  5", 0)] {
        type_search(&mut harness, text);
        project_lines::click_line(&mut harness, result);
        steps(&mut harness, 10);
        assert_eq!((selection(&harness).nodes, arm(&harness)), (vec!["y".to_owned()], rank), "{text}");
    }
}

/// `Find every use` empties the field, and a text typed takes the place of the uses.
#[test]
fn the_uses_and_the_text_take_the_place_of_each_other() {
    let mut harness = project();
    type_search(&mut harness, "settle");
    let field = |harness: &Harness<'_, State>| {
        let right = header(harness, "Search").expect("the panel").rect().right();
        harness
            .query_all_by_role(Role::TextInput)
            .find(|node| node.rect().right() < right)
            .and_then(|node| node.accesskit_node().value())
            .unwrap_or_default()
    };
    assert_eq!(field(&harness), "settle");
    find(&mut harness);
    assert_eq!((field(&harness).as_str(), list(&harness)), ("", OF_SETTLE.map(str::to_owned).to_vec()));
    // An option of a search that is not there leaves them, and so does a space.
    choose(&mut harness, "Match case");
    type_search(&mut harness, " ");
    assert_eq!(list(&harness), OF_SETTLE);
    // The comment alone: a call is no text.
    type_search(&mut harness, "settle(x)");
    assert_eq!(list(&harness), ["main  1", "bench.settle(x)  7"]);
}

/// A letter typed then erased before the uses come: they still show.
#[test]
fn the_uses_come_after_a_text_typed_and_erased() {
    let mut harness = project();
    *harness.state().host.hold.borrow_mut() = Some("project.uses");
    find(&mut harness);
    bars::press(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    steps(&mut harness, 2);
    // The time stands still until the text is erased: it is not looked for yet.
    let now = harness.ctx.input(|input| input.time);
    harness.input_mut().time = Some(now);
    harness.input_mut().events.push(egui::Event::Text("a".to_owned()));
    steps(&mut harness, 1);
    for (sender, answer) in std::mem::take(&mut *harness.state().host.held.borrow_mut()) {
        let _ = sender.send(answer);
    }
    steps(&mut harness, 1);
    harness.key_press(Key::Backspace);
    steps(&mut harness, 2);
    harness.input_mut().time = None;
    steps(&mut harness, 20);
    assert!(searches(&harness).is_empty());
    assert_eq!(list(&harness), OF_SETTLE);
}

/// A file that does not read is not searched, and the list says so.
#[test]
fn a_file_that_does_not_read_is_missing_from_the_results() {
    let torn = "labcraft 1\n\nfn torn(volts: f64) -> (y: f64) {\n    y = (volts\n}\n";
    let mut harness = harness(fake_with(&[&METERS[..], &[("/p/torn.lcf", torn)]].concat()));
    type_search(&mut harness, "volts");
    assert!(says(&harness, "1 file does not read: its results are missing"));
    assert_eq!(list(&harness), [&OF_VOLTS[..], &["torn.lcf"]].concat());
}

/// On macOS, the key of `Search` shows it from the view `Text` too, where it writes nothing.
#[test]
fn cmd_shift_f_on_macos_searches_from_the_text() {
    let mut harness = harness_framed(fake_with(&METERS), Prefs::default(), None);
    harness.ctx.set_os(egui::os::OperatingSystem::Mac);
    show_function(&mut harness, "meter");
    run_in_palette(&mut harness, "view.set_view {\"function\": \"meter\", \"view\": \"text\"}");
    steps(&mut harness, 4);
    harness.get_by_label("Text of meter.lcf").click();
    steps(&mut harness, 2);
    harness.key_press_modifiers(Modifiers::SHIFT | Modifiers::MAC_CMD | Modifiers::COMMAND, Key::F);
    steps(&mut harness, 3);
    assert!(header(&harness, "Search").is_some());
    assert!(!harness.state().host.sent.borrow().iter().any(|(id, _)| id == "file.format" || id == "file.write"));
}
