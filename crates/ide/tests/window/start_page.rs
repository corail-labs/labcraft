//! The start page (ide.md 10): the recent projects first, the examples by level under their one link, the actions.

use egui::accesskit::Role;
use kit_shell::start::Recent;
use labcraft_ide::catalog::{EXAMPLES, folders};

use super::*;

/// The start page alone, with no project open, as the desktop app gives it.
fn page(recent: Vec<Recent>) -> Harness<'static, State> {
    let mut harness = harness(fake());
    let state = harness.state_mut();
    state.closed = true;
    state.ide.set_connects_agents(true);
    state.start.examples = folders(false);
    state.start.recent = recent;
    steps(&mut harness, 4);
    harness
}

fn recent(name: &str, found: Option<bool>) -> Recent {
    Recent { name: name.to_owned(), path: format!("/benches/{name}"), found }
}

/// One link opens the examples whole; what they hold is text under it, by level, each with its sentence, which a click does
/// not open; the programs of the RFCs are a second link.
#[test]
fn one_link_opens_the_examples_and_lists_them_by_level() {
    let mut harness = page(Vec::new());
    for example in EXAMPLES {
        assert!(harness.query_by_role_and_label(Role::Link, example.name).is_none(), "{} is no link", example.name);
        assert!(harness.query_by_label(example.line).is_some(), "{} has its sentence", example.name);
        harness.get_by_label(example.name).click();
        steps(&mut harness, 2);
    }
    assert!(harness.state().outward.is_empty(), "{:?}", harness.state().outward);
    // Each level, once, above the examples that ide.md 10 puts in it.
    let top = |label: &str| harness.get_by_label(label).rect().top();
    let levels = [
        ("First steps", ["projectile"].as_slice()),
        ("One instrument", &["read_voltage", "check_voltage"]),
        ("A whole bench", &["two_benches", "soak_bench", "run_station"]),
        ("Real devices", &["first_bench"]),
    ];
    for (at, (level, names)) in levels.iter().enumerate() {
        let next = levels.get(at + 1).map_or(f32::INFINITY, |(next, _)| top(next));
        for name in *names {
            assert!(top(name) >= top(level) - 4.0 && top(name) < next - 4.0, "{name} is in {level}");
        }
    }
    shot(&mut harness, "start-first");
    harness.get_by_role_and_label(Role::Link, "The examples").click();
    steps(&mut harness, 2);
    harness.get_by_role_and_label(Role::Link, "The programs of the RFCs").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::OpenExample(0), Outward::OpenExample(1)]);
}

/// Scenario 10 of the acceptance of 0.9.0, point 3: with none, the page does not speak of recent projects.
#[test]
fn the_recent_projects_come_first_when_there_are_any() {
    let mut harness = page(Vec::new());
    assert!(harness.query_by_label("Recent").is_none());
    let found = Some(true);
    harness.state_mut().start.recent =
        vec![recent("supply_test", found), recent("old_bench", Some(false)), recent("relays", None), recent("a_bench_with_quite_a_long_name", found)];
    steps(&mut harness, 3);
    let top = |label: &str| harness.get_by_label(label).rect().top();
    assert!(top("Recent") < top("Examples") && top("supply_test") < top("Examples"));
    assert!(harness.query_by_label("not found").is_some());
    shot(&mut harness, "start-recent");
    // The one that is gone does not open; the last, on the second line, is still the fourth.
    for name in ["old_bench", "a_bench_with_quite_a_long_name", "relays"] {
        harness.get_by_label(name).click();
        steps(&mut harness, 2);
    }
    assert_eq!(harness.state().outward, [Outward::OpenRecent(3), Outward::OpenRecent(2)]);
}

#[test]
fn the_buttons_open_a_project_and_the_links_do_the_rest() {
    let mut harness = page(Vec::new());
    harness.get_by_role_and_label(Role::Button, "New project…").click();
    steps(&mut harness, 2);
    harness.get_by_role_and_label(Role::Button, "Open folder…").click();
    steps(&mut harness, 2);
    assert_eq!(harness.state().outward, [Outward::NewProject(None), Outward::OpenFolder(None)]);
    let top = |label: &str| harness.get_by_role_and_label(Role::Link, label).rect().top();
    assert!(top("Connect an AI agent…") < top("Settings…"));
    harness.get_by_role_and_label(Role::Link, "Settings…").click();
    steps(&mut harness, 4);
    shot(&mut harness, "start-settings");
}

/// Between the areas of a project, in a window 1,280 wide, the page has less than its width: its left was cut.
#[test]
fn nothing_is_cut_beside_the_areas_of_a_project() {
    let mut harness = harness(fake());
    harness.state_mut().start.examples = folders(false);
    harness.state_mut().start.recent = vec![recent("supply_test", Some(true)), recent("old_bench", Some(false))];
    run_in_palette(&mut harness, "ide.home {}");
    let project = harness.get_by_label("Shipped libraries").rect().right();
    let inspector = harness.query_all_by_label("Inspector").map(|node| node.rect().left()).fold(f32::INFINITY, f32::min);
    let names = EXAMPLES.iter().flat_map(|example| [example.name, example.line]);
    for label in names.chain(["New project…", "supply_test", "not found", "The programs of the RFCs"]) {
        let rect = harness.get_by_label(label).rect();
        assert!(rect.left() > project && rect.right() < inspector, "{label}: {rect:?}, between {project} and {inspector}");
    }
    shot(&mut harness, "start-beside");
}

/// The page of the web opens the examples in memory, and says so: it speaks of no copy (ide.md 12).
#[test]
fn on_the_web_the_page_speaks_of_no_copy() {
    let mut harness = page(Vec::new());
    assert!(harness.query_by_label_contains("copied into your documents").is_some());
    harness.state_mut().start.examples = folders(true);
    steps(&mut harness, 2);
    assert!(harness.query_by_label_contains("copied").is_none());
    assert!(harness.query_by_label_contains("in memory").is_some());
}
