//! The bars of icons, the header of a view, the toggles of the areas, their keys and the narrow window (ide.md 2; scenario 2
//! of `docs/acceptance-0.9.0.md`, items 1, 5, 6 and 8). What is expected is written by hand from ide.md 2: the icons in the
//! order of the views, which icon says that its view is shown, and what stays after a restart.

use std::collections::BTreeMap;

use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::Pane;
use labcraft_ide::areas::{Area, sound};

use super::*;

/// Where the bar of a side is.
fn bar(harness: &Harness<'_, State>, side: Area) -> egui::Rect {
    harness.get_by_label(if side == Area::Right { "Right bar" } else { "Left bar" }).rect()
}

/// The buttons of the two bars from top to bottom, "…" left out: the name of each, and whether it says that its view is shown.
pub(super) fn icons(harness: &Harness<'_, State>, side: Area) -> Vec<(String, bool)> {
    let bar = bar(harness, side);
    let mut found: Vec<(f32, String, bool)> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| bar.contains_rect(node.rect()))
        .map(|node| {
            let node_of = node.accesskit_node();
            (node.rect().top(), node_of.label().unwrap_or_default(), node_of.toggled() == Some(Toggled::True))
        })
        .filter(|(_, name, _)| !name.starts_with("Icons of the"))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, name, shown)| (name, shown)).collect()
}

/// What the bar of a side should have.
pub(super) fn listed(expected: &[(&str, bool)]) -> Vec<(String, bool)> {
    expected.iter().map(|(name, shown)| ((*name).to_owned(), *shown)).collect()
}

pub(super) fn icon(harness: &Harness<'_, State>, name: &str) -> egui::Pos2 {
    let bars = [bar(harness, Area::Left), bar(harness, Area::Right)];
    harness
        .query_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node().label().is_some_and(|label| label == name || label.starts_with(&format!("{name}, ")))
                && bars.iter().any(|bar| bar.contains_rect(node.rect()))
        })
        .unwrap_or_else(|| panic!("no icon {name}"))
        .rect()
        .center()
}

pub(super) fn click_icon(harness: &mut Harness<'_, State>, name: &str) {
    let at = icon(harness, name);
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 3);
}

pub(super) fn press(harness: &mut Harness<'_, State>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    steps(harness, 4);
}

fn drop_at(harness: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2) {
    drag_to(harness, from, to);
    release_at(harness, to);
    steps(harness, 3);
    sound(harness.state().ide.layout()).unwrap_or_else(|why| panic!("dropped at {to:?}: {why}"));
}

/// Two bars: the views of the left area at the top of the left one, those of the bottom area at its bottom, `Problems` the
/// lowest, those of the right area on the right one. An icon says whether its view is shown, and that of `Problems` how
/// many errors there are.
#[test]
fn each_view_has_its_icon_which_says_whether_it_is_shown() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        harness.set_size(egui::vec2(1400.0, 860.0));
        steps(&mut harness, 4);
        assert_eq!(
            icons(&harness, Area::Left),
            listed(&[("Project", true), ("Palette", false), ("Search", false), ("Build", false), ("Run", false), ("Problems, 1 error", true)])
        );
        assert_eq!(icons(&harness, Area::Right), listed(&[("Inspector", true), ("Agent", false)]));
        for bar in ["Left bar", "Right bar"] {
            assert!(harness.query_by_label(bar).is_some(), "{bar} is named");
        }
        shot(&mut harness, &format!("bars-{theme}"));
        // Every area folded: the bars stay, and no icon is on.
        for name in ["Project", "Problems", "Inspector"] {
            click_icon(&mut harness, name);
        }
        assert_eq!(folded(&harness), [Area::Left, Area::Bottom, Area::Right]);
        assert_eq!(
            icons(&harness, Area::Left),
            listed(&[("Project", false), ("Palette", false), ("Search", false), ("Build", false), ("Run", false), ("Problems, 1 error", false)])
        );
        shot(&mut harness, &format!("bars-folded-{theme}"));
    }
}

