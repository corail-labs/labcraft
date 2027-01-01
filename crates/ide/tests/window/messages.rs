//! What LabCraft says to the user (ide.md 2, "The messages"; 4 for `Problems`): a message that passes is in the middle of the
//! status bar, a problem that lasts is a line of `Problems`, and the canvas never moves for either. What is expected is
//! written by hand from ide.md 2 and 4. A step of the harness is 0.25 s: 32 of them are the 8 s of a message.

use egui::accesskit::{Live, Role};
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::areas::Area;
use labcraft_ide::{Lasting, Notice, Pane};

use super::*;

/// The steps of the harness in the time of a message, and a few more.
const ITS_TIME: usize = 32 + 4;

/// Where the canvas of the function shown is.
fn canvas(harness: &mut Harness<'_, State>) -> egui::Rect {
    let function = harness.state().host.snapshot().view.main.function.clone().unwrap();
    harness.state_mut().ide.shown_canvas(&function).unwrap().1.unwrap()
}

/// What the middle of the status bar shows, by its element: a hidden one has no size.
pub(super) fn shown_in_bar(harness: &Harness<'_, State>, text: &str) -> Option<egui::Rect> {
    let bottom = harness.ctx.content_rect().bottom();
    harness.query_all_by_label(text).map(|node| node.rect()).find(|rect| in_bar(*rect, bottom))
}

/// Whether an element at `rect` shows in the status bar of a window whose bottom is at `bottom`.
pub(super) fn in_bar(rect: egui::Rect, bottom: f32) -> bool {
    rect.width() > 0.0 && rect.center().y > bottom - 32.0
}

/// The text of an element: AccessKit keeps that of a label in its value.
pub(super) fn said_by(node: &egui_kittest::Node<'_>) -> Option<String> {
    let node = node.accesskit_node();
    if node.role() == Role::Label { node.value() } else { node.label() }
}

/// What the middle of the bar tells the readers of the screen, hidden or not.
pub(super) fn announced(harness: &Harness<'_, State>) -> Vec<String> {
    let live = harness.query_all(By::new().predicate(|node| node.live() == Live::Polite));
    live.filter_map(|node| said_by(&node)).collect()
}

/// A command that the session refuses, and the message.
fn refuse(harness: &mut Harness<'_, State>) -> &'static str {
    let unknown = "node.add: unknown function `core.nope`";
    harness.state_mut().ide.say(Said::message(unknown.to_owned()));
    steps(harness, 1);
    unknown
}

pub(super) fn undo(harness: &mut Harness<'_, State>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(harness, 2);
    written(harness);
}

/// The watcher of the folder saw the files of a step: a new check, after which the window asks for the last step.
pub(super) fn written(harness: &mut Harness<'_, State>) {
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 3);
}

fn add_abs(harness: &mut Harness<'_, State>) {
    run_in_palette(harness, "node.add {\"file\": \"main.lcf\", \"call\": \"core.abs\"}");
    written(harness);
}

/// #930: the refusal of the session is said in the bar, the canvas stays where it is before, during and after, and the message
/// goes by itself, with no key and no pointer.
#[test]
fn a_refusal_is_said_in_the_status_bar_and_the_canvas_never_moves() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let before = canvas(&mut harness);
        run_in_palette(&mut harness, "node.add {\"file\": \"main.lcf\", \"call\": \"core.nope\"}");
        let said = announced(&harness).into_iter().find(|text| text.contains("core.nope")).expect("the refusal is announced");
        assert!(shown_in_bar(&harness, &said).is_some(), "in the status bar: {said}");
        assert_eq!(canvas(&mut harness), before, "during");
        shot(&mut harness, &format!("message-refusal-{theme}"));
        steps(&mut harness, ITS_TIME);
        assert!(shown_in_bar(&harness, &said).is_none() && !announced(&harness).contains(&said), "its time is up");
        assert_eq!(canvas(&mut harness), before, "after");
    }
}

/// The middle shows one thing at a time: the message, then the gestures under the pointer, then the last step. The last step
/// stays for the readers of the screen while it is hidden, so that they do not say it again; the gestures are not announced.
#[test]
fn the_middle_shows_the_message_then_the_gestures_then_the_last_step() {
    let mut harness = harness(fake());
    add_abs(&mut harness);
    let last = format!("{} · user", history_labels(&harness)[0]);
    assert!(shown_in_bar(&harness, &last).is_some(), "`{last}` alone");
    assert_eq!(announced(&harness), [last.as_str()]);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    hover(&mut harness, on_a, Modifiers::NONE);
    let gestures = |harness: &Harness<'_, State>| harness.query_by_label_contains("click: select").is_some();
    assert!(gestures(&harness) && shown_in_bar(&harness, &last).is_none(), "the gestures in its place");
    assert_eq!(announced(&harness), [last.as_str()], "not the gestures");
    let said = refuse(&mut harness);
    assert!(shown_in_bar(&harness, said).is_some() && !gestures(&harness), "the message in the place of the gestures");
    assert_eq!(announced(&harness).len(), 2, "the message and the last step");
    steps(&mut harness, ITS_TIME);
    assert!(gestures(&harness) && shown_in_bar(&harness, said).is_none());
}

