//! The dialog `Settings` (ide.md 2): the keyboard, what a reader of the screen hears, and its room.

use super::project_lines::press;
use super::*;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT as _;

/// `Settings`, opened by its command in a window of `size` points, `scale` pixels each.
fn opened_in(size: [f32; 2], scale: f32, prefs: Prefs) -> Harness<'static, State> {
    WINDOW.set((size, scale));
    let mut harness = harness_with(fake(), prefs);
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 6);
    assert!(is_open(&harness), "open");
    harness
}

fn opened() -> Harness<'static, State> {
    opened_in([1280.0, 800.0], 1.0, Prefs::default())
}

fn is_open(harness: &Harness<'_, State>) -> bool {
    harness.query_by_role_and_label(Role::Label, "Block fill").is_some()
}

/// The role and the name of what has the keyboard.
fn focused(harness: &Harness<'_, State>) -> Option<(Role, String)> {
    let node = harness.root().children_recursive().find(|node| node.accesskit_node().is_focused())?;
    let node = node.accesskit_node();
    Some((node.role(), node.label().unwrap_or_default()))
}

/// Tab, until what has the keyboard is of `role` and named `name`: how many times.
fn tab_to(harness: &mut Harness<'_, State>, role: Role, name: &str) -> usize {
    for tabs in 0..100 {
        if focused(harness).is_some_and(|(its_role, its_name)| its_role == role && its_name == name) {
            return tabs;
        }
        harness.key_press(Key::Tab);
        steps(harness, 2);
    }
    panic!("Tab never comes to {role:?} {name}");
}

/// What the settings of the user hold for `key`.
fn user(harness: &Harness<'_, State>, key: &str) -> Option<Value> {
    harness.state().ide.prefs().settings.get(key).cloned()
}

/// What is typed as the dialog opens goes in the search, and Enter leaves the keyboard there.
#[test]
fn the_search_has_the_keyboard_as_the_dialog_opens_and_after_enter() {
    let search = Some((Role::TextInput, "Search settings".to_owned()));
    let mut harness = opened();
    assert_eq!(focused(&harness), search);
    for text in ["mot", "ion"] {
        harness.input_mut().events.push(egui::Event::Text(text.to_owned()));
        steps(&mut harness, 4);
        press(&mut harness, Key::Enter);
        assert_eq!(focused(&harness), search, "after Enter");
    }
    assert!(harness.query_by_role_and_label(Role::CheckBox, "Reduced motion").is_some(), "holds `motion`");
    assert!(!is_open(&harness), "a row that does not hold it is gone");
}

/// Tab stops once on each control: the seven groups of the rail, then the keys of commands.md 9.7 that `User` can change. That is
/// 8 of `Appearance` and a colour for each library, 9 of `View`, 12 of `Editor`, 2 of `Run`, 1 of `AI` and 1 of `Updates`; then `Close`.
#[test]
fn tab_stops_once_on_each_control_from_the_search_to_close() {
    let mut harness = opened();
    let libraries =
        harness.query_all_by_role(Role::ColorWell).filter(|node| node.accesskit_node().label().is_some_and(|name| name.ends_with(": color"))).count();
    assert!(libraries > 0, "CONTROL: the project calls libraries");
    assert_eq!(tab_to(&mut harness, Role::Button, "Close"), 7 + 8 + libraries + 9 + 12 + 2 + 1 + 1 + 1);
}

/// What gets the keyboard is brought into view.
#[test]
fn a_control_that_gets_the_keyboard_is_in_view() {
    let mut harness = opened();
    tab_to(&mut harness, Role::CheckBox, "Check for updates");
    steps(&mut harness, 40);
    let close = harness.get_by_role_and_label(Role::Button, "Close").rect().top();
    let field = harness.get_by_role_and_label(Role::TextInput, "Search settings").rect().bottom();
    let at = harness.get_by_role_and_label(Role::CheckBox, "Check for updates").rect();
    assert!(field <= at.top() && at.bottom() <= close, "{at:?} between {field} and {close}");
}

