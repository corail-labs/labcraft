//! What the window does with an edit already under way when the diagram locks. A list is open, a run of Ctrl and the arrows
//! goes on, or the copy of a cut or of a duplicate is on its way, while the function draws; then its text no longer parses, or
//! it no longer draws and its drawing is kept. Nothing is written, no step is made, and the window says why; a copy alone,
//! which edits nothing, still goes on the clipboard. A rename from `Project` names the file, and the type of an input is in its
//! signature, so only a text that does not parse refuses them. An edit of the block of a function called writes in the file of that function, so the text of that
//! function refuses it too, though the diagram shown is that of its caller. What is expected is worked out by hand from
//! commands.md 9.1 and ide.md 3: the file and the history as they were before, and the reason once more than where the
//! diagram itself shows it.

use super::*;

/// [`MAIN`], with an error whose category is picked in a list.
const CATEGORY: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: f64) -> (y: f64, b: error) {\n    a = core.mul(x, 2.0)\n    b = errors.make(io.timeout)\n    y = core.add(a, 1.0)\n}\n";
/// The node `a` of [`MAIN`], with a struct whose fields fit the input of `under`.
const FIELDS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, step: Step, volts: f64[V]) -> (a: f64, under: bool) {\n    a = core.mul(x, 2.0)\n    under = core.lt(volts, ?)\n}\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V] }\n";

/// `main` calls `helper`, a function of the project.
const CALLER: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = helper(x)\n    y = core.add(a, 1.0)\n}\n";
/// The file of `helper`, whose block has 4 places on the left, its input `x` on the first (spec 11.2).
const CALLED: &str =
    "labcraft 1\n\nuse core\n\nfn helper(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n\nterminals {\n    left 4\n    left 1 x\n}\n";

const PATH: &str = "/p/main.lcf";
const CALLED_PATH: &str = "/p/helper.lcf";

/// Why the diagram of `main` is locked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lock {
    /// The text typed in its view `Text` does not parse.
    Text,
    /// Its file holds an error that the drawing cannot get past.
    Kept,
}

impl Lock {
    fn why(self) -> &'static str {
        match self {
            Lock::Text => "The text does not read: fix it in the view Text",
            Lock::Kept => "This function does not draw now: its drawing is not the file, see Problems",
        }
    }

    /// The times the window shows the reason once something is refused: the notice, and for a text that does not parse the
    /// line over the diagram, there before any refusal.
    fn shown(self) -> usize {
        match self {
            Lock::Text => 2,
            Lock::Kept => 1,
        }
    }
}

/// The diagram of `main`, whose file holds `text`, drawn and not locked yet. For [`Lock::Text`], a text that does not parse is
/// typed, and the answer of the session that says so is held until [`breaks`].
fn on(text: &str, lock: Lock) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[(PATH, text), ("/p/Step.lct", STEP)]));
    if lock == Lock::Text {
        *harness.state().host.hold.borrow_mut() = Some("text.save");
        types_what_does_not_parse(&mut harness, "main");
        assert_eq!(harness.state().host.held.borrow().len(), 1, "the text typed is sent, its answer held");
        execute(&mut harness, "view.set_view", &json!({ "function": "main", "view": "diagram" }));
    }
    harness
}

pub(super) fn execute(harness: &mut Harness<'_, State>, id: &str, params: &Value) {
    harness.state().host.session.borrow_mut().execute(id, params).unwrap();
    steps(harness, 4);
}

/// `fn (` typed at the end of the text of `function`, in its view `Text`.
fn types_what_does_not_parse(harness: &mut Harness<'_, State>, function: &str) {
    execute(harness, "view.set_view", &json!({ "function": function, "view": "text" }));
    let field = format!("Text of {function}.lcf");
    harness.get_by_label(&field).click();
    steps(harness, 1);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
    steps(harness, 1);
    harness.get_by_label(&field).type_text("fn (");
    steps(harness, 5);
}

/// The diagram locks, from the next frame on.
fn breaks(harness: &Harness<'_, State>, text: &str, lock: Lock) {
    let host = &harness.state().host;
    match lock {
        Lock::Text => {
            *host.hold.borrow_mut() = None;
            host.release();
        }
        Lock::Kept => {
            // `x` is defined twice, `LC2012`, which the drawing cannot get past (cli.md 7.1).
            let broken = text.replace("core.mul(x, 2.0)", "core.mul(x, 2.0)\n    x = 3.0");
            let mut session = host.session.borrow_mut();
            session.execute("file.write", &json!({ "path": "main.lcf", "text": broken })).unwrap();
            session.files_changed();
            assert!(session.view().main.kept, "the last drawing is kept");
        }
    }
}

