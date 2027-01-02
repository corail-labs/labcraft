//! The keys of the window while a dialog is open in it (ide.md 2, "Dialogs"): they run no command, but those that open the
//! command palette over the dialog and the one that aborts the run; the dialog keeps its own keys. A list open behind a dialog
//! takes no key either, a field in place writes nothing, and a structure held as the tool is not placed. Each text expected is
//! written by hand from the command that the key runs (commands.md 6.7, 9.6 to 9.8).

use labcraft_ide::agents::{Asks, Question};
use labcraft_ide::areas::Area;

use super::*;

/// [`MAIN`] once [`edited`] wrote the constant of `y`.
const EDITED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 2.0)\n}\n";

/// `main` with one step to undo, and the keyboard on its canvas.
fn edited() -> Harness<'static, State> {
    let mut harness = harness(fake());
    let set = json!({ "file": "main.lcf", "to": "y.b", "value": "2.0", "replace": true });
    harness.state().host.session.borrow_mut().execute("input.set_constant", &set).unwrap();
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    assert!(untouched(&harness), "the edit is written, and its tab is open");
    harness
}

/// The edit of [`edited`] is there still, and so is the tab.
fn untouched(harness: &Harness<'_, State>) -> bool {
    text_of(harness, "/p/main.lcf") == EDITED && harness.state().host.snapshot().view.opened == ["main"]
}

/// Ctrl and `key`, with the two modifiers that a real Ctrl gives off macOS.
fn ctrl(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press_modifiers(Modifiers::CTRL | Modifiers::COMMAND, key);
    steps(harness, 4);
}

pub(super) fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

fn settings(harness: &mut Harness<'_, State>) {
    harness.get_by_label("Settings…").click();
}

pub(super) fn question(harness: &mut Harness<'_, State>) {
    agent_asks(harness, Asks::Command { label: "Start Run".to_owned(), effects: vec![labcraft_engine::registry::Effect::Run] });
}

/// An agent asks this in the window.
pub(super) fn agent_asks(harness: &mut Harness<'_, State>, asks: Asks) {
    let question =
        Question { id: 1, client: "Claude Code".to_owned(), signed: "Claude Code".to_owned(), project: "/p".to_owned(), asks, seconds_left: 58 };
    harness.state_mut().ide.set_agent_questions(vec![question]);
}

fn consent(harness: &mut Harness<'_, State>) {
    use labcraft_engine::consent::{Asked, Reaches};
    let reaches = Reaches::Endpoint { endpoint: "tcp:10.0.0.5:5025".to_owned(), given: "10.0.0.5:5025".to_owned() };
    let question = Asked { id: 1, run: "r1".to_owned(), client: "claude".to_owned(), project: Some(PathBuf::from("/p")), reaches, seconds_left: 58 };
    harness.state_mut().ide.set_consent_questions(vec![question]);
}

fn connect(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_connects_agents(true);
    harness.state_mut().ide.ask("ide.connect_agent");
}

fn updates(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_checks_updates(true);
    harness.state_mut().ide.ask("ide.check_updates");
}

fn about(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.ask("ide.about");
}

fn report(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.ask("ide.report_bug");
}

/// A dialog: its name in the messages, what opens it, what only it shows, and the button that closes it, else Escape.
pub(super) type Dialog = (&'static str, fn(&mut Harness<'_, State>), &'static str, Option<&'static str>);

pub(super) const DIALOGS: [Dialog; 8] = [
    ("Settings", settings, "Block fill", None),
    ("the question of an agent", question, "Claude Code asks: Start Run", Some("Refuse")),
    ("the question of consent", consent, "claude wants to reach real hardware", Some("Refuse")),
    ("Connect an AI agent", connect, "The MCP clients of this computer get the server", Some("Close")),
    ("the update dialog", updates, "Checking…", Some("Close")),
    ("the card About", about, "See it on the web", Some("Close")),
    ("Add library", |harness| harness.state_mut().ide.ask("library.add"), "Folder of the library", Some("Cancel")),
    ("the form of a report", report, "Exactly what is sent", Some("Close")),
];

/// Closes the dialog in front by its button `close`, else by Escape.
fn close_by(harness: &mut Harness<'_, State>, close: Option<&str>) {
    match close {
        Some(button) => harness.get_by_label(button).click(),
        None => harness.key_press(Key::Escape),
    }
    steps(harness, 4);
}

/// Ctrl+Z and Ctrl+W behind each dialog leave the text and the tab of the function; once the dialog is closed, both work.
#[test]
fn the_keys_of_the_window_run_no_command_behind_a_dialog() {
    let mut reached = Vec::new();
    for (dialog, open, shows, close) in DIALOGS {
        let mut harness = edited();
        assert!(!says(&harness, shows), "{dialog}: not open yet");
        open(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, shows), "{dialog}: open");
        ctrl(&mut harness, Key::Z);
        ctrl(&mut harness, Key::W);
        if !untouched(&harness) {
            // The other dialogs still say whether they stop the keys.
            reached.push(dialog);
            continue;
        }
        assert!(says(&harness, shows), "{dialog}: still open");
        close_by(&mut harness, close);
        assert!(!says(&harness, shows), "{dialog}: closed");
        ctrl(&mut harness, Key::Z);
        assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "{dialog}: Ctrl+Z once it is closed");
        ctrl(&mut harness, Key::W);
        let opened = harness.state().host.snapshot().view.opened.clone();
        assert!(opened.is_empty(), "{dialog}: Ctrl+W once it is closed: {opened:?}");
    }
    assert!(reached.is_empty(), "the keys acted on the window behind {reached:?}");
}

/// The search of `Settings` takes the keys that the window leaves: Ctrl+Z undoes what is typed in it, and Ctrl+W deletes its
/// last word, as in every text field of egui.
#[test]
fn the_search_of_the_settings_gets_the_keys_that_the_window_leaves() {
    let mut harness = edited();
    settings(&mut harness);
    steps(&mut harness, 4);
    for (key, name) in [(Key::Z, "Ctrl+Z"), (Key::W, "Ctrl+W")] {
        let field = harness.query_all_by_role(egui::accesskit::Role::TextInput).last().unwrap();
        field.focus();
        field.type_text("wire");
        steps(&mut harness, 4);
        assert!(field_holds(&harness, "wire"), "{name}: the search is typed");
        ctrl(&mut harness, key);
        assert!(untouched(&harness), "{name} leaves the text and the tab of the function");
        assert!(!field_holds(&harness, "wire"), "{name} acts in the search");
    }
}

/// Ctrl+Shift+P opens the command palette over a dialog, and the keys of the window work with the palette in front: Ctrl+B, which no
/// text field takes, folds the left area.
#[test]
fn the_palette_opens_over_a_dialog_and_leaves_the_keys_to_the_window() {
    let mut harness = edited();
    settings(&mut harness);
    steps(&mut harness, 4);
    palette_key(&mut harness);
    steps(&mut harness, 3);
    assert!(palette_open(&harness) && says(&harness, "Block fill"), "the palette, over the dialog");
    assert!(folded(&harness).is_empty());
    ctrl(&mut harness, Key::B);
    assert_eq!(folded(&harness), [Area::Left]);
    assert!(palette_open(&harness));
}

/// Shift+F5 (`Abort`) ends a run while the question of an agent is in front, and F5 (`Run`) starts no run. The test presses F5
/// behind the question once the run has ended: during a run, the window refuses a second run, whether a question is open or not.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn shift_f5_aborts_a_run_behind_a_question() {
    let running = |harness: &Harness<'_, State>| {
        harness.state().host.session.borrow_mut().execute("run.status", &json!({})).is_ok_and(|status| status["status"] == "running")
    };
    let mut harness = harness(fake_on(&[("/p/live.lcf", LIVE)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "live" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "live", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.key_press(Key::F5);
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        if running(&harness) {
            break;
        }
    }
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"), "the question is open");
    assert!(running(&harness), "the run goes on behind the question");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "Shift+F5 behind the question");
    // The window reads the end of the run in these frames, and could start another run after them.
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"), "the question is still open");
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "run.start"), 1, "F5 behind the question starts no run");
    // Once the question is closed, the same key starts a run: only the question stopped F5.
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.key_press(Key::F5);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "run.start"), 2, "F5 once the question is closed");
    assert!(running(&harness), "the second run goes on");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "Shift+F5 once the question is closed");
}

