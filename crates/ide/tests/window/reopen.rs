//! A project opened again with its tabs and its windows (ide.md 2, 3 and 9; setting `view.restore_tabs`). What is expected
//! is written by hand from those sections.

use std::path::Path;

use labcraft_engine::Workspace;
use labcraft_engine::settings::{FUNCTIONS_IN_WINDOWS, RESTORE_TABS};
use labcraft_engine::view::{Tab, ViewKind};
use labcraft_ide::pane::Pane;
use labcraft_ide::{LeftOpen, Place};

use super::*;

const VOLTS: (&str, &str) = ("/p/Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n");

fn project() -> Fake {
    fake_with(&[VOLTS])
}

fn run(harness: &mut Harness<'_, State>, id: &str, params: Value) {
    harness.state().host.session.borrow_mut().execute(id, &params).unwrap();
    steps(harness, 4);
}

fn function(name: &str) -> Opened {
    Opened::Function(name.to_owned())
}

fn volts() -> Opened {
    Opened::Type("Volts.lct".to_owned())
}

/// The tabs of the window of the project.
fn tabs(harness: &Harness<'_, State>) -> Vec<Opened> {
    harness.state().host.snapshot().view.opened.clone()
}

/// The tab that the window of the project shows.
fn showing(harness: &Harness<'_, State>) -> Option<Opened> {
    harness.state().host.snapshot().view.main.tab()
}

/// What the window keeps of the project, as the app would store it.
fn left(harness: &Harness<'_, State>) -> LeftOpen {
    harness.state().ide.left_open().cloned().expect("a project is open")
}

/// `main`, `helper` and the type `Volts`, `helper` shown, the text of `main` beside its diagram.
fn three_tabs(prefs: Prefs) -> Harness<'static, State> {
    let mut harness = harness_with(project(), prefs);
    run(&mut harness, "view.show_function", json!({ "function": "helper" }));
    run(&mut harness, "view.show_file", json!({ "file": "Volts.lct" }));
    run(&mut harness, "view.set_view", json!({ "function": "main", "view": "diagram", "split": "text", "divider": 0.3 }));
    run(&mut harness, "view.show_function", json!({ "function": "helper" }));
    harness
}

/// The project opened again: a new session, given what was left open before its first `view.open`, and a new window,
/// given it before its first frame. `before` changes the project first, `asked` is the file that `labcraft FILE` names.
fn opened_again(left: &LeftOpen, prefs: Prefs, before: impl FnOnce(&Fake), asked: Option<&str>) -> Harness<'static, State> {
    let mut harness = built_again(left, prefs, before, asked, |_| {});
    steps(&mut harness, 4);
    harness
}

fn built_again(
    left: &LeftOpen,
    prefs: Prefs,
    before: impl FnOnce(&Fake),
    asked: Option<&str>,
    setup: impl FnOnce(&egui::Context),
) -> Harness<'static, State> {
    let host = project();
    before(&host);
    {
        let mut session = host.session.borrow_mut();
        // As the desktop app, which has windows of the system.
        session.with_windows();
        session.set_user_settings(&prefs.settings);
        session.reopen(Some(left.open.clone()));
        session.open_on(asked.and_then(labcraft_ide::function_of_file));
        session.execute("view.open", &json!({ "folder": "." })).unwrap();
    }
    let left = left.clone();
    harness_built(host, prefs, None, |ctx, ide, host| {
        setup(ctx);
        ide.reopen(left);
        if let Some(file) = asked {
            ide.open_on(host, file);
        }
    })
}

/// Three tabs, the second shown, one split: the same come back, in the same order, with the same view shown.
#[test]
fn the_tabs_come_back_in_their_order_with_their_views_and_the_one_shown() {
    let kept = left(&three_tabs(Prefs::default()));
    let harness = opened_again(&kept, Prefs::default(), |_| {}, None);
    assert_eq!(tabs(&harness), [function("main"), function("helper"), volts()]);
    assert_eq!(showing(&harness), Some(function("helper")));
    let view = harness.state().host.snapshot().view;
    assert_eq!(view.tabs.get("main"), Some(&Tab { view: ViewKind::Diagram, split: Some(ViewKind::Text), divider: 0.3 }));
    assert_eq!(view.tabs.get("helper"), None);
    assert_eq!(view.type_views.get("Volts.lct"), Some(&ViewKind::Type));
    assert_eq!(view.preview, None);
    // The dock has a tab for each.
    for name in ["main", "helper", "Volts"] {
        assert!(harness.query_all_by_label_contains(name).count() >= 2, "`{name}` in Project and on its tab");
    }
}

