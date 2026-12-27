//! The question of an agent comes up by itself while something is typed or chosen and not entered, out of the canvas (ide.md 2,
//! "Dialogs"): the question writes nothing, and neither does a key pressed behind it, nor the click that answers it. Once it is
//! closed, a field has the keyboard again, its text and its selection as they were, and its key writes it. A `CONTROL` that
//! fails says nothing of the question; a `DEFECT` is what the question wrote. Each text expected is written by hand, from the
//! text of the file before the question and the command that the field sends (commands.md 6.7, 9.4 and 9.9). The last tests are of
//! a field of the `Inspector` whose node is renamed, with a question or none.

use super::dialogs::{ASKED, close_question, on_a_button, press, question, says, typed};
use super::*;
use egui::accesskit::Role;

const STEP: &str = "labcraft 1\n\ntype Step = struct { low: f64, high: f64 }\n";

/// The files that a test reads, each with its text; none for a file that is not there.
type Files<'a> = &'a [(&'a str, Option<&'a str>)];

fn assert_files(harness: &Harness<'_, State>, files: Files<'_>, why: &str) {
    for (path, text) in files {
        assert_eq!(file(harness, path).as_deref(), *text, "{why} ({path})");
    }
}

/// A field, of any kind, holds `text`.
fn holds(harness: &Harness<'_, State>, text: &str) -> bool {
    let roles = [Role::TextInput, Role::MultilineTextInput, Role::SpinButton];
    roles.into_iter().any(|role| harness.query_all_by_role(role).any(|node| node.value().as_deref() == Some(text)))
}

/// The question comes, once the answers under way have come, and stays five frames with no key pressed.
fn question_comes(harness: &mut Harness<'_, State>, files: Files<'_>) {
    steps(harness, 4);
    assert_files(harness, files, "CONTROL: nothing is written before the question");
    question(harness);
    steps(harness, 5);
    assert!(says(harness, ASKED), "CONTROL: the question is open");
}

/// A field holds `text`, not entered, when the question comes: `files` stay as they are.
fn assert_not_written(mut harness: Harness<'static, State>, text: &str, files: Files<'_>) {
    assert!(holds(&harness, text), "CONTROL: the field holds `{text}`");
    question_comes(&mut harness, files);
    assert_files(&harness, files, "DEFECT: the question wrote what was typed, with no key pressed");
}

/// A click on a button of the question, one that is not over `list`, what is open behind the question.
fn answer(harness: &mut Harness<'_, State>, list: egui::Rect) {
    let centre = |label: &'static str| harness.query_all_by_label(label).next().map(|node| node.rect().center());
    let at = ["Refuse", "Allow"].into_iter().filter_map(centre).find(|at| !list.contains(*at));
    let at = at.expect("CONTROL: a button of the question is clear of what is open behind it");
    click_at(harness, at, Modifiers::NONE);
    assert!(!says(harness, ASKED), "CONTROL: the question is answered");
}

/// The view `Type` of [`STEP`].
fn type_shown() -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/Step.lct", STEP)]));
    harness.state().host.session.borrow_mut().execute("view.show_file", &json!({ "file": "Step.lct" })).unwrap();
    steps(&mut harness, 8);
    harness
}

/// The field "Documentation" of the function, in the `Inspector`.
#[test]
fn a_text_of_the_inspector_is_not_written() {
    let mut harness = documentation_of_a_function();
    typed(&mut harness, "Doubles.");
    assert_not_written(harness, "Doubles.", &[("/p/main.lcf", Some(MAIN))]);
}

/// The width of an element of the panel, in the `Inspector`.
#[test]
fn an_integer_of_the_inspector_is_not_written() {
    let mut harness = of_the_element("Size W");
    assert!(holds(&harness, "144"), "CONTROL: a `numeric` is 144 wide (spec 11.5)");
    typed(&mut harness, "160");
    assert_not_written(harness, "160", &[("/p/panelled.lcf", Some(PANELLED))]);
}

#[test]
fn the_documentation_of_a_type_is_not_written() {
    let mut harness = documentation_of_a_type();
    typed(&mut harness, "A step.");
    assert_not_written(harness, "A step.", &[("/p/Step.lct", Some(STEP))]);
}

#[test]
fn the_name_of_a_member_of_a_type_is_not_written() {
    let mut harness = name_of_a_member();
    typed(&mut harness, "least");
    assert_not_written(harness, "least", &[("/p/Step.lct", Some(STEP))]);
}

#[test]
fn a_function_is_not_renamed_in_project() {
    let mut harness = function_renamed();
    typed(&mut harness, "main2");
    assert_not_written(harness, "main2", &[("/p/main.lcf", Some(MAIN)), ("/p/main2.lcf", None)]);
}

#[test]
fn a_new_function_is_not_made_in_project() {
    let mut harness = new_in_project("New function");
    typed(&mut harness, "fresh");
    assert_not_written(harness, "fresh", &[("/p/fresh.lcf", None)]);
}

#[test]
fn an_element_of_the_panel_is_not_renamed() {
    let mut harness = naming_x();
    typed(&mut harness, "volts");
    assert_not_written(harness, "volts", &[("/p/panelled.lcf", Some(PANELLED))]);
}

/// The view `Panel` of a tab while a run of [`LIVE`] goes on, with `control` beside, in a project that has the type `Mode`. The
/// operator window, a window of the system of its own, has its own keyboard.
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn running_with(control: &str) -> Harness<'static, State> {
    let stop = "    control stop: button\n";
    let text = LIVE.replace(stop, &format!("    control {control}\n{stop}"));
    let mode = "labcraft 1\n\ntype Mode = enum { Slow, Fast }\n";
    let mut harness = harness(fake_on(&[("/p/live.lcf", &text), ("/p/Mode.lct", mode)], Arc::new(Real(std::time::Instant::now()))));
    let host = &harness.state().host;
    host.send("view.show_function", json!({ "function": "live" })).take().unwrap().unwrap();
    host.send("view.set_view", json!({ "function": "live", "view": "panel" })).take().unwrap().unwrap();
    steps(&mut harness, 6);
    harness.key_press(Key::F5);
    let mut counts = false;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        counts = spoken(&harness, "count").is_some_and(|count| count != "0.0");
        if counts {
            break;
        }
    }
    assert!(counts, "CONTROL: the panel shows the values of the run");
    harness
}

/// [`running_with`] a `numeric`, `gain`.
fn running() -> Harness<'static, State> {
    running_with("gain: numeric(default: 1.0)")
}

/// [`running`], `5` typed in `gain` and not entered.
fn gain_typed() -> Harness<'static, State> {
    let mut harness = running();
    type_into(&mut harness, "gain", "5");
    assert_eq!(spoken(&harness, "gain").as_deref(), Some("5"), "CONTROL: the field holds what is typed");
    harness
}

/// The question comes over the panel of the run, which goes on: nothing goes to the run.
fn question_over_the_run(harness: &mut Harness<'_, State>) {
    steps(harness, 4);
    assert_eq!(set_elements(harness), Vec::<String>::new(), "CONTROL: nothing goes to the run before the question");
    question(harness);
    steps(harness, 5);
    assert!(says(harness, ASKED), "CONTROL: the question is open");
    let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).unwrap();
    assert_eq!(status["status"], "running", "CONTROL: the run goes on behind the question");
    assert_eq!(set_elements(harness), Vec::<String>::new(), "DEFECT: the question sent the value typed to the run, with no key pressed");
}

/// The values that the window sent to `gain` of the run, in order.
fn gains(harness: &Harness<'_, State>) -> Vec<Value> {
    let sent = harness.state().host.sent.borrow().clone();
    let sent = sent.into_iter().filter(|(id, params)| id == "run.set_element" && params["element"] == "gain");
    sent.map(|(_, params)| params["value"].clone()).collect()
}

#[test]
fn a_value_typed_in_a_control_does_not_go_to_the_run() {
    question_over_the_run(&mut gain_typed());
}

/// The control has the keyboard again, its text and its selection as they were: `7` typed over the `5` selected, or over the whole
/// value of a field just entered, goes to the run once, on Enter, and no key pressed behind the question does anything.
#[test]
fn a_control_goes_on_once_a_question_is_closed() {
    for (typed_before, key) in [(true, None), (true, Some(Key::Enter)), (true, Some(Key::Escape)), (true, Some(Key::Tab)), (false, None)] {
        let case = format!("typed before: {typed_before}, {key:?}");
        let mut harness = if typed_before { gain_typed() } else { running() };
        if typed_before {
            harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
        } else {
            harness.get_by_label("gain").focus();
        }
        steps(&mut harness, 2);
        if let Some(key) = key {
            question(&mut harness);
            steps(&mut harness, 1);
            harness.key_press(key);
        }
        question_over_the_run(&mut harness);
        assert!(!typed_before || spoken(&harness, "gain").as_deref() == Some("5"), "{case}: the field holds what is typed");
        close_question(&mut harness);
        steps(&mut harness, 2);
        typed(&mut harness, "7");
        assert_eq!(gains(&harness), Vec::<Value>::new(), "{case}: nothing goes to the run before Enter");
        press(&mut harness, &[Key::Enter]);
        assert_eq!(gains(&harness), [json!(7)], "{case}");
    }
}