/// A click on the icon of a view behind another shows it; on the icon of the one shown, folds the area; again, shows it.
#[test]
fn an_icon_shows_its_view_or_folds_its_area() {
    let mut harness = harness(fake());
    assert!(header(&harness, "Project").is_some() && header(&harness, "Palette").is_none(), "one view at a time, under its name");
    click_icon(&mut harness, "Palette");
    assert!(header(&harness, "Palette").is_some() && header(&harness, "Project").is_none());
    click_icon(&mut harness, "Palette");
    assert_eq!(folded(&harness), [Area::Left]);
    assert!(header(&harness, "Palette").is_none());
    click_icon(&mut harness, "Project");
    assert!(folded(&harness).is_empty() && header(&harness, "Project").is_some());
}

/// The menu of the header of a view: `Move to` the two other areas, and `Fold`; the ⋮ and a right click open the same.
#[test]
fn the_header_of_a_view_moves_it_and_folds_its_area() {
    let mut harness = harness(fake());
    let at = header(&harness, "Inspector").expect("the header").rect().center();
    click_with(&mut harness, at, egui::PointerButton::Secondary, Modifiers::NONE);
    assert!(harness.query_by_label("Move to").is_some() && harness.query_by_label("Fold").is_some());
    press(&mut harness, Modifiers::NONE, Key::Escape);
    click_role(&mut harness, "Menu of Inspector", Role::Button);
    let submenu = harness.get_by_label("Move to").rect().center();
    click_at(&mut harness, submenu, Modifiers::NONE);
    steps(&mut harness, 3);
    shot(&mut harness, "bars-header-menu");
    let to = menu_row(&harness, "Bottom area").expect("the row");
    click_at(&mut harness, to, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(zones(&harness).area_of(&Pane::Inspector), Some(Area::Bottom));
    assert!(has_tab(&harness, "Inspector"), "the bottom area keeps its tabs");
    assert_eq!(icons(&harness, Area::Right), listed(&[("Agent", true)]), "its icon follows it, and the area shows the next view");
    assert_eq!(
        icons(&harness, Area::Left),
        listed(&[
            ("Project", true),
            ("Palette", false),
            ("Search", false),
            ("Build", false),
            ("Inspector", true),
            ("Run", false),
            ("Problems, 1 error", false)
        ])
    );
    click_role(&mut harness, "Menu of Project", Role::Button);
    let fold = harness.get_by_label("Fold").rect().center();
    click_at(&mut harness, fold, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!(folded(&harness), [Area::Left]);
}

/// A view dragged by its icon goes to an area, by its header or its tab to a bar, an area that has none included.
#[test]
fn a_view_is_dragged_by_its_icon_its_header_or_its_tab() {
    let mut harness = harness(fake());
    agent_to_the_left(&mut harness);
    let (icon_at, bottom) = (icon(&harness, "Palette"), egui::pos2(620.0, 690.0));
    drag_to(&mut harness, icon_at, bottom);
    shot(&mut harness, "bars-drag-icon");
    release_at(&mut harness, bottom);
    steps(&mut harness, 3);
    assert_eq!(zones(&harness).area_of(&Pane::Palette), Some(Area::Bottom), "the icon to the bottom area");
    // The header to the lower half of the left bar, which is the bottom area's.
    let from = header(&harness, "Inspector").expect("the header").rect().center();
    let lower = bar(&harness, Area::Left).center() + egui::vec2(0.0, 200.0);
    drop_at(&mut harness, from, lower);
    assert_eq!(zones(&harness).area_of(&Pane::Inspector), Some(Area::Bottom), "the header to the left bar");
    // A tab of the bottom area to the right bar, whose area is empty now.
    let from = tab_centre(&harness, "Run");
    let on_bar = bar(&harness, Area::Right).center();
    drag_to(&mut harness, from, on_bar);
    shot(&mut harness, "bars-drag-tab");
    release_at(&mut harness, on_bar);
    steps(&mut harness, 3);
    assert_eq!(zones(&harness).area_of(&Pane::Run), Some(Area::Right), "the tab to the right bar");
    // And an icon to the other bar.
    let from = icon(&harness, "Project");
    drop_at(&mut harness, from, on_bar);
    assert_eq!(zones(&harness).right.views, [Pane::Run, Pane::Project]);
    assert_eq!(zones(&harness).left.views, [Pane::Search, Pane::Build, Pane::Agent]);
    // Dropped where it is, or on the centre, a view stays.
    let before = zones(&harness);
    for to in [on_bar, egui::pos2(620.0, 300.0)] {
        let from = icon(&harness, "Run");
        drop_at(&mut harness, from, to);
        assert_eq!(zones(&harness), before, "{to:?}");
    }
}

/// An area that its last view left has its size again when one comes back, after a restart too.
#[test]
fn an_area_left_empty_keeps_its_size() {
    let mut harness = harness(fake());
    let divider = egui::pos2(header(&harness, "Inspector").expect("the header").rect().left() - 3.0, 420.0);
    drag(&mut harness, divider, divider - egui::vec2(80.0, 0.0), None);
    let wide = zones(&harness).right.size;
    assert!((wide - 360.0).abs() < 6.0, "280 and the 80 of the drag: {wide}");
    agent_to_the_left(&mut harness);
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
    let mut harness = restarted(&harness);
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"right\"}");
    assert_eq!(zones(&harness).right.size, wide);
    assert_eq!(harness.state().ide.prefs().empty_areas, BTreeMap::new(), "the layout has it now");
}

/// "…" takes an icon off its bar: the view has no tab either, until a command shows it, and as long as it does. `Reset the
/// bar` gives every icon back, and moves nothing.
#[test]
fn an_icon_off_its_bar_comes_back_while_its_view_is_shown() {
    let mut harness = harness(fake());
    let choose = |harness: &mut Harness<'_, State>, row: &str| {
        click_role(harness, "Icons of the left bar", Role::Button);
        shot(harness, "bars-choose");
        let role = if row == "Reset the bar" { Role::Button } else { Role::CheckBox };
        let at = harness.get_by_role_and_label(role, row).rect().center();
        click_at(harness, at, Modifiers::NONE);
        steps(harness, 3);
    };
    choose(&mut harness, "Run");
    let without = listed(&[("Project", true), ("Palette", false), ("Search", false), ("Build", false), ("Problems, 1 error", true)]);
    assert_eq!(icons(&harness, Area::Left), without);
    assert!(!has_tab(&harness, "Run") && has_tab(&harness, "Problems"));
    let mut harness = restarted(&harness);
    assert_eq!(icons(&harness, Area::Left), without, "kept after a restart");
    // Shown by a command: its icon and its tab are there as long as it is shown.
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\"}");
    assert!(has_tab(&harness, "Run"));
    assert_eq!(
        icons(&harness, Area::Left),
        listed(&[("Project", true), ("Palette", false), ("Search", false), ("Build", false), ("Run", true), ("Problems, 1 error", false)])
    );
    click_icon(&mut harness, "Problems");
    assert_eq!(icons(&harness, Area::Left), without);
    assert!(!has_tab(&harness, "Run"));
    // The icon of the one shown taken off: the area shows another that has its icon.
    run_in_palette(&mut harness, "view.toggle_icon {\"panel\": \"project\"}");
    assert!(header(&harness, "Palette").is_some());
    // The last one: its area folds.
    for panel in ["search", "build", "palette"] {
        assert!(folded(&harness).is_empty());
        run_in_palette(&mut harness, &format!("view.toggle_icon {{\"panel\": \"{panel}\"}}"));
    }
    assert_eq!(folded(&harness), [Area::Left]);
    assert_eq!(icons(&harness, Area::Left), listed(&[("Problems, 1 error", true)]));
    choose(&mut harness, "Reset the bar");
    assert_eq!(
        icons(&harness, Area::Left),
        listed(&[("Project", false), ("Palette", false), ("Search", false), ("Build", false), ("Run", false), ("Problems, 1 error", true)])
    );
    assert_eq!(folded(&harness), [Area::Left], "no area moves");
}

