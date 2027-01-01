//! Every function in its window, and the window of the project as a narrow column (#472; ide.md 9; scenario 9 of
//! `docs/acceptance-0.9.0.md`, items 1 to 4). What is expected is written by hand from ide.md 9.
//!
//! The desktop is played here: [`frames`] gives the window of the project the place and the size that it asks for, as the
//! system does, and the windows of the functions are those of `detached.rs`.

use craft_behavior::{Monitor, MonitorKey};
use egui::accesskit::Role;
use egui::{Rect, Vec2, ViewportCommand, ViewportId, pos2, vec2};
use labcraft_engine::settings::FUNCTIONS_IN_WINDOWS;
use labcraft_ide::Pane;

use super::detached::{ASKED, CHILDREN, FOCUSED, MINIMIZED, bar_of_project, focus, in_window, open_windows, place_in, tell, told};
use super::*;

/// The window of the project as the test starts it, on the desktop.
pub(super) const WHOLE: Rect = Rect { min: pos2(200.0, 100.0), max: pos2(1480.0, 900.0) };

/// What the system did with the window of the project, and the commands that the window sent to the others.
#[derive(Default)]
pub(super) struct Desktop {
    least: Option<Vec2>,
    maximized: bool,
    /// The widths that the window of the project had, one after the other.
    widths: Vec<f32>,
    pub(super) focused: Vec<ViewportId>,
    raised: bool,
    /// The sizes asked for the other windows, and their limits.
    pub(super) sized: Vec<ViewportCommand>,
    /// The windows whose drag the system took.
    pub(super) dragged: Vec<ViewportId>,
}

pub(super) fn place_of(harness: &mut Harness<'_, State>) -> Rect {
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().outer_rect.unwrap()
}

/// `n` frames, the system doing what the window of the project asks after each.
pub(super) fn frames(harness: &mut Harness<'_, State>, desktop: &mut Desktop, n: usize) {
    for _ in 0..n {
        ASKED.take();
        steps(harness, 1);
        let mut place = place_of(harness);
        let mut commands = ASKED.take();
        for (id, output) in &harness.output().viewport_output {
            commands.extend(output.commands.iter().map(|command| (*id, command.clone())));
        }
        for (id, command) in commands {
            match command {
                ViewportCommand::Focus => desktop.focused.push(id),
                ViewportCommand::StartDrag => desktop.dragged.push(id),
                ViewportCommand::WindowLevel(_) if id != ViewportId::ROOT => desktop.raised = true,
                ViewportCommand::OuterPosition(at) if id == ViewportId::ROOT => place = Rect::from_min_size(at, place.size()),
                ViewportCommand::InnerSize(size) if id == ViewportId::ROOT => {
                    place = Rect::from_min_size(place.min, size.max(desktop.least.unwrap_or(Vec2::ZERO)));
                }
                ViewportCommand::MinInnerSize(least) if id == ViewportId::ROOT => desktop.least = Some(least),
                ViewportCommand::Maximized(on) if id == ViewportId::ROOT => desktop.maximized = on,
                ViewportCommand::InnerSize(_) | ViewportCommand::MinInnerSize(_) | ViewportCommand::MaxInnerSize(_) => desktop.sized.push(command),
                _ => {}
            }
        }
        put(harness, desktop, place);
        desktop.widths.push(place.width());
    }
}

/// The window of the project at `place`, as the system says it.
pub(super) fn put(harness: &mut Harness<'_, State>, desktop: &Desktop, place: Rect) {
    let info = harness.input_mut().viewports.entry(ViewportId::ROOT).or_default();
    info.inner_rect = Some(place);
    info.outer_rect = Some(place);
    info.native_pixels_per_point = Some(1.0);
    info.maximized = Some(desktop.maximized);
    harness.set_size(place.size());
}

/// The user minimizes the window of the project, which the system parks out of the desktop, or takes it back.
fn minimize(harness: &mut Harness<'_, State>, desktop: &Desktop, minimized: bool, place: Rect) {
    put(harness, desktop, if minimized { Rect::from_min_size(pos2(-32000.0, -32000.0), vec2(160.0, 28.0)) } else { place });
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().minimized = Some(minimized);
    // The runtime still draws it, at its size.
    harness.set_size(place.size());
}

pub(super) fn windows(harness: &Harness<'_, State>) -> Vec<String> {
    let view = harness.state().host.snapshot().view;
    view.detached.iter().filter_map(labcraft_engine::view::Shown::tab).map(|tab| tab.name().to_owned()).collect()
}

fn tabs(harness: &Harness<'_, State>) -> Vec<Opened> {
    harness.state().host.snapshot().view.opened.clone()
}

