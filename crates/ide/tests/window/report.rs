//! `Report a bug` (ide.md 2, #698): the form shows exactly what leaves, nothing of the project is in it before it is ticked, and
//! nothing leaves but by a click. What is expected is written by hand from ide.md 2 and commands.md 6.8.

use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT as _;
use labcraft_engine::bug_report::Machine;
use labcraft_ide::report::{NotSent, Sending, Sends};

use super::bars::{offer, press};
use super::problem_lines::line;
use super::*;

const SENT: &str = "Exactly what is sent";
const SYSTEM: &str = "Windows 11 (10.0.22631)";
const PICTURE: &str = "A picture of the window";
const FILE: &str = "The text of main.lcf";
const JOURNAL: &str = "The last lines of the journal";

fn machine() -> Machine {
    Machine { system: SYSTEM.to_owned(), home: Some("/home/me".to_owned()) }
}

fn window(prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(fake(), prefs);
    harness.state_mut().ide.set_machine(machine());
    harness.state().host.session.borrow_mut().with_machine(machine());
    steps(&mut harness, 4);
    harness
}

/// Opens the form by the button of the top bar.
fn open(harness: &mut Harness<'_, State>) {
    click_role(harness, "Report a bug", Role::Button);
    steps(harness, 3);
    assert!(is_open(harness));
}

fn is_open(harness: &Harness<'_, State>) -> bool {
    harness.query_by_label(SENT).is_some()
}

/// Opens the form with the keyboard in its description.
pub(super) fn describe(harness: &mut Harness<'_, State>) {
    open(harness);
    write(harness, "Description", "");
}

/// The text of a field, by its name.
fn holds(harness: &Harness<'_, State>, name: &str) -> String {
    let nodes: Vec<_> = harness.query_all_by_label(name).filter(|node| node.accesskit_node().is_text_input()).collect();
    assert_eq!(nodes.len(), 1, "{name}");
    nodes[0].value().unwrap_or_default()
}

fn write(harness: &mut Harness<'_, State>, name: &str, text: &str) {
    let node = harness.query_all_by_label(name).find(|node| node.accesskit_node().is_text_input()).expect("the field");
    node.focus();
    steps(harness, 2);
    harness.event(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

fn ticked(harness: &Harness<'_, State>, name: &str) -> bool {
    harness.get_by_label(name).accesskit_node().toggled() == Some(Toggled::True)
}

fn tick(harness: &mut Harness<'_, State>, name: &str) {
    harness.get_by_label(name).click();
    steps(harness, 4);
}

/// Clicks a way out: what it put on the clipboard, a picture as its size.
fn leave(harness: &mut Harness<'_, State>, button: &str) -> Vec<String> {
    harness.get_by_label(button).click();
    let mut copied = Vec::new();
    for _ in 0..4 {
        steps(harness, 1);
        copied.extend(harness.output().platform_output.commands.iter().filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            egui::OutputCommand::CopyImage(image) => Some(format!("{:?}", image.size)),
            _ => None,
        }));
    }
    copied
}

fn about() -> String {
    format!("LabCraft {}\n{SYSTEM}", labcraft_ide::VERSION)
}

/// What the command of the session drafts.
fn drafted(harness: &Harness<'_, State>, params: &Value) -> Value {
    harness.state().host.session.borrow_mut().execute("diagnostics.bug_report", params).unwrap()
}