fn says(harness: &Harness<'_, State>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// The file of `main`, and the steps of the history.
fn written(harness: &Harness<'_, State>) -> (Option<String>, Value) {
    let history = harness.state().host.session.borrow_mut().execute("history.list", &json!({})).unwrap();
    (file(harness, PATH), history)
}

/// Nothing is written since `before`, and the reason of `lock` is said.
fn refused(harness: &Harness<'_, State>, before: &(Option<String>, Value), lock: Lock) {
    assert_eq!(written(harness), *before, "{lock:?}: nothing is written");
    assert_eq!(harness.query_all_by_label(lock.why()).count(), lock.shown(), "{lock:?}: the window says why");
}

/// `opens` a list, which shows `row`, on the diagram of `text`; the diagram locks, for each reason in turn; `chooses` is
/// refused, and closes the list.
fn refuses_the_choice(text: &str, row: &str, opens: impl Fn(&mut Harness<'_, State>), chooses: impl Fn(&mut Harness<'_, State>)) {
    for lock in [Lock::Text, Lock::Kept] {
        let mut harness = on(text, lock);
        opens(&mut harness);
        breaks(&harness, text, lock);
        steps(&mut harness, 2);
        assert!(says(&harness, row), "{lock:?}: the list is open on `{row}`");
        let before = written(&harness);
        chooses(&mut harness);
        refused(&harness, &before, lock);
        assert!(!says(&harness, row), "{lock:?}: the list closes");
    }
}

fn enter(harness: &mut Harness<'_, State>) {
    harness.key_press(Key::Enter);
    steps(harness, 4);
}

fn types(harness: &mut Harness<'_, State>, text: &str) {
    harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
    steps(harness, 3);
}

/// Quick insertion on the empty canvas, `searched` typed in it. The click stays clear of the bottom of the canvas, since the
/// notice of a refusal moves the drawing down.
pub(super) fn quick(harness: &mut Harness<'_, State>, searched: &str) {
    let (on_a, _) = canvas_element(harness, "a, core.mul");
    click_at(harness, on_a + egui::vec2(40.0, 160.0), Modifiers::NONE);
    harness.key_press(Key::Space);
    steps(harness, 3);
    assert!(says(harness, "Structures"), "quick insertion is open");
    types(harness, searched);
}

/// A press of `key`, in one frame.
fn press(harness: &mut Harness<'_, State>, key: Key, modifiers: Modifiers) {
    harness.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    steps(harness, 1);
}

#[test]
fn quick_insertion_adds_no_node() {
    refuses_the_choice(MAIN, "core.abs", |harness| quick(harness, "abs"), enter);
}

/// The list of types, which would ask for the type of a notifier, does not open for an insertion refused.
#[test]
fn quick_insertion_asks_no_type_for_a_notifier() {
    let chooses = |harness: &mut Harness<'_, State>| {
        enter(harness);
        assert!(!says(harness, "The type of notifier.new"), "no list of types");
    };
    refuses_the_choice(MAIN, "notifier.new", |harness| quick(harness, "notifier.new"), chooses);
}

/// At rest, the structures are the first line of the list, which Enter chooses (notation 2.7).
#[test]
fn quick_insertion_takes_no_structure() {
    let chooses = |harness: &mut Harness<'_, State>| {
        enter(harness);
        assert!(!harness.state_mut().ide.shown_canvas("main").unwrap().0.draws_structure(), "no structure waits for its corners");
    };
    refuses_the_choice(MAIN, "Structures", |harness| quick(harness, ""), chooses);
}

#[test]
fn quick_insertion_leaves_no_wire_open() {
    let opens = |harness: &mut Harness<'_, State>| {
        let (from, _) = canvas_element(harness, "output result of a, f64");
        start_wire_at(harness, from);
        let there = from + egui::vec2(80.0, 160.0);
        harness.input_mut().events.push(egui::Event::PointerMoved(there));
        steps(harness, 1);
        click_with(harness, there, egui::PointerButton::Secondary, Modifiers::NONE);
    };
    let chooses = |harness: &mut Harness<'_, State>| {
        harness.get_by_label("Leave the wire open").click();
        steps(harness, 4);
    };
    refuses_the_choice(MAIN, "Leave the wire open", opens, chooses);
}