/// `main`, `helper` and `broken` open in tabs, `helper` shown, on a desktop that has windows.
fn three_tabs(prefs: Prefs) -> (Harness<'static, State>, Desktop) {
    three_tabs_framed(prefs, None)
}

/// [`three_tabs`], in windows whose frame was decided so.
pub(super) fn three_tabs_framed(prefs: Prefs, frame: Option<craft_window::policy::Decision>) -> (Harness<'static, State>, Desktop) {
    let host = fake();
    host.session.borrow_mut().with_windows();
    for function in ["broken", "helper"] {
        host.session.borrow_mut().execute("view.show_function", &json!({ "function": function })).unwrap();
    }
    let mut harness = harness_framed(host, prefs, frame);
    open_windows(&harness.ctx);
    let mut desktop = Desktop::default();
    put(&mut harness, &desktop, WHOLE);
    frames(&mut harness, &mut desktop, 4);
    desktop.widths.clear();
    (harness, desktop)
}

/// The button of the top bar, in a whole window or in the column.
pub(super) fn turn(harness: &mut Harness<'_, State>, desktop: &mut Desktop) {
    let at = with_role(harness, "Every function in its window", Role::Button).expect("the button of the mode").rect().center();
    click_at(harness, desktop, at, 1);
    frames(harness, desktop, 4);
}

/// The mode turned on by its button, from three tabs.
fn in_windows() -> (Harness<'static, State>, Desktop) {
    let (mut harness, mut desktop) = three_tabs(Prefs::default());
    turn(&mut harness, &mut desktop);
    (harness, desktop)
}

pub(super) fn click_line(harness: &mut Harness<'_, State>, desktop: &mut Desktop, function: &str, times: usize) {
    let at = harness.query_all_by_label(function).map(|node| node.rect().center()).next().unwrap_or_else(|| panic!("no line {function}"));
    click_at(harness, desktop, at, times);
}

/// `times` clicks in one frame, whose events all reach the pass that [`frames`] reads.
pub(super) fn click_at(harness: &mut Harness<'_, State>, desktop: &mut Desktop, at: egui::Pos2, times: usize) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    harness.input_mut().events.extend([true, false].repeat(times).into_iter().map(button));
    frames(harness, desktop, 4);
}

/// A command in the palette of the window of the project.
pub(super) fn command(harness: &mut Harness<'_, State>, desktop: &mut Desktop, typed: &str) {
    let key = |key, modifiers| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
    harness.input_mut().events.extend(key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT));
    frames(harness, desktop, 3);
    harness.input_mut().events.push(egui::Event::Text(typed.to_owned()));
    frames(harness, desktop, 2);
    harness.input_mut().events.extend(key(Key::Enter, Modifiers::NONE));
    frames(harness, desktop, 6);
}

/// The user goes back to the window of the project from that of a function.
pub(super) fn to_project(harness: &mut Harness<'_, State>, function: &str) {
    focus(harness, Some(function));
    focus(harness, None);
}

/// A click on the element `named` in the window of `function`.
pub(super) fn click_in(harness: &mut Harness<'_, State>, desktop: &mut Desktop, function: &str, named: &str) {
    let pos = place_in(function, named);
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for event in [egui::Event::PointerMoved(pos), button(true), button(false)] {
        CHILDREN.with_borrow_mut(|children| children.get_mut(function).unwrap().events.push(event));
        frames(harness, desktop, 1);
    }
    frames(harness, desktop, 6);
}

pub(super) fn viewport_of(function: &str) -> ViewportId {
    CHILDREN.with_borrow(|children| children.get(function).and_then(|child| child.id)).unwrap_or_else(|| panic!("no window of {function}"))
}