/// The field of a control entered and left as it was follows the value of the run behind the question, here one that an agent
/// sets, all of it selected.
#[test]
fn a_control_left_as_it_was_follows_the_run_behind_a_question() {
    let mut harness = running();
    harness.get_by_label("gain").focus();
    steps(&mut harness, 2);
    question_over_the_run(&mut harness);
    harness.state().host.session.borrow_mut().execute("run.set_element", &json!({ "element": "gain", "value": 3.0 })).unwrap();
    let mut follows = false;
    for _ in 0..300 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        steps(&mut harness, 1);
        follows = spoken(&harness, "gain").is_some_and(|gain| gain.starts_with('3'));
        if follows {
            break;
        }
    }
    assert!(follows, "CONTROL: the control shows the value of the run");
    steps(&mut harness, 2);
    close_question(&mut harness);
    typed(&mut harness, "7");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(gains(&harness), [json!(7)]);
}

/// The question is closed, and the two frames pass after which the field has the keyboard: the next key is the first that it hears.
fn just_closed(harness: &mut Harness<'_, State>) {
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(harness, 2);
}

/// Escape in the very frame after the control has the keyboard again cancels the value, as it always does, and sends nothing.
#[test]
fn escape_right_after_a_question_cancels_the_value_of_a_control() {
    let mut harness = gain_typed();
    question_over_the_run(&mut harness);
    just_closed(&mut harness);
    press(&mut harness, &[Key::Escape]);
    assert_eq!(gains(&harness), Vec::<Value>::new());
    assert_ne!(spoken(&harness, "gain").as_deref(), Some("5"), "the control shows its value");
}

/// Escape in the very frame in which a field takes the keyboard back, one frame before [`just_closed`]: nothing had the keyboard, so
/// it was pressed for what was in front.
fn escape_as_a_field_takes_the_keyboard(harness: &mut Harness<'_, State>, name: &str) {
    harness.state_mut().ide.set_agent_questions(Vec::new());
    steps(harness, 1);
    for pressed in [true, false] {
        let event = egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed, repeat: false, modifiers: Modifiers::NONE };
        harness.input_mut().events.push(event);
    }
    steps(harness, 1);
    assert!(harness.ctx.memory(|memory| memory.focused()).is_some(), "CONTROL, {name}: the field takes the keyboard in this frame");
    steps(harness, 3);
}

#[test]
fn escape_as_a_control_takes_the_keyboard_keeps_its_value() {
    let mut harness = gain_typed();
    question_over_the_run(&mut harness);
    escape_as_a_field_takes_the_keyboard(&mut harness, "gain");
    assert_eq!(spoken(&harness, "gain").as_deref(), Some("5"), "the field holds what is typed");
    press(&mut harness, &[Key::Enter]);
    assert_eq!(gains(&harness), [json!(5)]);
}

/// A run that ends behind the question takes the value typed with it, as a run that ends always does.
#[test]
fn a_value_typed_is_forgotten_when_its_run_ends_behind_a_question() {
    let mut harness = gain_typed();
    question_over_the_run(&mut harness);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::F5);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"), "CONTROL: Shift+F5 ends the run");
    close_question(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(set_elements(&harness), Vec::<String>::new());
    assert_ne!(spoken(&harness, "gain").as_deref(), Some("5"), "the control shows its value");
}

/// The command palette over the control takes the keyboard for its search, which enters the value, as a click elsewhere does.
#[test]
fn the_palette_over_a_control_sends_its_value() {
    let mut harness = gain_typed();
    press(&mut harness, &[Key::F1]);
    assert!(palette_open(&harness), "CONTROL: the palette is open");
    assert_eq!(gains(&harness), [json!(5)]);
}

/// Quick insertion opens in front of the question, by its command, and what is typed goes to its search.
fn list_in_front(harness: &mut Harness<'static, State>, name: &str) {
    harness.state_mut().ide.ask("ide.quick_insert");
    steps(harness, 4);
    typed(harness, "mul");
    assert!(says(harness, ASKED) && holds(harness, "mul"), "CONTROL, {name}: the list is open in front of the question, and has the keyboard");
}

/// The value typed goes to the run once, as on a click elsewhere, when the question is closed and a list has the keyboard: the list
/// keeps it. The diagram beside the panel is where quick insertion opens.
#[test]
fn a_control_leaves_the_keyboard_to_a_list_in_use() {
    let mut harness = running();
    let beside = json!({ "function": "live", "view": "panel", "split": "diagram" });
    harness.state().host.session.borrow_mut().execute("view.set_view", &beside).unwrap();
    steps(&mut harness, 4);
    type_into(&mut harness, "gain", "5");
    question_over_the_run(&mut harness);
    list_in_front(&mut harness, "gain");
    close_question(&mut harness);
    typed(&mut harness, "zz");
    steps(&mut harness, 2);
    assert_eq!((holds(&harness, "mulzz"), gains(&harness)), (true, vec![json!(5)]), "whether the list holds what is typed, and what the run gets");
}

/// The field "Top" of the view `Block`, which [`SET`] writes as 5 places.
#[test]
fn the_size_of_a_block_is_not_written() {
    let mut harness = top_of_a_block();
    typed(&mut harness, "7");
    assert_not_written(harness, "7", &[("/p/psu/set.lcf", Some(SET))]);
}

/// Enter behind the question, the command palette open under it on a command that would write `2.0` for `1.0`.
#[test]
fn enter_behind_a_question_runs_no_row_of_the_palette() {
    let mut harness = harness(fake());
    let files: Files<'_> = &[("/p/main.lcf", Some(MAIN))];
    harness.key_press(Key::F1);
    steps(&mut harness, 3);
    let command = "input.set_constant {\"file\": \"main.lcf\", \"to\": \"y.b\", \"value\": \"2.0\", \"replace\": true}";
    typed(&mut harness, command);
    assert!(holds(&harness, command) && says(&harness, "valid: Enter runs it"), "CONTROL: the palette is open on the command");
    question_comes(&mut harness, files);
    assert_files(&harness, files, "CONTROL: nothing is written before Enter");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED), "CONTROL: the question is open after Enter");
    assert_files(&harness, files, "DEFECT: Enter behind the question ran the row of the palette");
}

/// The palette on the rows of `view.toggle_area`: the first asks for its area in a form, the second, the shortest that gives
/// the area, folds the left one.
fn palette_on_toggle_area() -> Harness<'static, State> {
    let mut harness = harness(fake());
    press(&mut harness, &[Key::F1]);
    typed(&mut harness, "view.toggle_area");
    assert!(folded(&harness).is_empty(), "CONTROL: no area is folded");
    harness
}

/// Down behind the question chooses no other row: once the question is closed, Enter takes the first one, which opens its form.
#[test]
fn the_arrows_behind_a_question_choose_no_row_of_the_palette() {
    let mut harness = palette_on_toggle_area();
    question_comes(&mut harness, &[]);
    press(&mut harness, &[Key::ArrowDown]);
    close_question(&mut harness);
    // Not `palette_open`, which knows the search by its placeholder: only an empty field has one.
    assert!(holds(&harness, "view.toggle_area"), "CONTROL: the palette is open, with what was typed");
    press(&mut harness, &[Key::Enter]);
    assert!(folded(&harness).is_empty(), "Down behind the question chose another row");
    assert!(with_role(&harness, "Back", Role::Button).is_some(), "the form of the first row");
}

/// Enter behind the question, the form of a command open in the palette under it.
#[test]
fn enter_behind_a_question_runs_no_form_of_the_palette() {
    let mut harness = palette_on_toggle_area();
    press(&mut harness, &[Key::Enter]);
    typed(&mut harness, "left");
    assert!(holds(&harness, "left") && with_role(&harness, "Back", Role::Button).is_some(), "CONTROL: the form holds the area");
    question_comes(&mut harness, &[]);
    press(&mut harness, &[Key::Enter]);
    assert!(says(&harness, ASKED), "CONTROL: the question is open after Enter");
    assert!(folded(&harness).is_empty(), "DEFECT: Enter behind the question ran the form of the palette");
    close_question(&mut harness);
    press(&mut harness, &[Key::Enter]);
    assert_eq!(folded(&harness), [labcraft_ide::areas::Area::Left], "once the question is closed");
}

/// The palette opened over the question has its keys: Enter runs its row.
#[test]
fn the_palette_over_a_question_runs_its_row() {
    let mut harness = harness(fake());
    question_comes(&mut harness, &[]);
    run_in_palette(&mut harness, "input.set_constant {\"file\": \"main.lcf\", \"to\": \"y.b\", \"value\": \"2.0\", \"replace\": true}");
    assert!(says(&harness, ASKED), "the question is still open");
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("core.add(a, 1.0)", "core.add(a, 2.0)"));
}

