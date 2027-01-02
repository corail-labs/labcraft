//! `Move to ▸` of a line of `Project` and its dialog (ide.md 4; scenario 3 of acceptance-0.10.0.md, in the window). The texts of the files
//! expected are written by hand from commands.md 9.12; a move taken back is compared with the texts given here.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;

use super::libraries::shows;
use super::locked::execute;
use super::messages::announced;
use super::project_lines::{keyed, line, press};
use super::project_menu::{choose_entry, open_menu, sent_params, texts, there};
use super::types::settle;
use super::*;

const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const WITHIN: &str = "labcraft 1\n\nuse core\n\nfn within(volts: f64) -> (ok: bool) {\n    ok = core.ge(volts, 1.0)\n}\n";
const CHECK: &str = "labcraft 1\n\nfn check_charger(raw: f64) -> (ok: bool) {\n    volts = read_volts(raw)\n    ok = within(volts)\n}\n\nlayout {\n    node volts at (40, 80)\n}\n";
const MANIFEST: &str = "name = \"meas\"\nversion = \"0.1.0\"\n";
const BENCH: [(&str, &str); 5] = [
    ("/p/check_charger.lcf", CHECK),
    ("/p/read_volts.lcf", READ_VOLTS),
    ("/p/to_volts.lcf", TO_VOLTS),
    ("/p/within.lcf", WITHIN),
    ("/p/meas/labcraft.toml", MANIFEST),
];

fn bench() -> Harness<'static, State> {
    harness(fake_with(&BENCH))
}

fn of(harness: &Harness<'_, State>, files: &[(&str, &str)]) -> Vec<Option<String>> {
    let memory = &harness.state().host.memory;
    files.iter().map(|(path, _)| memory.get(path).map(|bytes| String::from_utf8(bytes.to_vec()).unwrap())).collect()
}

fn before(files: &[(&str, &str)]) -> Vec<Option<String>> {
    files.iter().map(|(_, text)| Some((*text).to_owned())).collect()
}

/// Opens `Move to ▸` on the line `name`.
fn move_to(harness: &mut Harness<'_, State>, name: &str) {
    open_menu(harness, name);
    choose_entry(harness, "Move to");
}

/// `New library…` of the submenu: the menu of the line has one too.
fn new_library(harness: &Harness<'_, State>) -> egui::Rect {
    let menu = menu_entry(harness, "Delete Delete").rect().left();
    let entries = harness.query_all_by_role_and_label(Role::Button, "New library…").map(|node| node.rect());
    entries.into_iter().find(|rect| (rect.left() - menu).abs() > 1.0).expect("the submenu is open")
}

fn choose_new_library(harness: &mut Harness<'_, State>) {
    let at = new_library(harness).center();
    click_at(harness, at, Modifiers::NONE);
    steps(harness, 5);
}

/// The entries of the submenu, from the top, and whether each can be chosen.
fn places(harness: &Harness<'_, State>) -> Vec<(String, bool)> {
    let (last, first) = (new_library(harness), menu_entry(harness, "Move to").rect().top() - 12.0);
    let mut found: Vec<(f32, String, bool)> = harness
        .query_all_by_role(Role::Button)
        .filter(|node| (node.rect().left() - last.left()).abs() < 1.0 && (first..=last.top()).contains(&node.rect().top()))
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?, !node.accesskit_node().is_disabled())))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label, enabled)| (label, enabled)).collect()
}

fn is_open(harness: &Harness<'_, State>) -> bool {
    harness.ctx.memory(egui::Memory::top_modal_layer).is_some()
}

fn click(harness: &mut Harness<'_, State>, button: &str) {
    harness.get_by_role_and_label(Role::Button, button).click();
    steps(harness, 4);
}

fn type_name(harness: &mut Harness<'_, State>, name: &str) {
    harness.event(egui::Event::Text(name.to_owned()));
    steps(harness, 2);
}

fn hold(harness: &Harness<'_, State>, held: bool) {
    *harness.state().host.hold.borrow_mut() = held.then_some("library.move");
}