/// An arrow goes to the next name of a choice and writes it, around the ends; Tab then leaves the choice.
#[test]
fn an_arrow_takes_the_next_name_of_a_choice() {
    let mut harness = opened();
    tab_to(&mut harness, Role::RadioButton, "Studio");
    for (key, name, written) in [
        (Key::ArrowRight, "Lab", "lab"),
        (Key::ArrowDown, "LabCraft", "labcraft"),
        (Key::ArrowRight, "Studio", "studio"),
        (Key::ArrowLeft, "LabCraft", "labcraft"),
        (Key::ArrowUp, "Lab", "lab"),
    ] {
        press(&mut harness, key);
        assert_eq!(focused(&harness), Some((Role::RadioButton, name.to_owned())), "{key:?}");
        assert_eq!(user(&harness, "appearance.look"), Some(json!(written)), "{key:?}");
    }
    // Its `Reset`, which it has since the user holds it, then the next row.
    press(&mut harness, Key::Tab);
    assert_eq!(focused(&harness), Some((Role::Button, "Reset: Look".to_owned())));
    press(&mut harness, Key::Tab);
    assert_eq!(focused(&harness), Some((Role::RadioButton, "Auto".to_owned())), "`Language`");
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    steps(&mut harness, 4);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    steps(&mut harness, 4);
    assert_eq!(focused(&harness), Some((Role::RadioButton, "Lab".to_owned())), "back on the name in force");
}

/// `Reset` pressed by its key goes, and the keyboard is on the control of its row: a checkbox, the name of a choice that is then in
/// force, or the colour of a library.
#[test]
fn the_keyboard_stays_on_the_row_after_a_reset() {
    let rows = [
        ("view.preview_tabs", json!(false), "Preview tabs", (Role::CheckBox, "Preview tabs")),
        ("appearance.look", json!("lab"), "Look", (Role::RadioButton, "Studio")),
        ("appearance.library_colors", json!({ "core": "#2563EB" }), "core", (Role::ColorWell, "core: color")),
    ];
    for (key, value, title, (role, name)) in rows {
        let mut harness = opened_in([1280.0, 800.0], 1.0, prefs_with(key, value));
        tab_to(&mut harness, Role::Button, &format!("Reset: {title}"));
        press(&mut harness, Key::Space);
        assert_eq!(user(&harness, key), None, "{title}: taken out");
        assert_eq!(focused(&harness), Some((role, name.to_owned())), "{title}");
    }
}

/// A name taken by its key in the list of a combo box closes the list, and so does Escape: the keyboard is on the box again, and
/// Escape then closes the dialog.
#[test]
fn a_list_closes_by_its_keys_and_gives_the_keyboard_back_to_its_box() {
    let on_box = Some((Role::ComboBox, "Operator window".to_owned()));
    let open = |harness: &Harness<'_, State>| harness.query_by_role_and_label(Role::Button, "helper").is_some();
    for key in [Key::Enter, Key::Space, Key::Escape] {
        let mut harness = opened();
        harness.get_by_role_and_label(Role::Tab, "Project").click();
        steps(&mut harness, 4);
        tab_to(&mut harness, Role::ComboBox, "Operator window");
        press(&mut harness, Key::Enter);
        assert!(open(&harness), "CONTROL: the list is open");
        tab_to(&mut harness, Role::Button, "helper");
        press(&mut harness, key);
        assert!(!open(&harness), "{key:?} closes the list");
        assert_eq!(focused(&harness), on_box, "{key:?}");
        let written = harness.state().host.memory.get("/p/.labcraft/config.toml").map(|bytes| String::from_utf8(bytes).unwrap());
        let chosen = (key != Key::Escape).then(|| "[panel]\noperator_window = \"helper\"\n".to_owned());
        assert_eq!(written, chosen, "{key:?}");
        assert!(is_open(&harness));
        press(&mut harness, Key::Escape);
        assert!(!is_open(&harness), "{key:?}, then Escape");
    }
}