/// The button of the top bar and the row of `Help` open the same form. It shows what is typed as it leaves; the two ways out give the
/// draft of the command, and nothing leaves before.
#[test]
fn the_form_shows_what_leaves_and_leaves_by_a_click_alone() {
    let mut harness = window(Prefs::default());
    menu_item(&harness, "Help").expect("the menu").click();
    steps(&mut harness, 3);
    let row = menu_row(&harness, "Report a bug…").expect("the row of the menu");
    click_at(&mut harness, row, Modifiers::NONE);
    steps(&mut harness, 3);
    assert!(is_open(&harness), "from the menu");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(!is_open(&harness), "Escape closes it");

    open(&mut harness);
    assert_eq!(holds(&harness, SENT), format!("[Bug]\n\n{}\n", about()));
    assert!([PICTURE, FILE, JOURNAL].iter().all(|name| !ticked(&harness, name)), "nothing is ticked");
    assert!(harness.get_by_label("Open GitHub Issue").accesskit_node().is_disabled(), "an issue has a title");
    // The title has the keyboard.
    harness.event(egui::Event::Text("A wire moves".to_owned()));
    steps(&mut harness, 2);
    write(&mut harness, "Description", "I opened /home/me/bench.");
    write(&mut harness, "To answer you (optional)", "@me");
    harness.get_by_label("Idea").click();
    steps(&mut harness, 2);
    let text = format!("[Idea] A wire moves\n\nI opened ~/bench.\n\n{}\n\nTo answer: @me\n", about());
    assert_eq!(holds(&harness, SENT), text);
    let sent = harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "diagnostics.bug_report").count();
    assert!(harness.state().outward.is_empty() && sent == 0, "nothing left, nothing was read");

    assert_eq!(leave(&mut harness, "Copy report"), [text.as_str()]);
    assert!(harness.state().outward.is_empty());
    assert_eq!(leave(&mut harness, "Open GitHub Issue"), [""; 0], "the clipboard stays as it is");
    let draft = drafted(&harness, &json!({ "kind": "idea", "title": "A wire moves", "description": "I opened /home/me/bench.", "contact": "@me" }));
    assert_eq!(harness.state().outward, [Outward::OpenLink(draft["link"].as_str().unwrap().to_owned())]);
    assert_eq!(draft["text"].as_str().unwrap(), text.trim_end());
}

/// A bug waits for a description, which what is ticked does not replace; an idea and a question need a title alone.
#[test]
fn a_bug_waits_for_a_description() {
    let mut harness = window(Prefs::default());
    let waits = |harness: &Harness<'_, State>| harness.get_by_label("Open GitHub Issue").accesskit_node().is_disabled();
    open(&mut harness);
    write(&mut harness, "Title", "Crash");
    write(&mut harness, "Description", " \n");
    write(&mut harness, "To answer you (optional)", "@me");
    tick(&mut harness, FILE);
    assert!(waits(&harness), "nothing says what happened");
    assert!(!harness.get_by_label("Copy report").accesskit_node().is_disabled());
    let button = harness.get_by_label("Open GitHub Issue").rect().center();
    harness.event(egui::Event::PointerMoved(button));
    steps(&mut harness, 60);
    assert!(harness.query_by_label("Describe the bug first").is_some());
    for kind in ["Idea", "Question"] {
        harness.get_by_label(kind).click();
        steps(&mut harness, 2);
        assert!(!waits(&harness), "{kind}");
    }
    harness.get_by_label("Bug").click();
    steps(&mut harness, 2);
    assert!(waits(&harness));
    write(&mut harness, "Description", "It moves.");
    assert!(!waits(&harness));
}

/// What is typed stays when the form closes and when LabCraft starts again; what is ticked does not. `Clear` empties the form.
#[test]
fn what_is_typed_stays_and_what_is_ticked_goes() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    write(&mut harness, "Title", "Kept");
    write(&mut harness, "Description", "Kept too");
    tick(&mut harness, FILE);
    tick(&mut harness, JOURNAL);
    let sent = holds(&harness, SENT);
    assert!(sent.contains(&format!("main.lcf:\n\n```text\n{MAIN}```")), "{sent}");
    assert!(sent.contains("The journal has no line yet."), "{sent}");
    assert_eq!(leave(&mut harness, "Copy report"), [sent.as_str()]);
    tick(&mut harness, FILE);
    assert!(!holds(&harness, SENT).contains("fn main"), "unticked, it is gone at once");
    harness.get_by_label("Close").click();
    steps(&mut harness, 3);
    assert!(!is_open(&harness));
    let mut again = restarted(&harness);
    for harness in [&mut harness, &mut again] {
        open(harness);
        assert_eq!((holds(harness, "Title"), holds(harness, "Description")), ("Kept".to_owned(), "Kept too".to_owned()));
        assert!(!ticked(harness, FILE) && !ticked(harness, JOURNAL));
        assert!(!holds(harness, SENT).contains("journal"));
    }
    // Ticks alone are something to clear, and so is the kind.
    for name in [FILE, JOURNAL, PICTURE] {
        tick(&mut harness, name);
        steps(&mut harness, 4);
        assert!(ticked(&harness, name), "CONTROL: {name}");
    }
    harness.get_by_label("Idea").click();
    steps(&mut harness, 2);
    harness.get_by_label("Clear").click();
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Title") + &holds(&harness, "Description"), "");
    assert!([PICTURE, FILE, JOURNAL].iter().all(|name| !ticked(&harness, name)));
    assert_eq!(holds(&harness, SENT), format!("[Bug]\n\n{}\n", about()));
    assert!(harness.get_by_label("Clear").accesskit_node().is_disabled());
    tick(&mut harness, JOURNAL);
    assert!(!harness.get_by_label("Clear").accesskit_node().is_disabled());
}