/// Scenario 9, item 1: a window for each tab; the window of the project keeps its place and its height, 340 wide, with
/// `Project`, no centre and no `Inspector`, and `Problems` at its bottom once it is asked for.
#[test]
fn the_mode_gives_each_tab_its_window_and_makes_a_column() {
    let (mut harness, mut desktop) = in_windows();
    assert_eq!((windows(&harness), tabs(&harness).len()), (vec!["main".to_owned(), "broken".to_owned(), "helper".to_owned()], 0));
    assert_eq!(place_of(&mut harness), Rect::from_min_size(WHOLE.min, vec2(340.0, 800.0)));
    assert_eq!(desktop.least, Some(vec2(280.0, 400.0)));
    // Its bar has a title alone: 32 high, not 36 as the top bar (ide.md 2), under the margin of 8 of the harness.
    let mark = harness.get_by_label("labcraft logo").rect();
    assert_eq!((mark.left(), mark.center().y), (18.0, 24.0));
    assert_eq!(desktop.focused, [viewport_of("helper")], "the function shown has the keyboard");
    assert!(harness.query_by_label("Inspector").is_none() && harness.query_by_label_contains("New function…").is_none(), "no centre");
    assert!(harness.query_all_by_label("Project").count() > 0);
    assert!(bar_of_project(&harness).iter().any(|text| text == "3 windows"), "{:?}", bar_of_project(&harness));
    assert!(harness.query_by_label("Function shown only").is_none(), "folded until it is asked for");
    // From the column, the menus and `Run` act on the function where the user worked last.
    to_project(&mut harness, "helper");
    put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(420.0, 800.0)));
    frames(&mut harness, &mut desktop, 2);
    assert!(bar_of_project(&harness).iter().any(|text| text == "helper.lcf · saved"), "where it has the room");
    put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(340.0, 800.0)));
    command(&mut harness, &mut desktop, "view.set_view {\"view\": \"text\"}");
    assert_eq!(harness.state().host.snapshot().view.tabs.keys().collect::<Vec<_>>(), ["helper"]);
    let icon = harness.query_all_by_label_contains("Problems").next().expect("its icon").rect().center();
    click_at(&mut harness, &mut desktop, icon, 1);
    let problems = harness.query_by_label("Function shown only").expect("`Problems`").rect();
    assert!(problems.top() > 400.0 && problems.right() < 340.0, "at the bottom, in the window: {problems:?}");
    // The height of the bottom is the user's.
    let tab = with_role(&harness, "Problems", Role::Tab).expect("its tab").rect();
    let line = pos2(180.0, tab.top() - 3.0);
    drag_from(&mut harness, line, line - vec2(0.0, 100.0));
    frames(&mut harness, &mut desktop, 2);
    let moved = harness.query_by_label("Function shown only").unwrap().rect();
    assert!((problems.top() - moved.top() - 100.0).abs() < 8.0, "{} then {}", problems.top(), moved.top());
}

/// A click on a function chooses its line and opens nothing; a double click opens it in its window, with the keyboard. The window
/// of the project is a column all along: a function opened is never a tab, even for a frame.
#[test]
fn a_click_opens_no_window_and_a_double_click_does() {
    let (mut harness, mut desktop) = in_windows();
    for function in ["main", "broken", "helper"] {
        harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": function })).unwrap();
    }
    frames(&mut harness, &mut desktop, 3);
    assert_eq!(windows(&harness).len(), 0);
    to_project(&mut harness, "helper");
    desktop.widths.clear();
    desktop.focused.clear();
    click_line(&mut harness, &mut desktop, "main", 1);
    assert_eq!((windows(&harness).len(), desktop.focused.len()), (0, 0));
    let line = |harness: &Harness<'_, State>| with_role(harness, "main", Role::TreeItem).is_some_and(|node| node.is_focused());
    assert!(line(&harness), "the line has the keyboard, for F5, F2 and Delete");
    // egui counts a third click after the two before: a pause, then the double click.
    frames(&mut harness, &mut desktop, 8);
    click_line(&mut harness, &mut desktop, "helper", 2);
    // The window opens, then takes the keyboard.
    frames(&mut harness, &mut desktop, 4);
    assert_eq!((windows(&harness), desktop.focused.last().copied()), (vec!["helper".to_owned()], Some(viewport_of("helper"))));
    // Its canvas has the keyboard: Space there opens quick insertion.
    focus(&mut harness, Some("helper"));
    let space = |pressed| egui::Event::Key { key: Key::Space, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    CHILDREN.with_borrow_mut(|children| children.get_mut("helper").unwrap().events.extend([space(true), space(false)]));
    frames(&mut harness, &mut desktop, 3);
    assert!(in_window("helper", |elements| elements.iter().any(|element| element.role == Role::TextInput)), "quick insertion");
    let escape = egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    CHILDREN.with_borrow_mut(|children| children.get_mut("helper").unwrap().events.push(escape));
    frames(&mut harness, &mut desktop, 3);
    focus(&mut harness, None);
    frames(&mut harness, &mut desktop, 8);
    click_line(&mut harness, &mut desktop, "main", 2);
    assert_eq!(windows(&harness), ["helper", "main"], "each has its own");
    assert!(desktop.widths.iter().all(|width| *width == 340.0), "{:?}", desktop.widths);
}

/// Scenario 9, items 3 and 4: `Dock` is greyed while the mode is on; off, every window is a tab again, the one where the user
/// works shown, and the window has its width and its centre back. On again, it is as wide as the user left the column.
#[test]
fn the_mode_turned_off_docks_every_window() {
    let (mut harness, mut desktop) = in_windows();
    // The user makes the column wider than any window that would be narrow: it is still one.
    put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(700.0, 800.0)));
    frames(&mut harness, &mut desktop, 4);
    assert!(harness.query_by_label("Inspector").is_none() && harness.query_by_label_contains("New function…").is_none());
    put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(420.0, 800.0)));
    frames(&mut harness, &mut desktop, 2);
    click_in(&mut harness, &mut desktop, "helper", "Dock");
    assert_eq!((tabs(&harness).len(), windows(&harness).len()), (0, 3), "greyed");
    to_project(&mut harness, "main");
    turn(&mut harness, &mut desktop);
    frames(&mut harness, &mut desktop, 4);
    let names: Vec<String> = tabs(&harness).iter().map(|tab| tab.name().to_owned()).collect();
    assert_eq!((names.join(" "), windows(&harness).len()), ("main broken helper".to_owned(), 0));
    assert_eq!(harness.state().ide.floating().len(), 0);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("main"), "where the user worked");
    assert_eq!((place_of(&mut harness), desktop.least), (WHOLE, Some(vec2(640.0, 400.0))));
    assert!(harness.query_all_by_label("Inspector").count() > 0);
    turn(&mut harness, &mut desktop);
    assert_eq!((tabs(&harness).len(), windows(&harness).len(), place_of(&mut harness).width()), (0, 3, 420.0));
    let kept = harness.state().ide.prefs().column;
    assert_eq!((kept.width, kept.whole), (Some(420.0), Some(1280.0)));
}