/// The range typed is the first row of the list of values of a `for` (notation 2.6).
#[test]
fn the_list_of_values_makes_no_structure() {
    let opens = |harness: &mut Harness<'_, State>| {
        let (on_a, _) = canvas_element(harness, "a, core.mul");
        click_at(harness, on_a, Modifiers::NONE);
        harness.state_mut().ide.ask("ide.surround_for");
        steps(harness, 3);
        types(harness, "0..3");
    };
    refuses_the_choice(MAIN, "0..3", opens, enter);
}

/// The insertion of a notifier, which waits for its type, is given up with it.
#[test]
fn the_list_of_types_adds_no_notifier() {
    let opens = |harness: &mut Harness<'_, State>| {
        quick(harness, "notifier.new");
        enter(harness);
    };
    refuses_the_choice(MAIN, "The type of notifier.new", opens, |harness| type_then_enter(harness, "f64"));
}

/// Once the function draws again, a notifier asks for its type as before: the one refused waits for none.
#[test]
fn a_notifier_refused_leaves_the_next_one_to_ask_its_type() {
    let mut harness = on(MAIN, Lock::Kept);
    quick(&mut harness, "notifier.new");
    enter(&mut harness);
    breaks(&harness, MAIN, Lock::Kept);
    steps(&mut harness, 2);
    let before = written(&harness);
    type_then_enter(&mut harness, "f64");
    refused(&harness, &before, Lock::Kept);
    {
        let mut session = harness.state().host.session.borrow_mut();
        session.execute("file.write", &json!({ "path": "main.lcf", "text": MAIN })).unwrap();
        session.files_changed();
        assert!(!session.view().main.kept, "the function draws again");
    }
    steps(&mut harness, 4);
    assert!(!says(&harness, "Not drawn since the last change"), "the diagram is back");
    quick(&mut harness, "notifier.new");
    assert!(says(&harness, "notifier.new"), "quick insertion is open on it");
    enter(&mut harness);
    assert!(says(&harness, "The type of notifier.new"), "the list of types opens");
}

#[test]
fn the_list_of_types_adds_no_input() {
    let opens = |harness: &mut Harness<'_, State>| {
        let (on_x, _) = canvas_element(harness, "input x, f64");
        click_with(harness, on_x, egui::PointerButton::Secondary, Modifiers::NONE);
        menu_entry(harness, "Add input").click();
        steps(harness, 3);
        type_then_enter(harness, "gain");
    };
    refuses_the_choice(MAIN, "The type of input gain", opens, |harness| type_then_enter(harness, "bool"));
}

/// The type of an output, from the section `Terminals` of the `Inspector` with nothing selected.
#[test]
fn the_list_of_types_changes_no_output() {
    let opens = |harness: &mut Harness<'_, State>| {
        click_role(harness, "output y: f64", egui::accesskit::Role::Button);
    };
    refuses_the_choice(MAIN, "A new type for output y", opens, |harness| type_then_enter(harness, "bool"));
}

/// The type of an input is in the signature, which the file has whatever the drawing kept shows: only a text that does not parse
/// refuses it.
#[test]
fn the_list_of_types_changes_an_input_unless_the_text_does_not_parse() {
    for lock in [Lock::Text, Lock::Kept] {
        let mut harness = on(MAIN, lock);
        click_role(&mut harness, "input x: f64", egui::accesskit::Role::Button);
        breaks(&harness, MAIN, lock);
        steps(&mut harness, 2);
        let before = written(&harness);
        type_then_enter(&mut harness, "bool");
        match lock {
            Lock::Text => refused(&harness, &before, lock),
            Lock::Kept => assert!(file(&harness, PATH).is_some_and(|text| text.contains("fn main(x: bool)")), "{:?}", file(&harness, PATH)),
        }
    }
}

#[test]
fn the_list_of_the_values_of_a_constant_writes_none() {
    let opens = |harness: &mut Harness<'_, State>| {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let b = drawing.placed.iter().find(|placed| placed.name == "b").unwrap();
        let (x, y, width, height) = b.category.as_ref().unwrap().area;
        let at = screen_of(harness, "a", "a, core.mul")(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false), button(true), button(false)]);
        steps(harness, 4);
        types(harness, "string.parse");
    };
    refuses_the_choice(CATEGORY, "string.parse", opens, enter);
}