/// A preview is not kept; when it was shown, the tab before it is, as when it closes.
#[test]
fn a_preview_does_not_come_back() {
    let mut harness = harness_with(project(), Prefs::default());
    run(&mut harness, "view.show_function", json!({ "function": "helper", "preview": true }));
    let kept = left(&harness);
    assert_eq!(kept.open.tabs.len(), 1);
    let harness = opened_again(&kept, Prefs::default(), |_| {}, None);
    assert_eq!(tabs(&harness), [function("main")]);
    assert_eq!(showing(&harness), Some(function("main")));
}

/// A function deleted in between is left out, without a word; the tab after the one shown is, when that one is gone.
#[test]
fn a_function_gone_is_left_out() {
    let kept = left(&three_tabs(Prefs::default()));
    let gone = |host: &Fake| host.memory.remove_file(Path::new("/p/helper.lcf")).unwrap();
    let harness = opened_again(&kept, Prefs::default(), gone, None);
    assert_eq!(tabs(&harness), [function("main"), volts()]);
    assert_eq!(showing(&harness), Some(volts()));
    assert!(harness.query_by_label_contains("helper").is_none());
}

/// With nothing left of what was open, the first function shows.
#[test]
fn with_every_tab_gone_the_first_function_shows() {
    let mut harness = harness_with(project(), Prefs::default());
    run(&mut harness, "view.show_function", json!({ "function": "helper" }));
    run(&mut harness, "view.close_function", json!({ "function": "main" }));
    let kept = left(&harness);
    let gone = |host: &Fake| host.memory.remove_file(Path::new("/p/helper.lcf")).unwrap();
    let harness = opened_again(&kept, Prefs::default(), gone, None);
    assert_eq!(tabs(&harness), [function("broken")]);
}

/// The setting off: the first function of the project alone, as a project never opened.
#[test]
fn with_the_setting_off_the_first_function_alone_shows() {
    let kept = left(&three_tabs(Prefs::default()));
    let harness = opened_again(&kept, prefs_with(RESTORE_TABS, json!(false)), |_| {}, None);
    assert_eq!(tabs(&harness), [function("broken")]);
    assert_eq!(showing(&harness), Some(function("broken")));
}

/// `labcraft FILE` shows the file asked for in front of what comes back.
#[test]
fn the_file_asked_for_shows_in_front_of_what_comes_back() {
    let kept = left(&three_tabs(Prefs::default()));
    let harness = opened_again(&kept, Prefs::default(), |_| {}, Some("broken.lcf"));
    assert_eq!(tabs(&harness), [function("main"), function("helper"), volts(), function("broken")]);
    assert_eq!(showing(&harness), Some(function("broken")));
}

/// Each canvas has its zoom again, that of a tab not shown once it is shown.
#[test]
fn each_canvas_has_its_zoom_again() {
    let mut harness = harness_with(project(), Prefs::default());
    let zoom = |harness: &mut Harness<'_, State>, name: &str, zoom: f32| {
        harness.state_mut().ide.shown_canvas(name).unwrap().0.zoom_to(zoom);
        steps(harness, 4);
    };
    zoom(&mut harness, "main", 0.5);
    run(&mut harness, "view.show_function", json!({ "function": "helper" }));
    zoom(&mut harness, "helper", 1.5);
    let kept = left(&harness);
    let mut harness = opened_again(&kept, Prefs::default(), |_| {}, None);
    let painted = |harness: &mut Harness<'_, State>, name: &str| harness.state_mut().ide.shown_canvas(name).unwrap().0.viewport().0;
    assert_eq!(painted(&mut harness, "helper"), 1.5);
    // Kept while its canvas is not there yet, should the project close now.
    assert_eq!(left(&harness).zooms.get("main"), Some(&0.5));
    run(&mut harness, "view.show_function", json!({ "function": "main" }));
    assert_eq!(painted(&mut harness, "main"), 0.5);
}

/// A canvas that fits its drawing keeps no zoom: its project opened again, in a window of another size, fits that one.
#[test]
fn a_canvas_that_fits_keeps_no_zoom() {
    let mut harness = harness_with(project(), Prefs::default());
    assert!(left(&harness).zooms.is_empty());
    harness.state_mut().ide.shown_canvas("main").unwrap().0.zoom_to(0.5);
    steps(&mut harness, 4);
    assert_eq!(left(&harness).zooms.get("main"), Some(&0.5));
    harness.state_mut().ide.shown_canvas("main").unwrap().0.fit();
    steps(&mut harness, 4);
    assert!(left(&harness).zooms.is_empty());
}