/// `Reset panels` leaves the windows while the mode is on; turned off, the next function has a tab. The column stays while the
/// mode is on, even with no window left.
#[test]
fn the_column_stays_with_no_window_left() {
    let (mut harness, mut desktop) = in_windows();
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "main" })).unwrap();
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "broken" })).unwrap();
    frames(&mut harness, &mut desktop, 3);
    // While it is on, `Reset panels` leaves the windows.
    to_project(&mut harness, "helper");
    command(&mut harness, &mut desktop, "view.reset_layout {}");
    frames(&mut harness, &mut desktop, 3);
    assert_eq!((windows(&harness), harness.state().ide.floating().len()), (vec!["helper".to_owned()], 1));
    turn(&mut harness, &mut desktop);
    assert_eq!((tabs(&harness).len(), windows(&harness).len(), place_of(&mut harness)), (1, 0, WHOLE));
    command(&mut harness, &mut desktop, "view.show_function {\"function\": \"main\"}");
    frames(&mut harness, &mut desktop, 3);
    assert_eq!((tabs(&harness).len(), windows(&harness).len()), (2, 0));
    turn(&mut harness, &mut desktop);
    for function in ["main", "helper"] {
        harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": function })).unwrap();
    }
    frames(&mut harness, &mut desktop, 6);
    assert_eq!((windows(&harness).len(), place_of(&mut harness).width()), (0, 340.0));
    // The start page needs the whole window, and gives way to the next function.
    command(&mut harness, &mut desktop, "ide.home {}");
    assert_eq!(place_of(&mut harness), WHOLE);
    assert!(harness.query_by_label_contains("Open folder").is_some());
    command(&mut harness, &mut desktop, "view.show_function {\"function\": \"main\"}");
    assert_eq!((windows(&harness).len(), place_of(&mut harness).width()), (1, 340.0));
}

/// A screen of the desktop, with a taskbar 40 high at its bottom.
pub(super) fn screen(name: &str, x: i32, [width, height]: [u32; 2]) -> Monitor {
    Monitor::new(MonitorKey::new(name, [width, height]), [x, 0], [width, height], 1.0).with_work_px([x, 0], [width, height - 40])
}

/// Maximized, the window becomes a column at the left edge of its screen, over the height that the taskbar leaves, and is
/// maximized again once the mode is off. The corner of a maximized window is out of its screen, on another one here.
#[test]
fn a_maximized_window_becomes_a_column_at_the_edge_of_its_screen() {
    SCREENS.set(vec![screen("left", -1920, [1920, 1080]), screen("right", 0, [1920, 1080])]);
    let (mut harness, mut desktop) = three_tabs(Prefs::default());
    desktop.maximized = true;
    put(&mut harness, &desktop, Rect::from_min_max(pos2(-7.0, -7.0), pos2(1927.0, 1047.0)));
    frames(&mut harness, &mut desktop, 2);
    turn(&mut harness, &mut desktop);
    assert!(!desktop.maximized);
    assert_eq!(place_of(&mut harness), Rect::from_min_size(pos2(0.0, 0.0), vec2(340.0, 1040.0)));
    turn(&mut harness, &mut desktop);
    assert!(desktop.maximized);
}