/// A question comes up over a wire by clicks: in the next frame the canvas has the keyboard still, and Backspace and Delete
/// touch neither the bend nor the wire (notation 2.7).
#[test]
fn a_question_over_a_wire_by_clicks_keeps_the_wire_and_its_bend() {
    let wiring = |harness: &mut Harness<'_, State>| harness.state_mut().ide.shown_canvas("main").unwrap().0.wiring_by_clicks();
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (from, _) = canvas_element(&harness, "output result of a, f64");
    let (input, _) = canvas_element(&harness, "input b of y, f64, constant 1.0");
    start_wire_at(&mut harness, from);
    click_at(&mut harness, from + egui::vec2(40.0, 120.0), Modifiers::NONE);
    assert!(wiring(&mut harness), "a wire under way, with a bend");
    question(&mut harness);
    steps(&mut harness, 1);
    for key in [Key::Backspace, Key::Delete] {
        for pressed in [true, false] {
            let event = egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: Modifiers::NONE };
            harness.input_mut().events.push(event);
        }
    }
    steps(&mut harness, 1);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    assert!(wiring(&mut harness), "Delete does not give the wire up");
    // The question goes, and the wire ends on its input.
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.input_mut().events.push(egui::Event::PointerMoved(input));
    steps(&mut harness, 2);
    click_at(&mut harness, input, Modifiers::NONE);
    steps(&mut harness, 4);
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("    y = core.add(a, a)\n"), "{text}");
    assert!(text.contains(" via ("), "Backspace does not take the bend away: {text}");
}

/// The form of a type reads its keys itself: Delete behind a dialog removes no field (ide.md 3).
#[test]
fn delete_behind_a_dialog_removes_no_field_of_a_type() {
    let step = "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n";
    let mut harness = harness(fake_with(&[("/p/Step.lct", step)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 8);
    // Its grip selects the line of the field.
    harness.get_by_label("Move low").click();
    steps(&mut harness, 3);
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/Step.lct"), step);
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(&mut harness, 3);
    harness.key_press(Key::Delete);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { high: f64 }\n", "once it is closed");
}

/// A paste asked by a menu waits for the text of the clipboard: a question that comes up meanwhile does not stop it.
#[test]
fn a_paste_asked_before_a_question_goes_on() {
    let mut harness = edited();
    harness.state_mut().ide.ask("ide.paste");
    steps(&mut harness, 1);
    question(&mut harness);
    steps(&mut harness, 1);
    harness.input_mut().events.push(egui::Event::Paste("labcraft 1\n\nfn clipboard() -> () {\n    limit = 2.5\n}\n".to_owned()));
    steps(&mut harness, 4);
    assert!(says(&harness, "Claude Code asks: Start Run"));
    let text = text_of(&harness, "/p/main.lcf");
    assert!(text.contains("\n    limit = 2.5\n"), "{text}");
}

/// The question that [`question`] asks, as the dialog says it.
pub(super) const ASKED: &str = "Claude Code asks: Start Run";

/// A press of each of `keys` in turn, with its release, and the frames that follow.
pub(super) fn press(harness: &mut Harness<'_, State>, keys: &[Key]) {
    for &key in keys {
        harness.key_press(key);
        steps(harness, 3);
    }
}

/// The key of the command palette, and the frames that follow.
pub(super) fn open_palette(harness: &mut Harness<'_, State>) {
    palette_key(harness);
    steps(harness, 3);
}

pub(super) fn typed(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

/// Closes the question of [`question`], as the app does once an agent waits no more.
pub(super) fn close_question(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(harness, 3);
}

/// Another window has the focus, as after Alt+Tab. Whether the question of [`question`] is in front as the window loses the focus, then
/// for a while, and as the window is about to have the focus again.
pub(super) fn another_window_has_the_focus(harness: &mut Harness<'_, State>, [before, meanwhile, after]: [bool; 3]) {
    let asks = |harness: &mut Harness<'_, State>, asked: bool| {
        if asked {
            question(harness);
        } else {
            harness.state_mut().ide.set_agent_questions(Vec::new());
        }
        steps(harness, 4);
        assert_eq!(says(harness, ASKED), asked, "CONTROL: whether the question is open");
    };
    asks(harness, before);
    harness.input_mut().focused = false;
    steps(harness, 2);
    asks(harness, meanwhile);
    asks(harness, after);
}

/// The window has the focus again, and the question, if there is one, is closed after that.
pub(super) fn the_window_has_the_focus_again(harness: &mut Harness<'_, State>) {
    harness.input_mut().focused = true;
    steps(harness, 2);
    close_question(harness);
}

/// Whether a row is named `text`, or a field holds `text`.
fn shows(harness: &Harness<'_, State>, text: &'static str) -> bool {
    let row =
        harness.query_all_by(move |node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == text)).next();
    row.is_some() || field_holds(harness, text)
}

/// The text of a file, or one expected, without its `layout`.
pub(super) fn body_of(text: &str) -> &str {
    text.split("\nlayout {").next().unwrap_or_default()
}

/// A window on the function `main` of these files.
fn window(files: &[(&str, &str)]) -> Harness<'static, State> {
    let mut harness = harness(fake_with(files));
    steps(&mut harness, 4);
    harness
}

/// The terminal `name` on the screen, an input or an output, from the box of `node`: the name of the node, and what the canvas calls
/// the node.
pub(super) fn port_at(harness: &Harness<'_, State>, node: (&str, &str), (name, input): (&str, bool)) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let port = drawing.ports.iter().find(|port| port.name == name && port.input == input).unwrap();
    screen_of(harness, node.0, node.1)(egui::pos2(port.x as f32, port.y as f32) / 100.0)
}

/// Quick insertion on the node `a` of [`MAIN`], `core.abs` the row chosen: of the calls that start with `core.a`, `core.abs` is
/// the first that takes a number, in the order of the alphabet, and `core.add` the next.
fn quick_insertion() -> Harness<'static, State> {
    let mut harness = window(&[]);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    press(&mut harness, &[Key::Space]);
    typed(&mut harness, "core.a");
    harness
}

/// [`MAIN`] once Enter inserted `core.abs` from [`quick_insertion`].
fn inserted() -> String {
    MAIN.replace("    y = core.add(a, 1.0)\n", "    abs = core.abs(a)\n    y = core.add(a, 1.0)\n")
}

const UNIT: &str = "labcraft 1\n\nuse core\n\nfn main(raw: f64) -> (y: f64[m]) {\n    v = core.with_unit(raw, [V])\n    y = v\n}\n";

/// The units of `v`: `m`, the first of the table of spec 3.3, is chosen, then `kg`.
fn units() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", UNIT)]);
    let (on_v, _) = canvas_element(&harness, "v, core.with_unit");
    constants::double_click(&mut harness, on_v);
    harness
}

/// The arms of [`arms::BENCH`]: `gain(x)` is chosen, then `stop`.
fn arms_offered() -> Harness<'static, State> {
    let mut harness = arms::on(arms::BENCH, Prefs::default());
    arms::click_plus(&mut harness);
    harness
}

/// The fields of `step` for the input `b` of `under`: `.voltage` is chosen, then `.low` and `.high`.
fn fields_of_a_value() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", fields::MAIN), ("/p/Step.lct", fields::STEP)]);
    let under = ("under", "under, core.lt");
    let (from, to) = (port_at(&harness, under, ("step", false)), port_at(&harness, under, ("under.b", true)));
    start_wire_at(&mut harness, from);
    harness.input_mut().events.push(egui::Event::PointerMoved(to));
    steps(&mut harness, 2);
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 2);
    harness
}

/// [`fields::MAIN`] once Enter wired `.voltage`. Neither of its two lines reads the other, so the command writes the lines by name
/// (spec 5.2): `over`, then `under`.
fn wired() -> String {
    fields::MAIN.replace(
        "    under = core.lt(volts, ?)\n    over = core.gt(volts, step.low)\n",
        "    over = core.gt(volts, step.low)\n    under = core.lt(volts, step.voltage)\n",
    )
}

/// Three values that a `match` takes, in the order of the signature.
const CHOICES: &str =
    "labcraft 1\n\nuse core\n\nfn main(x: f64, ok: bool, on: bool, n: i32) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";

/// [`MAIN`] with a panel of three buttons, which an `events` can wait on.
fn buttons() -> String {
    format!("{MAIN}\npanel {{\n    control go: button\n    control halt: button\n    control stop: button\n}}\n")
}

/// `text` with the node `a` in a structure of this head, whose first arm is `arm`; `others` holds its other arms.
fn surrounded(text: &str, head: &str, arm: &str, others: &str) -> String {
    let structure =
        format!("    a = {head} {{\n        {arm} => {{\n            a2 = core.mul(x, 2.0)\n            yield a2\n        }}\n{others}    }}\n");
    text.replace("    a = core.mul(x, 2.0)\n", &structure)
}