#[test]
fn the_list_of_the_fields_of_a_struct_wires_none() {
    let opens = |harness: &mut Harness<'_, State>| {
        let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
        let to_screen = screen_of(harness, "under", "under, core.lt");
        let port = |name: &str, input: bool| {
            let port = drawing.ports.iter().find(|port| port.name == name && port.input == input).unwrap();
            to_screen(egui::pos2(port.x as f32, port.y as f32) / 100.0)
        };
        let (step, under) = (port("step", false), port("under.b", true));
        start_wire_at(harness, step);
        harness.input_mut().events.push(egui::Event::PointerMoved(under));
        steps(harness, 2);
        click_at(harness, under, Modifiers::NONE);
        steps(harness, 2);
    };
    refuses_the_choice(FIELDS, ".voltage", opens, enter);
}

/// Where the canvas paints what a run of the arrows moves: the constant of `a`, from that of `y`, which stays, since the
/// notice of a refusal moves the drawing down; and whether a terminal has the mark of its move, a line through the centre of
/// a circle. Read from the shapes, since the tree of AccessKit gives the places of the drawing, which a run does not change.
fn painted(harness: &Harness<'_, State>) -> (egui::Vec2, bool) {
    let shapes = &harness.output().shapes;
    let texts = |wanted: &'static str| {
        shapes.iter().filter_map(move |found| match &found.shape {
            egui::Shape::Text(text) if text.galley.text() == wanted => Some((found.clip_rect, text.pos)),
            _ => None,
        })
    };
    let (canvas, y) = texts("1.0").next().expect("the constant of `y` is painted");
    // The one of the canvas: `Inspector` can show it too.
    let (_, a) = texts("2.0").find(|(clip, _)| *clip == canvas).expect("the constant of `a` is painted");
    let centres: Vec<egui::Pos2> =
        shapes.iter().filter_map(|found| if let egui::Shape::Circle(circle) = &found.shape { Some(circle.center) } else { None }).collect();
    let marked = shapes.iter().filter(|found| found.clip_rect == canvas).any(|found| match &found.shape {
        egui::Shape::LineSegment { points: [from, to], .. } => centres.iter().any(|centre| centre.distance(from.lerp(*to, 0.5)) < 0.5),
        _ => false,
    });
    (a - y, marked)
}

/// A run of Ctrl and `arrow` on `element` goes on while the diagram locks, for each reason in turn; once it `ends`, it is
/// refused, and the canvas paints `element` where it was. A frame of the harness lasts 0.25 s: `ends` takes fewer than the 3 s
/// after which the nodes of a move without an answer go back by themselves.
fn refuses_the_run(element: &str, arrow: Key, ends: impl Fn(&mut Harness<'_, State>)) {
    for lock in [Lock::Text, Lock::Kept] {
        let mut harness = on(MAIN, lock);
        let (at, _) = canvas_element(&harness, element);
        click_at(&mut harness, at, Modifiers::NONE);
        let (a, marked) = painted(&harness);
        let at_rest = |harness: &Harness<'_, State>| {
            let (now, marked_now) = painted(harness);
            (now - a).length() < 1.0 && marked_now == marked
        };
        press(&mut harness, arrow, Modifiers::COMMAND);
        assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Move), "{lock:?}: the run goes on");
        // A node is painted where it goes from the next frame on.
        steps(&mut harness, 1);
        assert!(!at_rest(&harness), "{lock:?}: the run moves `{element}` on the canvas");
        breaks(&harness, MAIN, lock);
        let before = written(&harness);
        ends(&mut harness);
        refused(&harness, &before, lock);
        assert!(at_rest(&harness), "{lock:?}: `{element}` is back where it was");
    }
}