/// The windows open in a cascade, beside the column; the place kept for the next one is that of the first, not a step of the
/// cascade.
#[test]
fn the_windows_open_in_a_cascade_beside_the_column() {
    let (mut harness, mut desktop) = three_tabs(Prefs::default());
    with_role(&harness, "Every function in its window", Role::Button).unwrap().click();
    frames(&mut harness, &mut desktop, 2);
    let places: Vec<Rect> = harness.state().ide.layout().floating.iter().map(|window| window.rect).collect();
    assert_eq!(places.len(), 3);
    for (nth, place) in places.iter().enumerate() {
        assert_eq!(place.size(), places[0].size());
        assert_eq!(place.min - places[0].min, Vec2::splat(32.0 * nth as f32));
    }
    let kept = harness.state().ide.prefs().detached.expect("the first is kept").rect;
    assert!(kept[0] >= 340.0, "beside the column: {kept:?}");
    assert!((kept[0] - 348.0).abs() < 1.0 && (kept[2] - (1280.0 - 348.0)).abs() < 1.0, "the room it leaves: {kept:?}");
}

/// LabCraft opened with the mode on: the first function in its window, and the column. The widths kept are those of before,
/// and not that of the window as it opened.
#[test]
fn a_project_opens_with_the_mode_on() {
    let mut prefs = prefs_with(FUNCTIONS_IN_WINDOWS, json!(true));
    (prefs.column.width, prefs.column.whole) = (Some(300.0), Some(1200.0));
    let host = fake();
    {
        let mut session = host.session.borrow_mut();
        session.with_windows();
        session.set_user_settings(&prefs.settings);
        session.execute("view.open", &json!({ "folder": "." })).unwrap();
    }
    let mut harness = harness_with(host, prefs);
    open_windows(&harness.ctx);
    let mut desktop = Desktop::default();
    put(&mut harness, &desktop, WHOLE);
    frames(&mut harness, &mut desktop, 8);
    assert_eq!((windows(&harness).len(), tabs(&harness).len()), (1, 0));
    assert!(harness.state().ide.layout().contains(&Pane::Centre));
    let kept = harness.state().ide.prefs().column;
    assert_eq!((place_of(&mut harness).width(), kept.width, kept.whole), (300.0, Some(300.0), Some(1200.0)));
}

/// A click on a function that has a window of its own brings it to the front without the keyboard, whatever `Preview tabs` says;
/// with `view.click_raises_window` off, it only chooses the line.
#[test]
fn a_click_brings_a_window_to_the_front_unless_the_setting_is_off() {
    use labcraft_engine::settings::{CLICK_RAISES_WINDOW, PREVIEW_TABS};
    for (key, on, raised) in [(CLICK_RAISES_WINDOW, true, true), (PREVIEW_TABS, false, true), (CLICK_RAISES_WINDOW, false, false)] {
        let (mut harness, mut desktop) = three_tabs(prefs_with(key, json!(on)));
        turn(&mut harness, &mut desktop);
        to_project(&mut harness, "helper");
        (desktop.raised, desktop.focused) = (false, Vec::new());
        click_line(&mut harness, &mut desktop, "main", 1);
        assert_eq!((desktop.raised, desktop.focused.len(), windows(&harness).len()), (raised, 0, 3), "{key}: {on}");
    }
}

/// A click on a function whose window is minimized takes it out of the taskbar; the system gives it the focus, which goes back to
/// the window of the project.
#[test]
fn a_click_on_a_minimized_window_leaves_the_keyboard_in_the_project() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "helper");
    MINIMIZED.set(true);
    told(&mut harness);
    desktop.focused.clear();
    click_line(&mut harness, &mut desktop, "main", 1);
    frames(&mut harness, &mut desktop, 2);
    MINIMIZED.set(false);
    FOCUSED.set(Some("main".to_owned()));
    tell(&mut harness);
    frames(&mut harness, &mut desktop, 2);
    assert_eq!(desktop.focused, [ViewportId::ROOT]);
}

/// `Dock all windows` with the mode off; while it is on, the palette greys it and says why.
#[test]
fn dock_all_windows_brings_every_tab_back() {
    let (mut harness, mut desktop) = three_tabs(Prefs::default());
    for function in ["main", "helper"] {
        harness.state().host.session.borrow_mut().execute("view.detach", &json!({ "function": function })).unwrap();
    }
    frames(&mut harness, &mut desktop, 4);
    assert_eq!((tabs(&harness).len(), windows(&harness).len()), (1, 2));
    to_project(&mut harness, "helper");
    command(&mut harness, &mut desktop, "view.dock_all {}");
    assert_eq!((tabs(&harness).len(), windows(&harness).len(), harness.state().ide.floating().len()), (3, 0, 0));
    turn(&mut harness, &mut desktop);
    to_project(&mut harness, "helper");
    command(&mut harness, &mut desktop, "Dock all windows");
    assert_eq!((tabs(&harness).len(), windows(&harness).len()), (0, 3), "greyed");
}