/// What the last button did is said until the report changes, by a tick too: what is on the clipboard is then another report.
#[test]
fn a_tick_ends_what_the_last_button_said() {
    const COPIED: &str = "The report is on the clipboard.";
    const PUBLIC: &str = "Open GitHub Issue is public: everyone can read it.";
    let mut harness = window(Prefs::default());
    open(&mut harness);
    for name in [FILE, JOURNAL, PICTURE] {
        leave(&mut harness, "Copy report");
        assert!(harness.query_by_label(COPIED).is_some() && harness.query_by_label(PUBLIC).is_none(), "CONTROL: {name}");
        tick(&mut harness, name);
        steps(&mut harness, 4);
        assert!(harness.query_by_label(COPIED).is_none() && harness.query_by_label(PUBLIC).is_some(), "{name}");
    }
}

/// `Report a bug…` of a line of `Problems` offers the file of that problem, not the function shown, as a bug whatever the last kind.
#[test]
fn a_problem_is_reported_with_its_own_file() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    harness.get_by_label("Question").click();
    steps(&mut harness, 2);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    let at = line(&harness, "error LC2001").expect("the problem of broken.lcf").center();
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    steps(&mut harness, 3);
    harness.get_by_label("Report a bug…").click();
    steps(&mut harness, 3);
    assert!(harness.query_by_label(FILE).is_none());
    tick(&mut harness, "The text of broken.lcf");
    let sent = holds(&harness, SENT);
    assert!(sent.starts_with("[Bug]") && sent.contains(&format!("broken.lcf:\n\n```text\n{BROKEN}```")), "{sent}");
}

#[test]
fn the_keyboard_returns_to_the_picture_box() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    for _ in 0..8 {
        if harness.get_by_label(PICTURE).accesskit_node().is_focused() {
            break;
        }
        press(&mut harness, Modifiers::NONE, Key::Tab);
    }
    assert!(harness.get_by_label(PICTURE).accesskit_node().is_focused(), "Tab reached the box");
    press(&mut harness, Modifiers::NONE, Key::Space);
    steps(&mut harness, 6);
    assert!(harness.query_by_label("The picture of the window").is_some());
    assert!(harness.get_by_label(PICTURE).accesskit_node().is_focused(), "the box kept the keyboard");
    press(&mut harness, Modifiers::NONE, Key::Tab);
    assert!(harness.get_by_label("Take again").accesskit_node().is_focused());
    shot(&mut harness, "report-picture-tab");
}