/// Opens the list of `command`, a "Surround with", on the node `a`.
fn surround(harness: &mut Harness<'_, State>, command: &str) {
    harness.state().host.send("view.select", json!({ "function": "main", "nodes": ["a"] })).take().unwrap().unwrap();
    steps(harness, 3);
    harness.state_mut().ide.ask(command);
    steps(harness, 3);
}

/// A window on `text`, the list that [`surround`] opens in it.
fn surrounds(text: &str, command: &str) -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", text)]);
    surround(&mut harness, command);
    harness
}

/// [`CHOICES`] once Enter chose `ok`, the first of the values.
fn matched() -> String {
    surrounded(CHOICES, "match ok", "true", "        false => yield ?\n")
}

fn values_of_a_match() -> Harness<'static, State> {
    surrounds(CHOICES, "ide.surround_match")
}

/// A search with few answers must not set the height of the next list that opens in the same window (#1393).
fn check_list_height(harness: &mut Harness<'_, State>, area: &str, open: impl Fn(&mut Harness<'_, State>), query: &str) {
    use egui::accesskit::Role;
    use egui_kittest::kittest::NodeT as _;

    let visible = |harness: &Harness<'_, State>| {
        let rect = harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique(area))).expect("the list is open");
        assert!(harness.ctx.content_rect().contains_rect(rect), "{area} outside the window: {rect:?}");
        // Only the buttons aligned with the search field, not those of the window behind the list.
        let field = harness.query_all_by_role(Role::TextInput).find(|node| node.accesskit_node().is_focused()).expect("the search field").rect();
        harness
            .query_all_by_role(Role::Button)
            .filter(|node| {
                let row = node.rect();
                (row.left() - field.left()).abs() < 1.0 && row.top() > field.bottom() && rect.contains_rect(row)
            })
            .count()
    };
    open(harness);
    let full = visible(harness);
    assert!(full > 3, "{area} starts with more rows than the search will leave");
    typed(harness, query);
    steps(harness, 4);
    let few = visible(harness);
    assert!(few > 0 && few < full, "{area}: {few} rows after the search, {full} before");
    harness.key_press(Key::Escape);
    steps(harness, 3);
    open(harness);
    assert_eq!(visible(harness), full, "{area} after a search and Escape");

    harness.set_size(egui::vec2(1280.0, 240.0));
    steps(harness, 4);
    let short = visible(harness);
    assert!(short > 0 && short < full, "{area} still shows rows in a short window");
}

#[test]
fn the_type_list_regains_its_height_after_a_search() {
    let mut harness = window(&[("/p/main.lcf", MAIN)]);
    check_list_height(
        &mut harness,
        "labcraft-type-list",
        |harness| {
            super::add_input::input_menu(harness, "x");
            menu_entry(harness, "Type…").click();
            steps(harness, 4);
        },
        "mA",
    );
}

#[test]
fn the_value_list_regains_its_height_after_a_search() {
    let inputs = (0..20).map(|i| format!("flag{i}: bool")).collect::<Vec<_>>().join(", ");
    let main = MAIN.replace("x: f64", &format!("x: f64, {inputs}"));
    let mut harness = window(&[("/p/main.lcf", &main)]);
    check_list_height(&mut harness, "labcraft-structure-value", |harness| surround(harness, "ide.surround_match"), "flag15");
}

/// The sources of a new `events`, `go` chosen with Down: one Enter puts `go` in the field, the next makes the `events`.
fn sources_with_a_row() -> Harness<'static, State> {
    let mut harness = surrounds(&buttons(), "ide.surround_events");
    press(&mut harness, &[Key::ArrowDown]);
    harness
}

/// The sources of a new `events`, the field holding a source that no row names: Enter makes the `events`.
fn sources_with_a_text() -> Harness<'static, State> {
    let mut harness = surrounds(&buttons(), "ide.surround_events");
    typed(&mut harness, "timeout 2 s");
    harness
}

/// The field of the source `stop` of an arm, on the canvas.
fn source_of_an_arm() -> Harness<'static, State> {
    let mut harness = arms::on(&arms::with_arm("stop => yield 0.0"), Prefs::default());
    let (tab, _) = arms::tabs(&harness);
    constants::double_click(&mut harness, tab);
    harness
}

/// The sources under [`source_of_an_arm`], `gain` chosen with Down: one Enter puts `gain` in the field, the next writes the field.
fn sources_of_an_arm() -> Harness<'static, State> {
    let mut harness = source_of_an_arm();
    press(&mut harness, &[Key::ArrowDown]);
    harness
}

const NAMES: &str = "labcraft 1\n\nfn main(x: bool) -> (n: i32) {\n    r = wait_for(halt)\n    n = r\n}\n\npanel {\n    control halt: button\n    control pause: button\n    indicator lamp: led\n}\n";
const WAIT_FOR: &str = "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool) -> (n: i32) {\n    halt = ui.get(stop)\n    n = 0\n}\n";

/// The elements that `stop` of `r` can name: the list opens on `halt`, the one named, and Down chooses `pause`, before `lamp`.
fn elements() -> Harness<'static, State> {
    let mut harness = window(&[("/p/main.lcf", NAMES), ("/p/wait_for.lcf", WAIT_FOR)]);
    let stop = port_at(&harness, ("r", "r, wait_for"), ("r.stop", true));
    constants::double_click(&mut harness, stop);
    press(&mut harness, &[Key::ArrowDown]);
    harness
}

/// A list open over the window.
struct List {
    /// Its name in the messages.
    name: &'static str,
    /// The window with the list open, a row chosen or a text typed.
    open: fn() -> Harness<'static, State>,
    /// What only the list shows: a row, or the text typed.
    shows: &'static str,
    file: &'static str,
    /// The text of `file` that Enter writes, and how many presses of Enter write it.
    written: String,
    enters: usize,
}

/// The lists that take Enter, the arrows and Escape out of the input. Of the rows of a list, only the row chosen writes `written`;
/// in "the sources, a text typed", no row is chosen, and the text typed writes `written`.
fn lists() -> Vec<List> {
    let list = |name: &'static str, open: fn() -> Harness<'static, State>, shows: &'static str, written: String| List {
        name,
        open,
        shows,
        file: "/p/main.lcf",
        written,
        enters: 1,
    };
    vec![
        list("quick insertion", quick_insertion, "core.abs", inserted()),
        list("the units", units, "kg", UNIT.replace("[V]", "[m]")),
        List { file: arms::path(), ..list("the arms", arms_offered, "timeout 1 s", arms::with_arm("gain(x) => yield ?")) },
        list("the fields of a value", fields_of_a_value, ".voltage", wired()),
        list("the values of a constant", constants::plus_of_flags, "true", constants::flags().replace("[true, false]", "[true, false, false]")),
        list("the values of a structure", values_of_a_match, "ok: bool", matched()),
        List { enters: 2, ..list("the sources, a row chosen", sources_with_a_row, "go", surrounded(&buttons(), "events", "go", "")) },
        list("the sources, a text typed", sources_with_a_text, "timeout 2 s", surrounded(&buttons(), "events", "timeout 2 s", "")),
        List {
            file: arms::path(),
            enters: 2,
            ..list("the sources under the field of an arm", sources_of_an_arm, "gain", arms::with_arm("gain => yield 0.0"))
        },
        list("the elements", elements, "pause  button, bool", NAMES.replace("wait_for(halt)", "wait_for(pause)")),
    ]
}

/// Presses the keys of `list` behind a question that came `frames` frames before, then Enter once the question is closed.
/// What went wrong, or the control that failed, which says nothing of the keys.
fn keys_behind_a_question(list: &List, frames: usize) -> Result<Vec<String>, &'static str> {
    // The file, and the text of each field: a source chosen goes in the field first.
    let held = |harness: &Harness<'_, State>| {
        let fields: Vec<Option<String>> = harness.query_all_by_role(egui::accesskit::Role::TextInput).map(|node| node.value()).collect();
        (text_of(harness, list.file), fields)
    };
    let mut harness = (list.open)();
    if !shows(&harness, list.shows) {
        return Err("the list did not open");
    }
    question(&mut harness);
    steps(&mut harness, frames);
    let before = held(&harness);
    press(&mut harness, &[Key::Enter]);
    // The question is looked for after Enter: egui draws a new area unseen in its first frame, to measure the area.
    if !says(&harness, ASKED) {
        return Err("the question did not show");
    }
    let mut wrong = Vec::new();
    let after = held(&harness);
    if after != before {
        wrong.push(format!("Enter behind the question made {before:?} into {after:?}"));
    }
    // One row down in all, a change of row in a list of two rows too.
    press(&mut harness, &[Key::ArrowDown, Key::ArrowDown, Key::ArrowUp, Key::Escape]);
    if !shows(&harness, list.shows) {
        wrong.push("Escape behind the question closed the list".to_owned());
    }
    if !says(&harness, ASKED) {
        wrong.push("the question is gone".to_owned());
    }
    close_question(&mut harness);
    press(&mut harness, &vec![Key::Enter; list.enters]);
    let text = text_of(&harness, list.file);
    if body_of(&text) != body_of(&list.written) {
        wrong.push(format!("Enter once the question is closed: expected {:?}, the file holds {text:?}", list.written));
    }
    Ok(wrong)
}