/// The mode turned off while the window of the project is minimized: it has its width back, at its place, once the user takes it back.
#[test]
fn a_minimized_window_is_whole_again_at_its_place() {
    let (mut harness, mut desktop) = in_windows();
    let column = place_of(&mut harness);
    minimize(&mut harness, &desktop, true, column);
    steps(&mut harness, 3);
    let off = json!({ "key": FUNCTIONS_IN_WINDOWS, "value": false, "scope": "user" });
    harness.state().host.session.borrow_mut().execute("settings.set", &off).unwrap();
    ASKED.take();
    // Longer than a window has to take its size.
    for _ in 0..150 {
        steps(&mut harness, 1);
        let asked = &harness.output().viewport_output[&ViewportId::ROOT].commands;
        assert!(!asked.iter().any(|command| matches!(command, ViewportCommand::OuterPosition(_) | ViewportCommand::InnerSize(_))), "{asked:?}");
    }
    minimize(&mut harness, &desktop, false, column);
    frames(&mut harness, &mut desktop, 6);
    assert_eq!(place_of(&mut harness), WHOLE);
    assert_eq!(harness.state().ide.prefs().column.width, Some(340.0));
}

/// The function where the user worked last is renamed: the column still acts on it, by its new name.
#[test]
fn a_function_renamed_is_still_the_one_where_the_user_works() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "main");
    harness.state().host.session.borrow_mut().execute("function.rename", &json!({ "file": "main.lcf", "name": "first" })).unwrap();
    // The folder is read again: here, by a command that shows what is shown.
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "helper" })).unwrap();
    frames(&mut harness, &mut desktop, 4);
    assert!(windows(&harness).contains(&"first".to_owned()), "{:?}", windows(&harness));
    harness.state_mut().outward.clear();
    command(&mut harness, &mut desktop, "Open a trace");
    assert_eq!(harness.state().outward, [Outward::OpenTrace(Some("first".to_owned()))]);
}

/// The start page gives way to a function opened from `Project`: the window is a column again.
#[test]
fn a_function_opened_closes_the_start_page() {
    let (mut harness, mut desktop) = in_windows();
    for function in ["main", "helper"] {
        harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": function })).unwrap();
    }
    frames(&mut harness, &mut desktop, 3);
    to_project(&mut harness, "broken");
    harness.state_mut().ide.ask("ide.home");
    frames(&mut harness, &mut desktop, 8);
    assert!(harness.state().ide.layout().contains(&Pane::Start) && place_of(&mut harness).width() == 1280.0);
    click_line(&mut harness, &mut desktop, "helper", 2);
    frames(&mut harness, &mut desktop, 6);
    assert_eq!(windows(&harness), ["broken", "helper"]);
    assert!(!harness.state().ide.layout().contains(&Pane::Start));
    assert_eq!(place_of(&mut harness).width(), 340.0);
}

/// `labcraft FILE` with the mode on, and a file of a shipped library not read yet: the user asked for them, and their windows
/// take the keyboard.
#[test]
fn a_file_asked_for_takes_the_keyboard() {
    let prefs = prefs_with(FUNCTIONS_IN_WINDOWS, json!(true));
    let host = fake_shipped(&[]);
    {
        let mut session = host.session.borrow_mut();
        session.with_windows();
        session.set_user_settings(&prefs.settings);
        session.execute("view.open", &json!({ "folder": "." })).unwrap();
    }
    let mut harness = harness_with(host, prefs);
    open_windows(&harness.ctx);
    let mut desktop = Desktop::default();
    put(&mut harness, &desktop, WHOLE);
    frames(&mut harness, &mut desktop, 8);
    let first = windows(&harness)[0].clone();
    to_project(&mut harness, &first);
    desktop.focused.clear();
    command(&mut harness, &mut desktop, "view.show_file {\"file\": \"<labcraft>/tool/Unit.lct\"}");
    frames(&mut harness, &mut desktop, 4);
    let unit = CHILDREN.with_borrow(|children| children.iter().find(|(title, _)| title.contains("Unit")).and_then(|(_, child)| child.id));
    assert!(unit.is_some(), "{:?}", windows(&harness));
    assert_eq!(desktop.focused.last().copied(), unit);
}

