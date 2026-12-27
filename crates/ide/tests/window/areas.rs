//! The areas of the window and its centre (ide.md 2; scenario 2 of `docs/acceptance-0.9.0.md`, items 2, 4, 6 and 7). What is
//! expected is written by hand from ide.md 2: where each view goes, that no gesture makes a view float, split an area or
//! enter the centre, and that the centre stays when its last tab leaves it.

use craft_behavior::dock::{Action, DockPlacement, DockSide, Permissions};
use egui::accesskit::Role;
use labcraft_ide::Pane;
use labcraft_ide::areas::{Area, Zones, sound};

use super::*;

const VIEWS: [Pane; 9] =
    [Pane::Project, Pane::Palette, Pane::Search, Pane::Build, Pane::Inspector, Pane::Agent, Pane::Problems, Pane::Run, Pane::Debug];

fn views(harness: &Harness<'_, State>, area: Area) -> Vec<Pane> {
    zones(harness).zone(area).views.clone()
}

fn is_empty(harness: &Harness<'_, State>) -> bool {
    harness.query_by_label("No tab open").is_some()
}

fn toggle(harness: &mut Harness<'_, State>, panel: &str) {
    run_in_palette(harness, &format!("view.toggle_panel {{\"panel\": \"{panel}\"}}"));
}

/// What a pane is dragged by: its tab, or the header of a view in the left or the right area.
fn grip<'h>(harness: &'h Harness<'_, State>, title: &'h str) -> Option<egui_kittest::Node<'h>> {
    tab(harness, title).or_else(|| header(harness, title))
}

fn grip_centre(harness: &Harness<'_, State>, title: &str) -> egui::Pos2 {
    grip(harness, title).unwrap_or_else(|| panic!("no tab nor header {title}")).rect().center()
}

/// Releases the button at `at`, with Ctrl held or not.
fn release_with(harness: &mut Harness<'_, State>, at: egui::Pos2, modifiers: Modifiers) {
    let button = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers };
    harness.input_mut().events.extend([egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(at)]);
    steps(harness, 2);
    harness.input_mut().events.extend([button, egui::Event::ModifiersChanged(Modifiers::NONE)]);
    steps(harness, 4);
}

/// Each tab dropped on points all over the window, from one arrangement to the next: a view goes to an area and nowhere
/// else; a function stays in the centre, or has a window when Ctrl is held.
#[test]
fn no_drop_takes_a_view_out_of_the_areas_nor_a_function_into_one() {
    let mut harness = harness(fake());
    let mut moved = 0;
    for source in ["Inspector", "Project", "Run", "main"] {
        for (at, modifiers) in (0..30).map(|at| (at, if at % 2 == 0 { Modifiers::NONE } else { Modifiers::COMMAND })) {
            let to = egui::pos2(40.0 + 240.0 * (at % 6) as f32, 60.0 + 170.0 * (at / 6) as f32);
            if source != "main" {
                // In front of the views of the area where the drop before left it.
                run_in_palette(&mut harness, &format!("view.toggle_panel {{\"panel\": \"{}\", \"on\": true}}", source.to_lowercase()));
            }
            let before = zones(&harness);
            let from = grip_centre(&harness, source);
            drag_to(&mut harness, from, to);
            release_with(&mut harness, to, modifiers);
            let said = format!("{source} dropped at {to:?} with {modifiers:?}");
            sound(harness.state().ide.layout()).unwrap_or_else(|why| panic!("{said}: {why}"));
            if source == "main" {
                assert!(VIEWS.iter().all(|view| before.area_of(view) == zones(&harness).area_of(view)), "{said}");
                if modifiers.is_none() {
                    assert!(harness.state().ide.floating().is_empty(), "{said}: it goes back to its place");
                } else if !harness.state().ide.floating().is_empty() {
                    run_in_palette(&mut harness, "view.dock {\"function\": \"main\"}");
                }
            } else {
                assert!(harness.state().ide.floating().is_empty(), "{said}");
                moved += usize::from(before != zones(&harness));
            }
        }
    }
    // `Inspector` to the left, then to the bottom; `Project` to the bottom; `Run` to the left, then to the bottom.
    assert!(moved >= 5, "the drops move the views: {moved}");
}