/// A gesture done, or undone, takes the refusal away at once; the pointer over it keeps it.
#[test]
fn a_gesture_done_takes_the_refusal_away_and_the_pointer_keeps_it() {
    let mut harness = harness(fake());
    let said = refuse(&mut harness);
    add_abs(&mut harness);
    assert!(shown_in_bar(&harness, said).is_none(), "a gesture done");
    refuse(&mut harness);
    undo(&mut harness);
    assert!(shown_in_bar(&harness, said).is_none(), "a gesture undone");
    refuse(&mut harness);
    let on = shown_in_bar(&harness, said).unwrap().center();
    hover(&mut harness, on, Modifiers::NONE);
    steps(&mut harness, ITS_TIME);
    assert!(shown_in_bar(&harness, said).is_some(), "under the pointer");
    hover(&mut harness, egui::pos2(640.0, 300.0), Modifiers::NONE);
    steps(&mut harness, ITS_TIME);
    assert!(shown_in_bar(&harness, said).is_none(), "once it left");
}

/// What the window says of the history: the last step in the middle of the bar, the name of the button `Undo`, and the message
/// of an undo.
fn told(harness: &Harness<'_, State>) -> (Vec<String>, String, Option<String>) {
    let (undone, last) = announced(harness).into_iter().partition::<Vec<_>, _>(|text| text.starts_with("Undone"));
    let buttons = harness.query_all_by_role(Role::Button).filter_map(|node| said_by(&node));
    let button = buttons.into_iter().find(|name| name.starts_with("Undo: ") || name == "Nothing to undo").expect("the button Undo");
    (last, button, undone.into_iter().next())
}

/// What [`told`] gives: the last step, the hover of `Undo`, the message.
fn says(last: &str, button: &str, undone: &str) -> (Vec<String>, String, Option<String>) {
    let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    (some(last).into_iter().collect(), button.to_owned(), some(undone))
}

fn redo(harness: &mut Harness<'_, State>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    steps(harness, 2);
    written(harness);
}

/// #1022: after an undo, the last step of the bar and the hover of `Undo` name the step that the next one undoes, and a message
/// says what was undone. The labels are those of the two steps, `node.add` and `node.delete`.
#[test]
fn an_undo_names_the_step_undone_and_the_bar_the_one_before() {
    let mut harness = harness(fake());
    add_abs(&mut harness);
    run_in_palette(&mut harness, "node.delete {\"file\": \"main.lcf\", \"nodes\": [\"a\"]}");
    written(&mut harness);
    assert_eq!(told(&harness), says("Delete nodes · user", "Undo: Delete nodes", ""), "the two steps");
    undo(&mut harness);
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", "Undone: Delete nodes · user"), "the first undo");
    assert!(shown_in_bar(&harness, "Undone: Delete nodes · user").is_some());
    shot(&mut harness, "message-undone");
    undo(&mut harness);
    assert_eq!(told(&harness), says("", "Nothing to undo", "Undone: Add node · user"), "the second undo");
    redo(&mut harness);
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", ""), "a redo");
}

/// Ctrl+Z then Ctrl+Y before the session answers the first: the step is done again, and nothing says that it was undone.
#[test]
fn a_step_done_again_at_once_is_not_said_undone() {
    let mut harness = harness(fake());
    add_abs(&mut harness);
    add_abs(&mut harness);
    undo(&mut harness);
    let before = says("Add node · user", "Undo: Add node", "Undone: Add node · user");
    assert_eq!(told(&harness), before);
    for (id, key) in [("history.undo", Key::Z), ("history.redo", Key::Y)] {
        *harness.state().host.hold.borrow_mut() = Some(id);
        harness.key_press_modifiers(Modifiers::COMMAND, key);
        steps(&mut harness, 1);
    }
    assert_eq!(harness.state().host.held.borrow().len(), 2, "both wait for their answer");
    harness.state().host.release();
    steps(&mut harness, 2);
    written(&mut harness);
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", ""));
}

/// An undo made by an agent says nothing in the window, and the bar follows it; one of a step of an agent, made in the
/// window, says whose the step was.
#[test]
fn an_undo_of_an_agent_has_no_message_and_one_of_its_step_names_it() {
    let mut harness = harness(fake());
    let agent = labcraft_engine::Author::Agent("claude".to_owned());
    let by_agent = |harness: &mut Harness<'_, State>, id: &str, params: Value| {
        harness.state().host.session.borrow_mut().execute_as(&agent, id, &params).unwrap();
        written(harness);
    };
    add_abs(&mut harness);
    let add = json!({ "file": "main.lcf", "call": "core.not" });
    by_agent(&mut harness, "node.add", add.clone());
    assert_eq!(told(&harness), says("Add node · claude", "Undo: Add node", ""));
    by_agent(&mut harness, "history.undo", json!({}));
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", ""));
    by_agent(&mut harness, "node.add", add);
    undo(&mut harness);
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", "Undone: Add node · claude"));
}

