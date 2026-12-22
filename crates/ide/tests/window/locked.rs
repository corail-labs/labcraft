//! A choice made on a diagram that locked since it was offered: a list is open, or a run of Ctrl and the arrows goes on, while
//! the function draws; then its text no longer parses (commands.md 9.1), or it no longer draws and its drawing is kept
//! (ide.md 3). The choice writes nothing, makes no step, and the window says why. What is expected is worked out by hand from
//! those two sections: the file and the history as they were before the choice, and the reason once more than where the
//! diagram itself shows it. A rename from `Project` names the file: only a text that does not parse refuses it.

use super::*;

/// [`MAIN`], with an error whose category is picked in a list.
const CATEGORY: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn main(x: f64) -> (y: f64, b: error) {\n    a = core.mul(x, 2.0)\n    b = errors.make(io.timeout)\n    y = core.add(a, 1.0)\n}\n";
/// The node `a` of [`MAIN`], with a struct whose fields fit the input of `under`.
const FIELDS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, step: Step, volts: f64[V]) -> (a: f64, under: bool) {\n    a = core.mul(x, 2.0)\n    under = core.lt(volts, ?)\n}\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { voltage: f64[V], low: f64[V] }\n";

const PATH: &str = "/p/main.lcf";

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

    /// The times the window shows the reason once a choice is refused: the notice, and for a text that does not parse the
    /// line over the diagram, there before any choice.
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
        set_view(&mut harness, "text");
        harness.get_by_label("Text of main.lcf").click();
        steps(&mut harness, 1);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::End);
        steps(&mut harness, 1);
        harness.get_by_label("Text of main.lcf").type_text("fn (");
        steps(&mut harness, 5);
        assert_eq!(harness.state().host.held.borrow().len(), 1, "the text typed is sent, its answer held");
        set_view(&mut harness, "diagram");
    }
    harness
}

fn set_view(harness: &mut Harness<'_, State>, view: &str) {
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "main", "view": view })).unwrap();
    steps(harness, 4);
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
            // `nowhere` is a value that nothing names, `LC2001`, which the drawing cannot get past (cli.md 7.1).
            let broken = text.replace("core.mul(x, 2.0)", "core.mul(nowhere, 2.0)");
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

/// After the choice, nothing is written since `before`, and the reason of `lock` is said.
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
fn quick(harness: &mut Harness<'_, State>, searched: &str) {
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
    press(harness, Key::F1, Modifiers::NONE);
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

/// The function and its file take the name (commands.md 6.7), the rest of the text as it was.
#[test]
fn a_rename_from_project_goes_through_while_the_drawing_is_kept() {
    let (harness, _) = rename(Lock::Kept);
    let renamed = "labcraft 1\n\nuse core\n\nfn renamed(x: f64) -> (y: f64) {\n    a = core.mul(nowhere, 2.0)\n    y = core.add(a, 1.0)\n}\n";
    assert_eq!((file(&harness, PATH), file(&harness, "/p/renamed.lcf").as_deref()), (None, Some(renamed)));
}