/// The whole of an area takes a view, up to its edges, and not its middle alone.
#[test]
fn an_area_takes_a_view_up_to_its_edges() {
    let left = [(58.0, 90.0), (286.0, 400.0), (58.0, 700.0), (172.0, 745.0)].map(|at| (at, Area::Left));
    let bottom = [(300.0, 610.0), (938.0, 670.0), (330.0, 745.0), (620.0, 745.0)].map(|at| (at, Area::Bottom));
    for ((x, y), area) in left.into_iter().chain(bottom) {
        let mut harness = harness(fake());
        let from = grip_centre(&harness, "Inspector");
        drag_to(&mut harness, from, egui::pos2(x, y));
        if (x, y) == (620.0, 745.0) {
            shot(&mut harness, "areas-edge");
        }
        release_at(&mut harness, egui::pos2(x, y));
        assert_eq!(zones(&harness).area_of(&Pane::Inspector), Some(area), "dropped at {x}, {y}");
        sound(harness.state().ide.layout()).unwrap();
    }
}

/// A tab released out of the window has a window of its own; released on an area, it goes back to its place.
#[test]
fn a_function_released_out_of_the_window_is_detached() {
    let mut harness = harness(fake());
    let from = tab_centre(&harness, "main");
    let on_project = egui::pos2(120.0, 400.0);
    drag_to(&mut harness, from, on_project);
    release_at(&mut harness, on_project);
    assert!(harness.state().ide.floating().is_empty() && has_tab(&harness, "main"));
    let out = egui::pos2(1400.0, 300.0);
    drag_to(&mut harness, from, out);
    release_at(&mut harness, out);
    assert_eq!(harness.state().ide.floating(), [Pane::Function("main".to_owned())]);
    assert!(harness.state().host.snapshot().view.is_detached("main"));
    assert!(is_empty(&harness), "the centre stays, empty");
}

/// A view dragged to another area stays there, after a restart too; the area it leaves shows its next view, and the menu of
/// its title brings it back (`view.move_panel`).
#[test]
fn a_view_moves_to_another_area_and_back() {
    let mut harness = harness(fake());
    let from = grip_centre(&harness, "Inspector");
    let to = egui::pos2(120.0, 400.0);
    drag_to(&mut harness, from, to);
    shot(&mut harness, "areas-drag");
    release_at(&mut harness, to);
    // As its last view.
    assert_eq!(views(&harness, Area::Left), [Pane::Project, Pane::Palette, Pane::Search, Pane::Build, Pane::Inspector]);
    assert_eq!(views(&harness, Area::Right), [Pane::Agent]);
    assert!(header(&harness, "Agent").is_some());
    let mut harness = restarted(&harness);
    assert_eq!(views(&harness, Area::Left), [Pane::Project, Pane::Palette, Pane::Search, Pane::Build, Pane::Inspector]);
    let at = grip_centre(&harness, "Inspector");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    for gone in ["Float", "Float Tab Group", "Move Panel To"] {
        assert!(harness.query_by_label(gone).is_none(), "the menu has no {gone}");
    }
    let submenu = harness.get_by_label("Move to").rect().center();
    click_at(&mut harness, submenu, Modifiers::NONE);
    shot(&mut harness, "areas-menu");
    assert!(menu_row(&harness, "Bottom area").is_some() && menu_row(&harness, "Left area").is_none(), "not the area it is in");
    let right = menu_row(&harness, "Right area").expect("the row of the right area");
    click_at(&mut harness, right, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(views(&harness, Area::Right), [Pane::Agent, Pane::Inspector]);
    assert!(grip_centre(&harness, "Inspector").x > 900.0, "on the right");
    // To an area folded: it unfolds, so that the view is not lost from sight.
    toggle(&mut harness, "problems");
    assert!(!has_tab(&harness, "Problems"));
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"palette\", \"area\": \"bottom\"}");
    assert_eq!(views(&harness, Area::Bottom), [Pane::Problems, Pane::Run, Pane::Debug, Pane::Palette]);
    assert_eq!(harness.state().ide.layout().panel_state(&Pane::Palette), PanelState::Front);
    assert!(has_tab(&harness, "Problems") && tab_centre(&harness, "Palette").y > 500.0);
    sound(harness.state().ide.layout()).unwrap();
}

