//! Back and Forward (scenario 8 of `docs/acceptance-0.9.0.md`, #934). What is expected is written by hand from ide.md 3 and
//! notation 2.6.

use egui::PointerButton;
use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::constants::double_click;
use super::project_menu::{choose_entry, open_in_a_window, open_menu};
use super::*;

const CALLS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = helper(x)\n    b = core.mul(a, 2.0)\n    c = core.neg(b)\n    y = core.add(c, 1.0)\n}\n";
const VOLTS: &str = "labcraft 1\n\ntype Volts = f64[V]\n";

/// It has no input, so that it can run.
const READY: &str = "labcraft 1\n\nfn ready() -> (y: f64) {\n    y = 1.0\n}\n";

/// `main`, whose node `a` calls `helper`, shown.
fn calls() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/main.lcf", CALLS), ("/p/ready.lcf", READY), ("/p/Volts.lct", VOLTS)]));
    steps(&mut harness, 4);
    harness
}

fn shown(harness: &Harness<'_, State>) -> String {
    harness.state().host.snapshot().view.main.tab().map(|tab| tab.name().to_owned()).unwrap_or_default()
}

fn selected(harness: &Harness<'_, State>) -> Vec<String> {
    selection(harness).nodes
}

fn select(harness: &mut Harness<'_, State>, node: &str) {
    let (at, _) = canvas_element(harness, node);
    click_at(harness, at, Modifiers::NONE);
}

/// A double click on the call to `helper`.
fn open_helper(harness: &mut Harness<'_, State>) {
    let (at, _) = canvas_element(harness, "a, helper");
    double_click(harness, at);
    steps(harness, 4);
    assert_eq!(shown(harness), "helper");
}

fn back(harness: &mut Harness<'_, State>) -> String {
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    steps(harness, 5);
    shown(harness)
}

fn forward(harness: &mut Harness<'_, State>) -> String {
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    steps(harness, 5);
    shown(harness)
}

fn line_at(harness: &Harness<'_, State>, label: &str) -> egui::Pos2 {
    super::project_lines::line(harness, label).unwrap_or_else(|| panic!("no line {label}")).center()
}

/// Whether the arrow is live.
fn live(harness: &Harness<'_, State>, arrow: &str) -> bool {
    !with_role(harness, arrow, Role::Button).unwrap_or_else(|| panic!("no arrow {arrow}")).accesskit_node().is_disabled()
}

/// Scenario 8, item 1: the double click, the keys, the arrows of the bar and the menu `Go`; the node selected comes back, and the
/// canvas has the keyboard.
#[test]
fn back_and_forward_go_between_a_call_and_its_function() {
    let mut harness = calls();
    assert!(!live(&harness, "Back") && !live(&harness, "Forward"));
    open_helper(&mut harness);
    assert!(live(&harness, "Back") && !live(&harness, "Forward"));
    shot(&mut harness, "back-live");
    assert_eq!(back(&mut harness), "main");
    assert_eq!(selected(&harness), ["a"]);
    // Escape clears the selection of the canvas that has the keyboard.
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    assert!(selected(&harness).is_empty(), "the canvas has the keyboard");
    assert_eq!(forward(&mut harness), "helper");
    for (arrow, there) in [("Back", "main"), ("Forward", "helper")] {
        let at = with_role(&harness, arrow, Role::Button).unwrap().rect().center();
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
        assert_eq!(shown(&harness), there, "the arrow {arrow}");
    }
    for (entry, there) in [("Back", "main"), ("Forward", "helper")] {
        let go = menu_item(&harness, "Go").unwrap().rect().center();
        click_at(&mut harness, go, Modifiers::NONE);
        let at = menu_item(&harness, entry).unwrap().rect().center();
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
        assert_eq!(shown(&harness), there, "the entry {entry}");
    }
    // Nothing is written, and no step is made.
    assert!(history_labels(&harness).is_empty());
    assert_eq!(text_of(&harness, "/p/main.lcf"), CALLS);
}

/// With nowhere to go, the key says why.
#[test]
fn with_nowhere_to_go_the_key_says_why() {
    let mut harness = calls();
    assert_eq!(back(&mut harness), "main");
    assert!(harness.query_by_label("Back goes to where the last jump started: no jump led here").is_some());
    assert_eq!(forward(&mut harness), "main");
    assert!(harness.query_by_label("Forward goes to where Back left: nowhere now").is_some());
}