/// The window of `helper`, detached where the user put their last window, comes back there, and not where the next one
/// would open.
#[test]
fn a_detached_window_comes_back_where_it_was() {
    let put = Place { rect: [300.0, 200.0, 500.0, 400.0], placement: None };
    let mut harness = harness_with(project(), Prefs { detached: Some(put), ..Prefs::default() });
    run(&mut harness, "view.show_function", json!({ "function": "helper" }));
    run(&mut harness, "view.detach", json!({ "function": "helper" }));
    let before = harness.state().ide.layout().floating[0].rect;
    assert_eq!(before.size(), egui::vec2(500.0, 400.0));
    let kept = left(&harness);
    let harness = opened_again(&kept, Prefs::default(), |_| {}, None);
    assert_eq!(tabs(&harness), [function("main")]);
    assert_eq!(harness.state().ide.floating(), [Pane::Function("helper".to_owned())]);
    assert_eq!(harness.state().ide.layout().floating[0].rect, before);
    // Its coming back is no move of the user: the next window opens where it would have.
    assert_eq!(harness.state().ide.prefs().detached, None);
}

/// With the feature of the desktop app: the windows of the system, drawn by [`super::detached::open_windows`].
#[cfg(feature = "native-windows")]
mod windows_of_the_system {
    use craft_behavior::placement::Placement;
    use craft_behavior::{Monitor, MonitorKey};
    use egui::{ViewportCommand, ViewportId};
    use labcraft_ide::WindowPlace;

    use super::super::detached::{ASKED, CHILDREN, FOCUSED, PLACES, focus, open_windows, tell, told};
    use super::super::sides::{ask, sides_of, two_windows};
    use super::*;

    /// The window of `helper` was on a second screen, at the left of the only one there is now: it opens on that one, its
    /// left edge at the left of the screen, and its project keeps where it was until the user moves it.
    #[test]
    fn a_window_whose_screen_is_gone_keeps_its_place_until_it_is_moved() {
        let mut harness = harness_with(project(), Prefs::default());
        open_windows(&harness.ctx);
        run(&mut harness, "view.show_function", json!({ "function": "helper" }));
        run(&mut harness, "view.detach", json!({ "function": "helper" }));
        let mut kept = left(&harness);
        let mut on_the_left = Placement::new([900.0, 600.0], 1.0);
        on_the_left.position_px = Some([-1500, 100]);
        on_the_left.normal.pos = [-1500.0, 100.0];
        on_the_left.monitor = Some(MonitorKey::new("left", [1920, 1080]));
        let place = Place { rect: [-1500.0, 100.0, 900.0, 600.0], placement: Some(on_the_left) };
        kept.places = vec![WindowPlace { tab: function("helper"), place: place.clone(), sides: kept.places[0].sides }];

        SCREENS.set(vec![Monitor::new(MonitorKey::new("primary", [1920, 1080]), [0, 0], [1920, 1080], 1.0)]);
        // Where the system opens a window asked there: moved right to the edge of the screen, at the same height.
        PLACES.with_borrow_mut(|places| places.insert("helper".to_owned(), egui::pos2(0.0, 100.0)));
        CHILDREN.with_borrow_mut(std::collections::BTreeMap::clear);
        let mut harness = built_again(&kept, Prefs::default(), |_| {}, None, open_windows);
        for _ in 0..4 {
            told(&mut harness);
        }
        let shown = |harness: &Harness<'_, State>| harness.state().ide.layout().floating[0].native.as_ref().and_then(|at| at.position_px);
        assert_eq!(shown(&harness), Some([0, 100]));
        assert_eq!(left(&harness).places, kept.places);
        assert_eq!(harness.state().ide.prefs().detached, None);

        PLACES.with_borrow_mut(|places| places.insert("helper".to_owned(), egui::pos2(300.0, 200.0)));
        for _ in 0..4 {
            tell(&mut harness);
            steps(&mut harness, 2);
        }
        let now = &left(&harness).places[0].place;
        assert_eq!(now.placement.as_ref().and_then(|at| at.position_px), Some([300, 200]));
    }

    /// Two windows with different sides each come back with their own; one kept without them, by an earlier LabCraft, takes what
    /// the user chose last, in any window.
    #[test]
    fn each_window_comes_back_with_its_palette_and_its_inspector() {
        let mut harness = two_windows();
        focus(&mut harness, Some("helper"));
        ask(&mut harness, "ide.detached_palette");
        focus(&mut harness, Some("main"));
        ask(&mut harness, "ide.detached_inspector");
        let (kept, prefs) = (left(&harness), harness.state().ide.prefs().clone());
        let again = |kept: &LeftOpen, prefs: &Prefs| {
            CHILDREN.with_borrow_mut(std::collections::BTreeMap::clear);
            let mut harness = built_again(kept, prefs.clone(), |_| {}, None, open_windows);
            steps(&mut harness, 6);
            (sides_of("helper"), sides_of("main"))
        };
        assert_eq!(again(&kept, &prefs), ((true, true), (false, false)));
        let mut earlier = serde_json::to_value(&kept).unwrap();
        for place in earlier["places"].as_array_mut().unwrap() {
            assert!(place.as_object_mut().unwrap().remove("sides").is_some());
        }
        assert_eq!(again(&serde_json::from_value(earlier).unwrap(), &prefs), ((true, false), (true, false)));
    }