/// Several undos that the window reads at once: it asks for more steps until it finds the last one done, and names none
/// meanwhile. One step more, and it asks for few again.
#[test]
fn the_last_step_done_is_found_far_down_the_history() {
    let mut harness = harness(fake());
    let execute = |harness: &Harness<'_, State>, id: &str, params: Value| {
        harness.state().host.session.borrow_mut().execute(id, &params).unwrap();
    };
    execute(&harness, "constant.add", json!({ "file": "main.lcf", "value": "1.0" }));
    written(&mut harness);
    let first = told(&harness);
    assert_ne!(first, says("Add node · user", "Undo: Add node", ""), "a label of its own");
    for _ in 0..9 {
        execute(&harness, "node.add", json!({ "file": "main.lcf", "call": "core.abs" }));
    }
    written(&mut harness);
    assert_eq!(told(&harness), says("Add node · user", "Undo: Add node", ""));
    for _ in 0..9 {
        execute(&harness, "history.undo", json!({}));
    }
    // A session slow to answer: each answer is read on its own.
    *harness.state().host.hold.borrow_mut() = Some("history.list");
    written(&mut harness);
    harness.state().host.release();
    steps(&mut harness, 1);
    assert_eq!(told(&harness), says("", "Undo: the last step", ""), "not found yet");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 6);
    assert_eq!(told(&harness), first, "the tenth of the list");
    execute(&harness, "node.add", json!({ "file": "main.lcf", "call": "core.abs" }));
    written(&mut harness);
    execute(&harness, "node.add", json!({ "file": "main.lcf", "call": "core.abs" }));
    written(&mut harness);
    let sent = harness.state().host.sent.borrow();
    let last = sent.iter().rev().find(|(id, _)| id == "history.list").map(|(_, params)| params.clone());
    assert_eq!(last, Some(json!({ "limit": 2 })), "not the whole history after each edit");
}

/// Everything undone, no step is looked for: the window asks for few steps, however many were undone.
#[test]
fn with_nothing_left_to_undo_the_window_asks_for_few_steps() {
    let mut harness = harness(fake());
    for _ in 0..4 {
        add_abs(&mut harness);
    }
    for _ in 0..4 {
        undo(&mut harness);
    }
    assert_eq!(told(&harness).1, "Nothing to undo");
    written(&mut harness);
    let sent = harness.state().host.sent.borrow();
    let last = sent.iter().rev().find(|(id, _)| id == "history.list").map(|(_, params)| params.clone());
    assert_eq!(last, Some(json!({ "limit": 2 })));
}

/// A run of `answer`, which has no input, that ends as `report` says.
fn run_ends(harness: &mut Harness<'_, State>, report: Value) {
    let host = &harness.state().host;
    *host.scripted.borrow_mut() = [report].into_iter().collect();
    harness.key_press(Key::F5);
    steps(harness, 6);
}

/// A run that failed is said until the user is there to see it, whatever panel is shown: a click shows `Run`, even with the
/// area at the bottom folded. A run that was aborted, or that ended well with `Run` in front, says nothing there.
#[test]
fn a_run_that_failed_is_said_and_a_click_shows_run() {
    let report =
        |status: &str, key: &str, why: Value| json!({ "status": status, "run": "r1", "function": "answer", "clock": { "real_ms": 12.0 }, key: why });
    let ends = [
        (report("error", "error", json!({ "message": "no answer" })), "Run answer: Ended with an error in 12 ms: no answer"),
        (report("fault", "fault", json!({ "code": "LC5001", "message": "too deep" })), "Run answer: Fault in 12 ms: LC5001 too deep"),
        (
            report(
                "refused",
                "check",
                json!({ "diagnostics": [{ "severity": "error", "function": "answer", "code": "LC2001", "message": "unknown" }] }),
            ),
            "Run answer: Not run: unknown (LC2001)",
        ),
    ];
    for (report, said) in ends {
        let mut harness = bench_harness(false, "light");
        run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"problems\", \"on\": false}");
        steps(&mut harness, 3);
        let before = canvas(&mut harness);
        run_ends(&mut harness, report);
        assert!(shown_in_bar(&harness, said).is_some(), "no `{said}`: {:?}", announced(&harness));
        assert_eq!(canvas(&mut harness), before);
        steps(&mut harness, 2 * ITS_TIME);
        let at = shown_in_bar(&harness, said).expect("the user did nothing since").center();
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 3);
        assert!(shown_in_bar(&harness, said).is_none(), "seen");
        let why = said.trim_start_matches("Run answer: ");
        assert!(harness.query_by_label_contains(why).is_some(), "the panel Run is shown");
    }
    for status in ["ok", "aborted"] {
        let mut harness = bench_harness(false, "light");
        run_ends(&mut harness, report(status, "outputs", json!([])));
        assert!(!announced(&harness).iter().any(|text| text.starts_with("Run answer")), "{status}: {:?}", announced(&harness));
    }
}

/// The end of a run that went well, and what the status bar says of it.
fn ends_well() -> (Value, &'static str) {
    (
        json!({ "status": "ok", "run": "r1", "function": "answer", "clock": { "real_ms": 9.0 }, "outputs": [{ "name": "y", "value": 3.5 }] }),
        "Run answer: Ended in 9 ms",
    )
}

/// Whether the area at the bottom is open, with `view` in front.
pub(super) fn in_front(harness: &Harness<'_, State>, view: &Pane) -> bool {
    !folded(harness).contains(&Area::Bottom) && zones(harness).zone(Area::Bottom).active.as_ref() == Some(view)
}