#[track_caller]
fn undone(harness: &mut Harness<'_, State>, files: &[(&str, &str)]) {
    super::libraries::undone(harness);
    assert_eq!(of(harness, files), before(files), "one undo takes it all back");
}

/// The dialog, on a function that `count` others have to go with, in the window of [`super::widths`]. Its names are those of the user.
pub(super) fn stays_behind(harness: &mut Harness<'_, State>, count: usize) {
    for at in 0..=count {
        let value = if at == count { "zz_x".to_owned() } else { format!("zz_supply_{}(zz_x)", at + 1) };
        let text = format!("labcraft 1\n\nfn zz_supply_{at}(zz_x: f64) -> (zz_y: f64) {{\n    zz_y = {value}\n}}\n");
        harness.state().host.memory.put(format!("/p/zz_supply_{at}.lcf"), text);
    }
    settle(harness);
    run_in_palette(harness, "view.toggle_panel {\"panel\": \"project\", \"on\": true}");
    steps(harness, 4);
    move_to(harness, "zz_supply_0");
    choose_entry(harness, "zz_meas");
}

#[test]
fn the_menu_lists_the_libraries_then_the_root_and_a_new_one() {
    let files = [BENCH.as_slice(), &[("/p/bench/raw/gain.lcf", "labcraft 1\n\nfn gain(x: f64) -> (y: f64) {\n    y = x\n}\n")]].concat();
    let mut harness = harness(fake_with(&files));
    let expected = |own: &str| {
        let places = ["bench/raw", "meas", "The root of the project", "New library…"];
        places.map(|place| (place.to_owned(), place != own)).to_vec()
    };
    move_to(&mut harness, "within");
    assert_eq!(places(&harness), expected("The root of the project"));
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    move_to(&mut harness, "gain");
    assert_eq!(places(&harness), expected("bench/raw"));
    let at = menu_entry(&harness, "bench/raw").rect().center();
    harness.hover_at(at);
    harness.ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    steps(&mut harness, 6);
    assert!(shows(&harness, "It is there already"), "{:?}", texts(&harness));
}

/// What is read only goes nowhere.
#[test]
fn a_function_of_labcraft_has_no_move_to() {
    let mut harness = bench();
    for name in ["Shipped libraries", "array"] {
        let at = line(&harness, name).unwrap_or_else(|| panic!("no line {name}")).center();
        click_at(&mut harness, at, Modifiers::NONE);
        steps(&mut harness, 4);
    }
    open_menu(&mut harness, "get");
    assert!(find_entry(&harness, "Find every use").is_some() && find_entry(&harness, "Move to").is_none());
}

/// Scenario 3, point 1.
#[test]
fn a_function_goes_to_a_library_by_the_menu() {
    let mut harness = bench();
    execute(&mut harness, "view.show_function", &json!({ "function": "within" }));
    steps(&mut harness, 4);
    move_to(&mut harness, "within");
    shot(&mut harness, "move_menu");
    choose_entry(&mut harness, "meas");
    settle(&mut harness);
    let check = CHECK.replace("labcraft 1\n\n", "labcraft 1\n\nuse meas\n\n").replace("= within", "= meas.within");
    assert_eq!(text_of(&harness, "/p/check_charger.lcf"), check, "the layout has not moved");
    assert_eq!(text_of(&harness, "/p/meas/within.lcf"), WITHIN);
    assert!(!there(&harness, "/p/within.lcf") && !is_open(&harness));
    assert_eq!(sent_params(&harness, "library.move"), [json!({ "files": ["within.lcf"], "folder": "meas", "create": false })]);
    assert!(announced(&harness).contains(&"Moved `within` to `meas`. Ctrl+Z puts it back".to_owned()), "{:?}", announced(&harness));
    assert_eq!(keyed(&harness).as_deref(), Some("within"), "the keyboard goes along");
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("meas.within"));
    shot(&mut harness, "moved");
    undone(&mut harness, &BENCH);
}