/// Escape closes the dialog at once from each kind of control.
#[test]
fn escape_closes_the_dialog_from_each_kind_of_control() {
    for (role, name) in [
        (Role::TextInput, "Search settings"),
        (Role::Tab, "User"),
        (Role::Button, "View"),
        (Role::RadioButton, "Light"),
        (Role::CheckBox, "Reduced motion"),
        (Role::ColorWell, "Channel color"),
        (Role::Button, "Close"),
    ] {
        let mut harness = opened();
        tab_to(&mut harness, role, name);
        press(&mut harness, Key::Escape);
        assert!(!is_open(&harness), "from {role:?} {name}");
    }
}

/// The canvas has the keyboard again once the dialog is closed, by Escape, by a click on `Close` or on the cross or by the key of either,
/// also when the dialog was asked for twice: Ctrl+A selects every node.
#[test]
fn the_canvas_has_the_keyboard_again_once_the_dialog_is_closed() {
    for way in ["Escape", "Escape, asked for twice", "a click", "Enter", "a click on the cross", "Enter on the cross"] {
        let mut harness = harness(fake());
        steps(&mut harness, 4);
        let (on_a, _) = canvas_element(&harness, "a, core.mul");
        click_at(&mut harness, on_a, Modifiers::NONE);
        harness.state_mut().ide.ask("ide.settings");
        steps(&mut harness, 6);
        if way.ends_with("twice") {
            harness.state_mut().ide.ask("ide.settings");
            steps(&mut harness, 6);
        }
        match way {
            "a click" => {
                harness.get_by_role_and_label(Role::Button, "Close").click();
                steps(&mut harness, 4);
            }
            "a click on the cross" => {
                harness.get_by_role_and_label(Role::Button, "Close (Esc)").click();
                steps(&mut harness, 4);
            }
            "Enter on the cross" => {
                tab_to(&mut harness, Role::Button, "Close (Esc)");
                press(&mut harness, Key::Enter);
            }
            "Enter" => {
                tab_to(&mut harness, Role::Button, "Close");
                press(&mut harness, Key::Enter);
            }
            _ => press(&mut harness, Key::Escape),
        }
        assert!(!is_open(&harness));
        assert_eq!(selection(&harness).nodes.len(), 1, "CONTROL: one node is selected");
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 3);
        assert!(selection(&harness).nodes.len() > 1, "by {way}");
    }
}

/// A choice is a group of radio buttons that has the name of its setting, and each control has a name of its own.
#[test]
fn a_reader_of_the_screen_hears_what_each_control_is_and_sets() {
    let harness = opened();
    harness.get_by_role_and_label(Role::Dialog, "Settings");
    let look = harness.get_by_role_and_label(Role::RadioGroup, "Look");
    let names: Vec<_> = look
        .query_all_by_role(Role::RadioButton)
        .map(|node| (node.accesskit_node().label().unwrap_or_default(), node.accesskit_node().toggled()))
        .collect();
    let off = Some(Toggled::False);
    assert_eq!(names, [("Studio".to_owned(), Some(Toggled::True)), ("Lab".to_owned(), off), ("LabCraft".to_owned(), off)]);
    let motion = harness.get_by_role_and_label(Role::CheckBox, "Reduced motion");
    assert_eq!(motion.accesskit_node().toggled(), off);
    harness.get_by_role_and_label(Role::ColorWell, "Channel color");
    harness.get_by_role_and_label(Role::ColorWell, "core: color");
    let nameless: Vec<_> = harness
        .query_all_by(|node| matches!(node.role(), Role::ColorWell | Role::RadioGroup | Role::RadioButton | Role::CheckBox | Role::Tab))
        .filter(|node| node.accesskit_node().label().is_none_or(|name| name.is_empty() || name == "Color"))
        .map(|node| node.accesskit_node().role())
        .collect();
    assert!(nameless.is_empty(), "{nameless:?}");
}