    /// The window that comes back takes the focus as the system opens it: the focus goes back to the window of the
    /// project, and the window that came back is brought in front again, without it.
    #[test]
    fn a_window_that_comes_back_leaves_the_keyboard_to_the_window_of_the_project() {
        let mut harness = harness_with(project(), Prefs::default());
        open_windows(&harness.ctx);
        run(&mut harness, "view.show_function", json!({ "function": "helper" }));
        run(&mut harness, "view.detach", json!({ "function": "helper" }));
        let kept = left(&harness);
        CHILDREN.with_borrow_mut(std::collections::BTreeMap::clear);
        let mut harness = built_again(&kept, Prefs::default(), |_| {}, None, open_windows);
        // The system gives the window that opens the focus.
        FOCUSED.with_borrow_mut(|focused| *focused = Some("helper".to_owned()));
        let (mut given_back, mut raised) = (false, false);
        for _ in 0..8 {
            ASKED.with_borrow_mut(Vec::clear);
            tell(&mut harness);
            steps(&mut harness, 1);
            // Asked in the pass of the window of the project, or taken out of it by that of another window.
            let mut asked = ASKED.with_borrow(Clone::clone);
            let output = harness.output().viewport_output.iter();
            asked.extend(output.flat_map(|(id, window)| window.commands.iter().map(|command| (*id, command.clone()))));
            let helper = CHILDREN.with_borrow(|children| children.get("helper").and_then(|child| child.id));
            let level = |(id, command): &(ViewportId, ViewportCommand)| Some(*id) == helper && matches!(command, ViewportCommand::WindowLevel(_));
            raised |= given_back && asked.iter().any(level);
            if asked.contains(&(ViewportId::ROOT, ViewportCommand::Focus)) {
                FOCUSED.with_borrow_mut(|focused| *focused = None);
                given_back = true;
            }
        }
        assert!(given_back, "the focus goes back to the window of the project");
        assert!(raised, "the window that came back is in front again");
        assert_eq!(harness.state().ide.floating(), [Pane::Function("helper".to_owned())]);
        assert_eq!(showing(&harness), Some(function("main")));
    }

    /// `labcraft FILE` names the function of a window that comes back: that window has the keyboard, whether the system
    /// gives it to that one or to another that came back.
    #[test]
    fn the_window_of_the_file_asked_for_takes_the_keyboard() {
        for (mode, others) in [(false, false), (false, true), (true, true)] {
            let prefs = if mode { prefs_with(FUNCTIONS_IN_WINDOWS, json!(true)) } else { Prefs::default() };
            let host = project();
            host.session.borrow_mut().with_windows();
            let mut harness = harness_with(host, prefs.clone());
            open_windows(&harness.ctx);
            assert_eq!(harness.state().host.snapshot().view.in_windows, mode);
            if others {
                run(&mut harness, "view.show_file", json!({ "file": "Volts.lct" }));
                run(&mut harness, "view.detach", json!({ "file": "Volts.lct" }));
            }
            run(&mut harness, "view.show_function", json!({ "function": "helper" }));
            run(&mut harness, "view.detach", json!({ "function": "helper" }));
            if mode {
                // Another window after that of the file: the last one has the keyboard when no file is asked for.
                run(&mut harness, "view.show_function", json!({ "function": "main" }));
                run(&mut harness, "view.detach", json!({ "function": "main" }));
            }
            let kept = left(&harness);
            CHILDREN.with_borrow_mut(std::collections::BTreeMap::clear);
            let mut harness = built_again(&kept, prefs, |_| {}, Some("helper.lcf"), open_windows);
            let given = if others { "Volts" } else { "helper" };
            FOCUSED.with_borrow_mut(|focused| *focused = Some(given.to_owned()));
            for _ in 0..8 {
                ASKED.with_borrow_mut(Vec::clear);
                tell(&mut harness);
                steps(&mut harness, 1);
                let mut asked = ASKED.with_borrow(Clone::clone);
                let output = harness.output().viewport_output.iter();
                asked.extend(output.flat_map(|(id, window)| window.commands.iter().map(|command| (*id, command.clone()))));
                let helper = CHILDREN.with_borrow(|children| children.get("helper").and_then(|child| child.id));
                if asked.iter().any(|(id, command)| Some(*id) == helper && *command == ViewportCommand::Focus) {
                    FOCUSED.with_borrow_mut(|focused| *focused = Some("helper".to_owned()));
                }
                assert!(!asked.contains(&(ViewportId::ROOT, ViewportCommand::Focus)), "the keyboard does not go to the project");
            }
            assert_eq!(FOCUSED.with_borrow(Clone::clone), Some("helper".to_owned()), "mode: {mode}, with another window: {others}");
        }
    }
}
