//! `Settings` in a window of the system of its own while every function has its window (#1439; ide.md 2 and 9). What is expected is
//! written by hand from ide.md.
//!
//! The windows of the system are those of `detached.rs`, and the desktop is that of `column.rs`.

use craft_behavior::{Monitor, MonitorKey};
use egui::accesskit::Role;
use egui::{Event, Pos2, Rect, ViewportId, pos2, vec2};
use labcraft_engine::settings::FUNCTIONS_IN_WINDOWS;

use super::bars::windows_frame;
use super::column::{Desktop, WHOLE, click_at, click_in, click_line, frames, place_of, put, three_tabs_framed, turn, viewport_of, windows};
use super::detached::{CHILDREN, CLOSES, INSPECTOR, focus, in_window, open_windows, place_in};
use super::*;

const SETTINGS: &str = "Settings";

/// The three functions in their windows, the window of the project the one in use, in the frame that the app draws under Windows.
fn in_windows() -> (Harness<'static, State>, Desktop) {
    let (mut harness, mut desktop) = three_tabs_framed(Prefs::default(), Some(windows_frame()));
    turn(&mut harness, &mut desktop);
    focus(&mut harness, Some("helper"));
    focus(&mut harness, None);
    (harness, desktop)
}

fn ask(harness: &mut Harness<'_, State>, desktop: &mut Desktop) {
    harness.state_mut().ide.ask("ide.settings");
    frames(harness, desktop, 6);
}

/// `Settings` asked for from the window of the project, which then has the focus of the system.
fn opened() -> (Harness<'static, State>, Desktop) {
    let (mut harness, mut desktop) = in_windows();
    ask(&mut harness, &mut desktop);
    assert!(has_window(&mut harness, &mut desktop), "open in its window");
    focus(&mut harness, Some(SETTINGS));
    (harness, desktop)
}

/// Whether a frame draws the window of `Settings`.
fn has_window(harness: &mut Harness<'_, State>, desktop: &mut Desktop) -> bool {
    CHILDREN.with_borrow_mut(|children| {
        if let Some(child) = children.get_mut(SETTINGS) {
            child.elements.clear();
        }
    });
    frames(harness, desktop, 1);
    CHILDREN.with_borrow(|children| children.get(SETTINGS).is_some_and(|child| !child.elements.is_empty()))
}

/// Whether the dialog is over the window of the project.
fn is_over_the_project(harness: &Harness<'_, State>) -> bool {
    harness.query_by_role_and_label(Role::TextInput, "Search settings").is_some()
}

/// Where its window asked to open, and its size.
fn place() -> Rect {
    CHILDREN.with_borrow(|children| Rect::from_min_size(children[SETTINGS].at.unwrap(), children[SETTINGS].fixed.unwrap()))
}

fn shows(text: &str) -> bool {
    in_window(SETTINGS, |elements| elements.iter().any(|element| element.text.as_deref() == Some(text)))
}

/// The name of what has the keyboard in the window of `Settings`.
fn keyed() -> Option<String> {
    in_window(SETTINGS, |elements| elements.iter().find(|element| element.keyed).and_then(|element| element.text.clone()))
}

fn key(harness: &mut Harness<'_, State>, desktop: &mut Desktop, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        let event = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        CHILDREN.with_borrow_mut(|children| children.get_mut(SETTINGS).unwrap().events.push(event));
        frames(harness, desktop, 2);
    }
    frames(harness, desktop, 2);
}

/// What has the keyboard in the window of the project.
fn keyed_in_project(harness: &Harness<'_, State>) -> Option<egui::Id> {
    harness.ctx.memory(|memory| memory.focused())
}

fn mode(harness: &Harness<'_, State>) -> bool {
    harness.state().ide.prefs().settings.get(FUNCTIONS_IN_WINDOWS) == Some(&json!(true))
}

fn screen(name: &str, x: i32, [width, height]: [u32; 2], scale: f32) -> Monitor {
    let bar = (40.0 * scale) as u32;
    Monitor::new(MonitorKey::new(name, [width, height]), [x, 0], [width, height], scale).with_work_px([x, 0], [width, height - bar])
}