/// When the view that an area shows leaves it, the area shows another that has its icon, by a command as by a drag, or
/// folds when none has: a view whose icon is off never comes in front by itself.
#[test]
fn an_area_that_its_view_leaves_shows_one_that_has_its_icon() {
    let without_run = || {
        let mut harness = harness(fake());
        run_in_palette(&mut harness, "view.toggle_icon {\"panel\": \"run\"}");
        for panel in ["agent", "console", "debug"] {
            run_in_palette(&mut harness, &format!("view.move_panel {{\"panel\": \"{panel}\", \"area\": \"left\"}}"));
        }
        run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"bottom\"}");
        assert_eq!(zones(&harness).bottom.views, [Pane::Problems, Pane::Run, Pane::Inspector]);
        harness
    };
    // Back to an area with no group, then to one that has views.
    for area in ["right", "left"] {
        let mut harness = without_run();
        run_in_palette(&mut harness, &format!("view.move_panel {{\"panel\": \"inspector\", \"area\": \"{area}\"}}"));
        assert_eq!(zones(&harness).bottom.active, Some(Pane::Problems), "{area}");
        assert!(has_tab(&harness, "Problems") && !has_tab(&harness, "Run"), "{area}");
    }
    let mut harness = without_run();
    let from = tab_centre(&harness, "Inspector");
    let to = header(&harness, "Debug").expect("the header").rect().center() + egui::vec2(0.0, 200.0);
    drop_at(&mut harness, from, to);
    assert_eq!(zones(&harness).area_of(&Pane::Inspector), Some(Area::Left));
    assert_eq!(zones(&harness).bottom.active, Some(Pane::Problems), "by a drag of the dock");
    // Its last view with an icon leaves: the area folds.
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"problems\", \"area\": \"left\"}");
    assert_eq!(folded(&harness), [Area::Bottom]);
    sound(harness.state().ide.layout()).unwrap_or_else(|why| panic!("{why}"));
}