#[test]
fn the_form_says_when_the_title_was_cut() {
    const CUT: &str = "A title holds 200 characters: the rest was cut.";
    let mut harness = window(Prefs::default());
    open(&mut harness);
    let start: String = "The wire moved after a paste in Café. ".repeat(6).chars().take(199).collect();
    let full = format!("{start}é");
    harness.event(egui::Event::Paste(full.clone()));
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Title"), full);
    assert!(harness.query_by_label(CUT).is_none(), "nothing cut at exactly 200 characters");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.event(egui::Event::Paste(format!("{full}x")));
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Title"), full);
    assert!(harness.query_by_label(CUT).is_some(), "the last character was cut");
    shot(&mut harness, "report-title-cut");
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(holds(&harness, "Title"), start);
    assert!(harness.query_by_label(CUT).is_none(), "the title is shorter");
    harness.event(egui::Event::Text("xy".to_owned()));
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Title"), format!("{start}x"));
    assert!(harness.query_by_label(CUT).is_some(), "typing past the limit");
    press(&mut harness, Modifiers::NONE, Key::Home);
    harness.event(egui::Event::Text("z".to_owned()));
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Title"), format!("{start}x"), "inserting at the start kept the end");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert!(holds(&harness, "Title").is_empty());
    assert!(harness.query_by_label(CUT).is_none());
}

/// The boxes stay under the pointer when the picture comes, at the smallest usual size of a window.
#[test]
fn the_picture_moves_no_box_above_it() {
    let mut harness = window(Prefs::default());
    harness.set_size(egui::vec2(1280.0, 720.0));
    steps(&mut harness, 4);
    open(&mut harness);
    let before = harness.get_by_label(PICTURE).rect();
    tick(&mut harness, PICTURE);
    steps(&mut harness, 4);
    assert!(harness.query_by_label("The picture of the window").is_some(), "CONTROL");
    let after = harness.get_by_label(PICTURE).rect();
    assert!((after.top() - before.top()).abs() < 2.0, "{before:?} {after:?}");
    shot(&mut harness, "report-picture-1280");
}

/// While the session has not answered, the report cannot leave without what was ticked; a refusal is said under its box.
#[test]
fn a_part_that_is_not_there_yet_holds_the_ways_out() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    write(&mut harness, "Title", "Slow");
    *harness.state().host.hold.borrow_mut() = Some("diagnostics.bug_report");
    let under = harness.get_by_label("To answer you (optional)").rect();
    tick(&mut harness, JOURNAL);
    assert!(harness.query_by_label("Reading…").is_some());
    assert_eq!(harness.get_by_label("To answer you (optional)").rect(), under, "nothing moves meanwhile");
    for button in ["Open GitHub Issue", "Copy report"] {
        assert!(harness.get_by_label(button).accesskit_node().is_disabled(), "{button}");
    }
    let (sender, result) = harness.state().host.held.borrow_mut().pop().expect("asked");
    let _ = sender.send(result);
    steps(&mut harness, 3);
    assert!(!harness.get_by_label("Copy report").accesskit_node().is_disabled());
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.session.borrow_mut().execute("file.delete", &json!({ "path": "main.lcf" })).unwrap();
    tick(&mut harness, FILE);
    assert!(harness.query_by_label("`main.lcf` does not exist").is_some());
    assert!(!harness.get_by_label("Copy report").accesskit_node().is_disabled());
}

/// The last error said is in the description of a form with nothing typed, and goes with it; `Report a bug…` of a line of `Problems`
/// puts that problem, after what was typed.
#[test]
fn the_form_opens_on_the_last_error() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    assert_eq!(holds(&harness, "Description"), "", "no error, nothing");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    harness.state_mut().ide.say(Said::message("a bug of LabCraft in `node.add`, caught: /home/me/x".to_owned()));
    steps(&mut harness, 2);
    open(&mut harness);
    assert_eq!(holds(&harness, "Description"), "The error:\na bug of LabCraft in `node.add`, caught: /home/me/x");
    assert!(holds(&harness, SENT).contains("caught: ~/x"));
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert_eq!(harness.state().ide.prefs().report, labcraft_ide::report::Kept::default(), "nobody wrote about it");

    // LabCraft closed on the open form: the error is not taken for what the user typed.
    harness.state_mut().ide.say(Said::message("a bug of LabCraft in `node.add`, caught: old".to_owned()));
    steps(&mut harness, 2);
    open(&mut harness);
    let mut again = restarted(&harness);
    open(&mut again);
    assert_eq!(holds(&again, "Description"), "");
    press(&mut harness, Modifiers::NONE, Key::Escape);

    // The message itself opens the form.
    harness.state_mut().ide.say(Said::message("a bug of LabCraft in `node.move`, caught: y".to_owned()));
    steps(&mut harness, 2);
    let message = harness.query_all_by_label_contains("a bug of LabCraft in `node.move`").next().expect("the message").rect().center();
    click_at(&mut harness, message, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(holds(&harness, "Description"), "The error:\na bug of LabCraft in `node.move`, caught: y");
    write(&mut harness, "Title", "Moved");
    press(&mut harness, Modifiers::NONE, Key::Escape);

    let at = line(&harness, "error LC2001").expect("the problem of broken.lcf").center();
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    steps(&mut harness, 3);
    harness.get_by_label("Report a bug…").click();
    steps(&mut harness, 3);
    let description = holds(&harness, "Description");
    assert!(description.starts_with("The error:\na bug of LabCraft in `node.move`, caught: y\n\nThe error:\n"), "{description}");
    assert!(description.contains("LC2001") && description.contains("broken.lcf:6:18"), "{description}");
}