/// ide.md 4: `Run` comes in front of `Problems` when the user starts a run, which says there how it ended, and the canvas
/// does not move.
#[test]
fn a_run_of_the_user_brings_the_panel_run_forward() {
    let (report, said) = ends_well();
    let mut harness = bench_harness(false, "light");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"problems\", \"on\": true}");
    steps(&mut harness, 3);
    assert!(in_front(&harness, &Pane::Problems));
    let before = canvas(&mut harness);
    run_ends(&mut harness, report);
    assert!(in_front(&harness, &Pane::Run));
    assert!(harness.query_by_label_contains("Ended in 9 ms\ny = 3.5").is_some(), "the panel says it, with the outputs");
    assert!(shown_in_bar(&harness, said).is_none(), "said once");
    assert_eq!(canvas(&mut harness), before);
    // The keys are still those of the canvas: F5 runs again.
    run_ends(&mut harness, ends_well().0);
    let sent = harness.state().host.sent.borrow();
    assert_eq!(sent.iter().filter(|(id, _)| id == "run.start").count(), 2);
}

/// With the area folded, it stays so, and the status bar says how the run ended until the user is there to see it; a click
/// shows the panel.
#[test]
fn with_the_area_folded_the_status_bar_says_how_the_run_ended() {
    let (report, said) = ends_well();
    let mut harness = bench_harness(false, "light");
    run_in_palette(&mut harness, "view.toggle_area {\"area\": \"bottom\"}");
    steps(&mut harness, 3);
    assert!(!in_front(&harness, &Pane::Run) && !in_front(&harness, &Pane::Problems), "folded");
    let before = canvas(&mut harness);
    run_ends(&mut harness, report);
    assert!(!in_front(&harness, &Pane::Run), "still folded");
    assert_eq!(canvas(&mut harness), before);
    shot(&mut harness, "run-folded");
    steps(&mut harness, 2 * ITS_TIME);
    let at = shown_in_bar(&harness, said).expect("the user did nothing since").center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    assert!(in_front(&harness, &Pane::Run) && shown_in_bar(&harness, said).is_none(), "seen");
}

/// `Console`, which a run leaves in front, does not show its end, nor does `Run` once the user
/// has gone to another function: the status bar says it.
#[test]
fn an_end_that_the_panel_does_not_show_is_said_in_the_status_bar() {
    let (report, said) = ends_well();
    let mut harness = bench_harness(false, "light");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\", \"on\": true}");
    steps(&mut harness, 3);
    click_role(&mut harness, "Console", egui::accesskit::Role::Tab);
    run_ends(&mut harness, report);
    assert!(harness.query_by_label_contains("This run wrote no line").is_some(), "`Console` is still in front");
    assert!(in_front(&harness, &Pane::Console));
    let at = shown_in_bar(&harness, said).expect("the panel does not say it").center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains("Ended in 9 ms\ny = 3.5").is_some(), "a click shows it");

    let mut harness = bench_harness(false, "light");
    let going = json!({ "status": "running", "run": "r1", "function": "answer" });
    *harness.state().host.scripted.borrow_mut() = std::iter::repeat_n(going, 30).chain([ends_well().0]).collect();
    harness.key_press(Key::F5);
    steps(&mut harness, 1);
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    assert!(!harness.state().host.scripted.borrow().is_empty(), "the run goes on");
    for _ in 0..100 {
        steps(&mut harness, 1);
        if harness.state().host.scripted.borrow().is_empty() {
            break;
        }
    }
    steps(&mut harness, 6);
    assert!(in_front(&harness, &Pane::Run));
    let at = shown_in_bar(&harness, said).unwrap_or_else(|| panic!("the panel is on `main`: {:?}", announced(&harness))).center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("answer"), "a click goes to its function");
    assert!(harness.query_by_label_contains("Ended in 9 ms\ny = 3.5").is_some());
}

/// ide.md 2 and 4: a run that ends well and lost an error (spec 7.5) says so in the panel `Run`, a line for each node, and in the status bar though
/// the user sees that panel; a click on either selects the node. The run is that of the engine: `12 V` is no number (spec A.2).
#[test]
fn an_error_that_a_run_lost_is_said_and_a_click_goes_to_its_node() {
    let read = "labcraft 1\n\nuse core\nuse string\n\n/// Reads a voltage written with its unit, which `string.to_f64` refuses.\nfn read() -> (double: f64) {\n    volts, _ = string.to_f64(\"12 V\")\n    double = core.mul(volts, 2.0)\n}\n";
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&[("/p/read.lcf", read)]), simulated(prefs_with("appearance.theme", json!(theme))));
        run_in_palette(&mut harness, "view.show_function {\"function\": \"read\"}");
        steps(&mut harness, 4);
        harness.key_press(Key::F5);
        steps(&mut harness, 12);
        assert!(in_front(&harness, &Pane::Run));
        let lost = "volts lost an error: string.parse: ";
        let labels = |harness: &Harness<'_, State>| -> Vec<(String, egui::Rect)> {
            harness.query_all(By::new()).filter_map(|node| Some((said_by(&node)?, node.rect()))).collect()
        };
        let found = labels(&harness);
        let line = found.iter().find(|(text, _)| text.starts_with(lost)).unwrap_or_else(|| panic!("no line in `Run`: {found:?}")).1;
        let bottom = harness.ctx.content_rect().bottom();
        let bar = found.iter().find(|(text, rect)| text.starts_with("Run read: Ended") && text.contains(lost) && in_bar(*rect, bottom));
        let bar = bar.unwrap_or_else(|| panic!("nothing in the status bar: {found:?}")).1;
        shot(&mut harness, &format!("lost-error-{theme}"));
        let goes_to_the_node = |harness: &mut Harness<'_, State>, at: egui::Pos2| {
            run_in_palette(harness, "view.select {\"function\": \"read\"}");
            steps(harness, 2);
            assert!(selection(harness).nodes.is_empty());
            click_at(harness, at, Modifiers::NONE);
            steps(harness, 6);
            assert_eq!(selection(harness).nodes, ["volts"], "{at:?}");
        };
        // The message first: its time starts at the first key.
        goes_to_the_node(&mut harness, bar.center());
        assert!(!labels(&harness).iter().any(|(text, _)| text.starts_with("Run read: Ended")), "the message goes once it is clicked");
        goes_to_the_node(&mut harness, line.left_center() + egui::vec2(8.0, 0.0));
    }
}