/// With no project the window has no area: the keys and the commands of the layout change nothing, and say what to do.
#[test]
fn with_no_project_the_layout_does_not_change() {
    let mut harness = harness(fake());
    // One icon off, which `view.reset_bar` would give back.
    run_in_palette(&mut harness, "view.toggle_icon {\"panel\": \"palette\"}");
    let before = harness.state().ide.prefs();
    harness.state_mut().closed = true;
    steps(&mut harness, 4);
    let (command, alt, shift) = (Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::ALT, Modifiers::COMMAND | Modifiers::SHIFT);
    let (area, panel) = ("view.toggle_area", "view.toggle_panel");
    for (modifiers, key, refused) in
        [(command, Key::B, area), (command, Key::J, area), (alt, Key::B, area), (shift, Key::E, panel), (shift, Key::M, panel)]
    {
        press(&mut harness, modifiers, key);
        // The status bar says the last refusal alone.
        let said = |command: &str| harness.query_all_by_label(&format!("{command}: open a project first")).count();
        let other = if refused == area { panel } else { area };
        assert_eq!((said(refused), said(other)), (1, 0), "{key:?}");
    }
    for row in ["view.toggle_icon {\"panel\": \"run\"}", "view.move_panel {\"panel\": \"run\", \"area\": \"left\"}", "view.reset_bar {}"] {
        run_in_palette(&mut harness, row);
    }
    let after = harness.state().ide.prefs();
    assert_eq!((after.folded, after.icons_off), (before.folded, before.icons_off));
    assert_eq!(after.layout.map(|kept| kept.layout().clone()), before.layout.map(|kept| kept.layout().clone()));
}

/// The three toggles of the top bar say whether their area is shown, and fold it or show it; that of an area with no view
/// is off, and its hover says why.
#[test]
fn the_toggles_of_the_top_bar_fold_the_areas() {
    let mut harness = harness(fake());
    let state = |harness: &Harness<'_, State>, name: &str| {
        let node = harness.query_all_by_label(name).find(|node| node.rect().top() < 40.0).unwrap_or_else(|| panic!("no toggle {name}"));
        let node = node.accesskit_node();
        (node.is_disabled(), node.toggled() == Some(Toggled::True))
    };
    for (name, area) in [("Left area", Area::Left), ("Bottom area", Area::Bottom), ("Right area", Area::Right)] {
        assert_eq!(state(&harness, name), (false, true));
        click_role(&mut harness, name, Role::Button);
        assert_eq!(folded(&harness), [area]);
        assert_eq!(state(&harness, name), (false, false));
        click_role(&mut harness, name, Role::Button);
        assert!(folded(&harness).is_empty());
    }
    agent_to_the_left(&mut harness);
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
    assert_eq!(state(&harness, "Right area"), (true, false));
    let at = harness.get_by_label("Right area").rect().center();
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    steps(&mut harness, 60);
    assert!(harness.query_by_label_contains("Right area: no view in it").is_some(), "the hover says why");
    // The command says so too, and changes nothing.
    let before = harness.state().ide.prefs();
    run_in_palette(&mut harness, "view.toggle_area {\"area\": \"right\"}");
    assert_eq!(harness.state().ide.prefs().folded, before.folded);
}