/// Behind a question, in the frame after the question comes and three frames later, no list takes Enter, the arrows or Escape;
/// once the question is closed, Enter writes the row that was chosen before (ide.md 2, "Dialogs").
#[test]
fn a_list_behind_a_question_takes_no_key() {
    let (mut controls, mut wrong) = (Vec::new(), Vec::new());
    for list in lists() {
        for frames in [1, 4] {
            let case = format!("{}, {frames} after", list.name);
            // A case that stops leaves the others to run.
            match std::panic::catch_unwind(|| keys_behind_a_question(&list, frames)) {
                Ok(Ok(found)) => wrong.extend(found.into_iter().map(|found| format!("{case}: {found}"))),
                Ok(Err(control)) => controls.push(format!("{case}: {control}")),
                Err(_) => controls.push(format!("{case}: stopped, by the panic above")),
            }
        }
    }
    let (controls, wrong) = (controls.join("\n"), wrong.join("\n"));
    assert!(controls.is_empty(), "A CONTROL FAILED, which says nothing of the keys:\n{controls}\nThe other cases:\n{wrong}");
    assert!(wrong.is_empty(), "a list took its keys behind the question:\n{wrong}");
}

/// A click while a question is up, here on the bar at the bottom of the window, which the question covers, closes no list; once the
/// question is closed, Enter writes the row that was chosen before.
#[test]
fn a_click_behind_a_question_closes_no_list() {
    let mut wrong = Vec::new();
    for list in lists() {
        let mut harness = (list.open)();
        assert!(shows(&harness, list.shows), "CONTROL, {}: the list is open", list.name);
        let before = text_of(&harness, list.file);
        question(&mut harness);
        steps(&mut harness, 4);
        click_at(&mut harness, egui::pos2(1270.0, 795.0), Modifiers::NONE);
        assert!(says(&harness, ASKED), "CONTROL, {}: the question is open", list.name);
        if !shows(&harness, list.shows) || text_of(&harness, list.file) != before {
            wrong.push(format!("{}: closed by the click", list.name));
            continue;
        }
        close_question(&mut harness);
        press(&mut harness, &vec![Key::Enter; list.enters]);
        let text = text_of(&harness, list.file);
        if body_of(&text) != body_of(&list.written) {
            wrong.push(format!("{}: expected {:?}, the file holds {text:?}", list.name, list.written));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A list that a command opens while a question is up stands in front of the question, since egui puts a new area on top: Enter
/// is the list's, and the question stays open.
#[test]
fn a_list_opened_in_front_of_a_question_takes_its_keys() {
    let mut harness = window(&[("/p/main.lcf", CHOICES)]);
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED), "the question is open before the list");
    surround(&mut harness, "ide.surround_match");
    assert!(shows(&harness, "ok: bool"), "the list is open");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), matched());
    assert!(says(&harness, ASKED), "the question is still open");
}

/// Left and Right go along the buttons of the structures of quick insertion at rest: behind a question, `match`, the first
/// button, stays the one chosen.
#[test]
fn left_and_right_behind_a_question_leave_the_structure_chosen() {
    for frames in [1, 4] {
        let mut harness = window(&[]);
        let (on_a, _) = canvas_element(&harness, "a, core.mul");
        click_at(&mut harness, on_a + egui::vec2(40.0, 200.0), Modifiers::NONE);
        press(&mut harness, &[Key::Space]);
        assert!(shows(&harness, "match"), "{frames} after: quick insertion is open");
        question(&mut harness);
        steps(&mut harness, frames);
        press(&mut harness, &[Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft]);
        assert!(says(&harness, ASKED), "{frames} after: the question is open");
        close_question(&mut harness);
        press(&mut harness, &[Key::Enter]);
        let tool = ["match", "handle", "for", "loop", "events"].into_iter().find(|word| says(&harness, &format!("{word}: click the first corner")));
        assert_eq!(tool, Some("match"), "{frames} after: the structure that Enter takes once the question is closed");
    }
}

/// Enter in the frame after a question comes, in which the field of the source of an arm loses the keyboard, does not put the row
/// chosen in the field, which stays open with its own text.
#[test]
fn enter_behind_a_question_puts_no_source_in_the_field_of_an_arm() {
    let before = arms::with_arm("stop => yield 0.0");
    for asked in [false, true] {
        let mut harness = sources_of_an_arm();
        assert!(field_holds(&harness, "stop"), "the field is open on its source");
        if asked {
            question(&mut harness);
            steps(&mut harness, 1);
        }
        press(&mut harness, &[Key::Enter]);
        if asked {
            assert!(says(&harness, ASKED), "the question is open");
            assert!(field_holds(&harness, "stop"), "the field is open still, with its own text");
        } else {
            assert!(field_holds(&harness, "gain"), "with no question, Enter puts the row chosen in the field");
        }
        assert_eq!(text_of(&harness, arms::path()), before, "a question in front: {asked}");
    }
}

/// `Settings`, opened over a list by its command, gets Escape: the dialog closes, and the list stays open with its row.
#[test]
fn escape_closes_the_settings_in_front_of_a_list_and_not_the_list() {
    let mut harness = quick_insertion();
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 4);
    assert!(says(&harness, "Block fill") && shows(&harness, "core.abs"), "Settings, over the list");
    press(&mut harness, &[Key::Escape]);
    assert_eq!((says(&harness, "Block fill"), shows(&harness, "core.abs")), (false, true), "whether Settings is open, and the list");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), inserted());
}

/// The command palette, opened over a list by its key, gets the arrows and Enter. Down chooses the second row of the palette, the
/// shortest that gives `view.toggle_area` its area, `left`, and Enter runs that row; the first row would ask for the area.
#[test]
fn the_palette_in_front_of_a_list_gets_its_keys() {
    let mut harness = quick_insertion();
    open_palette(&mut harness);
    assert!(palette_open(&harness) && shows(&harness, "core.abs"), "the palette, over the list");
    palette_field(&harness).type_text("view.toggle_area");
    steps(&mut harness, 2);
    assert!(folded(&harness).is_empty());
    press(&mut harness, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN, "the list writes nothing");
    assert_eq!(folded(&harness), [Area::Left]);
    assert!(!palette_open(&harness) && shows(&harness, "core.abs"), "the palette closed, and the list is open");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(body_of(&text_of(&harness, "/p/main.lcf")), inserted());
}

/// Whether a field, of one line or several, holds `text`.
fn holds(harness: &Harness<'_, State>, text: &str) -> bool {
    use egui::accesskit::Role;
    harness.query_all_by(|node| matches!(node.role(), Role::TextInput | Role::MultilineTextInput)).any(|node| node.value().as_deref() == Some(text))
}

/// Whether a button has the keyboard.
pub(super) fn on_a_button(harness: &Harness<'_, State>) -> bool {
    harness.query_all_by_role(egui::accesskit::Role::Button).any(|node| node.is_focused())
}

/// The field of the constant `2.0` of [`in_its_box::SPLIT`], at the zoom `percent`.
fn constant_at(percent: &str) -> Harness<'static, State> {
    let mut harness = in_its_box::on("light", percent);
    let number = in_its_box::box_of(&harness, "y.b");
    constants::double_click(&mut harness, number.center());
    harness
}

/// The field of the constant `2.0` in its box, `value` typed in it and not entered.
fn typed_in_its_box(value: &str) -> Harness<'static, State> {
    let mut harness = constant_at("100 %");
    typed(&mut harness, value);
    assert!(holds(&harness, value), "the field is open, and holds what is typed");
    assert_eq!(split(&harness), in_its_box::SPLIT, "nothing is written before the dialog");
    harness
}

/// The file of [`typed_in_its_box`].
fn split(harness: &Harness<'_, State>) -> String {
    text_of(harness, in_its_box::path())
}

/// [`in_its_box::SPLIT`] once its constant is `value`.
fn split_with(value: &str) -> String {
    in_its_box::SPLIT.replace("2.0", value)
}

/// The field of a text of several lines, which Ctrl+Enter writes.
fn text_of_several_lines() -> Harness<'static, State> {
    let mut harness = in_its_box::shown(in_its_box::LINES, "light", "100 %");
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = drawing.placed.iter().find(|node| node.name == "greeting").and_then(|node| node.constant).unwrap();
    let to_screen = screen_of(&harness, "p", "p, string.split");
    constants::double_click(&mut harness, to_screen(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0));
    harness
}