/// The content of the dialog is 720 x 688 as in a whole window, with 16 around it and 8 above its title; the window is at the centre of
/// what the taskbar leaves of the screen of the window of the project, and 80 % of a low screen.
#[test]
fn it_opens_at_the_centre_of_the_screen_of_the_project() {
    for (at, second, centre, size) in [
        (WHOLE.min, [1920, 1080], pos2(960.0, 520.0), vec2(752.0, 712.0)),
        (pos2(2000.0, 100.0), [1920, 1080], pos2(2880.0, 520.0), vec2(752.0, 712.0)),
        // 760 high without the taskbar: 608 of content.
        (pos2(2000.0, 100.0), [1280, 800], pos2(2560.0, 380.0), vec2(752.0, 632.0)),
    ] {
        SCREENS.set(vec![screen("left", 0, [1920, 1080], 1.0), screen("right", 1920, second, 1.0)]);
        let (mut harness, mut desktop) = in_windows();
        let column = place_of(&mut harness);
        put(&mut harness, &desktop, Rect::from_min_size(at, column.size()));
        frames(&mut harness, &mut desktop, 2);
        ask(&mut harness, &mut desktop);
        assert!(!is_over_the_project(&harness) && has_window(&mut harness, &mut desktop));
        assert_eq!((place().center(), place().size()), (centre, size), "{at:?}");
        let field = in_window(SETTINGS, |elements| elements.iter().find(|element| element.role == Role::TextInput).unwrap().rect);
        assert!((field.width() - 720.0).abs() < 1.0, "{field:?}");
    }
    SCREENS.take();
}

/// With the mode off, the dialog is over the window of the project, and has no window.
#[test]
fn with_the_mode_off_it_has_no_window() {
    let (mut harness, mut desktop) = three_tabs_framed(Prefs::default(), Some(windows_frame()));
    ask(&mut harness, &mut desktop);
    assert!(is_over_the_project(&harness) && !has_window(&mut harness, &mut desktop));
}

/// The window of the project takes no click and no key; a click in it brings `Settings` to the front. The windows of the functions stay
/// in use.
#[test]
fn the_window_of_the_project_waits_and_those_of_the_functions_do_not() {
    let (mut harness, mut desktop) = in_windows();
    click_line(&mut harness, &mut desktop, "main", 1);
    ask(&mut harness, &mut desktop);
    focus(&mut harness, Some(SETTINGS));
    desktop.focused.clear();
    frames(&mut harness, &mut desktop, 4);
    assert_eq!(desktop.focused, [], "CONTROL: nothing is asked of the system by itself");
    focus(&mut harness, None);
    turn(&mut harness, &mut desktop);
    assert!(mode(&harness), "its buttons take no click");
    assert_eq!(desktop.focused, [viewport_of(SETTINGS)], "and the click brings the dialog");
    let started = |harness: &Harness<'_, State>| harness.state().host.sent.borrow().iter().filter(|(id, _)| id == "run.start").count();
    let run = |harness: &mut Harness<'_, State>, desktop: &mut Desktop| {
        for pressed in [true, false] {
            let event = Event::Key { key: Key::F5, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
            harness.input_mut().events.push(event);
            frames(harness, desktop, 4);
        }
    };
    run(&mut harness, &mut desktop);
    assert_eq!(started(&harness), 0, "its keys do nothing");
    assert!(has_window(&mut harness, &mut desktop));

    let sides = || in_window("helper", |elements| elements.len());
    let before = sides();
    focus(&mut harness, Some("helper"));
    click_in(&mut harness, &mut desktop, "helper", INSPECTOR);
    assert_ne!(sides(), before, "the window of a function takes the click");
    focus(&mut harness, Some(SETTINGS));
    key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
    focus(&mut harness, None);
    run(&mut harness, &mut desktop);
    assert_eq!(started(&harness), 1, "CONTROL: once it is closed, the same key runs");
}