/// The keys of the areas fold and show them; those of `Project` and `Problems` show the view, and never fold.
#[test]
fn the_keys_of_the_areas_and_of_the_views() {
    let mut harness = harness(fake());
    let (command, alt, shift) = (Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::ALT, Modifiers::COMMAND | Modifiers::SHIFT);
    for (modifiers, key, area) in [(command, Key::B, Area::Left), (command, Key::J, Area::Bottom), (alt, Key::B, Area::Right)] {
        press(&mut harness, modifiers, key);
        assert_eq!(folded(&harness), [area], "{key:?}");
        press(&mut harness, modifiers, key);
        assert!(folded(&harness).is_empty(), "{key:?}");
    }
    click_icon(&mut harness, "Palette");
    click_icon(&mut harness, "Run");
    for _ in 0..2 {
        press(&mut harness, shift, Key::E);
        press(&mut harness, shift, Key::M);
        assert!(header(&harness, "Project").is_some(), "shown, and still there the second time");
        assert_eq!(harness.state().ide.layout().panel_state(&Pane::Problems), PanelState::Front);
        assert!(folded(&harness).is_empty());
    }
}

/// Under 1,000 points of width, the areas fold and the search of the top bar is an icon; an area called back takes the place
/// of the one before it; wide again, the areas shown before are there, whatever was called back.
#[test]
fn a_narrow_window_shows_one_area_at_a_time() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
        click_icon(&mut harness, "Inspector");
        let before = harness.state().ide.prefs();
        assert_eq!(folded(&harness), [Area::Right]);
        let search = |harness: &Harness<'_, State>| harness.get_by_label("Search or run a command").rect().width();
        assert!(search(&harness) > 140.0, "a field");
        harness.set_size(egui::vec2(900.0, 700.0));
        steps(&mut harness, 4);
        assert!(search(&harness) < 40.0, "an icon");
        assert_eq!(
            icons(&harness, Area::Left),
            listed(&[("Project", false), ("Palette", false), ("Search", false), ("Build", false), ("Run", false), ("Problems, 1 error", false)])
        );
        shot(&mut harness, &format!("bars-narrow-{theme}"));
        click_icon(&mut harness, "Project");
        assert!(header(&harness, "Project").is_some());
        shot(&mut harness, &format!("bars-narrow-called-{theme}"));
        click_icon(&mut harness, "Problems");
        assert!(has_tab(&harness, "Problems") && header(&harness, "Project").is_none(), "one at a time");
        click_icon(&mut harness, "Inspector");
        assert!(header(&harness, "Inspector").is_some() && !has_tab(&harness, "Problems"));
        // Nothing of it is kept: the settings have the areas of the wide window.
        assert_eq!(harness.state().ide.prefs().folded, before.folded);
        harness.set_size(egui::vec2(1280.0, 800.0));
        steps(&mut harness, 4);
        assert!(header(&harness, "Project").is_some() && has_tab(&harness, "Problems") && header(&harness, "Inspector").is_none());
        assert!(search(&harness) > 140.0);
    }
}

/// The frame that the app draws under Windows, whatever runs the test.
pub(super) fn windows_frame() -> craft_window::policy::Decision {
    use craft_host::target::{Backend, Os, Runtime};
    use craft_window::policy::{TitleBarPref, WindowKind, decide};
    let desktop = craft_window::desktop::Desktop::detect(Backend::default());
    decide(Os::Windows, Runtime::Native, Backend::default(), &desktop, WindowKind::Main, TitleBarPref::Integrated, None)
}