/// The dialog is as wide in `User`, in `Project` and with a search, and all that it holds is within its edges: in a window of
/// 1,280 x 720 and in the smallest one, in both themes and at 200 %.
#[test]
fn the_dialog_keeps_its_width_and_holds_its_controls() {
    // 720 of content, or what a window of 640 leaves: 16 of margin at each side of the dialog, and 16 around it.
    for (size, content) in [([1280.0, 720.0], 720.0), ([640.0, 400.0], 592.0)] {
        for (theme, scale) in [("light", 1.0), ("dark", 1.0), ("light", 2.0)] {
            let mut harness = opened_in(size, scale, prefs_with("appearance.theme", json!(theme)));
            for state in ["User", "Project", "a search"] {
                match state {
                    "Project" => harness.get_by_role_and_label(Role::Tab, "Project").click(),
                    "a search" => {
                        let field = harness.get_by_role_and_label(Role::TextInput, "Search settings");
                        field.focus();
                        field.type_text("wire");
                    }
                    _ => {}
                }
                steps(&mut harness, 6);
                let case = format!("{size:?}, {theme}, {scale}, {state}");
                let dialog = harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique("ide-settings"))).unwrap();
                // The edge of the frame is drawn too.
                assert!((dialog.width() - content - 32.0).abs() <= 2.0, "{case}: {} wide", dialog.width());
                assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into()).contains_rect(dialog), "{case}: {dialog:?} in its window");
                for (role, name) in [(Role::TextInput, "Search settings"), (Role::Button, "Close"), (Role::Button, "Close (Esc)")] {
                    let rect = harness.get_by_role_and_label(role, name).rect();
                    assert!(dialog.contains_rect(rect), "{case}: {name} at {rect:?} in {dialog:?}");
                }
                for node in harness.query_all_by(|node| matches!(node.role(), Role::RadioButton | Role::CheckBox | Role::ColorWell)) {
                    let across = node.rect().x_range();
                    assert!(
                        dialog.x_range().contains(across.min) && dialog.x_range().contains(across.max),
                        "{case}: {:?}",
                        node.accesskit_node().label()
                    );
                }
            }
        }
    }
}

/// A drag of the line of the title moves the dialog as far as the edges of the window, and the dialog comes back with the pointer; it
/// opens at the centre again.
#[test]
fn a_drag_of_the_title_moves_the_dialog_within_its_window() {
    let at = |harness: &Harness<'_, State>| harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique("ide-settings"))).unwrap();
    let mut harness = opened_in([1280.0, 720.0], 1.0, prefs_with("appearance.theme", json!("light")));
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let centre = at(&harness);
    assert!((centre.center() - window.center()).length() <= 1.0, "{centre:?}");
    let cross = harness.get_by_role_and_label(Role::Button, "Close (Esc)").rect();
    let (above, beside) = (cross.top() - centre.top(), centre.right() - cross.right());
    assert!((above - 8.0).abs() <= 1.5 && (beside - 8.0).abs() <= 1.5, "the cross is {above} from the top and {beside} from the right");
    // On its words, then on the empty part of the line.
    for x in [30.0, 400.0] {
        let before = at(&harness);
        let from = before.min + egui::vec2(x, 28.0);
        harness.drag_at(from);
        steps(&mut harness, 2);
        for by in [egui::vec2(20.0, 10.0), egui::vec2(60.0, 30.0)] {
            harness.hover_at(from + by);
            steps(&mut harness, 3);
            let moved = at(&harness).min - before.min;
            assert!((moved - by).length() <= 1.0, "from {x}, by {by:?}: {moved:?}");
        }
        harness.hover_at(from + egui::vec2(-2000.0, -2000.0));
        steps(&mut harness, 3);
        let corner = at(&harness);
        assert!(corner.min.to_vec2().length() <= 1.0, "{corner:?} at the corner");
        harness.hover_at(from);
        steps(&mut harness, 3);
        assert!((at(&harness).min - before.min).length() <= 1.0, "back with the pointer");
        harness.hover_at(from + egui::vec2(2000.0, 2000.0));
        steps(&mut harness, 3);
        harness.drop_at(from + egui::vec2(2000.0, 2000.0));
        steps(&mut harness, 3);
        let corner = at(&harness);
        assert!((corner.max - window.max).length() <= 1.0, "{corner:?} at the other corner");
        assert!(is_open(&harness), "dropped out of the dialog");
        press(&mut harness, Key::Escape);
        harness.state_mut().ide.ask("ide.settings");
        steps(&mut harness, 6);
        assert!((at(&harness).min - centre.min).length() <= 1.0, "opens at the centre again");
    }
}