/// The line goes in a folder that is folded: it opens. The type comes home, to the root.
#[test]
fn a_folded_library_opens_on_what_arrives() {
    let ty = "labcraft 1\n\ntype Range = enum { Low, High }\n";
    let files = [BENCH.as_slice(), &[("/p/meas/Range.lct", ty)]].concat();
    let mut harness = harness(fake_with(&files));
    let at = line(&harness, "meas").unwrap().center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 30);
    assert!(line(&harness, "type Range").is_none());
    move_to(&mut harness, "within");
    choose_entry(&mut harness, "meas");
    settle(&mut harness);
    assert!(line(&harness, "type Range").is_some());
    assert_eq!(keyed(&harness).as_deref(), Some("within"));
    move_to(&mut harness, "type Range");
    choose_entry(&mut harness, "The root of the project");
    settle(&mut harness);
    assert_eq!((text_of(&harness, "/p/Range.lct"), there(&harness, "/p/meas/Range.lct")), (ty.to_owned(), false));
    assert!(
        announced(&harness).contains(&"Moved type `Range` to the root of the project. Ctrl+Z puts it back".to_owned()),
        "{:?}",
        announced(&harness)
    );
    assert_eq!(keyed(&harness).as_deref(), Some("type Range"));
}

/// Scenario 3, point 2: what would stay is named, `Cancel` and Escape write nothing, and both go in one step.
#[test]
fn what_would_stay_behind_is_named_and_goes_too() {
    for theme in ["light", "dark"] {
        let mut harness = harness_with(fake_with(&BENCH), prefs_with("appearance.theme", json!(theme)));
        for close in ["Cancel", "Escape", "the cross"] {
            move_to(&mut harness, "read_volts");
            choose_entry(&mut harness, "meas");
            assert!(is_open(&harness) && shows(&harness, "Move to meas"), "{:?}", texts(&harness));
            let why = "`read_volts.lcf` uses `to_volts`, which stays in the root of the project: no library can use the root";
            assert!(shows(&harness, why) && shows(&harness, "`to_volts` has to move too."), "{:?}", texts(&harness));
            shot(&mut harness, &format!("move_dialog_{theme}"));
            match close {
                "Cancel" => click(&mut harness, "Cancel"),
                "Escape" => press(&mut harness, Key::Escape),
                _ => click(&mut harness, "Close (Esc)"),
            }
            steps(&mut harness, 3);
            assert!(!is_open(&harness), "{close}");
            assert_eq!((of(&harness, &BENCH), keyed(&harness).as_deref()), (before(&BENCH), Some("read_volts")), "{close}");
        }
        move_to(&mut harness, "read_volts");
        choose_entry(&mut harness, "meas");
        click(&mut harness, "Move both");
        settle(&mut harness);
        assert!(!is_open(&harness));
        assert_eq!(
            (text_of(&harness, "/p/meas/read_volts.lcf"), text_of(&harness, "/p/meas/to_volts.lcf")),
            (READ_VOLTS.to_owned(), TO_VOLTS.to_owned())
        );
        let said = "Moved `read_volts` and `to_volts` to `meas`. Ctrl+Z puts it back".to_owned();
        assert!(announced(&harness).contains(&said), "{:?}", announced(&harness));
        assert_eq!(keyed(&harness).as_deref(), Some("read_volts"));
        undone(&mut harness, &BENCH);
    }
}

/// The button that goes on has the keyboard: an undo takes it back.
#[test]
fn enter_moves_both() {
    let mut harness = bench();
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(there(&harness, "/p/meas/to_volts.lcf") && !is_open(&harness));
}