/// F1 with the palette already open under the question opens it again, in front, with the keyboard.
#[test]
fn f1_brings_the_palette_in_front_of_a_question() {
    let mut harness = harness(fake());
    press(&mut harness, &[Key::F1]);
    question_comes(&mut harness, &[]);
    press(&mut harness, &[Key::F1]);
    assert!(palette_field(&harness).is_focused(), "the search has the keyboard");
    typed(&mut harness, "input.set_constant {\"file\": \"main.lcf\", \"to\": \"y.b\", \"value\": \"2.0\", \"replace\": true}");
    press(&mut harness, &[Key::Enter]);
    steps(&mut harness, 4);
    assert!(says(&harness, ASKED), "the question is still open");
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("core.add(a, 1.0)", "core.add(a, 2.0)"));
}

/// The list of types that the insertion of a `notifier.new` waits for, `f64` typed in it, and what it covers.
fn waiting_for_a_type() -> (Harness<'static, State>, egui::Rect) {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    locked::quick(&mut harness, "notifier.new");
    harness.key_press(Key::Enter);
    steps(&mut harness, 4);
    typed(&mut harness, "f64");
    let title = harness.query_all_by_label_contains("The type of notifier.new").next().expect("CONTROL: the list of types is open").rect();
    assert!(holds(&harness, "f64"), "CONTROL: the field of the list holds what is typed");
    // The list is 260 wide, and its rows at most 280 high under its title and its field: more than it takes.
    (harness, egui::Rect::from_min_size(title.min - egui::vec2(20.0, 20.0), egui::vec2(320.0, 420.0)))
}

/// A click elsewhere, with no question, inserts the node without its type (notation 2.6).
#[test]
fn the_answer_to_a_question_inserts_no_node_that_waits_for_its_type() {
    let (mut harness, list) = waiting_for_a_type();
    let files: Files<'_> = &[("/p/main.lcf", Some(MAIN))];
    question_comes(&mut harness, files);
    assert_files(&harness, files, "CONTROL: nothing is written before the click");
    answer(&mut harness, list);
    assert_files(&harness, files, "DEFECT: the click that answers the question inserted the node");
    assert!(holds(&harness, "f64") && says(&harness, "The type of notifier.new"), "the list is open, with what was typed");
}

/// The palette opened over what covers `covered`, and a click on a row of it, which folds the left area.
fn click_in_the_palette(harness: &mut Harness<'static, State>, covered: egui::Rect) {
    press(harness, &[Key::F1]);
    typed(harness, "view.toggle_area");
    let row = menu_row(harness, "Left area").expect("CONTROL: the row of the left area, under the top bar");
    assert!(!covered.contains(row), "CONTROL: the row is clear of what is open behind the palette");
    click_at(harness, row, Modifiers::NONE);
    assert_eq!(folded(harness), [labcraft_ide::areas::Area::Left], "CONTROL: the click ran the row");
}

/// The palette is in front as a dialog is: a click in it is not a click elsewhere for the list of types.
#[test]
fn a_click_in_the_palette_inserts_no_node_that_waits_for_its_type() {
    let (mut harness, list) = waiting_for_a_type();
    click_in_the_palette(&mut harness, list);
    assert_files(&harness, &[("/p/main.lcf", Some(MAIN))], "the click in the palette inserted the node");
    assert!(holds(&harness, "f64") && says(&harness, "The type of notifier.new"), "the list is open, with what was typed");
}

/// The picker of "Colour" in the view `Block`, open on the colour of the mask, `#B45309`, whose red is typed as 10, `0A`, and
/// what it covers, its swatch too.
fn picking_a_colour() -> (Harness<'static, State>, egui::Rect) {
    let mut harness = block_harness();
    // The swatch, 36 wide, is just before the text of its colour.
    let swatch = harness.query_by_label_contains("#B45309").expect("CONTROL: the colour of the mask").rect().left_center() - egui::vec2(24.0, 0.0);
    click_at(&mut harness, swatch, Modifiers::NONE);
    assert!(harness.query_by_label("Done").is_some(), "CONTROL: the picker is open");
    let red = with_role(&harness, "R", Role::SpinButton).expect("CONTROL: the red of the picker").rect();
    click_at(&mut harness, red.center(), Modifiers::NONE);
    typed(&mut harness, "10");
    assert!(holds(&harness, "10") && says(&harness, "#0A"), "CONTROL: the picker shows the colour changed");
    let left = harness.get_by_label("Done").rect().left().min(red.left()).min(swatch.x);
    (harness, egui::Rect::everything_right_of(left - 40.0))
}

/// The picker is open on the colour changed, and `Done` writes it.
fn done_writes_the_colour(mut harness: Harness<'static, State>) {
    assert!(says(&harness, "#0A"), "the picker is open, with the colour changed");
    assert_files(&harness, &[("/p/psu/set.lcf", Some(SET))], "nothing is written before `Done`");
    harness.get_by_label("Done").click();
    steps(&mut harness, 6);
    let text = text_of(&harness, "/p/psu/set.lcf");
    assert!(text.contains("    color \"#0A"), "{text}");
}

#[test]
fn the_answer_to_a_question_writes_no_colour() {
    let (mut harness, picker) = picking_a_colour();
    let files: Files<'_> = &[("/p/psu/set.lcf", Some(SET))];
    question_comes(&mut harness, files);
    assert!(harness.query_by_label("Done").is_some(), "CONTROL: the picker is open behind the question");
    assert_files(&harness, files, "CONTROL: nothing is written before the click");
    answer(&mut harness, picker);
    assert_files(&harness, files, "DEFECT: the click that answers the question wrote the colour");
    done_writes_the_colour(harness);
}

/// A click in the palette is not a click elsewhere for the picker either.
#[test]
fn a_click_in_the_palette_writes_no_colour() {
    let (mut harness, picker) = picking_a_colour();
    click_in_the_palette(&mut harness, picker);
    done_writes_the_colour(harness);
}

/// What the view `Block` holds and has not written: its name in the messages, and the window that shows it.
type Held = (&'static str, fn() -> Harness<'static, State>);

/// `7` typed in the size `label` of the view `Block`, and not entered.
fn size_typed(label: &str) -> Harness<'static, State> {
    let mut harness = size_open(block_harness(), label);
    typed(&mut harness, "7");
    assert!(holds(&harness, "7"), "CONTROL, {label}: the field holds what is typed");
    harness
}