/// `Close` is at the right end, 16 from the edge, also in a window as narrow as the column of the project.
#[test]
fn close_is_at_the_right_end_in_a_wide_window_and_in_a_column() {
    for size in [[1280.0, 720.0], [340.0, 800.0], [280.0, 800.0]] {
        let harness = opened_in(size, 1.0, prefs_with("appearance.theme", json!("light")));
        let dialog = harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique("ide-settings"))).unwrap();
        let close = harness.get_by_role_and_label(Role::Button, "Close").rect();
        assert!((dialog.right() - close.right() - 16.0).abs() <= 1.5, "{size:?}: {close:?} in {dialog:?}");
    }
}

/// The folder of a policy kept is cut before the policy and `Remove`, however long it is.
#[test]
fn a_long_folder_ends_before_the_policy_of_its_agent() {
    let folder = format!("/benches/{}", "a_folder_with_a_long_name/".repeat(12));
    let mut harness = opened_in([1280.0, 720.0], 1.0, prefs_with("ai.policies", json!({ "claude": { &folder: "edits" } })));
    let field = harness.get_by_role_and_label(Role::TextInput, "Search settings");
    field.type_text("policies");
    steps(&mut harness, 6);
    let label = |says: &str| {
        let nodes = harness.query_all_by_role(Role::Label);
        let said =
            nodes.filter(|node| node.accesskit_node().value().is_some_and(|text| text == says || text.contains("a_folder") && says == "a_folder"));
        let found: Vec<_> = said.map(|node| node.rect()).collect();
        assert_eq!(found.len(), 1, "{says}");
        found[0]
    };
    let (folder, policy) = (label("a_folder"), label("Edits"));
    let mut buttons = harness.query_all_by_role(Role::Button);
    let remove = buttons.find(|node| node.accesskit_node().label().is_some_and(|name| name.starts_with("Remove: "))).unwrap().rect();
    assert!(folder.right() <= policy.left() && policy.right() <= remove.left(), "{folder:?}, {policy:?}, {remove:?}");
}

const CONFIG: &str = "/p/.labcraft/config.toml";
/// A file of the project that holds one key.
const ONE: &str = "[editor]\ndrag_pans = true\n";

/// `Settings` open with five keys in `User`, two of which are what an agent was allowed, and `project` as the file of `Project`.
fn opened_with_both_stores(project: &str) -> Harness<'static, State> {
    WINDOW.set(([1280.0, 800.0], 1.0));
    let mut prefs = Prefs::default();
    for (key, value) in [
        ("appearance.look", json!("lab")),
        ("view.preview_tabs", json!(false)),
        ("appearance.library_colors", json!({ "core": "#2563EB" })),
        ("ai.policies", json!({ "claude": { "/p": "edits" } })),
        ("ai.projects", json!({ "claude": { "/elsewhere": "/p" } })),
    ] {
        prefs.settings.insert(key.to_owned(), value);
    }
    let mut harness = harness_with(fake_with(&[(CONFIG, project)]), prefs);
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 6);
    assert!(is_open(&harness), "open");
    harness
}

fn click(harness: &mut Harness<'_, State>, role: Role, name: &str) {
    harness.get_by_role_and_label(role, name).click();
    steps(harness, 6);
}

/// The keys that `User` holds, in the window and in its session, by name.
fn held_by_user(harness: &Harness<'_, State>) -> Vec<String> {
    let mut window: Vec<String> = harness.state().ide.prefs().settings.keys().cloned().collect();
    let mut session: Vec<String> = harness.state().host.snapshot().view.settings.user.keys().cloned().collect();
    window.sort();
    session.sort();
    assert_eq!(window, session, "the window and its session");
    window
}