/// The field that F2 opens on the node `a` of [`MAIN`], for its name.
fn name_of_a_node() -> Harness<'static, State> {
    let mut harness = window(&[]);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    press(&mut harness, &[Key::F2]);
    harness
}

fn template() -> Harness<'static, State> {
    let mut harness = in_its_box::shown(in_its_box::FORMAT, "light", "100 %");
    let template = in_its_box::box_in(&harness, "t", "t, string.format", "t.template");
    constants::double_click(&mut harness, template.center());
    harness
}

/// The field of the name of the function that "Make a function…" makes of the node `a` of [`MAIN`].
fn name_of_a_new_function() -> Harness<'static, State> {
    let mut harness = window(&[]);
    harness.state().host.send("view.select", json!({ "function": "main", "nodes": ["a"] })).take().unwrap().unwrap();
    steps(&mut harness, 3);
    harness.state_mut().ide.ask("ide.extract_function");
    steps(&mut harness, 3);
    harness
}

/// A field in place of the canvas.
struct InPlace {
    /// Its name in the messages.
    name: &'static str,
    /// The window with the field open.
    open: fn() -> Harness<'static, State>,
    file: &'static str,
    typed: &'static str,
    /// The text of `file` once the field is written.
    written: String,
    /// What is held with the Enter that writes the field.
    held: Modifiers,
}

/// A field of each kind of text edit: in the box of a constant or over the canvas, of one line or several, with a list or without.
fn fields_in_place() -> Vec<InPlace> {
    let main = "/p/main.lcf";
    let field = |name: &'static str, open: fn() -> Harness<'static, State>, typed: &'static str, written: String| InPlace {
        name,
        open,
        file: main,
        typed,
        written,
        held: Modifiers::NONE,
    };
    let renamed = MAIN.replace("a = core.mul", "volts = core.mul").replace("core.add(a,", "core.add(volts,");
    let one_line = in_its_box::LINES.replace("\"ab\\nthe longest line\\ncd\\nd\\ne\\nf\\ng\\nh\\ni\\nj\\nk\\nl\"", "\"xyz\"");
    vec![
        field("a constant in its box", || constant_at("100 %"), "3.1", split_with("3.1")),
        field("a constant over the canvas", || constant_at("50 %"), "3.1", split_with("3.1")),
        InPlace { held: Modifiers::COMMAND, ..field("a text of several lines", text_of_several_lines, "xyz", one_line) },
        field("the name of a node", name_of_a_node, "volts", renamed),
        field("a template", template, "{v} V", in_its_box::FORMAT.replace("{v} in volts", "{v} V")),
        field("a new element", || constants::plus_of(constants::ARRAY), "4.5", constants::ARRAY.replace("3.0]", "3.0, 4.5]")),
        InPlace { file: arms::path(), ..field("the source of an arm", source_of_an_arm, "gain", arms::with_arm("gain => yield 0.0")) },
        field("the name of a new function", name_of_a_new_function, "doubled", MAIN.replace("core.mul(x, 2.0)", "doubled(x)")),
    ]
}

