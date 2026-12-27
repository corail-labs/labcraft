//! The panels to come (ide.md 6; scenario 11 of `docs/acceptance-0.9.0.md`): each opens by its ways, says what it will do and
//! gives commands that work today; none promises a date; and `Agent` is nowhere with AI off. What is expected is written by
//! hand from ide.md 2 and 6.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_ide::Pane;
use labcraft_ide::agents::{Connected, Policy};
use labcraft_ide::areas::{Area, sound};

use super::bars::{click_icon, icons, listed, press};
use super::*;

/// Each panel to come: its name, a line of what it will do, and the number of its issue.
const PLANNED: [(&str, &str, u32); 4] = [
    ("Search", "Find every use of a function, a type or a panel element.", 1039),
    ("Build", "Make a program that starts without LabCraft.", 932),
    ("Debug", "Stop a run at a node, then go on step by step.", 933),
    ("Agent", "Talk with an AI agent here, in the window.", 788),
];

fn show(harness: &mut Harness<'_, State>, name: &str) {
    run_in_palette(harness, &format!("view.toggle_panel {{\"panel\": \"{}\", \"on\": true}}", name.to_lowercase()));
}

/// Whether the panel is in front, with its text.
fn shows(harness: &Harness<'_, State>, name: &str) -> bool {
    let (_, will, _) = PLANNED.iter().find(|(planned, ..)| *planned == name).expect("a panel to come");
    harness.query_by_label(will).is_some() && harness.query_all_by_label("Planned").count() > 0
}

fn button<'h>(harness: &'h Harness<'_, State>, name: &'h str) -> egui_kittest::Node<'h> {
    // Under the top bar, whose menus are shut.
    harness.query_all_by_role_and_label(Role::Button, name).find(|node| node.rect().top() > 60.0).unwrap_or_else(|| panic!("no button {name}"))
}

fn click(harness: &mut Harness<'_, State>, name: &str) {
    let at = button(harness, name).rect().center();
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 4);
}

/// Every text of the window, as the readers of the screen have it.
fn texts(harness: &Harness<'_, State>) -> Vec<String> {
    harness
        .query_all_by(|node| node.label().is_some() || node.value().is_some())
        .filter_map(|node| node.accesskit_node().label().or(node.accesskit_node().value()))
        .collect()
}

/// By `View`, by `Run`, by its icon and by its key; `Debug`, which has no icon at the bottom, by its tab.
#[test]
fn each_panel_to_come_opens_by_its_ways() {
    for (name, ..) in PLANNED {
        let mut harness = harness(fake());
        assert!(!shows(&harness, name), "{name}");
        menus::open(&mut harness, &["View", name]);
        assert!(shows(&harness, name), "{name}, by `View`");
        sound(harness.state().ide.layout()).unwrap();
    }
    let mut harness = harness(fake());
    menus::open(&mut harness, &["Run", "Build"]);
    assert!(shows(&harness, "Build"));
    menus::open(&mut harness, &["Run", "Build"]);
    assert!(shows(&harness, "Build"), "`Run` never folds it");
    for name in ["Search", "Build", "Agent"] {
        click_icon(&mut harness, "Project");
        click_icon(&mut harness, name);
        assert!(shows(&harness, name), "{name}, by its icon");
    }
    let tab = tab_centre(&harness, "Debug");
    click_at(&mut harness, tab, Modifiers::NONE);
    steps(&mut harness, 3);
    assert!(shows(&harness, "Debug"));
    click_icon(&mut harness, "Project");
    for _ in 0..2 {
        press(&mut harness, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
        assert!(shows(&harness, "Search"), "its key shows it, and never folds");
    }
}

/// What a panel says: the word Planned, what it will do, `Today`, a sketch said to be one, and its issue; no date, no milestone.
#[test]
fn a_panel_to_come_says_so_and_follows_its_issue() {
    for theme in ["light", "dark"] {
        for (name, _, issue) in PLANNED {
            let mut harness = harness_with(fake(), prefs_with("appearance.theme", json!(theme)));
            harness.set_size(egui::vec2(1400.0, 900.0));
            harness.state_mut().ide.set_connects_agents(true);
            show(&mut harness, name);
            assert!(shows(&harness, name));
            for text in ["What it will do:", "Today"] {
                assert!(harness.query_by_label(text).is_some(), "{name}: {text}");
            }
            assert!(harness.query_by_label_contains("A sketch, not the real panel: ").is_some(), "{name}");
            for text in texts(&harness) {
                let milestone = text
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word.len() == 2 && word.starts_with('M') && word.ends_with(|c: char| c.is_ascii_digit()));
                assert!(!milestone && !text.contains("Planned,"), "{name}: {text}");
            }
            shot(&mut harness, &format!("planned-{}-{theme}", name.to_lowercase()));
            harness.get_by_label("Follow it on GitHub").click();
            steps(&mut harness, 3);
            let link = labcraft_ide::Outward::OpenLink(format!("https://github.com/corail-labs/labcraft/issues/{issue}"));
            assert!(harness.state().outward.contains(&link), "{name}: {:?}", harness.state().outward);
        }
    }
}