/// The menus of the column act on the function where the user worked last: `Open a trace…` names it.
#[test]
fn a_trace_opened_from_the_column_is_for_the_function_where_the_user_worked() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "main");
    harness.state_mut().outward.clear();
    command(&mut harness, &mut desktop, "Open a trace");
    assert_eq!(harness.state().outward, [Outward::OpenTrace(Some("main".to_owned()))]);
}

/// A function that the user makes opens in its window, with the keyboard, as one opened by a double click.
#[test]
fn a_function_that_the_user_makes_takes_the_keyboard() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "helper");
    desktop.focused.clear();
    let at = with_role(&harness, "New function, type or library", Role::Button).expect("the + of `Project`").rect().center();
    click_at(&mut harness, &mut desktop, at, 1);
    let at = harness.query_all_by_label_contains("New function…").next().expect("its menu").rect().center();
    click_at(&mut harness, &mut desktop, at, 1);
    harness.input_mut().events.push(egui::Event::Text("made".to_owned()));
    frames(&mut harness, &mut desktop, 2);
    let enter = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([true, false].map(enter));
    frames(&mut harness, &mut desktop, 2);
    // The folder is read again, as the app does when a file changes: here, by a command that shows what is shown.
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "helper" })).unwrap();
    frames(&mut harness, &mut desktop, 6);
    assert!(windows(&harness).contains(&"made".to_owned()), "{:?}", windows(&harness));
    assert_eq!(desktop.focused.last(), Some(&viewport_of("made")));
}

/// The system does not give the window the width asked: the width that it has then is not one that the user gave.
#[test]
fn a_width_that_the_system_refuses_is_not_kept() {
    let (mut harness, desktop) = three_tabs(Prefs::default());
    let at = with_role(&harness, "Every function in its window", Role::Button).expect("the button of the mode").rect().center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true), button(false)]);
    // Whatever is asked, for more than two seconds.
    for _ in 0..200 {
        put(&mut harness, &desktop, WHOLE);
        steps(&mut harness, 1);
    }
    let kept = harness.state().ide.prefs().column;
    assert!(kept.width.is_none_or(|width| width < 400.0), "{kept:?}");
    // The one that the user gives after is.
    put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(500.0, 800.0)));
    steps(&mut harness, 2);
    assert_eq!(harness.state().ide.prefs().column.width, Some(500.0));
}

/// Over the full screen, the window of a tab floats in the window of the project, with the mode or without: the focus that it
/// had when it opened goes with a press elsewhere.
#[test]
fn over_the_full_screen_the_focus_leaves_a_detached_tab() {
    let (mut harness, _) = three_tabs(Prefs::default());
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().fullscreen = Some(true);
    steps(&mut harness, 3);
    harness.state().host.session.borrow_mut().execute("view.detach", &json!({ "function": "helper" })).unwrap();
    steps(&mut harness, 4);
    let focused = |harness: &Harness<'_, State>| {
        let state = harness.state();
        state.ide.focused(&state.host.snapshot().view)
    };
    assert_eq!(focused(&harness), Some("helper".to_owned()));
    let at = harness.query_all_by_label("Project").next().unwrap().rect().center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.input_mut().events.extend([egui::Event::PointerMoved(at), button(true)]);
    steps(&mut harness, 1);
    harness.input_mut().events.push(button(false));
    steps(&mut harness, 3);
    assert_eq!(focused(&harness), None);
}

/// The column has no `Inspector`, and its top does not fold: what asks for one of them is told why, and changes nothing of the
/// whole window.
#[test]
fn the_column_says_what_it_does_not_have() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "helper");
    let before = harness.state().ide.layout().clone();
    for (asked, said) in [
        ("view.toggle_panel {\"panel\": \"inspector\"}", "Inspector: each function has it in its own window"),
        ("view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}", "Inspector: each function has it in its own window"),
        ("view.toggle_area {\"area\": \"left\"}", "Left area: it stays while every function has its window"),
    ] {
        command(&mut harness, &mut desktop, asked);
        assert!(bar_of_project(&harness).iter().any(|text| text == said), "{asked}: {:?}", bar_of_project(&harness));
        assert_eq!(*harness.state().ide.layout(), before, "{asked}");
    }
}

/// A function that an agent shows has its window, which leaves the keyboard where it is: the system gives a new window the
/// focus, and it goes back to the window that had it.
#[test]
fn a_function_that_an_agent_shows_does_not_take_the_keyboard() {
    let (mut harness, mut desktop) = in_windows();
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "main" })).unwrap();
    frames(&mut harness, &mut desktop, 2);
    to_project(&mut harness, "helper");
    desktop.focused.clear();
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "main" })).unwrap();
    frames(&mut harness, &mut desktop, 1);
    // The system gives it the focus.
    FOCUSED.set(Some("main".to_owned()));
    tell(&mut harness);
    // Another one opens at the same frame.
    harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": "broken" })).unwrap();
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "broken" })).unwrap();
    frames(&mut harness, &mut desktop, 2);
    assert_eq!(desktop.focused, [ViewportId::ROOT]);
}