/// A question comes up over a field in place whose text is typed and not entered: the file keeps its text, and the field its own,
/// with no key pressed, then on the key that writes the field. Once the question is closed, the same key writes the field.
#[test]
fn no_field_in_place_writes_behind_a_question() {
    let mut wrong = Vec::new();
    for InPlace { name, open, file, typed: text, written, held } in fields_in_place() {
        let mut harness = open();
        let before = text_of(&harness, file);
        typed(&mut harness, text);
        assert!(holds(&harness, text), "CONTROL, {name}: the field is open, and holds what is typed");
        assert_eq!(text_of(&harness, file), before, "CONTROL, {name}: nothing is written before the question");
        question(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, ASKED), "CONTROL, {name}: the question is open");
        let enter = |harness: &mut Harness<'_, State>| {
            harness.key_press_modifiers(held, Key::Enter);
            steps(harness, 4);
        };
        let kept = |harness: &Harness<'_, State>| (text_of(harness, file), holds(harness, text)) == (before.clone(), true);
        if !kept(&harness) {
            wrong.push(format!("{name}: written with no key"));
            continue;
        }
        enter(&mut harness);
        if !kept(&harness) {
            wrong.push(format!("{name}: written by its key behind the question"));
            continue;
        }
        close_question(&mut harness);
        enter(&mut harness);
        let after = text_of(&harness, file);
        if body_of(&after) != body_of(&written) {
            wrong.push(format!("{name}: its key once the question is closed: expected {written:?}, the file holds {after:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The field of the constant `2.0`, `3.0` typed in it and not entered, when the question of an agent comes; `keys` are pressed
/// one frame later. The text of the file after that.
fn typed_behind_a_question(keys: &[Key]) -> String {
    let mut harness = typed_in_its_box("3.0");
    question(&mut harness);
    steps(&mut harness, 1);
    for &key in keys {
        harness.key_press(key);
    }
    steps(&mut harness, 5);
    assert!(says(&harness, ASKED), "the question is open");
    split(&harness)
}

/// No key pressed: the question alone writes nothing.
#[test]
fn a_question_over_a_field_writes_nothing_with_no_key() {
    assert_eq!(typed_behind_a_question(&[]), in_its_box::SPLIT);
}

/// Enter in the frame after the question comes writes nothing.
#[test]
fn enter_behind_a_question_writes_nothing_from_a_field() {
    assert_eq!(typed_behind_a_question(&[Key::Enter]), in_its_box::SPLIT);
}

/// From the frame after a question comes, neither Tab nor Escape, which this question does not take, writes the field or takes its
/// text away. Tab goes along the widgets that could take the keyboard in the frame before, and egui draws the question disabled in
/// its first frame, to measure it: one frame after, Tab goes to a widget behind the question, which cannot keep the keyboard; from
/// two frames after on, to a button of the question. Two frames after, egui still says that the field lost the keyboard.
#[test]
fn tab_and_escape_behind_a_question_leave_a_field_as_it_was() {
    for (key, frames, button) in [(Key::Tab, 1, false), (Key::Tab, 2, true), (Key::Tab, 4, true), (Key::Escape, 1, false), (Key::Escape, 4, false)] {
        let case = format!("{key:?}, {frames} after");
        let mut harness = typed_in_its_box("3.1");
        question(&mut harness);
        steps(&mut harness, frames);
        press(&mut harness, &[key]);
        steps(&mut harness, 4);
        assert!(says(&harness, ASKED), "CONTROL, {case}: the question is open");
        assert_eq!(split(&harness), in_its_box::SPLIT, "{case}");
        assert!(holds(&harness, "3.1"), "{case}: the field holds what is typed");
        assert_eq!(on_a_button(&harness), button, "{case}: whether a button of the question has the keyboard");
        close_question(&mut harness);
        press(&mut harness, &[Key::Enter]);
        assert_eq!(split(&harness), split_with("3.1"), "{case}: Enter once the question is closed");
    }
}

/// Tab in the frame after a question comes gives the keyboard to the first row of the list under the field of a source. That row is
/// drawn after the field, and loses the keyboard as it is drawn, since it is behind the question too: it took nothing from the field,
/// which writes nothing. With no question, the same Tab reaches the row and ends the edit, which writes the field.
#[test]
fn tab_to_a_row_behind_a_question_writes_nothing_from_its_field() {
    for asked in [false, true] {
        let mut harness = source_of_an_arm();
        let before = text_of(&harness, arms::path());
        typed(&mut harness, "gain");
        if asked {
            question(&mut harness);
            steps(&mut harness, 1);
        }
        let event = egui::Event::Key { key: Key::Tab, physical_key: Some(Key::Tab), pressed: true, repeat: false, modifiers: Modifiers::NONE };
        harness.input_mut().events.push(event);
        steps(&mut harness, 1);
        let on_the_row = harness.query_all_by_label("gain").any(|node| node.is_focused());
        assert_eq!(on_the_row, !asked, "CONTROL, a question in front: {asked}: whether the row has the keyboard");
        steps(&mut harness, 4);
        assert_eq!(says(&harness, ASKED), asked, "CONTROL: the question is open");
        let expected = if asked { before } else { arms::with_arm("gain => yield 0.0") };
        assert_eq!(body_of(&text_of(&harness, arms::path())), expected, "a question in front: {asked}");
        assert!(!asked || holds(&harness, "gain"), "the field behind the question holds what is typed");
    }
}

/// What ends the edit of a field in these tests.
#[derive(Clone, Copy, Debug)]
enum End {
    Enter,
    /// A click on the empty canvas.
    Elsewhere,
    /// `5` typed first, where the cursor was, then Enter.
    TypedOn,
}

/// The file once `end` ends the edit of a field that holds `3.1`, its cursor before the `1`.
fn ended_by(harness: &mut Harness<'_, State>, end: End) -> String {
    match end {
        End::Enter => press(harness, &[Key::Enter]),
        End::Elsewhere => {
            let corner = screen_of(harness, "p", "p, string.split")(egui::Pos2::ZERO);
            click_at(harness, corner + egui::vec2(4.0, 4.0), Modifiers::NONE);
        }
        End::TypedOn => {
            typed(harness, "5");
            press(harness, &[Key::Enter]);
        }
    }
    steps(harness, 4);
    split(harness)
}

/// Each end of an edit, with what it writes.
const ENDS: [(End, &str); 3] = [(End::Enter, "3.1"), (End::Elsewhere, "3.1"), (End::TypedOn, "3.51")];

/// With no dialog, Enter and a click elsewhere write a field in place, and what is typed goes in at its cursor.
#[test]
fn enter_and_a_click_elsewhere_write_a_field() {
    for (end, value) in ENDS {
        let mut harness = typed_in_its_box("3.1");
        press(&mut harness, &[Key::ArrowLeft]);
        assert_eq!(ended_by(&mut harness, end), split_with(value), "{end:?}");
    }
}

/// Each dialog that comes up with no press on the window, closed by its button, and the question of consent by Escape: closing the
/// dialog writes nothing, then or some frames later, and the field has the keyboard again, its cursor where it was.
#[test]
fn a_field_goes_on_once_a_dialog_is_closed() {
    let clicked = |dialog: &str| dialog == "Settings";
    let by_escape: Dialog = ("the question of consent, closed by Escape", consent, "claude wants to reach real hardware", None);
    // `Settings` by its command: its search takes the keyboard, and gives it back.
    let settings = |close| -> Dialog { ("Settings, by its command", |harness| harness.state_mut().ide.ask("ide.settings"), "Block fill", close) };
    let more = [by_escape, settings(Some("Close")), settings(None)];
    for (dialog, open, shows, close) in DIALOGS.into_iter().filter(|(dialog, ..)| !clicked(dialog)).chain(more) {
        for (end, value) in ENDS {
            let case = format!("{dialog}, {end:?}");
            let mut harness = typed_in_its_box("3.1");
            press(&mut harness, &[Key::ArrowLeft]);
            open(&mut harness);
            steps(&mut harness, 4);
            assert!(says(&harness, shows), "CONTROL, {case}: the dialog is open");
            close_by(&mut harness, close);
            assert!(!says(&harness, shows), "CONTROL, {case}: the dialog is closed");
            // `TypedOn` types right after the close.
            if !matches!(end, End::TypedOn) {
                steps(&mut harness, 6);
            }
            assert_eq!(split(&harness), in_its_box::SPLIT, "{case}: the dialog wrote the field");
            assert!(holds(&harness, "3.1"), "{case}: the field holds what is typed");
            assert_eq!(ended_by(&mut harness, end), split_with(value), "{case}: once the dialog is closed");
        }
    }
}

/// The file once a question comes up over the field open in `harness` and is closed, then `5` is typed and entered.
fn typed_over_after_a_question(harness: &mut Harness<'_, State>) -> String {
    question(harness);
    steps(harness, 4);
    assert!(says(harness, ASKED), "CONTROL: the question is open");
    close_question(harness);
    assert!(!says(harness, ASKED), "CONTROL: the question is closed");
    typed(harness, "5");
    press(harness, &[Key::Enter]);
    steps(harness, 4);
    split(harness)
}

/// A field just opened has all of its text selected, and a question leaves it so: what is typed once the question is closed
/// replaces the text.
#[test]
fn a_field_just_opened_is_typed_over_once_a_question_is_closed() {
    let mut harness = constant_at("100 %");
    assert!(holds(&harness, "2.0"), "CONTROL: the field is open, with the constant");
    assert_eq!(typed_over_after_a_question(&mut harness), split_with("5"));
}

/// A refusal selects all of the text of its field again, and a question leaves it so: what is typed once the question is closed
/// replaces the text refused.
#[test]
fn a_field_refused_is_typed_over_once_a_question_is_closed() {
    let mut harness = typed_in_its_box("3.0 +");
    press(&mut harness, &[Key::Enter]);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "input.set_constant"), 1, "CONTROL: the field is sent");
    assert_eq!(split(&harness), in_its_box::SPLIT, "CONTROL: `3.0 +` reads as no value");
    assert!(holds(&harness, "3.0 +"), "CONTROL: the field refused stays open");
    assert_eq!(typed_over_after_a_question(&mut harness), split_with("5"));
}

/// The command palette, opened over a field in place, takes the keyboard for its search, and that ends the edit: the field is
/// written, and a command chosen there acts on the text written. A field refused then does not take the keyboard back from the
/// search, and takes it once the palette is closed, all of its text selected.
#[test]
fn the_palette_over_a_field_writes_it() {
    let mut harness = typed_in_its_box("3.1");
    open_palette(&mut harness);
    steps(&mut harness, 4);
    assert!(palette_open(&harness));
    assert_eq!(split(&harness), split_with("3.1"));
    let mut harness = typed_in_its_box("3.0 +");
    open_palette(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(split(&harness), in_its_box::SPLIT, "`3.0 +` reads as no value");
    assert!(holds(&harness, "3.0 +"), "the field refused stays open");
    assert!(palette_field(&harness).is_focused(), "the search has the keyboard");
    assert_eq!(sent(&harness, "input.set_constant"), 1, "the field is sent once");
    press(&mut harness, &[Key::Escape]);
    assert!(!palette_open(&harness));
    typed(&mut harness, "3.1");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(split(&harness), split_with("3.1"), "once the palette is closed");
}

/// The field of [`source_of_an_arm`], the source `gain` clicked in its list in the frame where a question comes: the field holds it, and
/// waits behind the question for the keyboard.
fn source_clicked_as_a_question_comes() -> Harness<'static, State> {
    let mut harness = source_of_an_arm();
    let row = harness
        .query_all_by(|node| node.role() == egui::accesskit::Role::Button && node.label().is_some_and(|label| label == "gain"))
        .map(|node| node.rect().center())
        .next()
        .expect("the row `gain` under the field");
    let before = text_of(&harness, arms::path());
    question(&mut harness);
    let button = |pressed| egui::Event::PointerButton { pos: row, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(row), button(true), button(false)]);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED) && holds(&harness, "gain"), "the question is open, and the field holds the source clicked");
    assert_eq!(text_of(&harness, arms::path()), before, "nothing is written behind the question");
    harness
}

/// `Save`, run from the palette over a question, enters the field as Enter does. It also enters a source clicked in the list of a
/// field in the frame where the question comes.
#[test]
fn save_from_the_palette_over_a_question_writes_a_field() {
    let mut harness = typed_in_its_box("3.1");
    question(&mut harness);
    steps(&mut harness, 4);
    run_in_palette(&mut harness, "ide.save {}");
    assert!(says(&harness, ASKED), "the question is still open");
    assert_eq!(split(&harness), split_with("3.1"));

    let mut harness = source_clicked_as_a_question_comes();
    run_in_palette(&mut harness, "ide.save {}");
    assert_eq!(body_of(&text_of(&harness, arms::path())), arms::with_arm("gain => yield 0.0"));
}

/// A field that a command opens while a question is up stands in front of the question, as a list does, though the canvas is
/// behind: the field takes the keyboard, and Enter writes it.
#[test]
fn a_field_opened_in_front_of_a_question_takes_the_keyboard() {
    let mut harness = window(&[]);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    question(&mut harness);
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.rename");
    steps(&mut harness, 4);
    typed(&mut harness, "volts");
    assert!(says(&harness, ASKED) && holds(&harness, "volts"), "the question is open, and the field holds what is typed");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(
        body_of(&text_of(&harness, "/p/main.lcf")),
        MAIN.replace("a = core.mul", "volts = core.mul").replace("core.add(a,", "core.add(volts,")
    );
}

/// A window on [`structures::H`], the pointer on its empty canvas.
fn on_the_empty_canvas() -> Harness<'static, State> {
    let mut harness = structures::on_h();
    let at = structures::unit(&harness, structures::EMPTY);
    click_at(&mut harness, at, Modifiers::NONE);
    harness
}

/// Space, then Enter on the first structure of the list: a `match` held as the tool of the canvas.
fn holding_a_match() -> Harness<'static, State> {
    let mut harness = on_the_empty_canvas();
    press(&mut harness, &[Key::Space, Key::Enter]);
    harness
}