/// The project changed while the dialog was open: it comes back with what has to come now, and sends nothing by itself.
#[test]
fn a_project_that_changed_under_the_dialog_is_asked_about_again() {
    let mut harness = bench();
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    let memory = harness.state().host.memory.clone();
    memory.put("/p/to_volts.lcf", TO_VOLTS.replace("= raw", "= gain(raw)"));
    memory.put("/p/gain.lcf", TO_VOLTS.replace("to_volts", "gain"));
    settle(&mut harness);
    click(&mut harness, "Move both");
    settle(&mut harness);
    assert!(is_open(&harness) && shows(&harness, "`gain` has to move too."), "{:?}", texts(&harness));
    assert_eq!(sent(&harness, "library.move"), 2);
    assert!(!there(&harness, "/p/meas/read_volts.lcf"));
    click(&mut harness, "Move all 3");
    settle(&mut harness);
    assert!(!is_open(&harness) && ["read_volts", "to_volts", "gain"].iter().all(|name| there(&harness, &format!("/p/meas/{name}.lcf"))));
}

/// Gone before `Move both`: the status bar says so, and nothing is written.
#[test]
fn a_file_gone_under_the_dialog_is_said() {
    let mut harness = bench();
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    execute(&mut harness, "file.delete", &json!({ "path": "read_volts.lcf" }));
    settle(&mut harness);
    click(&mut harness, "Move both");
    settle(&mut harness);
    assert!(!is_open(&harness) && there(&harness, "/p/to_volts.lcf"));
    assert!(announced(&harness).iter().any(|said| said.starts_with("Move `read_volts` and `to_volts`: ")), "{:?}", announced(&harness));
}

/// Scenario 3, points 2 and 3, for a library that the same step makes.
#[test]
fn a_new_library_is_made_with_what_goes_in_it() {
    let mut harness = bench();
    move_to(&mut harness, "within");
    choose_new_library(&mut harness);
    assert!(shows(&harness, "`within` goes there"), "{:?}", texts(&harness));
    shot(&mut harness, "move_new_library");
    for (name, why) in [("meas", "the folder `meas` exists already"), ("core", "`core` is the name of a library of LabCraft")] {
        type_name(&mut harness, name);
        press(&mut harness, Key::Enter);
        assert!(shows(&harness, why), "{name}: {:?}", texts(&harness));
        assert_eq!(sent(&harness, "library.move"), 0);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 1);
    }
    type_name(&mut harness, "limits");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/limits/labcraft.toml"), "name = \"limits\"\nversion = \"0.1.0\"\n");
    assert_eq!(text_of(&harness, "/p/limits/within.lcf"), WITHIN);
    assert_eq!((sent(&harness, "library.create"), sent(&harness, "library.move")), (0, 1));
    assert!(!shows(&harness, "goes there"), "the field is closed");
    assert_eq!(keyed(&harness).as_deref(), Some("within"));
    undone(&mut harness, &BENCH);
    assert!(!there(&harness, "/p/limits/labcraft.toml") && line(&harness, "limits").is_none());
}

/// The dialog keeps the library to make: nothing of it is there when the user gives up.
#[test]
fn a_new_library_waits_for_the_answer_of_the_dialog() {
    for both in [false, true] {
        let mut harness = bench();
        move_to(&mut harness, "read_volts");
        choose_new_library(&mut harness);
        type_name(&mut harness, "volts_of");
        press(&mut harness, Key::Enter);
        settle(&mut harness);
        assert!(is_open(&harness) && shows(&harness, "Move to volts_of"), "{:?}", texts(&harness));
        assert!(!shows(&harness, "goes there"), "the field is closed");
        click(&mut harness, if both { "Move both" } else { "Cancel" });
        settle(&mut harness);
        for file in ["labcraft.toml", "read_volts.lcf", "to_volts.lcf"] {
            assert_eq!(there(&harness, &format!("/p/volts_of/{file}")), both, "{file}");
        }
        if both {
            undone(&mut harness, &BENCH);
        }
        assert_eq!(of(&harness, &BENCH), before(&BENCH));
    }
}