/// The top bar never covers itself, from the narrowest window to a wide one, with the buttons of the window that the app draws
/// under Windows and without: no button is on another, the search opens the command palette, and there is empty bar left to
/// move the window. What leaves first comes back last, and the search is a field as soon as it has room, for good. So it is with
/// the button of a newer version.
#[test]
fn the_top_bar_never_covers_itself() {
    for (frame, newer) in [(None, false), (None, true), (Some(windows_frame()), false), (Some(windows_frame()), true)] {
        let drawn_by_app = frame.is_some();
        let mut harness = harness_framed(fake(), Prefs::default(), frame);
        if newer {
            offer(&mut harness, "9.1.0");
        }
        assert_eq!(harness.query_by_label("Minimize").is_some(), drawn_by_app, "the buttons of the window");
        let mut before: Option<(usize, bool)> = None;
        for width in (640..=1500).step_by(20) {
            harness.set_size(egui::vec2(width as f32, 700.0));
            steps(&mut harness, 6);
            let mut shown: Vec<(egui::Rect, String)> = [Role::Button, Role::ComboBox, Role::MenuItem, Role::Label]
                .into_iter()
                .flat_map(|role| harness.query_all_by_role(role))
                .map(|node| (node.rect(), node.accesskit_node().label().or(node.accesskit_node().value()).unwrap_or_default()))
                .filter(|(rect, _)| rect.bottom() < 42.0 && rect.width() > 0.0)
                .collect();
            shown.sort_by(|a, b| a.0.left().total_cmp(&b.0.left()));
            for pair in shown.windows(2) {
                let [(left, a), (right, b)] = pair else { continue };
                let inside = left.contains_rect(*right);
                assert!(inside || left.right() <= right.left() + 1.0, "{width}: `{a}` {left:?} is under `{b}` {right:?}");
            }
            assert!(shown.last().is_some_and(|(rect, _)| rect.right() <= width as f32), "{width}: {shown:?}");
            let search = harness.get_by_label("Search or run a command").rect();
            let field = search.width() >= 140.0;
            assert!(field || search.width() < 40.0, "{width}: a field or an icon");
            // The wider window has the parts of the narrower one, and its field.
            let count = shown.len();
            if let Some((least, was_field)) = before {
                assert!(count >= least, "{width}: {least} before, {shown:?}");
                assert!(field || !was_field, "{width}: the field went away");
            }
            before = Some((count, field));
            click_at(&mut harness, search.center(), Modifiers::NONE);
            steps(&mut harness, 3);
            // It panics when the command palette is not open.
            assert!(palette_field(&harness).rect().is_positive(), "{width}");
            press(&mut harness, Modifiers::NONE, Key::Escape);
            if [640, 900, 1000].contains(&width) {
                shot(&mut harness, &format!("bars-top-{width}-{drawn_by_app}-{newer}"));
            }
        }
        assert_eq!(before.map(|(_, field)| field), Some(true), "a wide window has the field");
    }
}

/// The app found a newer release.
pub(super) fn offer(harness: &mut Harness<'_, State>, version: &str) {
    use labcraft_ide::updates::{Found, Release};
    let page = format!("https://github.com/corail-labs/labcraft/releases/tag/v{version}");
    harness.state_mut().ide.set_checks_updates(true);
    let release = Release { version: version.to_owned(), notes: String::new(), page, installs: false };
    harness.state_mut().ide.update_found(Found::Newer(release), false);
    steps(harness, 6);
}

/// What the button of a newer version says at a width of the window, `""` for its icon alone, and whether the search is a field.
fn offered(harness: &mut Harness<'_, State>, width: f32) -> (String, bool) {
    harness.set_size(egui::vec2(width, 700.0));
    steps(harness, 6);
    let button = harness.get_by_label("Update to 9.1.0").rect();
    assert!(button.left() > 0.0 && button.right() <= width, "{width}: {button:?}");
    let texts = harness.output().shapes.iter().filter_map(|found| match &found.shape {
        egui::Shape::Text(text) if button.contains(text.pos) => Some(text.galley.text().to_owned()),
        _ => None,
    });
    (texts.collect(), harness.get_by_label("Search or run a command").rect().width() >= 140.0)
}