/// `Close`, Escape, the cross and the closing of the window do the same: the dialog goes, the window of the project comes back to the front,
/// and what had the keyboard in it has it again.
#[test]
fn each_way_to_close_it_gives_the_keyboard_back() {
    for way in ["Close", "Escape", "Escape after a click", "the cross", "the system"] {
        let (mut harness, mut desktop) = in_windows();
        click_line(&mut harness, &mut desktop, "main", 1);
        let before = keyed_in_project(&harness);
        assert!(before.is_some(), "CONTROL: the line has the keyboard");
        ask(&mut harness, &mut desktop);
        focus(&mut harness, Some(SETTINGS));
        assert_eq!(keyed().as_deref(), Some("Search settings"), "{way}");
        assert_eq!(keyed_in_project(&harness), None, "{way}: nothing behind has it");
        desktop.focused.clear();
        match way {
            "Close" => click_in(&mut harness, &mut desktop, SETTINGS, "Close"),
            "the cross" => click_in(&mut harness, &mut desktop, SETTINGS, "Close (Esc)"),
            "Escape" => key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE),
            "Escape after a click" => {
                click_in(&mut harness, &mut desktop, SETTINGS, "Project");
                assert_eq!(keyed(), None, "CONTROL: nothing in the dialog has the keyboard");
                key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
            }
            _ => {
                CLOSES.set(Some(SETTINGS.to_owned()));
                frames(&mut harness, &mut desktop, 1);
                CLOSES.set(None);
                frames(&mut harness, &mut desktop, 4);
            }
        }
        assert!(!has_window(&mut harness, &mut desktop) && !is_over_the_project(&harness), "{way}");
        assert_eq!(desktop.focused, [ViewportId::ROOT], "{way}");
        assert_eq!(keyed_in_project(&harness), before, "{way}");
    }
}

/// Asked for from the window of a function, it gives the keyboard back to that one.
#[test]
fn it_goes_back_to_the_window_of_the_function_that_asked() {
    let (mut harness, mut desktop) = in_windows();
    focus(&mut harness, Some("helper"));
    ask(&mut harness, &mut desktop);
    focus(&mut harness, Some(SETTINGS));
    desktop.focused.clear();
    key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
    assert!(!has_window(&mut harness, &mut desktop));
    assert_eq!(desktop.focused, [viewport_of("helper")]);
}

/// Escape closes what is in front alone: the question of `Reset all…`, then the dialog.
#[test]
fn escape_closes_the_question_alone() {
    let (mut harness, mut desktop) = opened();
    // Around the first control: the last one is `Close`.
    for _ in 0..8 {
        if keyed().as_deref() != Some("Reset all…") {
            key(&mut harness, &mut desktop, Key::Tab, Modifiers::SHIFT);
        }
    }
    key(&mut harness, &mut desktop, Key::Space, Modifiers::NONE);
    assert!(shows("Cancel"), "the mode is a setting that the user holds");
    assert_eq!(keyed().as_deref(), Some("Cancel"));
    key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
    assert!(has_window(&mut harness, &mut desktop) && !shows("Cancel"));
    assert_eq!(keyed().as_deref(), Some("Reset all…"));
    key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
    assert!(!has_window(&mut harness, &mut desktop));
}

/// Asked for again while it is open, here by the command palette of the window of a function, it comes to the front.
#[test]
fn asked_for_again_it_comes_to_the_front() {
    let (mut harness, mut desktop) = opened();
    focus(&mut harness, Some("helper"));
    desktop.focused.clear();
    ask(&mut harness, &mut desktop);
    assert_eq!(desktop.focused, [viewport_of(SETTINGS)]);
    assert!(has_window(&mut harness, &mut desktop) && !is_over_the_project(&harness));
}

/// The mode turned off from it leaves it in its window, where it is, over the window of the project, which still waits; the next time, it
/// opens over that one.
#[test]
fn the_mode_turned_off_from_it_leaves_it_open() {
    let (mut harness, mut desktop) = opened();
    let (id, before) = (viewport_of(SETTINGS), place());
    search(&mut harness, &mut desktop, "window of its own");
    click_in(&mut harness, &mut desktop, SETTINGS, the_mode());
    frames(&mut harness, &mut desktop, 6);
    assert!(!mode(&harness) && windows(&harness).is_empty(), "the functions are tabs again");
    assert!(has_window(&mut harness, &mut desktop) && !is_over_the_project(&harness));
    assert_eq!((viewport_of(SETTINGS), place()), (id, before));
    assert!(!desktop.focused.contains(&ViewportId::ROOT), "{:?}", desktop.focused);
    key(&mut harness, &mut desktop, Key::Escape, Modifiers::NONE);
    assert!(!has_window(&mut harness, &mut desktop));
    ask(&mut harness, &mut desktop);
    assert!(is_over_the_project(&harness) && !has_window(&mut harness, &mut desktop));
}