/// A report that a link does not hold is on the clipboard, whole, and the form says to paste it.
#[test]
fn a_report_too_long_for_a_link_goes_to_the_clipboard() {
    let mut harness = window(Prefs::default());
    open(&mut harness);
    write(&mut harness, "Title", "Long");
    let long = "é ".repeat(2_000);
    write(&mut harness, "Description", &long);
    steps(&mut harness, 6);
    shot(&mut harness, "report-long");
    let sent = holds(&harness, SENT);
    assert!(sent.contains(long.trim_end()));
    assert_eq!(leave(&mut harness, "Open GitHub Issue"), [sent]);
    let [Outward::OpenLink(link)] = harness.state().outward.as_slice() else { panic!("one link") };
    assert!(link.contains("Paste%20it%20here") && !link.contains("%C3%A9%20%C3%A9"), "{link}");
    assert!(harness.query_all_by_label_contains("too long for a link").next().is_some());
}

/// The picture is that of the window without the form; the text says its size, and it goes to the clipboard with the issue.
#[test]
fn the_picture_is_that_of_the_window_without_the_form() {
    let mut harness = window(Prefs::default());
    let set = json!({ "file": "main.lcf", "to": "y.b", "value": "2.0", "replace": true });
    harness.state().host.session.borrow_mut().execute("input.set_constant", &set).unwrap();
    let edited = text_of(&harness, "/p/main.lcf");
    assert_ne!(edited, MAIN, "CONTROL: there is a step to undo");
    steps(&mut harness, 4);
    open(&mut harness);
    write(&mut harness, "Title", "Seen");
    write(&mut harness, "Description", "It moves.");
    harness.get_by_label(PICTURE).click();
    (0..4).any(|_| {
        steps(&mut harness, 1);
        !is_open(&harness)
    });
    // The keys do nothing behind the form, which is not seen meanwhile.
    assert!(!is_open(&harness), "away while it is taken");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    steps(&mut harness, 6);
    assert!(is_open(&harness), "then back");
    assert_eq!(text_of(&harness, "/p/main.lcf"), edited);
    assert!(harness.query_by_label("The picture of the window").is_some());
    assert!(holds(&harness, SENT).contains("[A picture of the window, 1280 x 800]"));
    assert_eq!(leave(&mut harness, "Open GitHub Issue"), ["[1280, 800]"]);
    assert!(harness.query_by_label("The picture is on the clipboard: paste it under More.").is_some());
    shot(&mut harness, "report-picture");
    assert_eq!(leave(&mut harness, "Copy picture"), ["[1280, 800]"]);
    // An idea has no field `More`.
    harness.get_by_label("Idea").click();
    steps(&mut harness, 2);
    assert_eq!(leave(&mut harness, "Open GitHub Issue"), ["[1280, 800]"]);
    assert!(harness.query_by_label("The picture is on the clipboard: paste it in the issue.").is_some());
    tick(&mut harness, PICTURE);
    assert!(!holds(&harness, SENT).contains("picture"));
}