/// Another key ends the run (notation 2.6), here in the frame where the diagram locks.
fn another_key(harness: &mut Harness<'_, State>) {
    press(harness, Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
    steps(harness, 3);
}

/// No key: the run ends by itself, a second after its last press (notation 2.6), when the diagram is locked already.
fn no_key(harness: &mut Harness<'_, State>) {
    steps(harness, 6);
}

#[test]
fn a_run_of_the_arrows_moves_no_node() {
    refuses_the_run("a, core.mul", Key::ArrowRight, another_key);
}

#[test]
fn a_run_of_the_arrows_moves_no_terminal() {
    refuses_the_run("input x, f64", Key::ArrowDown, another_key);
}

#[test]
fn a_run_that_ends_by_itself_moves_no_node() {
    refuses_the_run("a, core.mul", Key::ArrowRight, no_key);
}

#[test]
fn a_run_that_ends_by_itself_moves_no_terminal() {
    refuses_the_run("input x, f64", Key::ArrowDown, no_key);
}

/// `main` renamed `renamed` in the field of its line in `Project` (ide.md 4), opened and typed before the diagram locks.
fn rename(lock: Lock) -> (Harness<'static, State>, (Option<String>, Value)) {
    let mut harness = on(MAIN, lock);
    harness.state_mut().ide.ask("function.rename");
    steps(&mut harness, 3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 1);
    types(&mut harness, "renamed");
    breaks(&harness, MAIN, lock);
    steps(&mut harness, 2);
    let before = written(&harness);
    enter(&mut harness);
    (harness, before)
}

/// The reason shows under the field, which stays open with the name typed.
#[test]
fn a_rename_from_project_is_refused_while_the_text_does_not_parse() {
    let (harness, before) = rename(Lock::Text);
    refused(&harness, &before, Lock::Text);
    assert_eq!(file(&harness, "/p/renamed.lcf"), None);
    assert!(harness.query_all_by_value("renamed").next().is_some(), "the field stays open");
}

/// The function and its file take the name (commands.md 6.7), the rest of the text as `breaks` left it: `x`, written before `a`,
/// which reads it.
#[test]
fn a_rename_from_project_goes_through_while_the_drawing_is_kept() {
    let (harness, _) = rename(Lock::Kept);
    let renamed = "labcraft 1\n\nuse core\n\nfn renamed(x: f64) -> (y: f64) {\n    x = 3.0\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";
    assert_eq!((file(&harness, PATH), file(&harness, "/p/renamed.lcf").as_deref()), (None, Some(renamed)));
}

/// `key` pressed on `a`, selected, on the diagram of `main`, which locks before the answer of `fragment.copy` comes: what was
/// written when it locked, and what the window put on the clipboard once the answer came.
fn locks_under_a_copy(lock: Lock, key: &egui::Event) -> (Harness<'static, State>, (Option<String>, Value), Option<String>) {
    let mut harness = on(MAIN, lock);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    assert_eq!(selection(&harness).nodes, ["a"], "{lock:?}: `a` is selected");
    let held = |harness: &Harness<'_, State>| harness.state().host.held.borrow().len();
    let waiting = held(&harness);
    *harness.state().host.hold.borrow_mut() = Some("fragment.copy");
    harness.input_mut().events.push(key.clone());
    steps(&mut harness, 2);
    assert_eq!(held(&harness), waiting + 1, "{lock:?}: the copy is asked, its answer held");
    assert!(!says(&harness, lock.why()), "{lock:?}: the diagram is not locked yet");
    breaks(&harness, MAIN, lock);
    let before = written(&harness);
    // For a text, `breaks` lets both answers come, in one frame.
    if lock == Lock::Kept {
        steps(&mut harness, 2);
        assert!(says(&harness, "Not drawn since the last change"), "the diagram locks before the copy comes");
        *harness.state().host.hold.borrow_mut() = None;
        harness.state().host.release();
    }
    let copied = copied(&mut harness);
    (harness, before, copied)
}

/// The clipboard too stays as it was, as for a key pressed on a diagram already locked.
fn refuses_once_copied(key: &egui::Event) {
    for lock in [Lock::Text, Lock::Kept] {
        let (harness, before, copied) = locks_under_a_copy(lock, key);
        refused(&harness, &before, lock);
        assert_eq!(copied, None, "{lock:?}: nothing goes on the clipboard");
    }
}

#[test]
fn a_cut_on_its_way_takes_no_node_away() {
    refuses_once_copied(&egui::Event::Cut);
}

#[test]
fn a_duplicate_on_its_way_adds_no_node() {
    let key = egui::Event::Key { key: Key::D, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    refuses_once_copied(&key);
}

/// The input of `a`, wired from outside the copy, is a hole in it (commands.md 6.7).
#[test]
fn a_copy_on_its_way_goes_on_the_clipboard() {
    let (harness, before, copied) = locks_under_a_copy(Lock::Kept, &egui::Event::Copy);
    assert!(copied.as_ref().is_some_and(|text| text.contains("    a = core.mul(?, 2.0)\n")), "{copied:?}");
    assert_eq!(written(&harness), before, "a copy writes nothing");
    assert!(!says(&harness, Lock::Kept.why()), "nor is it refused");
}

/// The diagram of `main`, which calls `helper`.
fn caller() -> Harness<'static, State> {
    harness(fake_with(&[(PATH, CALLER), (CALLED_PATH, CALLED)]))
}

/// The input `x` of the block of `helper` dragged with Alt from the first place of its left side to the third, 16 units
/// lower, since the places are 8 apart (spec 11.2).
fn drags_the_terminal(harness: &mut Harness<'_, State>) {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let block = drawing.placed.iter().position(|placed| placed.name == "a").unwrap();
    let x = drawing.ports.iter().find(|port| port.placed == Some(block) && port.input && port.caption == "x").unwrap();
    let at = egui::pos2(x.x as f32, x.y as f32) / 100.0;
    let to_screen = screen_of(harness, "a", "a, helper");
    let (from, to) = (to_screen(at), to_screen(at + egui::vec2(0.0, 16.0)));
    drag_holding(harness, from, to, Modifiers::ALT);
}

fn resets_the_block(harness: &mut Harness<'_, State>) {
    let (on_a, _) = canvas_element(harness, "a, helper");
    click_with(harness, on_a, egui::PointerButton::Secondary, Modifiers::NONE);
    menu_entry(harness, "Reset the terminals of this block").click();
    steps(harness, 4);
}

/// `edits` the block of `helper` from the diagram of `main`, while the text of `helper`, in its own tab, does not parse.
fn refuses_on_the_block(edits: impl Fn(&mut Harness<'_, State>)) {
    let mut harness = caller();
    execute(&mut harness, "view.show_function", &json!({ "function": "helper" }));
    types_what_does_not_parse(&mut harness, "helper");
    execute(&mut harness, "view.show_function", &json!({ "function": "main" }));
    assert!(!says(&harness, Lock::Text.why()), "the diagram of `main` is not locked");
    let before = (written(&harness), file(&harness, CALLED_PATH));
    edits(&mut harness);
    assert_eq!((written(&harness), file(&harness, CALLED_PATH)), before, "nothing is written");
    let why = "helper.lcf: The text does not read: fix it in the view Text";
    assert_eq!(harness.query_all_by_label(why).count(), 1, "the window says why, and of which file");
}

#[test]
fn a_terminal_of_a_block_is_not_moved_while_the_text_of_its_function_does_not_parse() {
    refuses_on_the_block(drags_the_terminal);
}

#[test]
fn a_block_is_not_reset_while_the_text_of_its_function_does_not_parse() {
    refuses_on_the_block(resets_the_block);
}

/// With no lock, the new place replaces the old one, and the reset removes the section (commands.md 6.7).
#[test]
fn the_block_of_a_function_called_is_edited_from_its_caller() {
    let mut harness = caller();
    drags_the_terminal(&mut harness);
    assert_eq!(text_of(&harness, CALLED_PATH), CALLED.replace("left 1 x", "left 3 x"));
    let mut harness = caller();
    resets_the_block(&mut harness);
    assert_eq!(text_of(&harness, CALLED_PATH), CALLED.replace("\nterminals {\n    left 4\n    left 1 x\n}\n", ""));
}

/// The middle of the box of `2.0`, the constant of `a` in [`MAIN`], on the screen.
fn constant_of_a(harness: &Harness<'_, State>) -> egui::Pos2 {
    let drawing = harness.state().host.session.borrow().view().main.drawing.clone().unwrap();
    let (x, y, width, height) = drawing.ports.iter().find(|port| port.input && port.name == "a.b").and_then(|port| port.constant).unwrap();
    screen_of(harness, "a", "a, core.mul")(egui::pos2((x + width / 2) as f32, (y + height / 2) as f32) / 100.0)
}

/// "Detach the constant" (notation 2.6) writes nothing from a menu opened before the diagram locks, and on a diagram locked
/// already no menu opens there.
#[test]
fn the_menu_detaches_no_constant() {
    let entry = "Detach the constant";
    for lock in [Lock::Text, Lock::Kept] {
        let mut harness = on(MAIN, lock);
        let at = constant_of_a(&harness);
        click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        assert!(find_entry(&harness, entry).is_some(), "{lock:?}: the menu is open");
        breaks(&harness, MAIN, lock);
        steps(&mut harness, 2);
        let before = written(&harness);
        if let Some(found) = find_entry(&harness, entry) {
            found.click();
        }
        steps(&mut harness, 4);
        assert_eq!(written(&harness), before, "{lock:?}: nothing is written");

        let mut harness = on(MAIN, lock);
        breaks(&harness, MAIN, lock);
        steps(&mut harness, 2);
        let before = written(&harness);
        let at = constant_of_a(&harness);
        click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
        assert!(find_entry(&harness, "Label…").is_none() && find_entry(&harness, entry).is_none(), "{lock:?}: no menu opens");
        assert_eq!(written(&harness), before, "{lock:?}: nothing is written");
    }
}