/// A size typed or a colour picked goes away when an agent shows something else in place of its view behind the question:
/// nothing is written, no agent waits for it (architecture 12.5), and the view shown again has the block as the file writes it.
#[test]
fn a_size_or_a_colour_goes_with_its_view() {
    let held: [Held; 3] = [("Top", || size_typed("Top")), ("Left", || size_typed("Left")), ("a colour", || picking_a_colour().0)];
    let hides = [("view.show_function", json!({ "function": "main" })), ("view.set_view", json!({ "function": "psu.set", "view": "diagram" }))];
    let shows = |harness: &mut Harness<'static, State>, command: &str, params: &Value| {
        harness.state().host.session.borrow_mut().execute(command, params).unwrap();
        steps(harness, 6);
    };
    let by_the_agent = SET.replace("    top 5\n", "    top 12\n");
    let mut wrong = Vec::new();
    for (name, open) in held {
        for &(command, ref params) in &hides {
            let mut harness = open();
            question_comes(&mut harness, &[("/p/psu/set.lcf", Some(SET))]);
            assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field), "CONTROL, {name}: the window says that it is held");
            shows(&mut harness, command, params);
            close_question(&mut harness);
            let lock = gesture(&harness);
            agent_does(&mut harness, "block.set_size", &json!({ "file": "psu/set.lcf", "top": 12 }));
            shows(&mut harness, "view.show_function", &json!({ "function": "psu.set" }));
            shows(&mut harness, "view.set_view", &json!({ "function": "psu.set", "view": "block" }));
            assert!(says(&harness, "Reset the block"), "CONTROL, {name}: the view is shown again");
            let back = holds(&harness, "7 places") || harness.query_by_label("Done").is_some();
            let text = text_of(&harness, "/p/psu/set.lcf");
            if lock.is_some() || back || text != by_the_agent {
                wrong.push(format!("{name}, {command}: the gesture: {lock:?}, held still: {back}, the file holds {text:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A click of the user that shows another view is a click elsewhere: it writes the size typed and the colour picked, once.
#[test]
fn a_click_on_another_view_writes_the_size_and_the_colour() {
    let held: [(Held, &str, &str); 2] = [
        (("Top", || size_typed("Top")), "block.set_size", "    top 7\n"),
        (("a colour", || picking_a_colour().0), "block.set_color", "    color \"#0A"),
    ];
    let mut wrong = Vec::new();
    for ((name, open), command, written) in held {
        let mut harness = open();
        let diagram = harness.get_by_role_and_label(Role::Button, "Diagram").rect().center();
        click_at(&mut harness, diagram, Modifiers::NONE);
        steps(&mut harness, 4);
        assert!(!harness.state().host.snapshot().view.tabs.contains_key("psu.set"), "CONTROL, {name}: the diagram alone is shown");
        let (text, times) = (text_of(&harness, "/p/psu/set.lcf"), sent(&harness, command));
        if !text.contains(written) || times != 1 || gesture(&harness).is_some() {
            wrong.push(format!("{name}: sent {times} times, the gesture: {:?}, the file holds {text:?}", gesture(&harness)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Escape behind the question, which this question does not take, is not the picker's.
#[test]
fn escape_behind_a_question_leaves_the_picker_open() {
    let (mut harness, _) = picking_a_colour();
    question_comes(&mut harness, &[]);
    press(&mut harness, &[Key::Escape]);
    assert!(says(&harness, ASKED), "CONTROL: the question is open after Escape");
    close_question(&mut harness);
    done_writes_the_colour(harness);
}

/// The list of the `dropdown` `mode` is open.
fn mode_open(harness: &Harness<'_, State>) -> bool {
    use egui_kittest::kittest::NodeT as _;
    harness.query_all_by_label("mode").any(|node| node.accesskit_node().data().is_expanded() == Some(true))
}

/// What is open out of the canvas and writes nothing when it closes: the uses of a member of a type, the menu of the agents, the
/// list of a `dropdown` during a run. Neither a click behind the question, nor Escape, nor Tab, which goes to a button of the
/// question, closes it; once the question is closed, a click elsewhere does.
#[test]
fn a_list_out_of_the_canvas_stays_open_behind_a_question() {
    type Open = (&'static str, fn() -> Harness<'static, State>, fn(&Harness<'_, State>) -> bool);
    let lists: [Open; 3] = [
        (
            "the uses of a member",
            || {
                let mut harness = type_shown();
                harness.get_by_label_contains("Used of low").click();
                steps(&mut harness, 3);
                harness
            },
            |harness| says(harness, "The uses of low"),
        ),
        (
            "the menu of the agents",
            || {
                let mut harness = harness(fake());
                harness.get_by_label("No agent").click();
                steps(&mut harness, 3);
                harness
            },
            |harness| says(harness, "AI settings"),
        ),
        (
            "the list of a dropdown",
            || {
                let mut harness = running_with("mode: dropdown(default: Mode.Slow)");
                let mode = element_rect(&harness, "mode");
                click(&mut harness, mode.center());
                harness
            },
            mode_open,
        ),
    ];
    // On the bar at the bottom of the window, which the question covers, and where no list is.
    let elsewhere = |harness: &mut Harness<'static, State>| click_at(harness, egui::pos2(640.0, 795.0), Modifiers::NONE);
    let mut wrong = Vec::new();
    for (name, open, is_open) in lists {
        for key in [None, Some(Key::Escape), Some(Key::Tab)] {
            let mut harness = open();
            assert!(is_open(&harness), "CONTROL, {name}: open");
            question(&mut harness);
            steps(&mut harness, 4);
            match key {
                Some(key) => press(&mut harness, &[key]),
                None => elsewhere(&mut harness),
            }
            assert!(says(&harness, ASKED), "CONTROL, {name}: the question is open");
            if !is_open(&harness) {
                wrong.push(format!("{name}: closed by {key:?}, none for a click"));
                continue;
            }
            close_question(&mut harness);
            assert!(is_open(&harness), "{name}: open once the question is closed");
            elsewhere(&mut harness);
            assert!(!is_open(&harness), "{name}: a click elsewhere closes it");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The files that a field writes, each with its text; none for a file that is not there.
type Texts = Vec<(String, Option<String>)>;

/// A field out of the canvas, and what writes it.
struct Outside {
    /// Its name in the messages.
    name: &'static str,
    /// The window with the field open, all of its text selected.
    open: fn() -> Harness<'static, State>,
    /// What is typed in it, and what is typed over the last letter of that.
    typed: &'static str,
    over: &'static str,
    /// The key that writes it, or a click elsewhere.
    end: fn(&mut Harness<'static, State>),
    /// The command that writes it.
    command: &'static str,
    /// The files that change, once the field is written with this text.
    written: fn(&str) -> Texts,
    /// `Save` enters it (ide.md 2).
    saved: bool,
}

impl Outside {
    /// What is typed in the field, `over` typed over its last letter.
    fn typed_over(&self) -> String {
        format!("{}{}", &self.typed[..self.typed.len() - 1], self.over)
    }

    /// The files as they are, those of each text that a test writes.
    fn files(&self, harness: &Harness<'_, State>) -> Texts {
        let paths = (self.written)(self.typed).into_iter().chain((self.written)(&self.typed_over()));
        paths.map(|(path, _)| (path.clone(), file(harness, &path))).collect()
    }

    /// The window with `typed` in the field, not entered.
    fn with_text(&self) -> Harness<'static, State> {
        let mut harness = (self.open)();
        typed(&mut harness, self.typed);
        assert!(holds(&harness, self.typed), "CONTROL, {}: the field holds what is typed", self.name);
        harness
    }

    /// What is wrong with the files, which `text` was to be written in, by one command.
    fn wrong(&self, harness: &Harness<'_, State>, text: &str) -> Option<String> {
        let expected = (self.written)(text);
        let found: Vec<_> = expected.iter().map(|(path, _)| (path.clone(), file(harness, path))).collect();
        let times = sent(harness, self.command);
        (found != expected || times != 1).then(|| format!("{}: expected {expected:?}, found {found:?}, sent {times} times", self.name))
    }
}

fn enter(harness: &mut Harness<'static, State>) {
    press(harness, &[Key::Enter]);
}

/// The key of a text of several lines.
fn ctrl_enter(harness: &mut Harness<'static, State>) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    steps(harness, 3);
}

fn only(path: &str, text: String) -> Texts {
    vec![(path.to_owned(), Some(text))]
}

/// The text input `name` of the `Inspector`, as a reader of the screen names it: `Name`, `Place X`.
fn inspector_field(harness: &Harness<'_, State>, name: &str) -> egui::Rect {
    with_role(harness, name, Role::TextInput).unwrap_or_else(|| panic!("CONTROL: no field `{name}`")).rect()
}

/// A click in the field at `at`, all of its text selected.
fn all_selected(harness: &mut Harness<'_, State>, at: egui::Pos2) {
    click_at(harness, at, Modifiers::NONE);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(harness, 1);
}

/// The field `label` of the `Inspector`, for the element `x` of [`PANELLED`].
fn of_the_element(label: &str) -> Harness<'static, State> {
    let mut harness = panel_shown();
    let x = element_rect(&harness, "x");
    click(&mut harness, x.center());
    let field = inspector_field(&harness, label);
    all_selected(&mut harness, field.center());
    harness
}

/// `item` of the menu of the root line of `Project`, named here without its `…`, which opens the field of a name.
fn new_in_project(item: &str) -> Harness<'static, State> {
    let mut harness = harness(fake());
    let root = harness.get_by_label("p").rect();
    click_with(&mut harness, root.center(), egui::PointerButton::Secondary, Modifiers::NONE);
    let item = harness.get_by_label(&format!("{item}…")).rect().center();
    click_at(&mut harness, item, Modifiers::NONE);
    harness
}

fn documentation_of_a_function() -> Harness<'static, State> {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let field = harness.query_all_by_role(Role::MultilineTextInput).next().expect("CONTROL: the field of the documentation").rect();
    click_at(&mut harness, field.center(), Modifiers::NONE);
    harness
}

fn documentation_of_a_type() -> Harness<'static, State> {
    let mut harness = type_shown();
    harness.get_by_label("Documentation of Step").click();
    steps(&mut harness, 2);
    harness
}

/// The field opens with its name selected.
fn name_of_a_member() -> Harness<'static, State> {
    let mut harness = type_shown();
    harness.get_by_label("Name of low").click();
    steps(&mut harness, 3);
    harness
}

fn function_renamed() -> Harness<'static, State> {
    let mut harness = harness(fake());
    harness.state_mut().ide.ask("function.rename");
    steps(&mut harness, 3);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 1);
    harness
}

/// The definition of the new type `Plan`, once its name is given.
fn definition_of_a_type() -> Harness<'static, State> {
    let mut harness = new_in_project("New type");
    typed(&mut harness, "Plan");
    press(&mut harness, &[Key::Enter]);
    harness
}

/// A click opens the field of the size `label` with its number selected.
fn size_open(mut harness: Harness<'static, State>, label: &str) -> Harness<'static, State> {
    let fields: Vec<egui::Rect> = harness.query_all_by_role(Role::SpinButton).map(|node| node.rect()).collect();
    let beside = |label: egui::Rect| fields.iter().find(|field| field.left() > label.right() && field.y_range().contains(label.center().y));
    let field = harness.query_all_by_label(label).find_map(|node| beside(node.rect())).expect("CONTROL: the field of the size");
    click_at(&mut harness, field.center(), Modifiers::NONE);
    harness
}

fn top_of_a_block() -> Harness<'static, State> {
    size_open(block_harness(), "Top")
}

/// [`top_of_a_block`], once its diagram was drawn: the canvas, where quick insertion opens, has a place in the window.
fn top_after_the_diagram() -> Harness<'static, State> {
    let mut harness = block_harness();
    for view in ["diagram", "block"] {
        harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "function": "psu.set", "view": view })).unwrap();
        steps(&mut harness, 4);
    }
    size_open(harness, "Top")
}

/// [`PANELLED`] once its element `x`, which shows the input `x`, is renamed.
fn element_renamed(name: &str) -> Texts {
    let text = PANELLED.replace("(x: f64)", &format!("({name}: f64)")).replace("y = x\n", &format!("y = {name}\n"));
    only("/p/panelled.lcf", text.replace("control x:", &format!("control {name}:")))
}

fn renamed_to(name: &str) -> Texts {
    vec![("/p/main.lcf".to_owned(), None), (format!("/p/{name}.lcf"), Some(MAIN.replace("fn main(", &format!("fn {name}("))))]
}

fn created(name: &str) -> Texts {
    only(&format!("/p/{name}.lcf"), format!("labcraft 1\n\nfn {name}() -> () {{}}\n"))
}

/// Each field out of the canvas that writes what is typed in it, but a control of a panel, which sends it to the run.
fn outside() -> Vec<Outside> {
    let field =
        |name: &'static str,
         open: fn() -> Harness<'static, State>,
         typed: (&'static str, &'static str),
         command: &'static str,
         written: fn(&str) -> Texts| { Outside { name, open, typed: typed.0, over: typed.1, end: enter, command, written, saved: false } };
    vec![
        Outside {
            end: ctrl_enter,
            ..field("the documentation of a function", documentation_of_a_function, ("Doubles.", "!"), "function.set_doc", |doc| {
                only("/p/main.lcf", MAIN.replace("fn main(", &format!("/// {doc}\nfn main(")))
            })
        },
        // The two free elements are fixed where they are, and `x` gets its size (spec 11.5).
        field(
            "the width of an element",
            || of_the_element("Size W"),
            ("160", "8"),
            "commands.batch",
            |width| {
                let layout = format!("\nlayout {{\n    element x at (0, 0) size ({width}, 48)\n    element y at (0, 56)\n}}\n");
                only("/p/panelled.lcf", format!("{PANELLED}{layout}"))
            },
        ),
        field("the name of an element in the inspector", || of_the_element("Name"), ("volts", "a"), "panel.rename", element_renamed),
        Outside { saved: true, ..field("the name of an element on the panel", naming_x, ("volts", "a"), "panel.rename", element_renamed) },
        // Enter is a line of this text: a click above the field writes it.
        Outside {
            end: |harness| {
                let field = harness.get_by_label("Documentation of Step").rect();
                click_at(harness, field.center_top() - egui::vec2(0.0, 12.0), Modifiers::NONE);
            },
            ..field("the documentation of a type", documentation_of_a_type, ("A step.", "!"), "type.set_doc", |doc| {
                only("/p/Step.lct", STEP.replace("type Step", &format!("/// {doc}\ntype Step")))
            })
        },
        Outside {
            saved: true,
            ..field("the name of a member of a type", name_of_a_member, ("least", "h"), "type.rename_member", |name| {
                only("/p/Step.lct", STEP.replace("low:", &format!("{name}:")))
            })
        },
        Outside { saved: true, ..field("the name of a function", function_renamed, ("main2", "3"), "function.rename", renamed_to) },
        Outside { saved: true, ..field("the name of a new function", || new_in_project("New function"), ("fresh", "t"), "function.create", created) },
        Outside {
            end: ctrl_enter,
            saved: true,
            ..field("the definition of a new type", definition_of_a_type, ("i8", "16"), "type.create", |definition| {
                only("/p/Plan.lct", format!("labcraft 1\n\ntype Plan = {definition}\n"))
            })
        },
        field("the top size of a block", top_of_a_block, ("7", "9"), "block.set_size", |top| {
            only("/p/psu/set.lcf", SET.replace("    top 5\n", &format!("    top {top}\n")))
        }),
    ]
}

fn outside_named(name: &str) -> Outside {
    outside().into_iter().find(|field| field.name == name).expect("CONTROL: a field of this name")
}

/// What an agent does once the user has allowed it, and the frames in which the window reads it.
fn agent_does(harness: &mut Harness<'static, State>, command: &str, params: &Value) {
    harness.state().host.session.borrow_mut().execute(command, params).unwrap();
    harness.state().host.session.borrow_mut().files_changed();
    steps(harness, 8);
}

/// The question comes `frames` frames before `key`, over `field`: the files and the field stay as they are, and the window
/// still says that it holds a text not written (architecture 12.5). What is wrong, else none.
fn asked_over(harness: &mut Harness<'static, State>, field: &Outside, (key, frames): (Option<Key>, usize)) -> Option<String> {
    let (files, lock) = (field.files(harness), gesture(harness));
    question(harness);
    steps(harness, frames);
    match key {
        Some(key) => harness.key_press(key),
        None => (field.end)(harness),
    }
    steps(harness, 5);
    assert!(says(harness, ASKED), "CONTROL, {}: the question is open", field.name);
    // A size says its unit while its field has no keyboard.
    let held = holds(harness, field.typed) || holds(harness, &format!("{} places", field.typed));
    if field.files(harness) != files || sent(harness, field.command) != 0 {
        return Some(format!("{}: written behind the question", field.name));
    }
    if !held || gesture(harness) != lock {
        return Some(format!("{}: the field holds what is typed: {held}, the gesture: {:?}", field.name, gesture(harness)));
    }
    None
}

/// Behind a question, no key writes a field, closes it or changes its text: the key that writes it, Escape, which this question
/// does not take, and Tab. Once the question is closed, the field has the keyboard, its last letter selected as before, and its
/// key writes it once.
#[test]
fn a_field_out_of_the_canvas_goes_on_once_a_question_is_closed() {
    let mut wrong = Vec::new();
    for field in outside() {
        for key in [(None, 1), (Some(Key::Escape), 1), (Some(Key::Tab), 1), (Some(Key::Tab), 4)] {
            let mut harness = field.with_text();
            harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
            steps(&mut harness, 2);
            if let Some(found) = asked_over(&mut harness, &field, key) {
                wrong.push(format!("{key:?}, {found}"));
                continue;
            }
            // A button that goes away with the question takes the keyboard from no field.
            assert!(key != (Some(Key::Tab), 4) || on_a_button(&harness), "CONTROL, {}: Tab goes to a button of the question", field.name);
            close_question(&mut harness);
            typed(&mut harness, field.over);
            (field.end)(&mut harness);
            steps(&mut harness, 4);
            wrong.extend(field.wrong(&harness, &field.typed_over()).map(|found| format!("{key:?}, {found}")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The fields of [`outside`] beside which quick insertion opens.
fn under_a_list() -> [Outside; 5] {
    let mut fields = [
        "the documentation of a function",
        "the width of an element",
        "the name of an element in the inspector",
        "the name of an element on the panel",
        "the top size of a block",
    ]
    .map(outside_named);
    fields[4].open = top_after_the_diagram;
    fields
}

/// A list opened in front of the question keeps the keyboard once the question is closed, and the edit of the field behind ends as
/// on a click elsewhere, which writes it once.
#[test]
fn a_field_out_of_the_canvas_leaves_the_keyboard_to_a_list_in_use() {
    let mut wrong = Vec::new();
    for field in under_a_list() {
        let mut harness = field.with_text();
        question(&mut harness);
        steps(&mut harness, 4);
        assert_eq!(sent(&harness, field.command), 0, "CONTROL, {}: the question wrote nothing", field.name);
        list_in_front(&mut harness, field.name);
        assert_eq!(sent(&harness, field.command), 0, "CONTROL, {}: the list wrote nothing", field.name);
        close_question(&mut harness);
        typed(&mut harness, "zz");
        steps(&mut harness, 4);
        let (kept, lock) = (holds(&harness, "mulzz"), gesture(&harness));
        if !kept || lock.is_some() {
            wrong.push(format!("{}: the list holds what is typed: {kept}, the gesture: {lock:?}", field.name));
        }
        wrong.extend(field.wrong(&harness, field.typed));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Escape in the frame in which a field takes the keyboard back closes the list in front, if there is one, and not the field: its key
/// still writes what was typed.
#[test]
fn escape_as_a_field_out_of_the_canvas_takes_the_keyboard_keeps_its_text() {
    let mut wrong = Vec::new();
    let alone = outside().into_iter().map(|field| (field, false));
    for (field, list) in alone.chain(under_a_list().map(|field| (field, true))) {
        let mut harness = field.with_text();
        question(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, ASKED), "CONTROL, {}: the question is open", field.name);
        if list {
            list_in_front(&mut harness, field.name);
        }
        escape_as_a_field_takes_the_keyboard(&mut harness, field.name);
        assert!(!list || !holds(&harness, "mul"), "CONTROL, {}: the list is closed", field.name);
        if sent(&harness, field.command) != 0 || !holds(&harness, field.typed) {
            wrong.push(format!("{}, a list: {list}: sent {} times, or its text lost", field.name, sent(&harness, field.command)));
            continue;
        }
        (field.end)(&mut harness);
        steps(&mut harness, 4);
        wrong.extend(field.wrong(&harness, field.typed).map(|found| format!("a list: {list}, {found}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The field of a name of the panel is open without the keyboard once its view is shown again: Escape closes it, as it does with the
/// keyboard, and no agent waits for it any more.
#[test]
fn escape_closes_a_name_of_the_panel_whose_view_is_shown_again() {
    let panelled = json!({ "function": "panelled" });
    let goes = [
        (("view.show_function", json!({ "function": "main" })), ("view.show_function", panelled)),
        (
            ("view.set_view", json!({ "function": "panelled", "view": "diagram" })),
            ("view.set_view", json!({ "function": "panelled", "view": "panel", "split": "diagram" })),
        ),
    ];
    let mut wrong = Vec::new();
    for ((away, hides), (back, shows)) in goes {
        let mut harness = naming_x();
        typed(&mut harness, "volts");
        for (command, params, shown) in [(away, &hides, false), (back, &shows, true)] {
            harness.state().host.session.borrow_mut().execute(command, params).unwrap();
            steps(&mut harness, 6);
            assert_eq!(holds(&harness, "volts"), shown, "CONTROL, {away}: whether the field is on the screen");
        }
        let keyed = harness.query_all_by_role(Role::TextInput).any(|node| node.is_focused());
        assert!(!keyed && gesture(&harness).is_some(), "CONTROL, {away}: the field is open, and has no keyboard");
        press(&mut harness, &[Key::Escape]);
        let (held, lock, sent) = (holds(&harness, "volts"), gesture(&harness), sent(&harness, "panel.rename"));
        if held || lock.is_some() || sent != 0 {
            wrong.push(format!("{away}: held: {held}, the gesture: {lock:?}, sent {sent} times"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What closing the window to install an update stops (ide.md 2): a text typed and not written, in whichever field it is, and
/// nothing for a field left as it was.
#[test]
fn an_update_says_that_a_text_typed_is_not_written() {
    use labcraft_ide::updates::{Found, Release};
    let mut wrong = Vec::new();
    for name in [
        "the documentation of a function",
        "the width of an element",
        "the name of an element on the panel",
        "the documentation of a type",
        "the name of a member of a type",
    ] {
        let field = outside_named(name);
        for text in [None, Some(field.typed)] {
            let mut harness = (field.open)();
            if let Some(text) = text {
                typed(&mut harness, text);
            }
            question(&mut harness);
            steps(&mut harness, 4);
            assert!(says(&harness, ASKED), "CONTROL, {name}: the question is open");
            harness.state_mut().ide.set_checks_updates(true);
            harness.state_mut().ide.ask("ide.check_updates");
            steps(&mut harness, 3);
            let release = Release { version: "9.1.0".to_owned(), notes: String::new(), page: String::new(), installs: true };
            harness.state_mut().ide.update_found(Found::Newer(release), true);
            steps(&mut harness, 3);
            harness.get_by_label("Install now").click();
            steps(&mut harness, 3);
            assert!(says(&harness, "Install LabCraft 9.1.0"), "CONTROL, {name}: the dialog says what the update stops");
            assert!(text.is_none_or(|text| holds(&harness, text)), "CONTROL, {name}: the field holds what is typed");
            let said = says(&harness, "a text typed and not written");
            if said != text.is_some() {
                wrong.push(format!("{name}, typed {text:?}: said: {said}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What an agent writes under a field of [`outside`]: the field, the command with its parameters, and what the field then shows.
fn written_by_an_agent() -> [(&'static str, &'static str, Value, &'static str); 4] {
    [
        ("the documentation of a function", "function.set_doc", json!({ "file": "main.lcf", "doc": "Halves." }), "Halves."),
        ("the width of an element", "panel.resize", json!({ "file": "panelled.lcf", "element": "x", "size": [1000, 48] }), "1000"),
        ("the documentation of a type", "type.set_doc", json!({ "file": "Step.lct", "doc": "One step." }), "One step."),
        ("the top size of a block", "block.set_size", json!({ "file": "psu/set.lcf", "top": 12 }), "12"),
    ]
}

/// A field open and left as it was holds nothing of the user: it takes the value that an agent writes, before the question is closed or
/// after, says no text typed (architecture 12.5), and writes nothing on a click elsewhere.
#[test]
fn a_field_left_as_it_was_takes_what_an_agent_writes() {
    let mut wrong = Vec::new();
    for (name, command, params, value) in written_by_an_agent() {
        let field = outside_named(name);
        for closed_before in [false, true] {
            let mut harness = (field.open)();
            let before = field.files(&harness);
            question(&mut harness);
            steps(&mut harness, 4);
            assert!(says(&harness, ASKED), "CONTROL, {name}: the question is open");
            if closed_before {
                close_question(&mut harness);
            }
            agent_does(&mut harness, command, &params);
            let files = field.files(&harness);
            assert_ne!(files, before, "CONTROL, {name}: the agent wrote");
            close_question(&mut harness);
            let held = holds(&harness, value) || holds(&harness, &format!("{value} places"));
            let lock = gesture(&harness);
            click_at(&mut harness, egui::pos2(640.0, 795.0), Modifiers::NONE);
            steps(&mut harness, 4);
            let sent = sent(&harness, field.command);
            if !held || lock.is_some() || field.files(&harness) != files || sent != 0 {
                wrong.push(format!("{name}, closed before: {closed_before}: holds `{value}`: {held}, the gesture: {lock:?}, sent {sent} times"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A text that the user changed stays when an agent writes behind the question, and is written over that once the user enters it.
#[test]
fn a_text_changed_stays_when_an_agent_writes_behind_a_question() {
    let mut wrong = Vec::new();
    for (name, command, params, _) in written_by_an_agent() {
        let field = outside_named(name);
        let mut harness = field.with_text();
        question(&mut harness);
        steps(&mut harness, 4);
        assert_eq!(sent(&harness, field.command), 0, "DEFECT, {name}: the question wrote what was typed");
        agent_does(&mut harness, command, &params);
        close_question(&mut harness);
        assert!(holds(&harness, field.typed), "{name}: the field holds what the user typed");
        (field.end)(&mut harness);
        steps(&mut harness, 4);
        wrong.extend(field.wrong(&harness, field.typed));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A number left as it was, all of it selected, takes a longer one with all of that selected: what is typed is the whole number.
#[test]
fn a_number_that_an_agent_changed_is_typed_over_whole() {
    let mut wrong = Vec::new();
    for (name, command, params, number) in written_by_an_agent().into_iter().filter_map(|(name, command, params, _)| match name {
        "the width of an element" => Some((name, command, params, "176")),
        "the top size of a block" => Some((name, command, params, "7")),
        _ => None,
    }) {
        let field = outside_named(name);
        for closed_before in [false, true] {
            let mut harness = (field.open)();
            question(&mut harness);
            steps(&mut harness, 4);
            if closed_before {
                close_question(&mut harness);
            }
            agent_does(&mut harness, command, &params);
            close_question(&mut harness);
            typed(&mut harness, number);
            (field.end)(&mut harness);
            steps(&mut harness, 4);
            wrong.extend(field.wrong(&harness, number).map(|found| format!("closed before: {closed_before}, {found}")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The field of a name goes away with what it names, when an agent renames that behind the question: the text typed is written
/// nowhere, and holds no agent up.
#[test]
fn the_field_of_a_name_closes_when_an_agent_renames_what_it_names() {
    let mut wrong = Vec::new();
    for (name, command, params, written) in [
        ("the name of a function", "function.rename", json!({ "file": "main.lcf", "name": "start" }), renamed_to("start")),
        (
            "the name of an element on the panel",
            "panel.rename",
            json!({ "file": "panelled.lcf", "element": "x", "name": "ohms" }),
            element_renamed("ohms"),
        ),
        (
            "the name of a member of a type",
            "type.rename_member",
            json!({ "file": "Step.lct", "member": "low", "name": "floor" }),
            only("/p/Step.lct", STEP.replace("low:", "floor:")),
        ),
    ] {
        let field = outside_named(name);
        for text in [None, Some(field.typed)] {
            let mut harness = (field.open)();
            if let Some(text) = text {
                typed(&mut harness, text);
            }
            question(&mut harness);
            steps(&mut harness, 4);
            assert_eq!(sent(&harness, field.command), 0, "DEFECT, {name}: the question wrote what was typed");
            agent_does(&mut harness, command, &params);
            close_question(&mut harness);
            click_at(&mut harness, egui::pos2(640.0, 795.0), Modifiers::NONE);
            steps(&mut harness, 4);
            let kept = written.iter().all(|(path, text)| file(&harness, path) == *text);
            let (held, lock, sent) = (text.is_some_and(|text| holds(&harness, text)), gesture(&harness), sent(&harness, field.command));
            if !kept || held || lock.is_some() || sent != 0 {
                wrong.push(format!(
                    "{name}, typed {text:?}: the files as the agent left them: {kept}, held: {held}, the gesture: {lock:?}, sent {sent} times"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The form of a type has its keys again once an agent renamed the member whose name was being typed.
#[test]
fn the_form_of_a_type_has_its_keys_once_the_member_typed_is_gone() {
    let mut harness = name_of_a_member();
    typed(&mut harness, "least");
    question(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(sent(&harness, "type.rename_member"), 0, "DEFECT: the question wrote what was typed");
    agent_does(&mut harness, "type.rename_member", &json!({ "file": "Step.lct", "member": "low", "name": "floor" }));
    close_question(&mut harness);
    harness.get_by_label("Move high").click();
    steps(&mut harness, 3);
    press(&mut harness, &[Key::Delete]);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/Step.lct"), "labcraft 1\n\ntype Step = struct { floor: f64 }\n");
}

/// A type file that does not read for a moment, saved half changed by another editor, takes no name typed away: the text is there
/// again with the form.
#[test]
fn the_name_of_a_member_comes_back_with_a_form_that_reads_again() {
    let mut harness = name_of_a_member();
    typed(&mut harness, "least");
    let saved = |harness: &mut Harness<'static, State>, text: &str| {
        harness.state().host.memory.put("/p/Step.lct", text);
        harness.state().host.session.borrow_mut().files_changed();
        steps(harness, 8);
    };
    saved(&mut harness, "labcraft 1\n\ntype Step = struct { low: f64\n");
    assert!(says(&harness, "This file does not read") && !holds(&harness, "least"), "CONTROL: the form is not shown");
    saved(&mut harness, STEP);
    assert!(says(&harness, "Name of high"), "CONTROL: the form is shown again");
    assert!(holds(&harness, "least"), "the text typed is lost");
    assert_eq!(sent(&harness, "type.rename_member"), 0);
}

/// The question goes away while another window has the focus, as when the user answers its agent in a terminal: the field waits for
/// the focus of the window with its text and its selection, and nothing is written meanwhile.
#[test]
fn a_field_out_of_the_canvas_waits_for_the_focus_of_the_window() {
    let mut wrong = Vec::new();
    for field in outside() {
        let mut harness = field.with_text();
        harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
        steps(&mut harness, 2);
        let files = field.files(&harness);
        question(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, ASKED), "CONTROL, {}: the question is open", field.name);
        harness.input_mut().focused = false;
        steps(&mut harness, 2);
        close_question(&mut harness);
        steps(&mut harness, 3);
        if field.files(&harness) != files || sent(&harness, field.command) != 0 {
            wrong.push(format!("{}: written with no key", field.name));
            continue;
        }
        harness.input_mut().focused = true;
        steps(&mut harness, 3);
        typed(&mut harness, field.over);
        (field.end)(&mut harness);
        steps(&mut harness, 4);
        wrong.extend(field.wrong(&harness, &field.typed_over()));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A field just opened has all of its text selected, or none: what is typed once a question is closed replaces it.
#[test]
fn a_field_out_of_the_canvas_just_opened_is_typed_over_once_a_question_is_closed() {
    let mut wrong = Vec::new();
    for field in outside() {
        let mut harness = (field.open)();
        question(&mut harness);
        steps(&mut harness, 4);
        assert!(says(&harness, ASKED), "CONTROL, {}: the question is open", field.name);
        close_question(&mut harness);
        typed(&mut harness, field.typed);
        (field.end)(&mut harness);
        steps(&mut harness, 4);
        wrong.extend(field.wrong(&harness, field.typed));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Fields of [`outside`] whose name can be refused: the field, a name taken, what is typed then, and the name that it makes.
const REFUSED: [(&str, &str, &str, &str); 3] = [
    ("the name of an element on the panel", "y", "volts", "volts"),
    ("the name of a function", "helper", "2", "helper2"),
    ("the name of a new function", "main", "2", "main2"),
];

/// A name refused keeps its field open, its cursor after the text, or on the panel all of its text selected; a question sends
/// it no other time, and what is typed once the question is closed goes there.
#[test]
fn a_name_refused_is_corrected_once_a_question_is_closed() {
    let mut wrong = Vec::new();
    for (name, refused, more, corrected) in REFUSED {
        let field = outside_named(name);
        let mut harness = (field.open)();
        typed(&mut harness, refused);
        press(&mut harness, &[Key::Enter]);
        steps(&mut harness, 4);
        assert!(holds(&harness, refused) && sent(&harness, field.command) == 1, "CONTROL, {name}: refused, the field stays open");
        question(&mut harness);
        steps(&mut harness, 6);
        assert!(says(&harness, ASKED), "CONTROL, {name}: the question is open");
        if !holds(&harness, refused) || sent(&harness, field.command) != 1 {
            wrong.push(format!("{name}: sent {} times", sent(&harness, field.command)));
            continue;
        }
        close_question(&mut harness);
        typed(&mut harness, more);
        press(&mut harness, &[Key::Enter]);
        steps(&mut harness, 4);
        for (path, text) in (field.written)(corrected) {
            if file(&harness, &path) != text {
                wrong.push(format!("{name}: {path} holds {:?}", file(&harness, &path)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A size emptied, its field open: what is typed once the question is closed is the whole number, and not digits beside the old one.
#[test]
fn a_size_emptied_is_typed_again_once_a_question_is_closed() {
    let mut harness = top_of_a_block();
    press(&mut harness, &[Key::Backspace]);
    assert!(!holds(&harness, "5"), "CONTROL: the field is empty");
    question_comes(&mut harness, &[("/p/psu/set.lcf", Some(SET))]);
    close_question(&mut harness);
    typed(&mut harness, "9");
    press(&mut harness, &[Key::Enter]);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/psu/set.lcf"), SET.replace("    top 5\n", "    top 9\n"));
}

/// An arrow in the very frame after a field has the keyboard again moves its cursor, and not the keyboard.
#[test]
fn an_arrow_right_after_a_question_moves_the_cursor_of_a_field() {
    let mut harness = documentation_of_a_function();
    typed(&mut harness, "Doubles.");
    question_comes(&mut harness, &[]);
    just_closed(&mut harness);
    press(&mut harness, &[Key::ArrowLeft]);
    typed(&mut harness, " x");
    ctrl_enter(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(text_of(&harness, "/p/main.lcf"), MAIN.replace("fn main(", "/// Doubles x.\nfn main("));
}

/// A name that the command palette over its field sends, and that is refused, leaves the search of the palette the keyboard;
/// once the palette is closed, the field has it.
#[test]
fn a_name_refused_under_the_palette_leaves_it_the_keyboard() {
    let mut wrong = Vec::new();
    for (name, refused, more, corrected) in REFUSED {
        let field = outside_named(name);
        let mut harness = (field.open)();
        typed(&mut harness, refused);
        press(&mut harness, &[Key::F1]);
        steps(&mut harness, 4);
        assert!(palette_open(&harness), "CONTROL, {name}: the palette is open");
        if !palette_field(&harness).is_focused() || !holds(&harness, refused) || sent(&harness, field.command) != 1 {
            wrong.push(format!(
                "{name}: the search has the keyboard: {}, sent {} times",
                palette_field(&harness).is_focused(),
                sent(&harness, field.command)
            ));
            continue;
        }
        press(&mut harness, &[Key::Escape]);
        assert!(!palette_open(&harness), "CONTROL, {name}: the palette is closed");
        typed(&mut harness, more);
        press(&mut harness, &[Key::Enter]);
        steps(&mut harness, 4);
        for (path, text) in (field.written)(corrected) {
            if file(&harness, &path) != text {
                wrong.push(format!("{name}: {path} holds {:?}", file(&harness, &path)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The command palette over the name of a new type ends it, as Enter does, and the field of the definition opens under the
/// palette: it leaves the search the keyboard, and has it once the palette is closed.
#[test]
fn a_definition_opened_under_the_palette_leaves_it_the_keyboard() {
    let mut harness = new_in_project("New type");
    typed(&mut harness, "Plan");
    press(&mut harness, &[Key::F1]);
    steps(&mut harness, 4);
    assert!(says(&harness, "type Plan ="), "CONTROL: the definition is open");
    assert!(palette_field(&harness).is_focused(), "the search has the keyboard");
    press(&mut harness, &[Key::Escape]);
    typed(&mut harness, "i8");
    ctrl_enter(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/Plan.lct").as_deref(), Some("labcraft 1\n\ntype Plan = i8\n"));
}

/// The question goes away with a list in use in front of it, which has `mul` in its search: `zz` typed then goes there too.
fn typed_in_the_list(harness: &mut Harness<'static, State>, name: &str) -> bool {
    question(harness);
    steps(harness, 4);
    list_in_front(harness, name);
    close_question(harness);
    typed(harness, "zz");
    holds(harness, "mulzz")
}

/// Escape closes the list, and leaves the keyboard to the field that waits for it.
fn close_the_list(harness: &mut Harness<'static, State>, name: &str) {
    press(harness, &[Key::Escape]);
    assert!(!holds(harness, "mulzz"), "CONTROL, {name}: the list is closed");
}

/// A name that is sent since a list has the keyboard once the question is closed, and that is refused, leaves it to the list; once the
/// list is closed, the field has it.
#[test]
fn a_name_refused_under_a_list_in_use_leaves_it_the_keyboard() {
    let mut wrong = Vec::new();
    for (name, refused, more, corrected) in REFUSED {
        let field = outside_named(name);
        let mut harness = (field.open)();
        typed(&mut harness, refused);
        let kept = typed_in_the_list(&mut harness, name);
        assert_eq!(sent(&harness, field.command), 1, "CONTROL, {name}: sent as the question is closed");
        if !kept || !holds(&harness, refused) {
            wrong.push(format!("{name}: the list holds what is typed: {kept}, the field its name: {}", holds(&harness, refused)));
            continue;
        }
        close_the_list(&mut harness, name);
        typed(&mut harness, more);
        press(&mut harness, &[Key::Enter]);
        steps(&mut harness, 4);
        for (path, text) in (field.written)(corrected) {
            if file(&harness, &path) != text {
                wrong.push(format!("{name}: {path} holds {:?}", file(&harness, &path)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The name of a new type ends in the same way, and the field of its definition opens under the list: it leaves it the keyboard, and
/// has it once the list is closed.
#[test]
fn a_definition_opened_under_a_list_in_use_leaves_it_the_keyboard() {
    let mut harness = new_in_project("New type");
    typed(&mut harness, "Plan");
    let kept = typed_in_the_list(&mut harness, "the name of a new type");
    assert!(says(&harness, "type Plan ="), "CONTROL: the definition is open");
    assert!(kept, "the list has the keyboard, and what is typed");
    close_the_list(&mut harness, "the definition of a new type");
    typed(&mut harness, "i8");
    ctrl_enter(&mut harness);
    steps(&mut harness, 4);
    assert_eq!(file(&harness, "/p/Plan.lct").as_deref(), Some("labcraft 1\n\ntype Plan = i8\n"));
}

/// The command palette over a field takes the keyboard for its search, which writes the field, as a click elsewhere does; the
/// definition of a new type waits for Ctrl+Enter, whatever has the keyboard.
#[test]
fn the_palette_over_a_field_out_of_the_canvas_writes_it() {
    let mut wrong = Vec::new();
    for field in outside().into_iter().filter(|field| field.command != "type.create") {
        let mut harness = field.with_text();
        press(&mut harness, &[Key::F1]);
        steps(&mut harness, 4);
        assert!(palette_open(&harness), "CONTROL, {}: the palette is open", field.name);
        wrong.extend(field.wrong(&harness, field.typed));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `Save`, run from the palette over a question, enters the fields that it enters with no question.
#[test]
fn save_over_a_question_enters_the_fields_out_of_the_canvas() {
    let mut wrong = Vec::new();
    for field in outside().into_iter().filter(|field| field.saved) {
        let mut harness = field.with_text();
        if let Some(found) = asked_over(&mut harness, &field, (Some(Key::Escape), 4)) {
            wrong.push(found);
            continue;
        }
        run_in_palette(&mut harness, "ide.save {}");
        assert!(says(&harness, ASKED), "CONTROL, {}: the question is still open", field.name);
        wrong.extend(field.wrong(&harness, field.typed));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One node or one element of `function`, by its `kind`, is what is selected.
fn select(harness: &mut Harness<'static, State>, function: &str, kind: &str, name: &str) {
    harness.state().host.send("view.select", json!({ "function": function, kind: [name] })).take().unwrap().unwrap();
    steps(harness, 4);
}

/// `984` is typed in a field of the `Inspector` of `first`, one of the `kind` of `function`, when the question comes, and an agent
/// selects `other` behind the question: the text goes away with its field, and is never written, neither there nor once
/// `first` is selected again.
fn goes_with_its_field(mut harness: Harness<'static, State>, files: Files<'_>, function: &str, (kind, first, other): (&str, &str, &str)) {
    typed(&mut harness, "984");
    assert!(holds(&harness, "984"), "CONTROL: the field holds what is typed");
    question_comes(&mut harness, files);
    select(&mut harness, function, kind, other);
    close_question(&mut harness);
    assert!(!holds(&harness, "984"), "the text of `{first}` is in the field of `{other}`");
    press(&mut harness, &[Key::Enter]);
    select(&mut harness, function, kind, first);
    assert!(!holds(&harness, "984"), "the text of `{first}` came back");
    press(&mut harness, &[Key::Enter]);
    assert_files(&harness, files, "nothing is written");
}

#[test]
fn a_width_typed_never_goes_to_the_element_selected_behind_a_question() {
    goes_with_its_field(of_the_element("Size W"), &[("/p/panelled.lcf", Some(PANELLED))], "panelled", ("elements", "x", "y"));
}

#[test]
fn a_place_typed_never_goes_to_the_node_selected_behind_a_question() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    let (on_a, _) = canvas_element(&harness, "a, core.mul");
    click_at(&mut harness, on_a, Modifiers::NONE);
    let field = inspector_field(&harness, "Place X");
    all_selected(&mut harness, field.center());
    goes_with_its_field(harness, &[("/p/main.lcf", Some(MAIN))], "main", ("nodes", "a", "y"));
}

/// A wait that the file does not name, which its first place gives the label `#wait` (commands.md 9.3), and a node with a name and
/// a place.
const WAITS: &str = "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64) -> (y: f64) {\n    time.wait(10 ms)\n    y = core.add(x, 1.0)\n}\n";
const NAMED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n\nlayout {\n    node a at (200, 80)\n}\n";

/// The `Inspector` of the node `name` of `main`, whose file holds `text`.
fn inspected(text: &str, name: &str) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[("/p/main.lcf", text)]));
    select(&mut harness, "main", "nodes", name);
    harness
}

/// `text` typed over the one of the field `label` of the `Inspector`, and not entered.
fn typed_over(harness: &mut Harness<'static, State>, label: &str, text: &str) {
    let field = inspector_field(harness, label);
    all_selected(harness, field.center());
    typed(harness, text);
    assert!(holds(harness, text), "CONTROL, {label}: the field holds what is typed");
}

/// The first edit of a node renames it, and the user goes on in its next field, by Tab or by a click: the field has the keyboard,
/// and what is typed in it is written, also when the session answers the first edit only once it is typed.
#[test]
fn the_next_field_of_a_node_that_an_edit_renames_has_the_keyboard() {
    type Edit<'a> = (&'a str, &'a str);
    type Goes = fn(&mut Harness<'static, State>, &str);
    /// The file and the node, its first field and what is typed in it, how the user goes to the next one and what is typed there,
    /// whether the answer of the session comes late, and the file that comes out.
    type Case<'a> = (Edit<'a>, Edit<'a>, Goes, Edit<'a>, bool, &'a str);
    // The titles of the sections and the choices between two fields take the keyboard too.
    let by_tab = |harness: &mut Harness<'static, State>, label: &str| {
        for _ in 0..8 {
            press(harness, &[Key::Tab]);
            if with_role(harness, label, Role::TextInput).is_some_and(|field| field.is_focused()) {
                break;
            }
        }
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(harness, 1);
    };
    let by_a_click = |harness: &mut Harness<'static, State>, label: &str| {
        let field = inspector_field(harness, label);
        all_selected(harness, field.center());
    };
    let labelled = WAITS.replace("    time.wait(", "    #wait: time.wait(") + "\nlayout {\n    node #wait at (400, 300)\n}\n";
    let volts = NAMED.replace("a = core.mul", "volts = core.mul").replace("add(a, ", "add(volts, ").replace("node a at (200", "node volts at (640");
    let cases: [Case<'_>; 4] = [
        ((WAITS, "@7"), ("Place X", "400"), by_tab, ("Place Y", "300"), false, &labelled),
        ((NAMED, "a"), ("Name", "volts"), by_tab, ("Place X", "640"), false, &volts),
        ((NAMED, "a"), ("Name", "volts"), by_a_click, ("Place X", "640"), false, &volts),
        ((NAMED, "a"), ("Name", "volts"), by_a_click, ("Place X", "640"), true, &volts),
    ];
    let mut wrong = Vec::new();
    for ((text, node), (first, value), goes, (next, then), late, expected) in cases {
        let mut harness = inspected(text, node);
        typed_over(&mut harness, first, value);
        *harness.state().host.hold.borrow_mut() = late.then_some("value.rename");
        goes(&mut harness, next);
        typed(&mut harness, then);
        assert_eq!(harness.state().host.held.borrow().len(), usize::from(late), "CONTROL: whether an answer is held");
        *harness.state().host.hold.borrow_mut() = None;
        harness.state().host.release();
        steps(&mut harness, 4);
        press(&mut harness, &[Key::Enter]);
        steps(&mut harness, 4);
        let found = text_of(&harness, "/p/main.lcf");
        if found != expected {
            wrong.push(format!("{first} of {node}, then {next}, the answer late: {late}: the file holds {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The name that a node had before the user renamed it can go to another one: what is typed for the first never goes there.
#[test]
fn a_place_typed_never_goes_to_the_node_that_takes_the_name_of_a_node_renamed() {
    let two =
        "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    b = core.mul(x, 3.0)\n    y = core.add(a, b)\n}\n";
    let mut harness = inspected(two, "a");
    typed_over(&mut harness, "Name", "volts");
    press(&mut harness, &[Key::Enter]);
    steps(&mut harness, 4);
    agent_does(&mut harness, "value.rename", &json!({ "file": "main.lcf", "value": "b", "name": "a" }));
    let renamed = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 3.0)\n    volts = core.mul(x, 2.0)\n    y = core.add(volts, a)\n}\n";
    assert_eq!(text_of(&harness, "/p/main.lcf"), renamed, "CONTROL: both are renamed");
    let field = inspector_field(&harness, "Place X");
    all_selected(&mut harness, field.center());
    goes_with_its_field(harness, &[("/p/main.lcf", Some(renamed))], "main", ("nodes", "volts", "a"));
}