/// An area folded gives its room to the centre, and comes back with its width and the view it showed; folded still after
/// a restart.
#[test]
fn an_area_folds_and_comes_back_as_it_was() {
    let mut harness = harness(fake());
    toggle(&mut harness, "palette");
    // The divider at the right end of the left area.
    let start = zones(&harness).left.size;
    assert_eq!(start, 240.0);
    let at = egui::pos2(grip(&harness, "Palette").expect("the header").rect().right() + 3.0, 420.0);
    drag(&mut harness, at, at + egui::vec2(90.0, 0.0), None);
    let wide = zones(&harness).left.size;
    assert!((wide - 330.0).abs() < 4.0, "the left area is wider: {wide}");
    let before = zones(&harness);
    let open = tab_centre(&harness, "main").x;
    toggle(&mut harness, "palette");
    toggle(&mut harness, "inspector");
    let folded = |harness: &Harness<'_, State>| {
        assert!(["Project", "Palette", "Inspector"].iter().all(|view| grip(harness, view).is_none()));
        assert!(tab_centre(harness, "main").x < open - 300.0, "the centre takes the room");
    };
    folded(&harness);
    shot(&mut harness, "areas-folded");
    let mut harness = restarted(&harness);
    folded(&harness);
    toggle(&mut harness, "palette");
    toggle(&mut harness, "inspector");
    let after = zones(&harness);
    assert_eq!((&after.left, &after.bottom, &after.right), (&before.left, &before.bottom, &before.right));
    assert!((tab_centre(&harness, "main").x - open).abs() < 1.0);
}

/// #891: the last tab closed, by its × or with the others, or detached, leaves the centre empty at its place, and the next
/// function opens in it.
#[test]
fn the_centre_stays_when_its_last_tab_leaves_it() {
    for (leave, back) in [
        ("view.close_function {\"function\": \"main\"}", "view.show_function {\"function\": \"main\"}"),
        ("view.close_all {}", "view.show_function {\"function\": \"main\"}"),
        ("view.detach {\"function\": \"main\"}", "view.dock {\"function\": \"main\"}"),
    ] {
        let mut harness = harness(fake());
        if leave.starts_with("view.close_all") {
            run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
        }
        let (tab, problems) = (tab_centre(&harness, "main"), tab_centre(&harness, "Problems"));
        run_in_palette(&mut harness, leave);
        steps(&mut harness, 3);
        assert!(is_empty(&harness), "{leave}");
        shot(&mut harness, "areas-empty");
        assert_eq!(tab_centre(&harness, "Problems"), problems, "{leave}: the bottom area keeps its place");
        sound(harness.state().ide.layout()).unwrap_or_else(|why| panic!("{leave}: {why}"));
        run_in_palette(&mut harness, back);
        steps(&mut harness, 3);
        assert!(!is_empty(&harness) && !has_tab(&harness, "Start"), "{leave}");
        assert_eq!((tab_centre(&harness, "main"), tab_centre(&harness, "Problems")), (tab, problems), "{leave}");
    }
}

/// The start page opens in the centre, wherever it was when it closed: not in the window of the function that it was beside.
#[test]
fn the_start_page_opens_in_the_centre_each_time() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.close_all {}");
    run_in_palette(&mut harness, "ide.home {}");
    assert!(has_tab(&harness, "Start"));
    // It gives way to `main`, which leaves for a window.
    run_in_palette(&mut harness, "view.show_function {\"function\": \"main\"}");
    assert!(!has_tab(&harness, "Start"));
    run_in_palette(&mut harness, "view.detach {\"function\": \"main\"}");
    assert!(is_empty(&harness));
    run_in_palette(&mut harness, "ide.home {}");
    assert!(has_tab(&harness, "Start") && !is_empty(&harness));
    assert_eq!(harness.state().ide.floating(), [Pane::Function("main".to_owned())]);
    sound(harness.state().ide.layout()).unwrap();
}

/// `Close all` closes the start page as the other tabs, beside them or alone.
#[test]
fn close_all_closes_the_start_page_too() {
    let mut harness = harness(fake());
    for beside in [true, false] {
        run_in_palette(&mut harness, "ide.home {}");
        assert!(has_tab(&harness, "Start") && has_tab(&harness, "main") == beside);
        run_in_palette(&mut harness, "view.close_all {}");
        assert!(is_empty(&harness) && !has_tab(&harness, "Start") && !has_tab(&harness, "main"));
    }
}