/// ide.md 4: a call without a name is said by what it calls, a node of another function after that function, and a click goes to each. Then `Run`,
/// greyed by an error of the program (section 3), says it on a line of its own above the errors that the run before lost.
#[test]
fn an_error_lost_without_a_name_or_in_another_function_says_where() {
    let half = "labcraft 1\n\nuse core\nuse string\n\nfn half(text: string) -> (y: f64) {\n    volts, _ = string.to_f64(text)\n    y = core.div(volts, 2.0)\n}\n";
    let gives = "labcraft 1\n\nuse errors\n\nfn gives() -> (err: error) {\n    err = errors.make(message: \"late\", category: io.timeout)\n}\n";
    // In canonical order (spec 5.2), without which no node is named by its line: the two calls without a name are on the lines 7 and 8.
    let twins = "labcraft 1\n\nuse core\nuse string\n\nfn twins() -> (y: f64) {\n    _, _ = string.to_f64(\"z\")\n    gives()\n    a = half(\"x\")\n    volts, _ = string.to_f64(\"x\")\n    y = core.add(a, volts)\n}\n";
    let files = [("/p/gives.lcf", gives), ("/p/half.lcf", half), ("/p/twins.lcf", twins)];
    let mut harness = harness_with(fake_with(&files), simulated(Prefs::default()));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"twins\"}");
    steps(&mut harness, 4);
    harness.key_press(Key::F5);
    steps(&mut harness, 12);
    let labels = |harness: &Harness<'_, State>| -> Vec<(String, egui::Rect)> {
        harness.query_all(By::new()).filter_map(|node| Some((said_by(&node)?, node.rect()))).collect()
    };
    let line = |harness: &Harness<'_, State>, start: &str| {
        let found = labels(harness);
        found.iter().find(|(text, _)| text.starts_with(start)).unwrap_or_else(|| panic!("no `{start}`: {found:?}")).1.left_center()
    };
    shot(&mut harness, "lost-errors-where");
    let bar = labels(&harness).into_iter().find(|(text, _)| text.starts_with("Run twins: Ended")).map(|(text, _)| text);
    let bar = bar.expect("nothing in the status bar");
    assert!(bar.contains(", but string.to_f64 lost an error: string.parse: ") && bar.ends_with(", and 3 others were lost"), "{bar}");
    // Its own `volts` is said without a function: the fourth line, below what the panel shows.
    line(&harness, "volts lost an error: string.parse: ");
    let rows = [
        ("string.to_f64 lost an error: string.parse: ", "twins", "@7"),
        ("gives lost an error: io.timeout: late", "twins", "@8"),
        ("half › volts lost an error: string.parse: ", "half", "volts"),
    ];
    for (said, function, node) in rows {
        let at = line(&harness, said) + egui::vec2(8.0, 0.0);
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 8);
        assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some(function), "{said}");
        assert_eq!(selection(&harness).nodes, [node], "{said}");
    }
    run_in_palette(&mut harness, "view.show_function {\"function\": \"twins\"}");
    let text = twins.replace("core.add(a, volts)", "core.add(a)");
    harness.state().host.session.borrow_mut().execute("file.write", &json!({ "path": "twins.lcf", "text": text })).unwrap();
    written(&mut harness);
    steps(&mut harness, 4);
    harness.key_press(Key::F5);
    steps(&mut harness, 8);
    click_role(&mut harness, "Run", Role::Tab);
    let not_run = line(&harness, "Not run: the required input `b` of `core.add` is not wired").y;
    let last_run = line(&harness, "Last run: Ended").y;
    let lost = line(&harness, "half › volts lost an error: ").y;
    assert!(not_run < last_run && last_run < lost, "{not_run} {last_run} {lost}");
}