/// The commands of `Today` run; greyed, a button does nothing and says why.
#[test]
fn the_buttons_of_today_run_their_commands() {
    let mut harness = harness(fake());
    show(&mut harness, "Search");
    assert!(button(&harness, "Go to definition").accesskit_node().is_disabled(), "nothing selected");
    let at = button(&harness, "Go to definition").rect().center();
    hover(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 60);
    assert!(harness.query_by_label_contains("select one call on the diagram").is_some(), "it says why");
    click(&mut harness, "Palette");
    assert!(header(&harness, "Palette").is_some());

    show(&mut harness, "Debug");
    let on = |harness: &Harness<'_, State>| button(harness, "Values on the wires").accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
    assert!(on(&harness), "on by default");
    click(&mut harness, "Values on the wires");
    assert!(!on(&harness));
    click(&mut harness, "Values of the last run");
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.iter().any(|(id, params)| id == "view.open_trace" && params["function"] == "main"), "{sent:?}");

    show(&mut harness, "Build");
    click(&mut harness, "Operator window");
    let sent = harness.state().host.sent.borrow().clone();
    assert!(sent.iter().any(|(id, params)| id == "view.operator_window" && params["function"] == "main"), "{sent:?}");
}

/// In the bottom area as it is by default, low, the buttons of `Debug` and its link show without scrolling.
#[test]
fn the_buttons_of_debug_show_in_a_low_area() {
    let mut harness = harness(fake());
    for width in [1100.0, 1280.0, 1400.0] {
        harness.set_size(egui::vec2(width, 800.0));
        steps(&mut harness, 4);
        show(&mut harness, "Debug");
        assert_eq!(zones(&harness).bottom.size, 180.0);
        let bottom = harness.get_by_label("No simulation").rect().top();
        for shown in ["Values on the wires", "Values of the last run", "Follow it on GitHub"] {
            assert!(harness.get_by_label(shown).rect().bottom() < bottom, "{shown}, {width} wide");
        }
    }
}

#[test]
fn a_call_selected_can_be_followed_from_search() {
    let host = fake_with(&[
        ("/p/main.lcf", "labcraft 1\n\nfn main() -> (y: f64) {\n    y = helper()\n}\n"),
        ("/p/helper.lcf", "labcraft 1\n\nfn helper() -> (y: f64) {\n    y = 1.0\n}\n"),
    ]);
    let mut harness = harness(host);
    let (call, _) = canvas_element(&harness, "y, helper");
    click_at(&mut harness, call, Modifiers::NONE);
    steps(&mut harness, 4);
    show(&mut harness, "Search");
    click(&mut harness, "Go to definition");
    steps(&mut harness, 4);
    assert_eq!(shown_tab(&harness), "helper");
}

/// With no function shown, what needs one is greyed.
#[test]
fn without_a_function_the_buttons_that_need_one_are_greyed() {
    let mut harness = harness(fake());
    run_in_palette(&mut harness, "view.close_all {}");
    for (panel, way) in [("Build", "Operator window"), ("Debug", "Values of the last run")] {
        show(&mut harness, panel);
        assert!(button(&harness, way).accesskit_node().is_disabled(), "{way}");
    }
}

/// `Agent` (ide.md 8): it connects an agent on the desktop, says where to do it on the web, and who works on the project.
#[test]
fn agent_says_what_the_window_can_do() {
    let mut harness = harness(fake());
    show(&mut harness, "Agent");
    assert!(harness.query_by_label("Connect an AI agent…").is_none(), "a window that connects none, as on the web");
    assert!(harness.query_by_label_contains("connect it from the LabCraft app of your computer").is_some());
    harness.state_mut().ide.set_connects_agents(true);
    steps(&mut harness, 4);
    assert!(harness.query_by_label_contains("can already read and edit this project").is_some());
    let agent = Connected { id: 1, client: "claude".to_owned(), signed: "claude".to_owned(), project: "/p".to_owned(), policy: Some(Policy::Edits) };
    harness.state_mut().ide.set_agents(vec![agent]);
    steps(&mut harness, 4);
    assert!(shows(&harness, "Agent"), "it is planned still");
    assert!(harness.query_by_label_contains("claude is connected").is_some());
    shot(&mut harness, "planned-agent-connected");
    click(&mut harness, "Agents connected…");
    assert!(harness.query_by_label("Disconnect").is_some(), "the menu of the pill");
    shot(&mut harness, "planned-agent-menu");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    click(&mut harness, "Connect an AI agent…");
    assert!(harness.query_by_label_contains("The MCP clients of this computer get the server").is_some());
}