/// A refusal that the name alone does not tell, a value that bears it, is under the field, where another name can be typed.
#[test]
fn a_name_that_a_value_has_is_refused_under_the_field() {
    let mut harness = bench();
    move_to(&mut harness, "within");
    choose_new_library(&mut harness);
    type_name(&mut harness, "volts");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(shows(&harness, "`check_charger.lcf`") && shows(&harness, "`volts`"), "{:?}", texts(&harness));
    assert_eq!(of(&harness, &BENCH), before(&BENCH));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(&mut harness, 1);
    type_name(&mut harness, "limits");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(there(&harness, "/p/limits/within.lcf"));
}

/// In French, each entry of the submenu is on one line, and what stops a move is in French too: in the status bar, and under the field.
#[test]
fn a_move_speaks_french() {
    let files = [BENCH.as_slice(), &[("/p/meas/within.lcf", WITHIN)]].concat();
    let mut harness = harness(fake_with(&files));
    // This thread alone.
    kit_i18n::set_language(kit_i18n::from_code("fr").unwrap());
    steps(&mut harness, 4);
    let open = |harness: &mut Harness<'_, State>| {
        let at = line(harness, "within").unwrap().left_center() + egui::vec2(60.0, 0.0);
        right_click(harness, at);
        choose_entry(harness, "Déplacer vers");
    };
    let new_libraries = |harness: &Harness<'_, State>| {
        let mut found: Vec<_> = harness.query_all_by_role_and_label(Role::Button, "Nouvelle bibliothèque…").map(|node| node.rect()).collect();
        found.sort_by(|a, b| a.left().total_cmp(&b.left()));
        found
    };
    open(&mut harness);
    shot(&mut harness, "move_menu_french");
    let found = new_libraries(&harness);
    let [of_line, of_submenu] = found.as_slice() else { panic!("{found:?}") };
    assert!((of_line.height() - of_submenu.height()).abs() < 0.5, "{found:?}");
    choose_entry(&mut harness, "meas");
    settle(&mut harness);
    let why = "Déplacer `within` : `within.lcf` ne peut pas y aller : `meas/within.lcf` porte déjà son nom";
    assert!(shows(&harness, why), "{:?}", texts(&harness));
    open(&mut harness);
    let at = new_libraries(&harness).last().unwrap().center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 5);
    for (name, why) in [
        ("meas", "le dossier `meas` existe déjà : choisir un autre nom"),
        ("core", "`core` est le nom d’une bibliothèque de LabCraft : choisir un autre nom"),
        ("a b", "`a b` n’est pas un nom : une lettre, puis des lettres, des chiffres et `_`, et pas un mot réservé"),
    ] {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        steps(&mut harness, 1);
        type_name(&mut harness, name);
        steps(&mut harness, 3);
        assert!(shows(&harness, why), "{name}: {:?}", texts(&harness));
    }
    kit_i18n::set_language(kit_i18n::Lang::EN);
    assert_eq!(of(&harness, &files), before(&files));
}

/// Scenario 3, point 4: a private function that stays; moved too, it arrives public, which is said.
#[test]
fn a_private_function_arrives_public_and_is_said() {
    let manifest = "name = \"meas\"\nversion = \"0.1.0\"\nprivate = [\"to_volts\"]\n";
    let files = [
        ("/p/meas/labcraft.toml", manifest),
        ("/p/meas/read_volts.lcf", READ_VOLTS),
        ("/p/meas/to_volts.lcf", TO_VOLTS),
        ("/p/dsp/within.lcf", WITHIN),
    ];
    let mut harness = harness(fake_with(&files));
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "dsp");
    assert!(shows(&harness, "`meas/read_volts.lcf` uses `to_volts`, which stays, and is private to `meas`"), "{:?}", texts(&harness));
    click(&mut harness, "Move both");
    settle(&mut harness);
    let said = "Moved `read_volts` and `to_volts` to `dsp`. `to_volts` was private, and is public there. Ctrl+Z puts it back".to_owned();
    assert!(announced(&harness).contains(&said), "{:?}", announced(&harness));
    undone(&mut harness, &files);
}