/// Whether the `match` is held as the tool, and nothing is written.
fn holds_the_match(harness: &Harness<'_, State>) -> bool {
    let before = format!("{}{}", structures::H, structures::LAYOUT);
    says(harness, "match: click the first corner") && text_of(harness, structures::path()) == before
}

/// Enter places the structure held at the pointer, at its default size: an empty `match` (commands.md 9.6).
fn enter_places_the_match(harness: &mut Harness<'_, State>) {
    press(harness, &[Key::Enter]);
    steps(harness, 3);
    let line = "    #match_node: _ = match ? {\n        _ => {\n        }\n    }\n";
    assert_eq!(structures::without(harness, line), structures::H);
}

/// A `match` held as the tool of the canvas when the question of an agent comes: Enter behind the question places no structure,
/// and the tool stays held. With no question, and once the question is closed, Enter places it.
#[test]
fn enter_behind_a_question_places_no_structure_held_as_the_tool() {
    let mut harness = holding_a_match();
    assert!(holds_the_match(&harness), "CONTROL: the tool is held");
    enter_places_the_match(&mut harness);
    for frames in [1, 4] {
        let mut harness = holding_a_match();
        question(&mut harness);
        steps(&mut harness, frames);
        press(&mut harness, &[Key::Enter]);
        assert!(says(&harness, ASKED), "CONTROL, {frames} after: the question is open");
        assert!(holds_the_match(&harness), "{frames} after: Enter behind the question");
        close_question(&mut harness);
        enter_places_the_match(&mut harness);
    }
}

/// The canvas that holds a structure leaves the keyboard to the question: Tab goes to a button of the question.
#[test]
fn tab_behind_a_question_reaches_its_buttons_from_a_structure_held() {
    let mut harness = holding_a_match();
    question(&mut harness);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED) && holds_the_match(&harness), "CONTROL: the question is open, and the tool is held");
    press(&mut harness, &[Key::Tab]);
    assert!(on_a_button(&harness));
}

/// A structure chosen in a list in front of a question: the canvas behind the question asks for the keyboard in the next frame,
/// and Enter in that frame places nothing.
#[test]
fn a_structure_chosen_in_front_of_a_question_is_not_placed_behind_it() {
    let mut harness = on_the_empty_canvas();
    question(&mut harness);
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.quick_insert");
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED) && shows(&harness, "match"), "CONTROL: the list is open, and the question");
    // One frame each: the list takes the first Enter, and the canvas would take the second.
    for _ in 0..2 {
        for pressed in [true, false] {
            let event = egui::Event::Key { key: Key::Enter, physical_key: Some(Key::Enter), pressed, repeat: false, modifiers: Modifiers::NONE };
            harness.input_mut().events.push(event);
        }
        steps(&mut harness, 1);
    }
    steps(&mut harness, 4);
    assert!(holds_the_match(&harness));
    close_question(&mut harness);
    enter_places_the_match(&mut harness);
}

/// A dialog stays in the window of the project when that is a narrow column (ide.md 9): the question about what a run of an
/// agent reaches shows what it reaches and its three answers, the palette its rows and their keys, a card its buttons.
#[test]
fn a_dialog_stays_in_a_window_as_narrow_as_a_column() {
    use labcraft_engine::consent::{Asked, Reaches};
    let inside = |harness: &Harness<'_, State>, label: &str| {
        // The lowest: a button of the toolbar can have the name of a row of the palette.
        let found = harness.query_all_by_label(label).map(|node| node.rect());
        let rect = found.max_by(|a, b| a.top().total_cmp(&b.top())).unwrap_or_else(|| panic!("no {label}"));
        assert!(rect.left() >= 0.0 && rect.right() <= harness.ctx.content_rect().right(), "{label}: {rect:?}");
    };
    for width in [280.0, 340.0] {
        let mut harness = harness(fake());
        harness.set_size(egui::vec2(width, 800.0));
        steps(&mut harness, 3);
        let given = "TCPIP0::a-host-with-a-long-name.example::5025::SOCKET";
        let reaches = Reaches::Endpoint { endpoint: "tcp:a-host-with-a-long-name.example:5025".to_owned(), given: given.to_owned() };
        let asked = Asked { id: 1, run: "r3".to_owned(), client: "claude".to_owned(), project: Some("/p".into()), reaches, seconds_left: 58 };
        harness.state_mut().ide.set_consent_questions(vec![asked]);
        steps(&mut harness, 4);
        for label in ["tcp:a-host-with-a-long-name.example:5025", given, "Refuse", "Until the window closes", "For this run"] {
            inside(&harness, label);
        }
        harness.get_by_label("Refuse").click();
        steps(&mut harness, 4);
        palette_key(&mut harness);
        steps(&mut harness, 3);
        for label in ["About LabCraft", "Actual size"] {
            inside(&harness, label);
        }
        harness.key_press(Key::Escape);
        run_in_palette(&mut harness, "ide.about {}");
        for label in ["See it on the web", "Close"] {
            inside(&harness, label);
        }
    }
}

/// How many commands that can change a file the window sent.
fn edits_sent(harness: &Harness<'_, State>) -> usize {
    harness.state().host.sent.borrow().iter().filter(|(id, params)| labcraft_engine::gesture::waits(id, params)).count()
}