/// Back and Forward in the column (ide.md 9, "Its top"): the arrows stand before the field of the command palette, over nothing;
/// a function opened from `Project` is a jump from the window where the user works, and Back brings that one to the front.
#[test]
fn back_and_forward_go_between_the_windows() {
    let (mut harness, mut desktop) = in_windows();
    let button = |harness: &Harness<'_, State>, name: &str| with_role(harness, name, Role::Button).unwrap_or_else(|| panic!("no {name}")).rect();
    for width in [280.0, 340.0] {
        put(&mut harness, &desktop, Rect::from_min_size(WHOLE.min, vec2(width, 800.0)));
        frames(&mut harness, &mut desktop, 4);
        let (back, forward, field) = (button(&harness, "Back"), button(&harness, "Forward"), button(&harness, "Search or run a command"));
        assert!(back.right() <= forward.left() && forward.right() <= field.left() && field.width() >= 40.0, "{back:?} {forward:?} {field:?}");
        assert!(back.y_range().contains(field.center().y), "one row");
    }
    focus(&mut harness, Some("main"));
    to_project(&mut harness, "main");
    click_line(&mut harness, &mut desktop, "helper", 2);
    let went_to = |harness: &mut Harness<'_, State>, desktop: &mut Desktop, arrow: &str, function: &str| {
        desktop.focused.clear();
        let at = button(harness, arrow).center();
        click_at(harness, desktop, at, 1);
        assert!(desktop.focused.contains(&viewport_of(function)), "{arrow} brings `{function}`: {:?}", desktop.focused);
    };
    went_to(&mut harness, &mut desktop, "Back", "main");
    went_to(&mut harness, &mut desktop, "Forward", "helper");
    assert_eq!(windows(&harness).len(), 3, "no window opened or closed");
}

/// F1 in the column, which has no `Inspector` (ide.md 9): the help is in the window of the function used last, which comes to the front;
/// with no window, the status bar says so.
#[test]
fn f1_in_the_column_shows_the_help_in_the_window_of_a_function() {
    let (mut harness, mut desktop) = in_windows();
    to_project(&mut harness, "helper");
    desktop.focused.clear();
    let f1 =
        || [true, false].map(|pressed| egui::Event::Key { key: Key::F1, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    let at = harness.query_all_by_label("main").next().expect("its line").rect().center();
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    frames(&mut harness, &mut desktop, 2);
    harness.input_mut().events.extend(f1());
    frames(&mut harness, &mut desktop, 6);
    assert_eq!(desktop.focused.last().copied(), Some(viewport_of("helper")));
    let title = |elements: &[super::detached::Element]| elements.iter().any(|element| element.text.as_deref() == Some("Help main"));
    assert!(in_window("helper", title), "the help of the line under the pointer");
    for function in ["main", "broken", "helper"] {
        harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "function": function })).unwrap();
    }
    frames(&mut harness, &mut desktop, 3);
    focus(&mut harness, None);
    harness.input_mut().events.extend(f1());
    frames(&mut harness, &mut desktop, 3);
    assert!(harness.query_by_label_contains("Help: open a function first").is_some(), "{:?}", bar_of_project(&harness));
}

/// The button of a newer version (ide.md 2, #1289) is in the bar of the column too, whole in the window whatever the agent
/// beside it is called.
#[test]
fn the_column_keeps_the_button_of_a_newer_version_in_sight() {
    use labcraft_ide::agents::{Connected, Policy};
    let (mut harness, mut desktop) = in_windows();
    super::bars::offer(&mut harness, "9.1.0");
    for client in ["", "claude", "an agent whose name is far too long for a window as narrow as a column"] {
        let agent = |client: &str| Connected {
            id: 1,
            client: client.to_owned(),
            signed: client.to_owned(),
            project: "/p".to_owned(),
            policy: Some(Policy::Edits),
        };
        harness.state_mut().ide.set_agents(if client.is_empty() { Vec::new() } else { vec![agent(client)] });
        frames(&mut harness, &mut desktop, 4);
        let width = place_of(&mut harness).width();
        let button = harness.get_by_label("Update to 9.1.0").rect();
        assert!(width < 500.0 && button.left() >= 0.0 && button.right() <= width, "{client}: {button:?} in {width}");
        shot(&mut harness, &format!("update-column-{}", client.len()));
    }
}