/// On the start page there is no function and no journal: their boxes are greyed, and a report leaves all the same.
#[test]
fn the_start_page_reports_too() {
    let mut harness = window(Prefs::default());
    harness.state_mut().closed = true;
    steps(&mut harness, 4);
    open(&mut harness);
    for name in ["The text of the function shown", JOURNAL] {
        assert!(harness.get_by_label(name).accesskit_node().is_disabled(), "{name}");
    }
    write(&mut harness, "Title", "Start");
    assert_eq!(leave(&mut harness, "Copy report"), [format!("[Bug] Start\n\n{}\n", about())]);
}

/// The form and the button of the top bar stay inside the window at each size, in the two themes, a newer version offered or not.
#[test]
fn the_form_and_its_button_stay_in_the_window() {
    for theme in ["light", "dark"] {
        let mut harness = window(prefs_with("appearance.theme", json!(theme)));
        harness.state_mut().ide.set_sends_reports(Sends::Yes);
        for (width, height) in [(1280.0, 720.0), (1000.0, 700.0), (640.0, 400.0)] {
            harness.set_size(egui::vec2(width, height));
            steps(&mut harness, 6);
            offer(&mut harness, "9.1.0");
            let room = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
            let button = harness.get_by_role_and_label(Role::Button, "Report a bug").rect();
            let newer = harness.get_by_label("Update to 9.1.0").rect();
            assert!(room.contains_rect(button) && button.left() >= newer.right(), "{width}: {button:?}, {newer:?}");
            open(&mut harness);
            for name in ["Close", "Copy report", "Open GitHub Issue", "Send"] {
                let rect = harness.get_by_label(name).rect();
                assert!(room.contains_rect(rect), "{width} x {height}, {name}: {rect:?}");
            }
            shot(&mut harness, &format!("report-{width}-{theme}"));
            press(&mut harness, Modifiers::NONE, Key::Escape);
        }
    }
}

const PLACE: &str = "Send goes to the maintainers of LabCraft, in a private place. No account needed.";
const ARRIVED: &str = "Sent. Thank you: the maintainers of LabCraft have it.";

/// A form of an app that sends, with a title.
fn ready() -> Harness<'static, State> {
    let mut harness = window(Prefs::default());
    harness.state_mut().ide.set_sends_reports(Sends::Yes);
    open(&mut harness);
    assert!(harness.query_by_label(PLACE).is_some(), "where it goes is said before");
    assert!(harness.get_by_label("Send").accesskit_node().is_disabled(), "a report has a title");
    write(&mut harness, "Title", "Seen");
    assert!(harness.get_by_label("Send").accesskit_node().is_disabled(), "and a bug a description");
    write(&mut harness, "Description", "It moves.");
    harness
}

/// Tab goes through the last row as it reads: from left to right, and from top to bottom in a narrow window, where the main button
/// is the first. Shift+Tab goes the other way.
#[test]
fn tab_goes_through_the_last_row_as_it_reads() {
    let wide = ["Copy report", "Open GitHub Issue", "Send"];
    let narrow = ["Send", "Open GitHub Issue", "Copy report"];
    for (width, names) in [(1280.0, wide), (360.0, narrow)] {
        let mut harness = ready();
        harness.set_size(egui::vec2(width, 800.0));
        steps(&mut harness, 6);
        let places = names.map(|name| harness.get_by_label(name).rect());
        for pair in places.windows(2) {
            let reads = if width > 400.0 { pair[0].right() < pair[1].left() } else { pair[0].bottom() < pair[1].top() };
            assert!(reads, "{width}: {places:?}");
        }
        let has_keyboard = |harness: &Harness<'_, State>, name: &str| harness.get_by_label(name).accesskit_node().is_focused();
        for _ in 0..20 {
            if names.iter().any(|name| has_keyboard(&harness, name)) {
                break;
            }
            press(&mut harness, Modifiers::NONE, Key::Tab);
        }
        assert!(has_keyboard(&harness, names[0]), "{width}: the first one Tab comes to");
        for name in &names[1..] {
            press(&mut harness, Modifiers::NONE, Key::Tab);
            assert!(has_keyboard(&harness, name), "{width}: Tab to {name}");
        }
        for name in names[..2].iter().rev() {
            press(&mut harness, Modifiers::SHIFT, Key::Tab);
            assert!(has_keyboard(&harness, name), "{width}: Shift+Tab to {name}");
        }
    }
}