/// Another window has the focus for a while, with a question that comes meanwhile, that goes, that does both, or with none: a field in
/// place keeps its text and writes nothing. Once the window has the focus again and no question is in front, what is typed goes on at its
/// cursor, and its key writes the field once.
#[test]
fn a_field_in_place_goes_on_once_its_window_has_the_focus_again() {
    let mut wrong = Vec::new();
    for InPlace { name, open, file, typed: text, written, held } in fields_in_place() {
        let (half, rest) = text.split_at(text.len() - 1);
        for asked in [[false, false, false], [false, true, true], [false, true, false], [true, false, false]] {
            let case = format!("{name}, a question before, meanwhile and after: {asked:?}");
            let mut harness = open();
            typed(&mut harness, half);
            let (before, edits) = (text_of(&harness, file), edits_sent(&harness));
            another_window_has_the_focus(&mut harness, asked);
            if text_of(&harness, file) != before || edits_sent(&harness) != edits || !holds(&harness, half) {
                wrong.push(format!("{case}: written, or its text lost, while another window has the focus"));
                continue;
            }
            the_window_has_the_focus_again(&mut harness);
            typed(&mut harness, rest);
            harness.key_press_modifiers(held, Key::Enter);
            steps(&mut harness, 4);
            let (after, times) = (text_of(&harness, file), edits_sent(&harness) - edits);
            if body_of(&after) != body_of(&written) || times != 1 {
                wrong.push(format!("{case}: expected {written:?}, the file holds {after:?}, sent {times} times"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A question comes, and quick insertion opens in front of it, by its command, with `mul` typed in its search. Whether the list has that.
fn list_in_front_of_a_question(harness: &mut Harness<'_, State>) -> bool {
    question(harness);
    steps(harness, 4);
    harness.state_mut().ide.ask("ide.quick_insert");
    steps(harness, 4);
    typed(harness, "mul");
    says(harness, ASKED) && holds(harness, "mul")
}

/// A field in place of the canvas is open when a question comes, and quick insertion opens in front of the question, by its command: once
/// the question is closed, what is typed still goes to the search of the list, and the edit of the field ends as on a click elsewhere,
/// which writes it once.
#[test]
fn a_list_in_use_keeps_the_keyboard_from_a_field_in_place_once_a_question_is_closed() {
    let mut wrong = Vec::new();
    for InPlace { name, open, file, typed: text, written, .. } in fields_in_place() {
        let mut harness = open();
        typed(&mut harness, text);
        let edits = edits_sent(&harness);
        if !list_in_front_of_a_question(&mut harness) || !holds(&harness, text) || edits_sent(&harness) != edits {
            wrong.push(format!("CONTROL, {name}: the list is open in front of the question, and the field open still, not written"));
            continue;
        }
        close_question(&mut harness);
        typed(&mut harness, "zz");
        steps(&mut harness, 4);
        let (kept, after, times) = (holds(&harness, "mulzz"), text_of(&harness, file), edits_sent(&harness) - edits);
        if !kept || body_of(&after) != body_of(&written) || times != 1 {
            wrong.push(format!("{name}: the list holds what is typed: {kept}, sent {times} times, expected {written:?}, the file holds {after:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A source clicked in the list of its field as a question comes: the field waits for the keyboard since then, but leaves it to a list in
/// use once the question is closed, and is written once.
#[test]
fn a_source_clicked_as_a_question_comes_is_written_under_a_list_in_use() {
    let mut harness = source_clicked_as_a_question_comes();
    assert!(list_in_front_of_a_question(&mut harness), "CONTROL: the list is open in front of the question");
    close_question(&mut harness);
    typed(&mut harness, "zz");
    steps(&mut harness, 4);
    let found = (holds(&harness, "mulzz"), sent(&harness, "structure.set_patterns"));
    assert_eq!(found, (true, 1), "whether the list holds what is typed, and how many times the field is sent");
    assert_eq!(body_of(&text_of(&harness, arms::path())), arms::with_arm("gain => yield 0.0"));
}

/// A field in place with nothing typed in it closes once the question is closed, if a list is in use: it writes nothing, and the list keeps
/// the keyboard.
#[test]
fn a_field_in_place_left_as_it_was_closes_under_a_list_in_use_once_a_question_is_closed() {
    let mut harness = constant_at("100 %");
    assert!(list_in_front_of_a_question(&mut harness), "CONTROL: the list is open in front of the question");
    close_question(&mut harness);
    typed(&mut harness, "zz");
    steps(&mut harness, 4);
    let open = harness.state_mut().ide.shown_canvas("main").is_some_and(|(canvas, _)| canvas.field_open());
    let found = (holds(&harness, "mulzz"), open, edits_sent(&harness));
    assert_eq!(found, (true, false, 0), "whether the list holds what is typed, whether the field is open, how many times it is sent");
}

/// Enter and Escape close a field in place, and the canvas has the keyboard again: Ctrl+A selects every node.
#[test]
fn the_canvas_has_the_keyboard_again_once_a_field_in_place_closes() {
    for (key, value) in [(Key::Enter, "3.1"), (Key::Escape, "2.0")] {
        let mut harness = typed_in_its_box("3.1");
        press(&mut harness, &[key]);
        steps(&mut harness, 4);
        assert_eq!(split(&harness), split_with(value), "CONTROL, {key:?}: the field is closed");
        assert!(selection(&harness).nodes.len() < 2, "CONTROL, {key:?}: not every node is selected");
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 3);
        assert_eq!(selection(&harness).nodes.len(), 2, "{key:?}");
    }
}

/// Escape in the frame in which the question goes away, or in the next one, in which the field takes the keyboard back, closes the list in
/// front, and not the field: its key still writes what was typed, once.
#[test]
fn escape_as_a_question_is_closed_closes_the_list_and_not_the_field_in_place() {
    let mut wrong = Vec::new();
    for InPlace { name, open, file, typed: text, written, held } in fields_in_place() {
        for frames in [0, 1] {
            let case = format!("{name}, {frames} after");
            let mut harness = open();
            typed(&mut harness, text);
            let edits = edits_sent(&harness);
            if !list_in_front_of_a_question(&mut harness) {
                wrong.push(format!("CONTROL, {case}: the list is open in front of the question"));
                continue;
            }
            harness.state_mut().ide.set_agent_questions(Vec::new());
            steps(&mut harness, frames);
            for pressed in [true, false] {
                let event =
                    egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed, repeat: false, modifiers: Modifiers::NONE };
                harness.input_mut().events.push(event);
            }
            steps(&mut harness, 4);
            if holds(&harness, "mul") || !holds(&harness, text) || edits_sent(&harness) != edits {
                let (list, field, times) = (holds(&harness, "mul"), holds(&harness, text), edits_sent(&harness) - edits);
                wrong.push(format!("{case}: the list is open: {list}, the field holds its text: {field}, sent {times} times"));
                continue;
            }
            harness.key_press_modifiers(held, Key::Enter);
            steps(&mut harness, 4);
            let (after, times) = (text_of(&harness, file), edits_sent(&harness) - edits);
            if body_of(&after) != body_of(&written) || times != 1 {
                wrong.push(format!("{case}: expected {written:?}, the file holds {after:?}, sent {times} times"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The command of a field in place that a list in use ends once the question is closed can be refused: the list keeps the keyboard while it
/// is open, and the field, open still with its text, has it once the list is closed, all of its text selected.
#[test]
fn a_field_in_place_refused_under_a_list_in_use_leaves_it_the_keyboard() {
    let mut harness = typed_in_its_box("3.0 +");
    assert!(list_in_front_of_a_question(&mut harness), "CONTROL: the list is open in front of the question");
    close_question(&mut harness);
    typed(&mut harness, "zz");
    steps(&mut harness, 4);
    let found = (holds(&harness, "mulzz"), sent(&harness, "input.set_constant"), holds(&harness, "3.0 +"));
    assert_eq!(found, (true, 1, true), "whether the list holds what is typed, how many times the field is sent, whether it holds its text");
    assert_eq!(split(&harness), in_its_box::SPLIT, "CONTROL: `3.0 +` reads as no value");
    press(&mut harness, &[Key::Escape]);
    assert!(!holds(&harness, "mulzz") && holds(&harness, "3.0 +"), "Escape closes the list, and not the field");
    typed(&mut harness, "3.1");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(split(&harness), split_with("3.1"), "once the list is closed");
}

/// With no list, a field that a click on the canvas ends and whose command is refused takes the keyboard back from the canvas.
#[test]
fn a_field_in_place_refused_takes_the_keyboard_from_the_canvas() {
    let mut harness = typed_in_its_box("3.0 +");
    assert_eq!(ended_by(&mut harness, End::Elsewhere), in_its_box::SPLIT, "CONTROL: `3.0 +` reads as no value");
    assert_eq!(sent(&harness, "input.set_constant"), 1, "CONTROL: the click sends the field");
    typed(&mut harness, "3.1");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(split(&harness), split_with("3.1"));
}

/// The field of a source has a list of its own under it: open still under a list in use, since its command is refused, it leaves that list
/// the arrows, and Enter sends what it holds once the list is closed, and not a row chosen meanwhile.
#[test]
fn the_sources_of_a_field_refused_leave_the_arrows_to_a_list_in_use() {
    let mut harness = source_of_an_arm();
    typed(&mut harness, "gain(");
    assert!(list_in_front_of_a_question(&mut harness), "CONTROL: the list is open in front of the question");
    close_question(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "structure.set_patterns"), 1, "the field is sent once");
    assert!(holds(&harness, "gain("), "CONTROL: `gain(` reads as no arm, and the field stays open");
    press(&mut harness, &[Key::ArrowDown, Key::Escape]);
    assert!(!holds(&harness, "mul"), "CONTROL: the list is closed");
    press(&mut harness, &[Key::Enter]);
    steps(&mut harness, 4);
    assert_eq!((holds(&harness, "gain("), sent(&harness, "structure.set_patterns")), (true, 2));
}

/// Whether quick insertion is open: its search is empty, and says what goes there.
pub(super) fn quick_insertion_open(harness: &Harness<'_, State>) -> bool {
    use egui_kittest::kittest::NodeT as _;
    let hints = ["A function, a type or a value: 240 V", "What gives this input its value", "What takes this value", "What goes into this wire"];
    let mut fields = harness.query_all_by_role(egui::accesskit::Role::TextInput);
    fields.any(|field| field.accesskit_node().placeholder().is_some_and(|said| hints.contains(&said)))
}

/// Escape, in quick insertion, then Ctrl+A, which selects the two nodes of the diagram.
fn escape_then_ctrl_a(harness: &mut Harness<'_, State>) {
    assert!(quick_insertion_open(harness), "CONTROL: quick insertion is open");
    press(harness, &[Key::Escape]);
    steps(harness, 4);
    assert!(!harness.state_mut().ide.shown_canvas("main").unwrap().0.field_open(), "CONTROL: the field is closed too");
    assert!(selection(harness).nodes.len() < 2, "CONTROL: not every node is selected");
    let open = quick_insertion_open(harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(harness, 3);
    assert_eq!(selection(harness).nodes.len(), 2, "how many nodes Ctrl+A selects, with quick insertion open: {open}");
}

/// The value of a constant is being typed in its box, and quick insertion opens over it, by its command, and is closed some frames later.
#[test]
fn ctrl_a_selects_every_node_once_quick_insertion_over_a_field_is_closed() {
    for frames in 2..=6 {
        let mut harness = typed_in_its_box("3.1");
        harness.state_mut().ide.ask("ide.quick_insert");
        steps(&mut harness, frames);
        escape_then_ctrl_a(&mut harness);
        assert_eq!(split(&harness), split_with("3.1"), "{frames} frames: the field is written");
    }
}

/// The question of an agent comes over the field, quick insertion opens in front of the question, and the question is closed first.
#[test]
fn ctrl_a_selects_every_node_once_quick_insertion_opened_in_front_of_a_question_is_closed() {
    let mut harness = typed_in_its_box("3.1");
    question(&mut harness);
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.quick_insert");
    steps(&mut harness, 4);
    close_question(&mut harness);
    steps(&mut harness, 4);
    escape_then_ctrl_a(&mut harness);
}