/// No move of more files would do: there is nothing to offer, so the status bar says why.
#[test]
fn what_no_move_would_mend_is_said_in_the_status_bar() {
    let user = "labcraft 1\n\nuse meas\n\nfn user(volts: f64) -> (ok: bool) {\n    ok = meas.within(volts)\n}\n";
    let files = [("/p/meas/labcraft.toml", MANIFEST), ("/p/meas/within.lcf", WITHIN), ("/p/other/user.lcf", user)];
    let mut harness = harness(fake_with(&files));
    move_to(&mut harness, "within");
    choose_entry(&mut harness, "The root of the project");
    settle(&mut harness);
    assert!(!is_open(&harness));
    let said = "Move `within`: `other/user.lcf` uses `within`, which would go to the root of the project: no library can use the root".to_owned();
    assert!(announced(&harness).contains(&said), "{:?}", announced(&harness));
    assert_eq!((of(&harness, &files), keyed(&harness).as_deref()), (before(&files), Some("within")));
}

/// Many would stay: the first ones are named, the others counted, and the list has them all.
#[test]
fn many_files_are_counted_and_listed() {
    let chain: Vec<(String, String)> = (1..=30)
        .map(|at| {
            let value = if at == 30 { "x".to_owned() } else { format!("f{}(x)", at + 1) };
            (format!("/p/f{at}.lcf"), format!("labcraft 1\n\nfn f{at}(x: f64) -> (y: f64) {{\n    y = {value}\n}}\n"))
        })
        .collect();
    let mut files: Vec<(&str, &str)> = chain.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    files.push(("/p/meas/labcraft.toml", MANIFEST));
    let mut harness = harness(fake_with(&files));
    move_to(&mut harness, "f1");
    choose_entry(&mut harness, "meas");
    // In the order of their files: `f10` is before `f2`.
    assert!(shows(&harness, "29 more have to move too: `f10`, `f11`, `f12` and 26 others."), "{:?}", texts(&harness));
    assert!(shows(&harness, "f10.lcf"));
    shot(&mut harness, "move_dialog_many");
    click(&mut harness, "Move all 30");
    settle(&mut harness);
    assert!(there(&harness, "/p/meas/f30.lcf") && there(&harness, "/p/meas/f1.lcf"));
    undone(&mut harness, &files);
}

/// The answer comes while another dialog is open: one at a time, and the first keeps its place.
#[test]
fn the_dialog_waits_for_the_one_that_is_open() {
    let mut harness = bench();
    hold(&harness, true);
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    harness.state_mut().ide.ask("ide.settings");
    steps(&mut harness, 4);
    harness.state().host.release();
    hold(&harness, false);
    steps(&mut harness, 4);
    assert!(is_open(&harness) && !shows(&harness, "`to_volts` has to move too."), "the settings alone");
    press(&mut harness, Key::Escape);
    steps(&mut harness, 4);
    assert!(is_open(&harness) && shows(&harness, "`to_volts` has to move too."), "{:?}", texts(&harness));
}

/// The project is closed before the answer: the next one is asked nothing.
#[test]
fn another_project_forgets_what_was_asked_of_the_one_before() {
    let mut harness = bench();
    hold(&harness, true);
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    harness.state_mut().host.number += 1;
    steps(&mut harness, 2);
    harness.state().host.release();
    hold(&harness, false);
    steps(&mut harness, 4);
    assert!(!is_open(&harness) && !shows(&harness, "has to move too"));
}

/// Two moves refused before the first answer: a question for each, one at a time.
#[test]
fn two_questions_come_one_after_the_other() {
    let mut harness = bench();
    hold(&harness, true);
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    move_to(&mut harness, "read_volts");
    choose_new_library(&mut harness);
    type_name(&mut harness, "limits");
    press(&mut harness, Key::Enter);
    harness.state().host.release();
    hold(&harness, false);
    steps(&mut harness, 4);
    assert!(shows(&harness, "Move to meas") && !shows(&harness, "goes there"), "{:?}", texts(&harness));
    click(&mut harness, "Cancel");
    assert!(shows(&harness, "Move to limits") && !shows(&harness, "Move to meas"), "{:?}", texts(&harness));
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(!is_open(&harness) && there(&harness, "/p/limits/to_volts.lcf"));
    assert_eq!(keyed(&harness).as_deref(), Some("read_volts"));
}