/// A detached window holds one function (ide.md 9): no part of it takes another, neither a tab of the centre nor another
/// window; and its menu has one way back, `Dock`.
#[test]
fn a_detached_window_takes_no_other_function() {
    let other = HELPER.replace("helper", "other");
    let mut harness = harness(fake_with(&[("/p/other.lcf", other.as_str())]));
    for function in ["helper", "other"] {
        run_in_palette(&mut harness, &format!("view.show_function {{\"function\": \"{function}\"}}"));
        run_in_palette(&mut harness, &format!("view.detach {{\"function\": \"{function}\"}}"));
    }
    assert_eq!(harness.state().ide.floating().len(), 2);
    for source in ["main", "other"] {
        let helper = Pane::Function("helper".to_owned());
        let windows = &harness.state().ide.layout().floating;
        let window = windows.iter().find(|window| window.contains(&helper)).unwrap().rect;
        for share in [0.02, 0.1, 0.3, 0.5, 0.7, 0.9, 0.98] {
            let to = egui::pos2(window.left() + 24.0, window.top() + share * window.height()) + egui::vec2(16.0, 40.0);
            let from = tab_centre(&harness, source);
            drag_to(&mut harness, from, to);
            release_at(&mut harness, to);
            sound(harness.state().ide.layout()).unwrap_or_else(|why| panic!("{source} dropped at {share} of the window: {why}"));
        }
    }
    let at = tab_centre(&harness, "helper");
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(harness.query_by_role_and_label(Role::MenuItem, "Dock").is_some() && harness.query_by_label("Dock Panel").is_none());
}

/// A view moved to an area that has none leaves the detached windows as they are: the same windows, at their places, and the
/// place of the next one too. The area that it leaves empty, folded, comes back open.
#[test]
fn a_view_moved_to_an_empty_area_leaves_the_windows() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    for function in ["helper", "main"] {
        run_in_palette(&mut harness, &format!("view.detach {{\"function\": \"{function}\"}}"));
    }
    agent_to_the_left(&mut harness);
    toggle(&mut harness, "inspector");
    let kept = |harness: &Harness<'_, State>| {
        let windows = harness.state().ide.layout().floating.iter().map(|window| (window.id, window.rect)).collect::<Vec<_>>();
        (windows, serde_json::to_value(harness.state().ide.prefs().detached).unwrap())
    };
    let before = kept(&harness);
    assert_eq!(before.0.len(), 2);
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
    assert!(harness.state().ide.prefs().folded.is_empty(), "the right area is gone, not folded");
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"right\"}");
    assert_eq!(views(&harness, Area::Right), [Pane::Inspector]);
    assert_eq!(kept(&harness), before);
}

/// What the empty centre offers: a new function, in the field of `Project`, whose area unfolds; and the start page, a tab
/// that closes as another.
#[test]
fn the_empty_centre_leads_to_a_function() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.close_all {}");
    toggle(&mut harness, "project");
    assert!(grip(&harness, "Project").is_none());
    harness.get_by_label("New function…").click();
    steps(&mut harness, 4);
    assert!(grip(&harness, "Project").is_some(), "the field of the new function is in Project");
    harness.key_press(Key::Escape);
    steps(&mut harness, 3);
    harness.get_by_role_and_label(Role::Link, "Start page").click();
    steps(&mut harness, 4);
    assert!(has_tab(&harness, "Start") && !is_empty(&harness));
    click_role(&mut harness, "Close Start", Role::Button);
    assert!(is_empty(&harness) && !has_tab(&harness, "Start"));
    harness.get_by_label("Command palette…").click();
    steps(&mut harness, 3);
    palette_field(&harness);
}

/// The empty part of a strip of tabs moves nothing (the comment of #891): dropped over a detached window that floats in the
/// page, over another area or out of the window, every group stays.
#[test]
fn the_empty_part_of_a_strip_moves_nothing() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.detach {\"function\": \"helper\"}");
    let before = harness.state().ide.layout().clone();
    let window = before.floating[0].rect.center();
    let main = tab_centre(&harness, "main");
    let run = tab_centre(&harness, "Run");
    for from in [egui::pos2(main.x + 300.0, main.y), egui::pos2(run.x + 200.0, run.y)] {
        for to in [window, egui::pos2(120.0, 400.0), egui::pos2(1400.0, 300.0)] {
            drag_to(&mut harness, from, to);
            release_at(&mut harness, to);
            assert_eq!(harness.state().ide.layout(), &before, "from {from:?} to {to:?}");
        }
    }
    // By its tab, the function alone moves: out of the window.
    let out = egui::pos2(1400.0, 300.0);
    drag_to(&mut harness, main, out);
    release_at(&mut harness, out);
    assert_eq!(harness.state().ide.floating().len(), 2);
    assert!(is_empty(&harness));
}