fn project_file(harness: &Harness<'_, State>) -> String {
    harness.state().host.memory.get(CONFIG).map(|bytes| String::from_utf8(bytes).unwrap()).unwrap_or_default()
}

/// Whether the question of `Reset all…` is there: the only place with a button `Cancel`.
fn asks(harness: &Harness<'_, State>) -> bool {
    harness.query_by_role_and_label(Role::Button, "Cancel").is_some()
}

/// `Reset all…` takes out what the tab shown holds, whatever the search, once its question is answered: `Cancel` changes nothing, the
/// other store keeps its key, and so does what the agents were allowed.
#[test]
fn reset_all_takes_out_what_the_tab_shown_holds() {
    let mut harness = opened_with_both_stores(ONE);
    let before = held_by_user(&harness);
    assert_eq!(before.len(), 5, "CONTROL: {before:?}");
    harness.get_by_role_and_label(Role::TextInput, "Search settings").type_text("theme");
    steps(&mut harness, 4);
    assert!(!is_open(&harness), "CONTROL: the search leaves out the keys held");
    click(&mut harness, Role::Button, "Reset all…");
    assert!(asks(&harness) && harness.query_by_label_contains("3 settings of this computer (User)").is_some());
    shot(&mut harness, "settings-reset-all");
    click(&mut harness, Role::Button, "Cancel");
    assert!(!asks(&harness));
    assert_eq!(held_by_user(&harness), before, "Cancel");
    click(&mut harness, Role::Button, "Reset all…");
    click(&mut harness, Role::Button, "Reset");
    assert!(!asks(&harness));
    assert_eq!(held_by_user(&harness), ["ai.policies", "ai.projects"]);
    assert_eq!(project_file(&harness), ONE, "the other store");

    click(&mut harness, Role::Tab, "Project");
    click(&mut harness, Role::Button, "Reset all…");
    assert!(harness.query_by_label_contains("1 setting of this project (Project)").is_some());
    click(&mut harness, Role::Button, "Reset");
    assert_eq!(project_file(&harness), "");
    assert_eq!(held_by_user(&harness), ["ai.policies", "ai.projects"]);
}

/// With nothing to take out, the button is greyed and says why; what the agents were allowed is not for it.
#[test]
fn reset_all_is_greyed_when_the_tab_holds_nothing() {
    let policies = prefs_with("ai.policies", json!({ "claude": { "/p": "edits" } }));
    for (prefs, user) in
        [(Prefs::default(), "You hold no setting to reset"), (policies, "You hold no setting to reset. What you allowed the agents stays")]
    {
        let mut harness = opened_in([1280.0, 800.0], 1.0, prefs);
        for (tab, why) in [("User", user), ("Project", "The project holds no setting to reset")] {
            click(&mut harness, Role::Tab, tab);
            let button = harness.get_by_role_and_label(Role::Button, "Reset all…");
            assert!(button.accesskit_node().is_disabled(), "{tab}");
            button.hover();
            steps(&mut harness, 60);
            assert!(harness.query_by_label(why).is_some(), "{tab}: {why}");
        }
    }
}

/// The question has the keyboard on `Cancel`. Escape closes it alone and gives the keyboard back to `Reset all…`; after `Reset` it is on
/// `Close`.
#[test]
fn escape_closes_the_question_of_reset_all_alone() {
    let on = |name: &str| Some((Role::Button, name.to_owned()));
    let mut harness = opened_with_both_stores(ONE);
    tab_to(&mut harness, Role::Button, "Reset all…");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(focused(&harness), on("Cancel"));
    press(&mut harness, Key::Escape);
    steps(&mut harness, 4);
    assert!(!asks(&harness) && is_open(&harness), "the dialog stays");
    assert_eq!(focused(&harness), on("Reset all…"));
    assert_eq!(held_by_user(&harness).len(), 5);
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    tab_to(&mut harness, Role::Button, "Reset");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    assert_eq!(held_by_user(&harness), ["ai.policies", "ai.projects"]);
    assert_eq!(focused(&harness), on("Close"));
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
}