/// A call without a name that lost an error comes into view from its line in `Run`. It is selected too, but not in a file that canonical form
/// would reorder, where no node is named by its line (commands.md 9.2).
#[test]
fn a_call_without_a_name_that_lost_an_error_comes_into_view() {
    let gives = "labcraft 1\n\nuse errors\n\nfn gives(x: f64) -> (err: error) {\n    err = errors.make(message: \"late\", category: io.timeout)\n}\n";
    let chain: String = (1..60).map(|n| format!("    n{n} = core.add(n{}, 1.0)\n", n - 1)).collect();
    // 5 lines before `n0`, then 60 of `n`: the call without a name, which comes first in canonical order (spec 5.2), is on the line 66 or 67.
    let (call, y) = ("    gives(n59)\n", "    y = core.add(n59, 1.0)\n");
    for (last, label, selected) in [(format!("{call}{y}"), "@66, ", Some("@66")), (format!("{y}{call}"), "@67, ", None)] {
        let long = format!("labcraft 1\n\nuse core\n\nfn long() -> (y: f64) {{\n    n0 = core.add(1.0, 1.0)\n{chain}{last}}}\n");
        let mut harness = harness_with(fake_with(&[("/p/gives.lcf", gives), ("/p/long.lcf", long.as_str())]), simulated(Prefs::default()));
        run_in_palette(&mut harness, "view.show_function {\"function\": \"long\"}");
        steps(&mut harness, 4);
        bars::press(&mut harness, Modifiers::COMMAND, Key::Num1);
        steps(&mut harness, 4);
        harness.key_press(Key::F5);
        steps(&mut harness, 12);
        let in_view = |harness: &Harness<'_, State>| {
            let left = header(harness, "Project").expect("the tree").rect().right();
            let right = header(harness, "Inspector").expect("the inspector").rect().left();
            let mut nodes = harness.query_all_by_label_contains(label).filter(|node| node.accesskit_node().role() == Role::ListBoxOption);
            nodes.any(|node| (left..right).contains(&node.rect().center().x))
        };
        assert!(!in_view(&harness), "{label}");
        let line =
            harness.query_all(By::new()).find(|node| said_by(node).is_some_and(|text| text.starts_with("gives lost an error: io.timeout: late")));
        let at = line.expect("no line in `Run`").rect().left_center() + egui::vec2(8.0, 0.0);
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 8);
        assert_eq!(selection(&harness).nodes, Vec::from_iter(selected), "{label}");
        assert!(in_view(&harness), "{label}");
    }
}

/// A run that an agent starts in the session changes nothing in front of the user.
#[test]
fn a_run_of_an_agent_leaves_the_panels_as_they_are() {
    let mut harness = bench_harness(false, "light");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"problems\", \"on\": true}");
    steps(&mut harness, 3);
    harness.state().host.session.borrow_mut().execute("run.start", &json!({ "function": "answer" })).unwrap();
    steps(&mut harness, 6);
    assert!(in_front(&harness, &Pane::Problems));
    assert!(!announced(&harness).iter().any(|text| text.starts_with("Run answer")), "{:?}", announced(&harness));
}

pub(super) fn settings_unread() -> Notice {
    Notice::open_file(kit_i18n::says!("settings.toml cannot be read: line 3"), PathBuf::from("/config/settings.toml"))
}

/// Whether the icon of `Problems` says `said`: its count is in its name.
fn badge(harness: &Harness<'_, State>, said: &str) -> bool {
    with_role(harness, said, Role::Button).is_some()
}

/// A problem of LabCraft that lasts is the first line of `Problems`, whatever its filters, and in its count and its badge;
/// `Open the file` asks the app for its file; solved, it is gone.
#[test]
fn a_problem_that_lasts_is_the_first_line_of_problems_until_it_is_solved() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        let before = canvas(&mut harness);
        harness.state_mut().ide.set_lasting(Lasting::Settings, Some(settings_unread()));
        harness.state().host.notices.borrow_mut().push(kit_i18n::says!("the folder cannot be watched").into());
        steps(&mut harness, 3);
        assert_eq!(canvas(&mut harness), before);
        assert!(badge(&harness, "Problems, 1 error, 2 LabCraft problems"));
        assert!(harness.query_by_label("1 error, 0 warnings, 2 LabCraft problems").is_some(), "the header");
        let top = |harness: &Harness<'_, State>, text: &str| harness.query_by_label_contains(text).map(|node| node.rect().top());
        let (line, error) = (top(&harness, "cannot be read"), top(&harness, "LC2001"));
        assert!(line.is_some() && line < error, "{line:?} above {error:?}");
        shot(&mut harness, &format!("problems-labcraft-{theme}"));
        for filter in ["Errors only", "Function shown only"] {
            harness.get_by_label(filter).click();
            steps(&mut harness, 3);
        }
        assert!(top(&harness, "LC2001").is_none(), "`main` has no error");
        assert!(top(&harness, "cannot be read").is_some() && top(&harness, "cannot be watched").is_some(), "no filter hides them");
        harness.get_by_label("Open the file").click();
        steps(&mut harness, 2);
        let outward = &harness.state().outward;
        assert!(matches!(outward.as_slice(), [Outward::OpenFile(path)] if path == std::path::Path::new("/config/settings.toml")), "{outward:?}");
        harness.state_mut().ide.set_lasting(Lasting::Settings, None);
        harness.state().host.notices.borrow_mut().clear();
        steps(&mut harness, 3);
        assert!(top(&harness, "cannot be read").is_none() && badge(&harness, "Problems, 1 error"));
    }
}