/// Clicks `Send`, or `Try again`: what the app is asked to send since the last time.
fn send(harness: &mut Harness<'_, State>, button: &str) -> Vec<Outward> {
    harness.state_mut().outward.clear();
    harness.get_by_label(button).click();
    steps(harness, 3);
    harness.state().outward.clone()
}

fn end(harness: &mut Harness<'_, State>, end: Result<(), NotSent>) {
    harness.state_mut().ide.report_sent(end);
    steps(harness, 3);
}

/// `Send` gives the app the text that the form shows, once whatever is clicked meanwhile; the picture goes only when it is ticked.
/// A report that arrived empties the form.
#[test]
fn send_gives_what_the_form_shows_once() {
    let mut harness = ready();
    let text = holds(&harness, SENT);
    assert_eq!(text, format!("[Bug] Seen\n\nIt moves.\n\n{}\n", about()));
    let at = harness.get_by_label("Send").rect().center();
    assert_eq!(send(&mut harness, "Send"), [Outward::SendReport(Sending { text, picture: None })]);
    for _ in 0..2 {
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 2);
    }
    assert_eq!(harness.state().outward.len(), 1, "a second click sends nothing");
    for name in ["Copy report", "Open GitHub Issue", "Clear"] {
        assert!(harness.get_by_label(name).accesskit_node().is_disabled(), "{name}");
    }
    shot(&mut harness, "report-sending");
    end(&mut harness, Ok(()));
    assert!(harness.query_by_label(ARRIVED).is_some() && harness.query_by_label("Send").is_none());
    assert_eq!(holds(&harness, "Title"), "");
    assert_eq!(harness.state().ide.prefs().report, labcraft_ide::report::Kept::default());
    shot(&mut harness, "report-sent");
    // Another report may follow at once.
    write(&mut harness, "Title", "Another");
    write(&mut harness, "Description", "It stays.");
    assert!(harness.query_by_label(ARRIVED).is_none() && !harness.get_by_label("Send").accesskit_node().is_disabled());

    tick(&mut harness, PICTURE);
    steps(&mut harness, 4);
    let asked = send(&mut harness, "Send");
    let [Outward::SendReport(Sending { text, picture: Some(picture) })] = asked.as_slice() else { panic!("one report with its picture") };
    assert!(text.contains("[A picture of the window, 1280 x 800]"));
    assert_eq!(picture.size, [1280, 800]);
}

/// A report that did not arrive stays, with why, what was ticked and the two other ways; the next change ends the message.
#[test]
fn a_report_not_sent_stays() {
    let mut harness = ready();
    tick(&mut harness, JOURNAL);
    let text = holds(&harness, SENT);
    let mut button = "Send";
    for why in [NotSent::NoAnswer, NotSent::Unknown, NotSent::Busy, NotSent::TooLarge, NotSent::Refused] {
        let at = harness.get_by_label(button).rect();
        assert_eq!(send(&mut harness, button), [Outward::SendReport(Sending { text: text.clone(), picture: None })], "{why:?}");
        end(&mut harness, Err(why));
        button = "Try again";
        assert!(harness.query_by_label(&why.says().english()).is_some(), "{why:?}");
        assert!(harness.query_by_label("Open GitHub Issue is public: everyone can read it.").is_some(), "the way that is left");
        assert!(harness.get_by_label(button).accesskit_node().is_focused(), "the keyboard is on it");
        assert!((harness.get_by_label(button).rect().top() - at.top()).abs() < 1.0, "the button stays under the pointer");
        assert_eq!(holds(&harness, SENT), text);
        assert!(!harness.get_by_label("Copy report").accesskit_node().is_disabled());
    }
    shot(&mut harness, "report-not-sent");
    tick(&mut harness, JOURNAL);
    assert!(harness.query_by_label(PLACE).is_some() && harness.query_by_label("Send").is_some());
}