/// Each way to open a function that is a jump: Back goes to `main` after it.
#[test]
fn each_way_to_open_a_function_is_a_jump() {
    type Way = (&'static str, fn(&mut Harness<'_, State>), &'static str);
    let ways: [Way; 8] = [
        (
            "F12",
            |harness| {
                select(harness, "a, helper");
                harness.key_press(Key::F12);
            },
            "helper",
        ),
        (
            "a click in Problems",
            |harness| {
                let at = harness.query_all_by_label_contains("LC2001").next().unwrap().rect().center();
                click_at(harness, at, Modifiers::NONE);
            },
            "broken",
        ),
        (
            "a double click in Project",
            |harness| {
                let at = line_at(harness, "helper");
                double_click(harness, at);
            },
            "helper",
        ),
        (
            "Enter in Project",
            |harness| {
                let at = line_at(harness, "helper");
                click_at(harness, at, Modifiers::NONE);
                harness.key_press(Key::Enter);
            },
            "helper",
        ),
        (
            "Run in Project",
            |harness| {
                open_menu(harness, "ready");
                choose_entry(harness, "Run F5");
            },
            "ready",
        ),
        ("the palette", |harness| run_in_palette(harness, "view.show_function {\"function\": \"helper\"}"), "helper"),
        (
            "a type",
            |harness| {
                let at = line_at(harness, "type Volts");
                double_click(harness, at);
            },
            "Volts.lct",
        ),
        (
            "a new function",
            |harness| {
                let root = line_at(harness, "p");
                click_with(harness, root, PointerButton::Secondary, Modifiers::NONE);
                let item = harness.get_by_label("New function…").rect().center();
                click_at(harness, item, Modifiers::NONE);
                harness.input_mut().events.push(egui::Event::Text("fresh".to_owned()));
                steps(harness, 2);
                harness.key_press(Key::Enter);
                steps(harness, 3);
                // The app reads the files again by itself once they change (architecture 12).
                harness.state().host.session.borrow_mut().files_changed();
            },
            "fresh",
        ),
    ];
    for (way, go, there) in ways {
        let mut harness = calls();
        go(&mut harness);
        steps(&mut harness, 8);
        assert_eq!(shown(&harness), there, "{way}");
        assert_eq!(back(&mut harness), "main", "{way}");
        assert!(!live(&harness, "Back"), "{way}: one jump");
        assert_eq!(forward(&mut harness), there, "{way}");
    }
}

/// `Open in a window` on a line is a jump too: from that window, Back goes to the tab of the window of the project.
#[test]
fn open_in_a_window_is_a_jump() {
    let mut harness = calls();
    open_in_a_window(&mut harness, "helper");
    let view = harness.state().host.snapshot().view;
    assert!(view.is_detached("helper"));
    assert_eq!(view.jumps.back.last().map(|tab| tab.name()), Some("main"));
    assert!(live(&harness, "Back") && !live(&harness, "Forward"));
    assert_eq!(back(&mut harness), "main");
    assert!(!live(&harness, "Back") && live(&harness, "Forward"));
}