/// Without an error in the project, the problems of LabCraft alone are in the badge.
#[test]
fn the_badge_counts_the_problems_of_labcraft_alone() {
    let mut harness = harness(fake_with(&[("/p/broken.lcf", "labcraft 1\n\nfn broken() -> () {}\n")]));
    assert!(badge(&harness, "Problems"));
    harness.state_mut().ide.set_lasting(Lasting::Settings, Some(settings_unread()));
    steps(&mut harness, 3);
    assert!(badge(&harness, "Problems, 1 LabCraft problem"));
    shot(&mut harness, "badge-labcraft");
}

/// With no project, there is no `Problems`: the start page says it, and `Problems` once a project is open.
#[test]
fn the_start_page_says_what_lasts_while_no_project_is_open() {
    let mut harness = harness(fake());
    harness.state_mut().closed = true;
    harness.state_mut().ide.set_lasting(Lasting::Settings, Some(settings_unread()));
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("settings.toml cannot be read").is_some());
    shot(&mut harness, "start-problem");
}

/// A text kept from an earlier time has its line, which shows the view `Text` that offers it back, and goes with it.
#[test]
fn a_text_kept_has_its_line_until_it_is_taken_back() {
    let mut harness = harness(fake_with(&[("/p/.labcraft/recovery/helper.lcf", "labcraft 1\n\nfn (")]));
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("A text of `helper.lcf` that did not read was kept").is_some());
    harness.get_by_label("Show the text").click();
    steps(&mut harness, 6);
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.main.function.as_deref(), Some("helper"));
    assert!(harness.query_by_label("Text of helper.lcf").is_some(), "on its view Text");
    shot(&mut harness, "text-kept");
    harness.get_by_label("Discard").click();
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Show the text").is_none());
}

/// The place of the cursor, in the view `Text` alone. Line 5 of `MAIN` is `fn main…`; the file ends after its 9th line.
#[test]
fn the_line_and_the_column_show_in_the_view_text_alone() {
    let mut harness = harness(fake());
    assert!(harness.query_by_label_contains(", column ").is_none(), "the diagram has none");
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": "text" })).unwrap();
    steps(&mut harness, 4);
    harness.get_by_label("Text of main.lcf").click();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    steps(&mut harness, 2);
    assert!(shown_in_bar(&harness, "Line 1, column 1").is_some());
    for _ in 0..4 {
        harness.key_press(Key::ArrowDown);
    }
    harness.key_press(Key::ArrowRight);
    steps(&mut harness, 2);
    assert!(shown_in_bar(&harness, "Line 5, column 2").is_some());
    shot(&mut harness, "status-line-column");
}

/// In a narrow window the middle is cut, on one line, and the two sides stay whole; the hover gives the whole text.
#[test]
fn a_long_message_is_cut_between_the_two_sides() {
    let mut harness = harness(fake());
    harness.set_size(egui::vec2(700.0, 600.0));
    steps(&mut harness, 4);
    let (left, zoom) = ("main.lcf · saved", "Types in colour");
    let before = (shown_in_bar(&harness, left), shown_in_bar(&harness, zoom));
    assert!(before.0.is_some() && before.1.is_some(), "{before:?}");
    let long = "The wire is refused:\n".to_owned() + &"a text far longer than the bar ".repeat(20);
    harness.state_mut().ide.say(Said::message(long.clone()));
    steps(&mut harness, 1);
    let rect = shown_in_bar(&harness, &long).unwrap();
    assert_eq!((shown_in_bar(&harness, left), shown_in_bar(&harness, zoom)), before, "the sides stay");
    assert!(rect.left() >= before.0.unwrap().right() && rect.right() <= before.1.unwrap().left() && rect.height() < 25.0, "one line: {rect:?}");
    shot(&mut harness, "message-cut");
    hover(&mut harness, rect.center(), Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(harness.query_all_by_label(&long).count() > 1, "the whole text under the pointer");
}

/// The keys of `settings.toml` read again (commands.md 9.7) stay those of the window while its session has not taken them:
/// what it publishes meanwhile, with a setting changed just before, holds the keys of before the file was read.
#[test]
fn the_settings_read_again_are_not_undone_by_a_session_that_is_late() {
    let mut harness = harness(fake());
    let file: serde_json::Map<String, Value> =
        [("editor.drag_pans".to_owned(), json!(true)), ("appearance.theme".to_owned(), json!("dark"))].into_iter().collect();
    harness.state().host.slow_settings.set(true);
    let state = harness.state_mut();
    state.ide.set_user_settings(file.clone(), Some(&state.host));
    state.host.session.borrow_mut().execute("settings.set", &json!({ "key": "view.constant_names", "value": true })).unwrap();
    steps(&mut harness, 3);
    assert_eq!(harness.state().ide.prefs().settings, file, "the session is late");
    harness.state().host.take_settings();
    steps(&mut harness, 3);
    assert_eq!(harness.state().ide.prefs().settings, file);
    // Followed again.
    harness.state().host.session.borrow_mut().execute("settings.set", &json!({ "key": "editor.drag_pans", "value": false })).unwrap();
    steps(&mut harness, 3);
    assert_ne!(harness.state().ide.prefs().settings.get("editor.drag_pans"), Some(&json!(true)));
}

/// #1009: the settings of the project that do not read have their line, with their file to open where it is on the disk, until
/// they read; then they are in force.
#[test]
fn the_settings_of_the_project_that_do_not_read_have_their_line_until_they_do() {
    let mut harness = harness(fake_with(&[("/p/.labcraft/config.toml", "[editor\ndrag_pans = true\n")]));
    steps(&mut harness, 3);
    let said = "the settings of the project are not used";
    assert!(harness.query_by_label_contains(said).is_some() && badge(&harness, "Problems, 1 error, 1 LabCraft problem"));
    harness.get_by_label("Open the file").click();
    steps(&mut harness, 2);
    let outward = &harness.state().outward;
    assert!(matches!(outward.as_slice(), [Outward::OpenFile(path)] if path == std::path::Path::new("/p/.labcraft/config.toml")), "{outward:?}");
    harness.state_mut().start.in_memory = true;
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains(said).is_some() && harness.query_by_label("Open the file").is_none(), "no file on the web");
    harness.state().host.memory.put("/p/.labcraft/config.toml", "[editor]\ndrag_pans = true\n");
    harness.state().host.session.borrow_mut().read_project_settings_again();
    steps(&mut harness, 3);
    assert!(harness.query_by_label_contains(said).is_none() && badge(&harness, "Problems, 1 error"));
    assert!(harness.state().host.snapshot().view.settings.values().drag_pans);
}