/// A file of the project that cannot be written keeps every key, and the window says why.
#[test]
fn a_reset_of_a_project_that_cannot_be_written_changes_nothing_and_says_why() {
    let two = "[editor]\ndrag_pans = true\ndrag_between_frames = \"stay\"\n";
    let mut harness = opened_with_both_stores(two);
    harness.state().host.memory.set_read_only(CONFIG, true);
    click(&mut harness, Role::Tab, "Project");
    click(&mut harness, Role::Button, "Reset all…");
    assert!(harness.query_by_label_contains("2 settings of this project").is_some(), "CONTROL: two are held");
    click(&mut harness, Role::Button, "Reset");
    // Over its status bar, which a small window has under the dialog.
    let dialog = harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique("ide-settings"))).unwrap();
    let says = |harness: &Harness<'_, State>| {
        let mut said = harness.query_all_by_role(Role::Label);
        said.any(|node| {
            let text = node.accesskit_node().value().or_else(|| node.accesskit_node().label()).unwrap_or_default();
            text.contains("cannot be written") && dialog.contains_rect(node.rect())
        })
    };
    assert!(says(&harness), "said in the dialog");
    shot(&mut harness, "settings-refused");
    assert_eq!(project_file(&harness), two);
    assert_eq!(harness.state().host.snapshot().view.settings.project.len(), 2, "still in force");
    press(&mut harness, Key::Escape);
    assert!(harness.query_all_by_label_contains("cannot be written").next().is_some(), "said");
}

/// Every key of the project goes, not the first alone.
#[test]
fn reset_all_takes_out_every_key_of_the_project() {
    let mut harness = opened_with_both_stores("[editor]\ndrag_pans = true\ndrag_between_frames = \"stay\"\n\n[panel]\noperator_window = \"main\"\n");
    click(&mut harness, Role::Tab, "Project");
    click(&mut harness, Role::Button, "Reset all…");
    assert!(harness.query_by_label_contains("3 settings of this project").is_some());
    click(&mut harness, Role::Button, "Reset");
    assert!(harness.state().host.snapshot().view.settings.project.is_empty());
    assert!(!project_file(&harness).contains('='), "{}", project_file(&harness));
    assert_eq!(held_by_user(&harness).len(), 5, "the other store");
}

/// On the start page, with no project open, the settings that the window keeps go.
#[test]
fn reset_all_works_without_a_project() {
    WINDOW.set(([1280.0, 800.0], 1.0));
    let mut prefs = prefs_with("appearance.look", json!("lab"));
    prefs.settings.insert("view.preview_tabs".to_owned(), json!(false));
    prefs.settings.insert("ai.policies".to_owned(), json!({ "claude": { "/p": "edits" } }));
    let mut harness = harness_with(fake(), prefs);
    harness.state_mut().closed = true;
    steps(&mut harness, 4);
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 6);
    click(&mut harness, Role::Button, "Reset all…");
    assert!(harness.query_by_label_contains("2 settings of this computer (User)").is_some());
    click(&mut harness, Role::Button, "Reset");
    let held: Vec<String> = harness.state().ide.prefs().settings.keys().cloned().collect();
    assert_eq!(held, ["ai.policies"]);
}

/// In the smallest windows the question and its buttons are in the window, and `Settings` asked for again leaves the question.
#[test]
fn the_question_of_reset_all_fits_a_small_window() {
    for size in [[640.0, 400.0], [340.0, 800.0], [280.0, 800.0]] {
        let mut harness = opened_in(size, 1.0, prefs_with("appearance.look", json!("lab")));
        click(&mut harness, Role::Button, "Reset all…");
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        for name in ["Reset", "Cancel"] {
            let at = harness.get_by_role_and_label(Role::Button, name).rect();
            assert!(window.contains_rect(at), "{size:?}: {name} at {at:?}");
        }
        let (reset, cancel) = ["Reset", "Cancel"].map(|name| harness.get_by_role_and_label(Role::Button, name).rect()).into();
        assert!(cancel.right() < reset.left() && (cancel.center().y - reset.center().y).abs() < 1.0, "{size:?}: {cancel:?}, {reset:?}");
        let says = harness.get_by_label_contains("1 setting of this computer").rect();
        assert!(window.contains_rect(says), "{size:?}: {says:?}");
        harness.state_mut().ide.ask("ide.settings");
        steps(&mut harness, 6);
        assert!(!asks(&harness) && user(&harness, "appearance.look").is_some(), "{size:?}: asked for again");
    }
}