/// A click on the title of a tab and a node chosen in the function shown are no jumps; a single click in `Project` is one once
/// the user goes on from it.
#[test]
fn what_is_no_jump_adds_no_place() {
    let mut harness = calls();
    select(&mut harness, "b, core.mul");
    select(&mut harness, "a, helper");
    assert!(!live(&harness, "Back"));
    // Two single clicks, then Back: to `main`, not to the first of them.
    for name in ["helper", "broken  (1 error)"] {
        let at = line_at(&harness, name);
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
    }
    assert_eq!(shown(&harness), "broken");
    assert_eq!(back(&mut harness), "main");
    assert!(!live(&harness, "Back"));
    open_helper(&mut harness);
    let title = tab_centre(&harness, "main");
    click_at(&mut harness, title, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(shown(&harness), "main");
    assert!(!live(&harness, "Back"), "the only place is the tab shown");
}

/// Scenario 8, item 2: a tab closed, a function renamed, one deleted.
#[test]
fn back_opens_a_tab_closed_follows_a_rename_and_passes_over_what_is_gone() {
    let mut harness = calls();
    open_helper(&mut harness);
    select(&mut harness, "y, core.add");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"broken\"}");
    run_in_palette(&mut harness, "view.close_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "function.rename {\"file\": \"helper.lcf\", \"name\": \"adds\"}");
    steps(&mut harness, 4);
    assert_eq!(shown(&harness), "broken");
    assert_eq!(back(&mut harness), "adds");
    assert_eq!(selected(&harness), ["y"]);
    assert!(has_tab(&harness, "adds"));
    assert_eq!(forward(&mut harness), "broken");
    harness.state().host.send("file.delete", json!({ "path": "adds.lcf" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    assert_eq!(back(&mut harness), "main");
}

/// Alt and the arrows leave the selection as it is; Shift+Alt adds one level to it, and Ctrl+Shift+Alt every level.
#[test]
fn shift_alt_and_the_arrows_extend_the_selection() {
    let mut harness = calls();
    let press = |harness: &mut Harness<'_, State>, modifiers, key, from: &str| {
        select(harness, from);
        harness.key_press_modifiers(modifiers, key);
        steps(harness, 4);
        let mut found = selected(harness);
        found.sort();
        found.join(" ")
    };
    let level = Modifiers::ALT | Modifiers::SHIFT;
    let every = level | Modifiers::COMMAND;
    assert_eq!(press(&mut harness, Modifiers::ALT, Key::ArrowLeft, "c, core.neg"), "c");
    assert_eq!(press(&mut harness, Modifiers::ALT, Key::ArrowRight, "c, core.neg"), "c");
    assert_eq!(press(&mut harness, level, Key::ArrowLeft, "c, core.neg"), "b c");
    assert_eq!(press(&mut harness, every, Key::ArrowLeft, "c, core.neg"), "a b c");
    assert_eq!(press(&mut harness, level, Key::ArrowRight, "a, helper"), "a b");
    assert_eq!(press(&mut harness, every, Key::ArrowRight, "a, helper"), "a b c y");
}

/// The two buttons of the side of a mouse, over any part of the window.
#[test]
fn the_buttons_of_the_side_of_the_mouse_go_back_and_forward() {
    let mut harness = calls();
    open_helper(&mut harness);
    let at = harness.ctx.content_rect().center();
    click_with(&mut harness, at, PointerButton::Extra1, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(shown(&harness), "main");
    click_with(&mut harness, at, PointerButton::Extra2, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(shown(&harness), "helper");
}

/// Back brings the selection into view when none of it is seen, and leaves the view where it is otherwise.
#[test]
fn back_moves_the_diagram_only_when_the_selection_is_out_of_view() {
    let mut harness = calls();
    let (_, whole) = harness.state().ide.viewport("main").unwrap();
    open_helper(&mut harness);
    assert_eq!(back(&mut harness), "main");
    assert_eq!(harness.state().ide.viewport("main").unwrap().1, whole, "`a` is seen");
    // The wheel takes the drawing out of the window.
    let (at, _) = canvas_element(&harness, "a, helper");
    super::constants::wheel_at(&mut harness, at, -5000.0, Modifiers::NONE);
    steps(&mut harness, 12);
    let away = harness.state().ide.viewport("main").unwrap().1;
    assert!((away - whole).length() > 1000.0, "{away:?}");
    harness.key_press(Key::F12);
    steps(&mut harness, 6);
    assert_eq!(shown(&harness), "helper");
    assert_eq!(back(&mut harness), "main");
    let (at, picked) = canvas_element(&harness, "a, helper");
    let tab = harness.ctx.content_rect();
    assert!(picked && tab.shrink(100.0).contains(at), "{at:?}");
}

/// A field in place open when the user goes enters its text, as on a click elsewhere (notation 2.6), by the key and by the arrow.
#[test]
fn a_field_open_is_entered_before_the_user_goes() {
    for by_key in [true, false] {
        let mut harness = calls();
        open_helper(&mut harness);
        select(&mut harness, "y, core.add");
        run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
        select(&mut harness, "b, core.mul");
        harness.key_press(Key::F2);
        steps(&mut harness, 3);
        harness.input_mut().events.push(egui::Event::Text("double".to_owned()));
        steps(&mut harness, 1);
        if by_key {
            harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
        } else {
            let at = with_role(&harness, "Back", Role::Button).unwrap().rect().center();
            click_at(&mut harness, at, Modifiers::NONE);
        }
        steps(&mut harness, 6);
        assert_eq!(shown(&harness), "helper", "by key: {by_key}");
        let text = text_of(&harness, "/p/main.lcf");
        assert!(text.contains("    double = core.mul(a, 2.0)\n    c = core.neg(double)\n"), "by key: {by_key}: {text}");
    }
}

/// With nowhere to go, the field stays open and nothing is written: what is typed next goes on in it.
#[test]
fn with_nowhere_to_go_a_field_stays_open() {
    let mut harness = calls();
    select(&mut harness, "b, core.mul");
    harness.key_press(Key::F2);
    steps(&mut harness, 3);
    harness.input_mut().events.push(egui::Event::Text("dou".to_owned()));
    steps(&mut harness, 1);
    assert_eq!(back(&mut harness), "main");
    assert_eq!(text_of(&harness, "/p/main.lcf"), CALLS);
    harness.input_mut().events.push(egui::Event::Text("ble".to_owned()));
    steps(&mut harness, 1);
    harness.key_press(Key::Enter);
    steps(&mut harness, 6);
    assert!(text_of(&harness, "/p/main.lcf").contains("    double = core.mul(a, 2.0)\n"), "{}", text_of(&harness, "/p/main.lcf"));
}

/// From a field of a panel, the canvas of the function gone to takes the keyboard: Escape clears its selection.
#[test]
fn from_a_field_of_a_panel_the_canvas_takes_the_keyboard() {
    let mut harness = calls();
    open_helper(&mut harness);
    // `Palette` is the tab behind `Project` (ide.md 2).
    let tab = harness.query_all_by_label("Palette").map(|node| node.rect().center()).next().unwrap();
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 2);
    let search = |node: &egui_kittest::Node<'_>| node.accesskit_node().placeholder() == Some("Search a function");
    let field = harness.query_all_by_role(Role::TextInput).find(search).unwrap().rect().center();
    click_at(&mut harness, field, Modifiers::NONE);
    steps(&mut harness, 2);
    assert!(harness.ctx.egui_wants_keyboard_input());
    assert_eq!(back(&mut harness), "main");
    assert_eq!(selected(&harness), ["a"]);
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    assert!(selected(&harness).is_empty(), "the canvas has the keyboard");
}

/// A file that the project opens on is where the user starts; one asked for later is a jump.
#[test]
fn the_file_that_a_project_opens_on_is_no_jump() {
    let mut harness = calls();
    let state = harness.state_mut();
    state.ide.open_on(&state.host, "helper.lcf");
    steps(&mut harness, 4);
    assert_eq!(shown(&harness), "helper");
    assert!(!live(&harness, "Back"));
    let state = harness.state_mut();
    state.ide.show_file(&state.host, "Volts.lct");
    steps(&mut harness, 4);
    assert_eq!(shown(&harness), "Volts.lct");
    assert_eq!(back(&mut harness), "helper");
}

/// The keys act in the view `Text` too, and its text half typed is written.
#[test]
fn the_keys_act_in_the_view_text() {
    let mut harness = text_of_main();
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    harness.get_by_label("Text of main.lcf").click();
    steps(&mut harness, 2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    harness.input_mut().events.push(egui::Event::Text("// more".to_owned()));
    steps(&mut harness, 1);
    assert_eq!(back(&mut harness), "helper");
    steps(&mut harness, 10);
    assert!(text_of(&harness, "/p/main.lcf").ends_with("// more"), "{}", text_of(&harness, "/p/main.lcf"));
}

/// What an agent shows is no jump; `Show` of its notice is not tried here.
#[test]
fn what_an_agent_shows_is_no_jump() {
    let mut harness = calls();
    let agent = labcraft_engine::Author::Agent("claude".to_owned());
    harness.state().host.session.borrow_mut().execute_as(&agent, "view.show_function", &json!({ "function": "helper" })).unwrap();
    steps(&mut harness, 4);
    assert_eq!(shown(&harness), "helper");
    assert!(!live(&harness, "Back"));
}

/// Where the top bar has no room, the arrows leave before undo and redo; the menu `Go` has them still.
#[test]
fn the_arrows_leave_the_bar_before_undo_and_redo() {
    let mut harness = calls();
    let has = |harness: &Harness<'_, State>, name: &str| with_role(harness, name, Role::Button).is_some();
    let mut alone = false;
    for width in (440..=1280).rev().step_by(20) {
        harness.set_size(egui::vec2(width as f32, 700.0));
        steps(&mut harness, 4);
        let (arrows, undo) = (has(&harness, "Back"), has(&harness, "Nothing to undo"));
        assert_eq!(arrows, has(&harness, "Forward"), "{width}");
        assert!(undo || !arrows, "{width}: undo left before the arrows");
        alone |= undo && !arrows;
        if arrows {
            // They stand after redo and before the search, over nothing.
            let rect = |name: &str| with_role(&harness, name, Role::Button).unwrap().rect();
            let row = [rect("Nothing to redo"), rect("Back"), rect("Forward"), rect("Search or run a command")];
            assert!(row.windows(2).all(|pair| pair[0].right() <= pair[1].left()), "{width}: {row:?}");
        }
    }
    assert!(alone, "at some width, undo is there and the arrows are not");
    let go = menu_item(&harness, "Go").unwrap().rect().center();
    click_at(&mut harness, go, Modifiers::NONE);
    assert!(menu_item(&harness, "Back").is_some());
}

/// Scenario 8, item 2: a function in a window of its own. A jump from it goes back to it, its window in front; closed since, its
/// function opens in the window of the project.
#[cfg(feature = "native-windows")]
#[test]
fn back_brings_the_window_that_the_jump_came_from() {
    use super::detached::{ASKED, CHILDREN, FOCUSED, focus, open_windows};
    CHILDREN.take();
    FOCUSED.take();
    let other = CALLS.replace("fn main(", "fn other(");
    let mut harness = harness(fake_with(&[("/p/main.lcf", CALLS), ("/p/other.lcf", &other)]));
    open_windows(&harness.ctx);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"other\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"other\"}");
    harness.state().host.session.borrow_mut().execute("view.select", &json!({ "function": "other", "nodes": ["a"] })).unwrap();
    focus(&mut harness, Some("other"));
    steps(&mut harness, 4);
    let key = |harness: &mut Harness<'_, State>, window: Option<&str>, key: Key| {
        let events = [true, false].map(|pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: if key == Key::F12 { Modifiers::NONE } else { Modifiers::ALT },
        });
        match window {
            Some(window) => CHILDREN.with_borrow_mut(|children| children.get_mut(window).unwrap().events.extend(events)),
            None => harness.input_mut().events.extend(events),
        }
        steps(harness, 6);
    };
    key(&mut harness, Some("other"), Key::F12);
    assert_eq!(shown(&harness), "helper");
    focus(&mut harness, None);
    ASKED.take();
    let window = CHILDREN.with_borrow(|children| children["other"].id).unwrap();
    let mut asked = Vec::new();
    harness.input_mut().events.extend([true, false].map(|pressed| egui::Event::Key {
        key: Key::ArrowLeft,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    }));
    for _ in 0..6 {
        steps(&mut harness, 1);
        asked.extend(ASKED.take());
        asked.extend(harness.output().viewport_output.iter().flat_map(|(id, output)| output.commands.iter().map(|command| (*id, command.clone()))));
    }
    assert_eq!(shown(&harness), "helper", "the tab of the project stays");
    assert!(
        asked.iter().any(|(id, command)| *id == window && *command == egui::ViewportCommand::Focus),
        "the window of `other` comes to the front: {asked:?}"
    );
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.detached[0].selection.nodes, ["a"]);
    // From the window, Forward goes to the tab, then the window closes.
    focus(&mut harness, Some("other"));
    key(&mut harness, Some("other"), Key::ArrowRight);
    assert_eq!(shown(&harness), "helper");
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "other" })).unwrap();
    steps(&mut harness, 4);
    focus(&mut harness, None);
    key(&mut harness, None, Key::ArrowLeft);
    assert_eq!(shown(&harness), "other");
    assert_eq!(selected(&harness), ["a"]);
}