/// With AI off, `Agent` has no icon, no header, no entry in a menu nor in the command palette, and its command says why; the
/// area that showed it shows another view. AI on again, it has its place.
#[test]
fn agent_is_nowhere_with_ai_off() {
    let off = || prefs_with(labcraft_engine::settings::AI_ENABLED, json!(false));
    let mut shown = harness(fake());
    show(&mut shown, "Agent");
    let layout = shown.state().ide.prefs().layout;
    for prefs in [off(), Prefs { layout, ..off() }] {
        let mut harness = harness_with(fake(), prefs);
        assert_eq!(icons(&harness, Area::Right), listed(&[("Inspector", true)]));
        assert!(header(&harness, "Inspector").is_some() && !shows(&harness, "Agent"));
        menus::open(&mut harness, &["View"]);
        assert!(menu_item(&harness, "Build").is_some() && harness.query_all_by_label("Agent").count() == 0);
        press(&mut harness, Modifiers::NONE, Key::Escape);
        press(&mut harness, Modifiers::NONE, Key::Escape);
        for command in [
            "view.toggle_panel {\"panel\": \"agent\"}",
            "view.move_panel {\"panel\": \"agent\", \"area\": \"left\"}",
            "view.toggle_icon {\"panel\": \"agent\"}",
        ] {
            run_in_palette(&mut harness, command);
            assert!(harness.query_by_label("Agent: AI is off in Settings").is_some(), "{command}");
            assert!(!shows(&harness, "Agent"));
        }
        // Alone in its area, it leaves nothing to show.
        run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"left\"}");
        assert_eq!(icons(&harness, Area::Right), []);
        assert!(!shows(&harness, "Agent"));
        sound(harness.state().ide.layout()).unwrap();
        run_in_palette(&mut harness, "view.move_panel {\"panel\": \"inspector\", \"area\": \"right\"}");
        assert!(header(&harness, "Inspector").is_some());
        run_in_palette(&mut harness, "settings.set {\"key\": \"ai.enabled\", \"value\": true}");
        steps(&mut harness, 4);
        assert!(icons(&harness, Area::Right).iter().any(|(name, _)| name == "Agent"));
    }
}

/// `Debug` has its tab at the bottom and no icon; to the left, an icon, which "…" may take off; back, its tab again.
#[test]
fn debug_has_an_icon_out_of_the_bottom_area_only() {
    let mut harness = harness(fake());
    let has_icon = |harness: &Harness<'_, State>| icons(harness, Area::Left).iter().any(|(name, _)| name == "Debug");
    assert!(has_tab(&harness, "Debug") && !has_icon(&harness));
    run_in_palette(&mut harness, "view.toggle_icon {\"panel\": \"debug\"}");
    assert!(has_tab(&harness, "Debug"));
    assert!(harness.query_by_label_contains("Debug: it has no icon at the bottom").is_some());
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"debug\", \"area\": \"left\"}");
    assert!(has_icon(&harness) && header(&harness, "Debug").is_some() && shows(&harness, "Debug"));
    run_in_palette(&mut harness, "view.toggle_icon {\"panel\": \"debug\"}");
    assert!(!has_icon(&harness));
    run_in_palette(&mut harness, "view.move_panel {\"panel\": \"debug\", \"area\": \"bottom\"}");
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"run\"}");
    assert!(has_tab(&harness, "Debug") && !has_icon(&harness), "its tab is there behind `Run`");
    assert!(harness.state().ide.prefs().icons_off.is_empty());
}

/// `Reset panels` puts the four back, and a window under 1,000 points wide shows each.
#[test]
fn the_panels_to_come_reset_and_show_in_a_narrow_window() {
    let mut harness = harness(fake());
    for panel in ["search", "agent", "debug"] {
        run_in_palette(
            &mut harness,
            &format!("view.move_panel {{\"panel\": \"{panel}\", \"area\": \"{}\"}}", if panel == "search" { "right" } else { "left" }),
        );
    }
    run_in_palette(&mut harness, "view.reset_layout {}");
    assert_eq!(zones(&harness).left.views, [Pane::Project, Pane::Palette, Pane::Search, Pane::Build]);
    assert_eq!(zones(&harness).bottom.views, [Pane::Problems, Pane::Run, Pane::Debug]);
    assert_eq!(zones(&harness).right.views, [Pane::Inspector, Pane::Agent]);
    harness.set_size(egui::vec2(900.0, 700.0));
    steps(&mut harness, 4);
    for (name, ..) in PLANNED {
        show(&mut harness, name);
        assert!(shows(&harness, name), "{name}");
        shot(&mut harness, &format!("planned-{}-narrow", name.to_lowercase()));
    }
}