/// The button of a newer version (ide.md 2, #1289) gets shorter as the window does and never leaves: its whole text beside the
/// field of the search, then `Update`, then its icon, whose hover says the whole text. It is a target of the keyboard. With no
/// newer version, skipped or put off, there is none.
#[test]
fn the_button_of_a_newer_version_gets_shorter_and_never_leaves() {
    use labcraft_ide::agents::{Connected, Policy};
    for theme in ["dark", "light"] {
        let mut harness = harness_framed(fake(), prefs_with("appearance.theme", json!(theme)), Some(windows_frame()));
        assert!(harness.query_by_label("Update to 9.1.0").is_none());
        offer(&mut harness, "9.1.0");
        for (width, text, field) in [
            (1500.0, "Update to 9.1.0", true),
            (1320.0, "Update to 9.1.0", true),
            (1280.0, "Update", true),
            (960.0, "Update", false),
            (640.0, "", false),
        ] {
            assert_eq!(offered(&mut harness, width), (text.to_owned(), field), "{width}");
            shot(&mut harness, &format!("update-{width}-{theme}"));
        }
        // From the widest to the narrowest and back, it only gets shorter, then longer.
        let widths: Vec<usize> = (640..=1500).step_by(20).map(|width| offered(&mut harness, width as f32).0.len()).collect();
        assert!(widths.is_sorted(), "{widths:?}");
        // The name of the project stays with an agent attached too. The font of the tests is wider than that of the app.
        let agent =
            Connected { id: 1, client: "claude".to_owned(), signed: "claude".to_owned(), project: "/p".to_owned(), policy: Some(Policy::Edits) };
        harness.state_mut().ide.set_agents(vec![agent]);
        assert!(offered(&mut harness, 1320.0).1, "the field, with an agent");
        shot(&mut harness, &format!("update-agent-{theme}"));
        harness.state_mut().ide.set_agents(Vec::new());
        let _ = offered(&mut harness, 640.0);
        harness.hover_at(harness.get_by_label("Update to 9.1.0").rect().center());
        steps(&mut harness, 60);
        assert!(harness.query_all_by_label("Update to 9.1.0").count() > 1, "the hover of the icon says the whole text");
        shot(&mut harness, &format!("update-hover-{theme}"));
        harness.get_by_label_contains("Settings").hover();
        steps(&mut harness, 60);
        harness.get_by_label("Update to 9.1.0").focus();
        steps(&mut harness, 2);
        press(&mut harness, Modifiers::NONE, Key::Enter);
        steps(&mut harness, 2);
        assert!(harness.query_by_label("LabCraft 9.1.0 is out").is_some(), "Enter opens the dialog");
        for (action, version) in [("Remind me later", "9.1.0"), ("Skip this version", "9.2.0")] {
            harness.get_by_label(action).click();
            steps(&mut harness, 4);
            assert!(harness.query_by_label_contains("Update to").is_none(), "{action}");
            if version == "9.1.0" {
                offer(&mut harness, "9.2.0");
                harness.get_by_label("Update to 9.2.0").click();
                steps(&mut harness, 2);
            }
        }
    }
}