/// The centre takes two groups of tabs, side by side or one above the other, and no third.
#[test]
fn the_centre_has_two_groups_at_most() {
    let other = HELPER.replace("helper", "other");
    let mut harness = harness(fake_with(&[("/p/other.lcf", other.as_str())]));
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    run_in_palette(&mut harness, "view.show_function {\"function\": \"other\"}");
    let in_centre = |harness: &Harness<'_, State>| {
        labcraft_ide::pane::groups(harness.state().ide.layout()).into_iter().filter(|(group, _)| group.iter().any(Pane::is_centre)).count()
    };
    let (main, bottom) = (tab_centre(&harness, "main"), tab_centre(&harness, "Problems"));
    // The right half of the body of the centre.
    let beside = egui::pos2(940.0, (main.y + bottom.y) / 2.0);
    let from = tab_centre(&harness, "other");
    drag_to(&mut harness, from, beside);
    shot(&mut harness, "areas-split");
    release_at(&mut harness, beside);
    assert_eq!(in_centre(&harness), 2);
    assert!(tab_centre(&harness, "other").x > tab_centre(&harness, "main").x + 200.0, "side by side");
    let from = tab_centre(&harness, "helper");
    for to in [beside, egui::pos2(beside.x, bottom.y - 40.0), egui::pos2(300.0, beside.y)] {
        drag_to(&mut harness, from, to);
        release_at(&mut harness, to);
        assert!(in_centre(&harness) <= 2, "{to:?}");
        sound(harness.state().ide.layout()).unwrap();
        run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    }
}

/// `Reset panels`, from areas changed in every way, gives the layout of ide.md 2, and keeps the tabs.
#[test]
fn reset_layout_gives_the_areas_back() {
    let mut harness = harness(fake());
    for command in [
        "view.show_function {\"function\": \"helper\"}",
        "view.move_panel {\"panel\": \"inspector\", \"area\": \"bottom\"}",
        "view.move_panel {\"panel\": \"project\", \"area\": \"right\"}",
        "view.toggle_panel {\"panel\": \"palette\"}",
        "view.toggle_panel {\"panel\": \"palette\"}",
        "view.show_function {\"function\": \"main\"}",
        "view.reset_layout {}",
    ] {
        run_in_palette(&mut harness, command);
    }
    let (now, default) = (zones(&harness), Zones::read(&Zones::default().layout()));
    assert_eq!((now.left, now.bottom, now.right), (default.left, default.bottom, default.right));
    assert!(harness.state().ide.prefs().folded.is_empty());
    assert_eq!(strip(&harness, &["main", "helper"]), ["main", "helper"]);
    assert_eq!(shown_tab(&harness), "main");
}

/// A layout kept by 0.8.0, its panels moved, split, floating and hidden, opens in the areas, no view lost and none twice.
#[test]
fn a_layout_of_0_8_opens_in_the_areas() {
    let mut saved = labcraft_ide::areas::to_save(&labcraft_ide::areas::default_workspace());
    // 0.8.0 had no panel to come (ide.md 6).
    let new = [Pane::Search, Pane::Build, Pane::Debug, Pane::Agent];
    for view in &new {
        saved.apply(Action::close(view.clone()), false, |_| Permissions::ALL).unwrap();
    }
    saved.forget_hidden(|view| new.contains(view));
    let rect = egui::Rect::from_min_size(egui::pos2(300.0, 200.0), egui::vec2(300.0, 300.0));
    for action in [
        Action::float(Pane::Palette, rect),
        Action::move_beside(Pane::Inspector, Pane::Project, DockPlacement::Split(DockSide::Bottom)),
        Action::close(Pane::Problems),
        Action::close(Pane::Run),
    ] {
        saved.apply(action, false, |_| Permissions::ALL).unwrap();
    }
    // As 0.8.0 wrote it: no `folded`.
    let text = json!({ "layout": saved, "fields_taken": true }).to_string();
    let mut harness = harness_with(fake(), serde_json::from_str(&text).unwrap());
    sound(harness.state().ide.layout()).unwrap();
    assert_eq!(views(&harness, Area::Left), [Pane::Project, Pane::Inspector, Pane::Palette, Pane::Search, Pane::Build]);
    assert_eq!(views(&harness, Area::Right), [Pane::Agent]);
    assert!(header(&harness, "Agent").is_none(), "the only view of an area that was empty: the area is folded");
    assert!(!has_tab(&harness, "Problems") && !has_tab(&harness, "Run"), "hidden in 0.8.0: the area is folded");
    shot(&mut harness, "areas-converted");
    toggle(&mut harness, "run");
    assert!(has_tab(&harness, "Problems") && has_tab(&harness, "Run"));
    assert_eq!(harness.state().ide.layout().panel_state(&Pane::Run), PanelState::Front);
}