/// The mode turned on from it gives it its window at once, with its search, in front of the windows of the functions.
#[test]
fn the_mode_turned_on_from_it_gives_it_its_window() {
    let (mut harness, mut desktop) = three_tabs_framed(Prefs::default(), Some(windows_frame()));
    ask(&mut harness, &mut desktop);
    harness.input_mut().events.push(Event::Text("window of its own".to_owned()));
    frames(&mut harness, &mut desktop, 4);
    desktop.focused.clear();
    let at = harness.get_by_role_and_label(Role::CheckBox, the_mode()).rect().center();
    click_at(&mut harness, &mut desktop, at, 1);
    frames(&mut harness, &mut desktop, 8);
    assert!(mode(&harness) && windows(&harness).len() == 3, "CONTROL: the functions have their windows");
    assert!(!is_over_the_project(&harness) && has_window(&mut harness, &mut desktop));
    assert!(shows(the_mode()) && !shows("Block fill"), "the search is kept");
    assert_eq!(keyed().as_deref(), Some("Search settings"));
    assert_eq!(desktop.focused.last(), Some(&viewport_of(SETTINGS)), "{:?}", desktop.focused);
}

/// The key of `Abort` works from it, as over the window of the project: the run may drive a real instrument.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn the_key_of_abort_works_from_it() {
    let host = fake_on(&[("/p/live.lcf", LIVE)], Arc::new(Real(std::time::Instant::now())));
    host.session.borrow_mut().with_windows();
    host.session.borrow_mut().execute("view.show_function", &json!({ "function": "live" })).unwrap();
    let mut harness = harness_framed(host, Prefs::default(), Some(windows_frame()));
    open_windows(&harness.ctx);
    let mut desktop = Desktop::default();
    put(&mut harness, &desktop, WHOLE);
    frames(&mut harness, &mut desktop, 4);
    turn(&mut harness, &mut desktop);
    focus(&mut harness, Some("live"));
    harness.state_mut().ide.ask("ide.run");
    frames(&mut harness, &mut desktop, 4);
    ask(&mut harness, &mut desktop);
    focus(&mut harness, Some(SETTINGS));
    key(&mut harness, &mut desktop, Key::F5, Modifiers::NONE);
    let status = harness.state().host.session.borrow_mut().execute("run.status", &json!({})).unwrap();
    assert_eq!(status["status"], "running", "CONTROL: the run goes on");
    key(&mut harness, &mut desktop, Key::F5, Modifiers::SHIFT);
    assert_eq!(ended(&mut harness).as_deref(), Some("aborted"));
    assert!(has_window(&mut harness, &mut desktop), "the dialog stays");
}

/// The title moves the window: the system takes the drag.
#[test]
fn a_drag_of_its_title_moves_the_window() {
    let (mut harness, mut desktop) = opened();
    let title = in_window(SETTINGS, |elements| {
        elements.iter().find(|element| element.role == Role::Label && element.text.as_deref() == Some(SETTINGS)).unwrap().rect.center()
    });
    let send = |event| CHILDREN.with_borrow_mut(|children| children.get_mut(SETTINGS).unwrap().events.push(event));
    let button = |pressed| Event::PointerButton { pos: title, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    send(Event::PointerMoved(title));
    frames(&mut harness, &mut desktop, 1);
    send(button(true));
    frames(&mut harness, &mut desktop, 2);
    assert_eq!(desktop.dragged, [viewport_of(SETTINGS)]);
}

fn search(harness: &mut Harness<'_, State>, desktop: &mut Desktop, text: &str) {
    let at: Pos2 = place_in(SETTINGS, "Search settings");
    assert!(at.x > 0.0);
    CHILDREN.with_borrow_mut(|children| children.get_mut(SETTINGS).unwrap().events.push(Event::Text(text.to_owned())));
    frames(harness, desktop, 4);
}

/// The name of the setting of the mode.
fn the_mode() -> &'static str {
    labcraft_engine::settings::find(FUNCTIONS_IN_WINDOWS).unwrap().title
}