/// The system gives Ctrl+V as a paste, with no key: a gesture as another.
#[test]
fn a_paste_takes_the_refusal_away() {
    let mut harness = harness(fake());
    let said = refuse(&mut harness);
    harness.event(egui::Event::Paste("nothing of a diagram".to_owned()));
    steps(&mut harness, 1);
    // Its step.
    harness.state().host.session.borrow_mut().execute("node.add", &json!({ "file": "main.lcf", "call": "core.abs" })).unwrap();
    written(&mut harness);
    assert!(shown_in_bar(&harness, said).is_none());
}

/// The line of a text kept goes with its file: no view is left to offer it back.
#[test]
fn a_text_kept_of_a_file_that_is_gone_has_no_line() {
    let mut harness = harness(fake_with(&[("/p/.labcraft/recovery/helper.lcf", "labcraft 1\n\nfn (")]));
    steps(&mut harness, 4);
    assert!(harness.query_by_label("Show the text").is_some());
    harness.state().host.session.borrow_mut().execute("file.delete", &json!({ "path": "helper.lcf" })).unwrap();
    written(&mut harness);
    assert!(harness.query_by_label("Show the text").is_none());
}

/// #1302: a refusal goes as soon as another command of the window works or the user goes to another function,
/// while a result message (such as the end of a run) keeps its time.
#[test]
fn a_refusal_goes_when_another_command_works_or_another_function_opens_while_run_stays() {
    // 1. F8 on a function with no problem says so; opening one with a problem and pressing F8 leaves no message about the first.
    let files = [
        ("/p/main.lcf", "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n"),
        ("/p/broken.lcf", "labcraft 1\n\nuse core\n\nfn broken(x: f64) -> (y: f64) {\n    a = core.add(x, ?)\n    y = a\n}\n"),
    ];
    let mut harness = harness(fake_with(&files));
    steps(&mut harness, 4);
    harness.key_press(Key::F8);
    steps(&mut harness, 4);
    let no_problem = "`Problems` lists no problem of `main`";
    assert!(shown_in_bar(&harness, no_problem).is_some(), "refusal shown on `main`");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"broken\"}");
    steps(&mut harness, 4);
    assert!(shown_in_bar(&harness, no_problem).is_none(), "opening `broken` clears the refusal");
    harness.key_press(Key::F8);
    steps(&mut harness, 4);
    assert!(shown_in_bar(&harness, no_problem).is_none(), "F8 on `broken` leaves no message about `main`");

    // 2. A refusal on the same function clears when another command of the window works there.
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    steps(&mut harness, 4);
    let no_run = "Abort: no run going";
    assert!(shown_in_bar(&harness, no_run).is_some());
    harness.key_press(Key::F8);
    steps(&mut harness, 4);
    assert!(shown_in_bar(&harness, no_run).is_none(), "working F8 clears the earlier refusal");

    // 3. Ctrl+W with no tab open says so; opening a file clears it.
    run_in_palette(&mut harness, "view.close_all {}");
    steps(&mut harness, 4);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::W);
    steps(&mut harness, 4);
    let no_tab = "There is no tab to close";
    assert!(shown_in_bar(&harness, no_tab).is_some());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    steps(&mut harness, 4);
    assert!(shown_in_bar(&harness, no_tab).is_none(), "opening a file clears `There is no tab to close`");

    // 4. The message of the end of a run stays when the user goes to another function.
    let (report, said) = ends_well();
    let mut harness = bench_harness(false, "light");
    run_in_palette(&mut harness, "view.toggle_area {\"area\": \"bottom\", \"on\": false}");
    steps(&mut harness, 3);
    run_ends(&mut harness, report);
    assert!(shown_in_bar(&harness, said).is_some(), "run end shown while bottom area is folded");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("main"));
    assert!(shown_in_bar(&harness, said).is_some(), "run end message stays after switching function");
}
