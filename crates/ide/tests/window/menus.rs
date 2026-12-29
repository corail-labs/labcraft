//! The menus of the top bar and the rows of the command palette that show a panel, an area or a view (ide.md 1 to 3). What is
//! expected is written by hand from the tree of ide.md 2.

use egui::accesskit::Toggled;
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::areas::Area;

use super::*;

fn checked(harness: &Harness<'_, State>, label: &str) -> bool {
    menu_item(harness, label).unwrap_or_else(|| panic!("no row {label}")).accesskit_node().toggled() == Some(Toggled::True)
}

/// Clicks each title of `path`, from the bar down.
pub(super) fn open(harness: &mut Harness<'_, State>, path: &[&str]) {
    for label in path {
        let rect = menu_item(harness, label).unwrap_or_else(|| panic!("no row {label} in {path:?}")).rect();
        click_at(harness, egui::pos2(rect.min.x + 12.0, rect.center().y), Modifiers::NONE);
        steps(harness, 14);
    }
}

/// Each menu opens on the rows of ide.md 2, a submenu on its own.
#[test]
fn each_menu_opens_on_its_rows() {
    let themes: &[&str] = if std::env::var_os("LABCRAFT_IDE_SHOT").is_some() { &["light", "dark"] } else { &["light"] };
    let menus: [(&[&str], &[&str]); 12] = [
        (&["File"], &["New project…", "Open folder…", "Export the diagram…", "Start page", "Settings…"]),
        (&["Edit"], &["Undo", "Select", "Add a node…", "Start a wire", "Surround with", "Structure", "Format file"]),
        (&["Edit", "Select"], &["Select all"]),
        (&["Edit", "Surround with"], &["match…"]),
        (&["Edit", "Structure"], &["Add arm…", "Continue on error", "Parallel"]),
        (
            &["View"],
            &[
                "Command palette…",
                "Appearance",
                "Editor",
                "Canvas",
                "Project",
                "Palette",
                "Search",
                "Inspector",
                "Problems",
                "Build",
                "Debug",
                "Agent",
            ],
        ),
        (&["View", "Appearance"], &["Left area", "Bottom area", "Right area", "Dark theme", "Reset panels"]),
        (&["View", "Editor"], &["Diagram", "Text", "Block", "Panel", "Text beside the diagram", "Panel beside the diagram"]),
        (&["View", "Canvas"], &["Values on the wires", "Color wires by type"]),
        (&["Go"], &["Go to definition", "Find every use"]),
        (&["Run"], &["Abort", "Build"]),
        (&["Help"], &["Install and run an example", "Draw your first program", "Give it a panel and run it", "About LabCraft"]),
    ];
    for theme in themes {
        for (path, expected) in menus {
            let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
            steps(&mut harness, 4);
            open(&mut harness, path);
            shot(&mut harness, &format!("menu-{}-{theme}", path.join("-").to_lowercase().replace(' ', "-")));
            for label in expected {
                assert!(menu_item(&harness, label).is_some(), "{path:?}: no row {label}");
            }
        }
    }
}

/// The areas in `View`: checked when the area shows, and a row folds it.
#[test]
fn the_rows_of_the_areas_say_which_ones_show() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    open(&mut harness, &["View", "Appearance"]);
    assert!(["Left area", "Bottom area", "Right area"].iter().all(|area| checked(&harness, area)), "the three show");
    open(&mut harness, &["Right area"]);
    assert_eq!(folded(&harness), [Area::Right]);
    if menu_item(&harness, "Right area").is_none() {
        open(&mut harness, &["View", "Appearance"]);
    }
    assert!(!checked(&harness, "Right area") && checked(&harness, "Left area"));
}

/// An area with no view has nothing to show: its row is greyed, as its toggle.
#[test]
fn the_row_of_an_area_with_no_view_is_greyed() {
    let mut harness = harness(fake());
    agent_to_the_left(&mut harness);
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
    open(&mut harness, &["View", "Appearance"]);
    let greyed = |label: &str| menu_item(&harness, label).expect(label).accesskit_node().is_disabled();
    assert!(greyed("Right area") && !greyed("Left area"));
}

/// `Editor ▸` checks the view of the tab shown, alone or beside another.
#[test]
fn the_row_of_the_view_shown_is_checked() {
    let views = ["Diagram", "Text", "Block", "Panel", "Text beside the diagram", "Panel beside the diagram"];
    for (chosen, call) in [("Diagram", json!({ "view": "diagram" })), ("Text beside the diagram", json!({ "view": "text", "split": "diagram" }))] {
        let mut harness = harness(fake());
        let mut params = call.clone();
        params["function"] = json!("main");
        harness.state().host.send("view.set_view", params).take().unwrap().unwrap();
        steps(&mut harness, 6);
        open(&mut harness, &["View", "Editor"]);
        let now: Vec<&str> = views.into_iter().filter(|view| checked(&harness, view)).collect();
        assert_eq!(now, [chosen]);
    }
}

/// The command palette has a panel, an area and a view under its name, with nothing to type after it.
#[test]
fn the_palette_shows_a_panel_an_area_and_a_view_by_name() {
    let mut harness = harness(fake());
    steps(&mut harness, 4);
    run_in_palette(&mut harness, "Right area");
    assert_eq!(folded(&harness), [Area::Right]);
    run_in_palette(&mut harness, "Text beside the diagram");
    let sent = harness.state().host.sent.borrow().iter().rfind(|(id, _)| id == "view.set_view").map(|(_, params)| params.clone());
    let sent = sent.expect("the view is set");
    assert_eq!((&sent["view"], &sent["split"]), (&json!("text"), &json!("diagram")));
}