/// In the question of `Reset all…`, Tab goes from left to right, and Shift+Tab the other way.
#[test]
fn tab_goes_from_left_to_right_in_the_question_of_reset_all() {
    let button = |name: &str| Some((Role::Button, name.to_owned()));
    for size in [[1000.0, 700.0], [340.0, 800.0]] {
        let mut harness = opened_in(size, 1.0, prefs_with("appearance.look", json!("lab")));
        tab_to(&mut harness, Role::Button, "Reset all…");
        harness.key_press(Key::Space);
        steps(&mut harness, 4);
        assert_eq!(focused(&harness), button("Cancel"), "{size:?}: what changes nothing");
        harness.key_press(Key::Tab);
        steps(&mut harness, 1);
        assert_eq!(focused(&harness), button("Reset"), "{size:?}: Tab");
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
        steps(&mut harness, 1);
        assert_eq!(focused(&harness), button("Cancel"), "{size:?}: Shift+Tab");
    }
}

/// The refusal of a session slow to answer comes once `Close` has the keyboard, which stays there, also when the refusal goes.
#[test]
fn a_refusal_that_comes_late_leaves_the_keyboard_on_close() {
    let close = Some((Role::Button, "Close".to_owned()));
    let mut harness = opened_with_both_stores(ONE);
    harness.state().host.memory.set_read_only(CONFIG, true);
    click(&mut harness, Role::Tab, "Project");
    *harness.state().host.hold.borrow_mut() = Some("settings.set");
    click(&mut harness, Role::Button, "Reset all…");
    click(&mut harness, Role::Button, "Reset");
    let says = |harness: &Harness<'_, State>| harness.query_all_by_label_contains("cannot be written").next().is_some();
    assert!(!says(&harness), "CONTROL: no answer yet");
    assert_eq!(focused(&harness), close);
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 6);
    assert!(says(&harness), "said");
    assert_eq!(focused(&harness), close, "once it is said");
    // Past the 8 s of a message, at 0.25 s a step.
    steps(&mut harness, 40);
    assert!(!says(&harness), "CONTROL: gone");
    assert_eq!(focused(&harness), close, "once it is gone");
}

/// A `settings.toml` that cannot be written is said in `User`, and not in `Project`, until it can.
#[test]
fn settings_of_the_user_that_are_not_kept_are_said_in_user() {
    let why = "`settings.toml` cannot be written";
    let mut harness = opened();
    // Above the last row, at its left end: `Problems`, behind the dialog, has a line with the same text.
    let says = |harness: &Harness<'_, State>| {
        let under = harness.get_by_role_and_label(Role::Button, "Reset all…").rect();
        harness.query_all_by_label_contains(why).any(|node| (node.rect().left() - under.left()).abs() < 1.0 && node.rect().bottom() <= under.top())
    };
    assert!(!says(&harness), "CONTROL");
    harness.state_mut().ide.set_lasting(labcraft_ide::Lasting::Settings, Some(kit_i18n::Said::message(why.to_owned()).into()));
    steps(&mut harness, 4);
    assert!(says(&harness), "User");
    click(&mut harness, Role::Tab, "Project");
    assert!(!says(&harness), "Project");
    click(&mut harness, Role::Tab, "User");
    harness.state_mut().ide.set_lasting(labcraft_ide::Lasting::Settings, None);
    steps(&mut harness, 4);
    assert!(!says(&harness), "solved");
}