/// What the segments say decides what fits, as it is now: a long text gone, the bar is the one it was before it. The version
/// leaves first, with or without an agent beside it, and the button of a newer one stays (ide.md 2).
#[test]
fn the_top_bar_follows_what_its_segments_say() {
    use labcraft_ide::agents::{Connected, Policy};
    let version = labcraft_ide::VERSION;
    for width in [712.0, 732.0, 990.0] {
        let mut harness = harness_framed(fake(), Prefs::default(), Some(windows_frame()));
        harness.set_size(egui::vec2(width, 700.0));
        steps(&mut harness, 6);
        let shown = |harness: &Harness<'_, State>| {
            let on_bar = harness.query_all_by_role(Role::Button).filter(|node| node.rect().bottom() < 42.0);
            on_bar.map(|node| (node.accesskit_node().label().unwrap_or_default(), node.rect().left() as i32)).collect::<Vec<_>>()
        };
        let before = shown(&harness);
        assert!(harness.query_by_label("No agent").is_some(), "{width}");
        let client = "an agent whose name is a long one".to_owned();
        let agent = Connected { id: 1, client: client.clone(), signed: client, project: "/p".to_owned(), policy: Some(Policy::Edits) };
        harness.state_mut().ide.set_agents(vec![agent]);
        steps(&mut harness, 6);
        assert_ne!(shown(&harness), before, "{width}");
        harness.state_mut().ide.set_agents(Vec::new());
        steps(&mut harness, 6);
        assert_eq!(shown(&harness), before, "{width}: the same bar once the agent is gone");
        if width == 990.0 {
            assert!(harness.query_by_label(version).is_none(), "the version left");
            offer(&mut harness, "9.1.0");
            assert!(harness.query_by_label("Update to 9.1.0").is_some(), "the button of a newer one is there");
            assert!(harness.query_by_label("Nothing to undo").is_some());
        }
    }
    // With no agent to show, the version is not the last to leave.
    let off = prefs_with(labcraft_engine::settings::AI_ENABLED, json!(false));
    let mut harness = harness_framed(fake(), off, Some(windows_frame()));
    assert!(harness.query_by_label(version).is_some());
    harness.set_size(egui::vec2(752.0, 700.0));
    steps(&mut harness, 6);
    assert!(harness.query_by_label(version).is_none(), "the version left");
    assert!(harness.query_by_label("Left area").is_some(), "the toggles did not");
}

/// Scenario 9 of `docs/acceptance-0.9.0.md`, item 6: where no function can have a window of the system, as on the web, the
/// button of the mode is greyed and says why, and the setting changes nothing.
#[test]
fn every_function_in_its_window_is_greyed_without_windows() {
    let mut harness = harness_with(fake(), prefs_with(labcraft_engine::settings::FUNCTIONS_IN_WINDOWS, json!(true)));
    let button = harness.query_all_by_label_contains("Every function in its window: not here").next().expect("the button says why");
    assert!(button.accesskit_node().is_disabled());
    run_in_palette(&mut harness, "view.show_function {\"function\": \"helper\"}");
    let view = harness.state().host.snapshot().view;
    assert_eq!((view.opened.len(), view.detached.len()), (2, 0));
}

/// ide.md 2 (#1167): the field in the middle of the top bar has the name of the folder of the project, and its hover adds the
/// whole path to what the field does; with no project open, both say what the field does alone.
#[test]
fn the_field_of_the_top_bar_names_the_folder_and_its_hover_gives_the_path() {
    const PATH: &str = "C:/work/benches/2026/power supplies/bench_check";
    const SEARCH: &str = "Search or run a command";
    // Read from the shapes: the field paints its text, and tells the readers of the screen what it does.
    let painted = |harness: &Harness<'_, State>, field: egui::Rect| -> Vec<String> {
        let texts = harness.output().shapes.iter().filter_map(|found| match &found.shape {
            egui::Shape::Text(text) if field.contains(text.pos) => Some(text.galley.text().to_owned()),
            _ => None,
        });
        texts.collect()
    };
    let mut harness = harness(Fake { folder: PATH, ..fake() });
    let field = with_role(&harness, SEARCH, Role::Button).expect("the field").rect();
    let texts = painted(&harness, field);
    assert!(texts.iter().any(|text| text == "bench_check"), "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("benches")), "{texts:?}");
    assert!(harness.query_by_label(PATH).is_none());
    harness.hover_at(field.center());
    steps(&mut harness, 60);
    assert!(harness.query_by_label(PATH).is_some(), "the hover gives the path");
    assert!(with_role(&harness, SEARCH, Role::Label).is_some(), "the hover says what the field does");
    shot(&mut harness, "folder-name");

    // The project closes: the pointer still rests on the field.
    harness.state_mut().closed = true;
    steps(&mut harness, 60);
    let field = with_role(&harness, SEARCH, Role::Button).expect("the field").rect();
    let texts = painted(&harness, field);
    assert!(texts.iter().any(|text| text == SEARCH) && !texts.iter().any(|text| text == "bench_check"), "{texts:?}");
    assert!(harness.query_by_label(PATH).is_none());
    assert!(with_role(&harness, SEARCH, Role::Label).is_some(), "the hover says what the field does");
}