/// A file that the dialog adds does not read: the status bar names it, and nothing is sent.
#[test]
fn a_file_added_that_does_not_read_is_named() {
    let mut harness = bench();
    execute(&mut harness, "view.show_function", &json!({ "function": "to_volts" }));
    super::locked::types_what_does_not_parse(&mut harness, "to_volts");
    move_to(&mut harness, "read_volts");
    choose_entry(&mut harness, "meas");
    click(&mut harness, "Move both");
    assert!(announced(&harness).iter().any(|said| said.starts_with("to_volts.lcf: ")), "{:?}", announced(&harness));
    assert_eq!(sent(&harness, "library.move"), 1);
    assert_eq!(of(&harness, &BENCH), before(&BENCH));
}

/// Forty libraries in a small window: the list scrolls, and `New library…` stays in sight.
#[test]
fn a_long_list_of_libraries_scrolls() {
    let many: Vec<String> = (10..50).map(|at| format!("/p/library_{at}/labcraft.toml")).collect();
    let files: Vec<(&str, &str)> = many
        .iter()
        .map(|path| (path.as_str(), "version = \"0.1.0\"\n"))
        .chain([("/p/library_10/a.lcf", "labcraft 1\n\nfn a(x: f64) -> (y: f64) {\n    y = x\n}\n")])
        .collect();
    let mut harness = harness(fake_with(&files));
    harness.set_size(egui::vec2(640.0, 400.0));
    run_in_palette(&mut harness, "view.toggle_panel {\"panel\": \"project\", \"on\": true}");
    steps(&mut harness, 4);
    move_to(&mut harness, "a");
    shot(&mut harness, "move_menu_many");
    let window = harness.ctx.content_rect();
    let entry = new_library(&harness);
    assert!(window.contains_rect(entry), "{entry:?}");
    choose_new_library(&mut harness);
    assert!(shows(&harness, "`a` goes there"), "{:?}", texts(&harness));
}

/// A library of another folder is no place to go to, and nothing leaves it: its files are those of another project. What calls it
/// still does from its new library.
#[test]
fn a_linked_library_is_neither_a_place_nor_a_source() {
    let user = "labcraft 1\n\nuse meas\n\nfn user(volts: f64) -> (ok: bool) {\n    ok = meas.within(volts)\n}\n";
    let linked = [("/bench_a/meas/labcraft.toml", MANIFEST), ("/bench_a/meas/within.lcf", WITHIN)];
    let own = [
        ("/p/labcraft.toml", "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n"),
        ("/p/dsp/labcraft.toml", "version = \"0.1.0\"\n"),
        ("/p/user.lcf", user),
    ];
    let mut harness = harness(fake_with(&[linked.as_slice(), &own].concat()));
    steps(&mut harness, 4);
    open_menu(&mut harness, "within");
    assert!(find_entry(&harness, "Find every use").is_some() && find_entry(&harness, "Move to").is_none());
    press(&mut harness, Key::Escape);
    move_to(&mut harness, "user");
    let expected = [("dsp", true), ("The root of the project", false), ("New library…", true)];
    assert_eq!(places(&harness), expected.map(|(place, enabled)| (place.to_owned(), enabled)));
    // A new library cannot take its name.
    choose_new_library(&mut harness);
    type_name(&mut harness, "meas");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(shows(&harness, "`meas` is the name of a library of another folder, in the `dependencies` of `labcraft.toml`"), "{:?}", texts(&harness));
    assert!(!there(&harness, "/p/meas/labcraft.toml"));
    press(&mut harness, Key::Escape);
    move_to(&mut harness, "user");
    choose_entry(&mut harness, "dsp");
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/dsp/user.lcf"), user);
    assert_eq!(of(&harness, &linked), before(&linked));
    undone(&mut harness, &own);
}