/// The form may close while a report is on its way: the status bar says what it came to, and what was typed stays unless it arrived.
#[test]
fn a_form_closed_meanwhile_hears_the_end() {
    for (came_to, says, title) in [(Err(NotSent::NoAnswer), NotSent::NoAnswer.says().english(), "Seen"), (Ok(()), ARRIVED.to_owned(), "")] {
        let mut harness = ready();
        tick(&mut harness, JOURNAL);
        let text = holds(&harness, SENT);
        send(&mut harness, "Send");
        press(&mut harness, Modifiers::NONE, Key::Escape);
        assert!(!is_open(&harness));
        open(&mut harness);
        assert_eq!(holds(&harness, SENT), text, "what is on its way");
        assert!(harness.get_by_role_and_label(Role::Button, "Sending…").accesskit_node().is_disabled());
        press(&mut harness, Modifiers::NONE, Key::Escape);
        end(&mut harness, came_to);
        assert!(harness.query_all_by_label_contains(&says).next().is_some(), "{says}");
        open(&mut harness);
        assert_eq!(holds(&harness, "Title"), title);
    }
}

/// A report that did not arrive while the form was closed: the status bar says it with its mark, however long the user is away, and a
/// click opens the form as it left. It is never the error of the next report.
#[test]
fn a_click_on_a_report_not_sent_opens_it_again() {
    let mut harness = ready();
    tick(&mut harness, PICTURE);
    steps(&mut harness, 4);
    let first = send(&mut harness, "Send");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    end(&mut harness, Err(NotSent::Unknown));
    let says = NotSent::Unknown.says().english();
    let message = harness.query_all_by_label_contains(&says).next().expect("the message").rect().center();
    click_at(&mut harness, message, Modifiers::NONE);
    steps(&mut harness, 4);
    assert!(is_open(&harness) && harness.query_by_label(&says).is_some());
    assert_eq!(send(&mut harness, "Try again"), first, "its picture too");
    end(&mut harness, Err(NotSent::Unknown));
    // Closed by hand, what is ticked goes, as ever.
    press(&mut harness, Modifiers::NONE, Key::Escape);
    open(&mut harness);
    assert!(!ticked(&harness, PICTURE) && harness.query_by_label("Send").is_some());
    harness.get_by_label("Clear").click();
    steps(&mut harness, 2);
    press(&mut harness, Modifiers::NONE, Key::Escape);
    open(&mut harness);
    assert_eq!(holds(&harness, "Description"), "");
}

/// Opened again before the end, the form sends again all that left the first time.
#[test]
fn try_again_sends_what_left_the_first_time() {
    let mut harness = ready();
    tick(&mut harness, PICTURE);
    steps(&mut harness, 4);
    let first = send(&mut harness, "Send");
    assert!(matches!(first.as_slice(), [Outward::SendReport(Sending { picture: Some(_), .. })]), "CONTROL");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    open(&mut harness);
    end(&mut harness, Err(NotSent::Busy));
    assert_eq!(send(&mut harness, "Try again"), first);
}

/// No `Send` where the app cannot, as on the web page, nor on a computer that does not, which says so. The command of an agent opens the
/// form and drafts a report, and sends none.
#[test]
fn send_is_there_for_a_person_alone() {
    const OFF: &str = "This computer does not send reports (LABCRAFT_NO_SEND).";
    let mut harness = window(Prefs::default());
    for (sends, says) in [(Sends::No, false), (Sends::Off, true)] {
        harness.state_mut().ide.set_sends_reports(sends);
        open(&mut harness);
        assert!(harness.query_by_label("Send").is_none() && harness.query_by_label(PLACE).is_none());
        assert_eq!(harness.query_by_label(OFF).is_some(), says);
        press(&mut harness, Modifiers::NONE, Key::Escape);
    }
    harness.state_mut().ide.set_sends_reports(Sends::Yes);
    drafted(&harness, &json!({ "title": "By an agent" }));
    steps(&mut harness, 4);
    assert!(harness.state().outward.is_empty());
}
