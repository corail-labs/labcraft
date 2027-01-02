//! The page of a library (ide.md 3 and 4; scenarios 2 and 4 of acceptance-0.10.0.md): `New library…`, the fields of the manifest,
//! the box `Private`, the padlock and what `Problems` offers. Each text expected is written by hand from commands.md 6.7
//! (`library.*`): a key is written in its place, and the rest of the manifest stays byte for byte.

use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::NodeT as _;

use super::constants::{double_click, wheel_at};
use super::project_lines::{keyed, line, press};
use super::project_menu::{choose_entry, open_menu, texts};
use super::types::settle;
use super::*;

/// Not as LabCraft writes one: what a field does not change stays as it is.
const MANIFEST: &str = "# The readings of the bench.\nversion  = \"1.2.0\" # given to the line\nname = \"meas\"\nlicense = \"MIT\"\ndescription = \"Readings\"\nprivate = [\"to_volts\"]\n\n[mask]\nband = \"MEAS\"\ncolor = \"#2F6F5E\"\n";
const TO_VOLTS: &str = "labcraft 1\n\n/// Gives the unit volt.\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const CHECK: &str = "labcraft 1\n\nuse meas\n\nfn check_charger(raw: f64) -> (volts: f64) {\n    volts = meas.read_volts(raw)\n}\n";
const QUICK: &str = "labcraft 1\n\nuse meas\n\nfn quick_look(raw: f64) -> (volts: f64) {\n    volts = meas.to_volts(raw)\n}\n";
const FILES: [(&str, &str); 5] = [
    ("/p/meas/labcraft.toml", MANIFEST),
    ("/p/meas/to_volts.lcf", TO_VOLTS),
    ("/p/meas/read_volts.lcf", READ_VOLTS),
    ("/p/check_charger.lcf", CHECK),
    ("/p/quick_look.lcf", QUICK),
];
const PAGE: &str = "meas/labcraft.toml";

fn bench() -> Harness<'static, State> {
    harness(fake_with(&FILES))
}

/// The bench, the page of `meas` shown.
fn on_page() -> Harness<'static, State> {
    let mut harness = bench();
    super::types::show(&mut harness, PAGE);
    harness
}

fn field<'h>(harness: &'h Harness<'_, State>, name: &'h str) -> egui_kittest::Node<'h> {
    with_role(harness, name, Role::TextInput).unwrap_or_else(|| panic!("no field {name}"))
}

fn value(harness: &Harness<'_, State>, name: &str) -> String {
    field(harness, name).accesskit_node().value().unwrap_or_default()
}

/// `text` typed in place of what the field holds; it is not left yet.
fn retype(harness: &mut Harness<'_, State>, name: &str, text: &str) {
    field(harness, name).click();
    steps(harness, 2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(harness, 1);
    harness.event(egui::Event::Text(text.to_owned()));
    steps(harness, 2);
}

fn all(harness: &Harness<'_, State>) -> Vec<String> {
    FILES.iter().map(|(path, _)| text_of(harness, path)).collect()
}

fn before() -> Vec<String> {
    FILES.iter().map(|(_, text)| (*text).to_owned()).collect()
}

pub(super) fn shows(harness: &Harness<'_, State>, text: &str) -> bool {
    texts(harness).iter().any(|shown| shown.contains(text))
}

fn page_shown(harness: &Harness<'_, State>) -> Option<String> {
    harness.state().host.snapshot().view.main.library.clone()
}

pub(super) fn undone(harness: &mut Harness<'_, State>) {
    undo(harness);
    settle(harness);
}

fn private_box(harness: &Harness<'_, State>, name: &str) -> (egui::Rect, bool) {
    let label = format!("Private: {name}");
    let node = with_role(harness, &label, Role::CheckBox).unwrap_or_else(|| panic!("no box {label}"));
    (node.rect(), node.accesskit_node().toggled() == Some(Toggled::True))
}

/// Scenario 2, points 1 and 3.
#[test]
fn new_library_makes_a_folder_with_its_manifest_and_opens_its_page() {
    let mut harness = bench();
    open_menu(&mut harness, "p");
    choose_entry(&mut harness, "New library…");
    harness.event(egui::Event::Text("supply".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/supply/labcraft.toml"), "name = \"supply\"\nversion = \"0.1.0\"\n");
    assert_eq!(page_shown(&harness).as_deref(), Some("supply/labcraft.toml"));
    assert!(has_tab(&harness, "supply") && line(&harness, "supply").is_some());
    assert!(shows(&harness, "library of p") && shows(&harness, "No function yet"), "{:?}", texts(&harness));
    assert_eq!((value(&harness, "Name"), value(&harness, "Version")), ("supply".to_owned(), "0.1.0".to_owned()));
    shot(&mut harness, "library_new");
    undone(&mut harness);
    assert!(harness.state().host.memory.get("/p/supply/labcraft.toml").is_none());
    assert!(!has_tab(&harness, "supply") && line(&harness, "supply").is_none());
    assert_eq!(all(&harness), before());
}

/// Scenario 2, point 2: why a name cannot be is under the field as it is typed, and Enter writes nothing.
#[test]
fn a_name_that_no_library_can_have_is_said_as_it_is_typed() {
    for (name, why) in [
        ("meas", "the folder `meas` exists already"),
        ("Meas", "differs from `meas`"),
        ("core", "`core` is the name of a library of LabCraft"),
        ("2nd", "2nd"),
    ] {
        let mut harness = bench();
        open_menu(&mut harness, "p");
        choose_entry(&mut harness, "New library…");
        harness.event(egui::Event::Text(name.to_owned()));
        steps(&mut harness, 2);
        assert!(shows(&harness, why), "{name}: {:?}", texts(&harness));
        press(&mut harness, Key::Enter);
        assert!(shows(&harness, why), "{name}, after Enter");
        assert_eq!(sent(&harness, "library.create"), 0, "{name}");
        // Another name clears it.
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.event(egui::Event::Text("supply".to_owned()));
        steps(&mut harness, 2);
        assert!(!shows(&harness, why), "{name}, then another");
        press(&mut harness, Key::Enter);
        settle(&mut harness);
        assert_eq!(page_shown(&harness).as_deref(), Some("supply/labcraft.toml"), "{name}");
    }
}

/// Scenario 2, point 4: each field is one step that changes its own key; Escape and a text that did not change write nothing.
#[test]
fn each_field_of_the_page_changes_its_own_key() {
    let mut harness = on_page();
    shot(&mut harness, "library_page");
    for (name, text, old, new) in [
        ("Version", "1.3.0", "version  = \"1.2.0\"", "version  = \"1.3.0\""),
        ("Description", "Reads the bench", "description = \"Readings\"", "description = \"Reads the bench\""),
        ("Licence", "Apache-2.0", "license = \"MIT\"", "license = \"Apache-2.0\""),
        ("Blocks", "VOLTS", "band = \"MEAS\"", "band = \"VOLTS\""),
    ] {
        retype(&mut harness, name, text);
        assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST, "{name}: nothing before it is left");
        press(&mut harness, Key::Enter);
        settle(&mut harness);
        assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST.replace(old, new), "{name}");
        assert_eq!(value(&harness, name), text);
        undone(&mut harness);
        assert_eq!(all(&harness), before(), "{name}");
        assert_ne!(value(&harness, name), text, "{name} follows the undo");
    }
    let written = history_labels(&harness).len();
    retype(&mut harness, "Version", "9.9.9");
    press(&mut harness, Key::Escape);
    settle(&mut harness);
    assert_eq!(value(&harness, "Version"), "1.2.0", "Escape gives the value back");
    retype(&mut harness, "Version", "1.2.0");
    press(&mut harness, Key::Enter);
    retype(&mut harness, "Name", " ");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!((value(&harness, "Name"), all(&harness)), ("meas".to_owned(), before()));
    assert_eq!(history_labels(&harness).len(), written, "no step");
}

/// A field that another tab, or the end of the app, takes the user from is written.
#[test]
fn a_field_is_written_when_its_tab_is_left() {
    let mut harness = on_page();
    retype(&mut harness, "Version", "2.0.0");
    harness.state().host.session.borrow_mut().execute("view.show_function", &json!({ "function": "main" })).unwrap();
    steps(&mut harness, 6);
    assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST.replace("1.2.0", "2.0.0"));
}

/// The view `Text` takes the user from the fields of the page; another program then writes the key that a field had, clicked and not
/// changed: nothing is written over it, and a text typed meanwhile is said, not written.
#[test]
fn a_field_left_writes_what_was_typed_and_nothing_else() {
    let view = |harness: &mut Harness<'_, State>, view: &str| {
        harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "file": PAGE, "view": view })).unwrap();
        steps(harness, 6);
    };
    let text = |harness: &Harness<'_, State>| text_of(harness, "/p/meas/labcraft.toml");
    let newer = MANIFEST.replace("1.2.0", "4.0.0");
    let mut harness = on_page();
    retype(&mut harness, "Version", "2.0.0");
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field), "an agent waits");
    view(&mut harness, "text");
    assert_eq!((text(&harness), gesture(&harness)), (MANIFEST.replace("1.2.0", "2.0.0"), None));
    view(&mut harness, "page");
    for typed in [false, true] {
        let mut harness = on_page();
        if typed {
            retype(&mut harness, "Version", "3.0.0");
        } else {
            field(&harness, "Version").click();
            steps(&mut harness, 2);
            assert_eq!(gesture(&harness), None, "a field with the keyboard holds nobody");
        }
        harness.state().host.memory.put("/p/meas/labcraft.toml", newer.as_str());
        settle(&mut harness);
        harness.state().host.session.borrow_mut().execute("view.close_function", &json!({ "file": PAGE })).unwrap();
        steps(&mut harness, 8);
        assert_eq!(text(&harness), newer, "{typed}");
        assert_eq!(shows(&harness, "changed in the manifest meanwhile: `3.0.0` is not written"), typed, "{:?}", texts(&harness));
    }
}

/// A manifest that stops reading while the user types takes the fields away: the edit ends, which an agent waits for, and nothing is
/// written over the text that is there.
#[test]
fn a_manifest_that_stops_reading_ends_the_edit() {
    let mut harness = on_page();
    retype(&mut harness, "Version", "3.0.0");
    assert_eq!(gesture(&harness), Some(labcraft_engine::Gesture::Field));
    harness.state().host.memory.put("/p/meas/labcraft.toml", "name = ");
    settle(&mut harness);
    assert_eq!((gesture(&harness), text_of(&harness, "/p/meas/labcraft.toml")), (None, "name = ".to_owned()));
    assert!(shows(&harness, "`3.0.0` is not written"), "{:?}", texts(&harness));
}

/// A field written again before the first command has its answer: the last text is the one written, be it the one before both.
#[test]
fn a_field_written_twice_before_an_answer_keeps_the_last() {
    for last in ["3.0.0", "1.2.0"] {
        let mut harness = on_page();
        *harness.state().host.hold.borrow_mut() = Some("library.set_manifest");
        for text in ["2.0.0", last] {
            retype(&mut harness, "Version", text);
            press(&mut harness, Key::Enter);
            steps(&mut harness, 3);
            assert_eq!(value(&harness, "Version"), text, "the field shows what was written");
        }
        harness.state().host.release();
        *harness.state().host.hold.borrow_mut() = None;
        settle(&mut harness);
        assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST.replace("1.2.0", last), "{last}");
        assert_eq!(value(&harness, "Version"), last);
    }
}

/// Renamed twice before the first rename has its answer: the second goes from the new folder.
#[test]
fn a_library_renamed_twice_before_an_answer_has_the_last_name() {
    let mut harness = on_page();
    *harness.state().host.hold.borrow_mut() = Some("library.rename");
    for name in ["gauge", "probe"] {
        retype(&mut harness, "Name", name);
        press(&mut harness, Key::Enter);
        steps(&mut harness, 3);
    }
    assert_eq!(sent(&harness, "library.rename"), 1);
    harness.state().host.release();
    *harness.state().host.hold.borrow_mut() = None;
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/probe/labcraft.toml"), MANIFEST.replace("name = \"meas\"", "name = \"probe\""));
    assert_eq!((page_shown(&harness).as_deref(), value(&harness, "Name").as_str()), (Some("probe/labcraft.toml"), "probe"));
}

/// The name of a library whose page is open too: refused, and each page keeps what is its own.
#[test]
fn a_name_that_another_open_library_has_is_refused_in_its_field() {
    let files = [FILES.as_slice(), &[("/p/gauge/labcraft.toml", "name = \"gauge\"\nversion = \"7.0.0\"\n")]].concat();
    let mut harness = harness(fake_with(&files));
    super::types::show(&mut harness, "gauge/labcraft.toml");
    super::types::show(&mut harness, PAGE);
    *harness.state().host.hold.borrow_mut() = Some("library.rename");
    retype(&mut harness, "Name", "gauge");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    harness.state().host.release();
    *harness.state().host.hold.borrow_mut() = None;
    settle(&mut harness);
    assert_eq!((page_shown(&harness).as_deref(), value(&harness, "Name").as_str()), (Some(PAGE), "gauge"));
    assert!(shows(&harness, "the folder `gauge` exists already"), "{:?}", texts(&harness));
    super::types::show(&mut harness, "gauge/labcraft.toml");
    assert_eq!((value(&harness, "Name"), value(&harness, "Version")), ("gauge".to_owned(), "7.0.0".to_owned()));
    assert_eq!(all(&harness), before());
}

/// The app ends while a rename has no answer: what waits for it, and what is typed, are written in the new folder.
#[test]
fn the_end_of_the_app_writes_what_waits_for_a_rename() {
    let mut harness = on_page();
    *harness.state().host.hold.borrow_mut() = Some("library.rename");
    retype(&mut harness, "Name", "gauge");
    press(&mut harness, Key::Tab);
    steps(&mut harness, 3);
    let at = private_box(&harness, "to_volts").0.center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    retype(&mut harness, "Version", "3.0.0");
    harness.state().host.release();
    *harness.state().host.hold.borrow_mut() = None;
    let State { ide, host, .. } = harness.state_mut();
    ide.before_exit(host);
    let expected = MANIFEST.replace("name = \"meas\"", "name = \"gauge\"").replace("private = [\"to_volts\"]\n", "").replace("1.2.0", "3.0.0");
    assert_eq!(text_of(&harness, "/p/gauge/labcraft.toml"), expected);
}

/// Another program writes the key that the user types in: whatever takes the user from the field, what it wrote stays, and the status bar
/// says what is not written. The same text needs no word.
#[test]
fn a_field_never_writes_over_what_came_meanwhile() {
    let newer = MANIFEST.replace("1.2.0", "4.0.0");
    for (leaves, typed) in [("Enter", "3.0.0"), ("Tab", "3.0.0"), ("a tab", "3.0.0"), ("Enter", "4.0.0")] {
        let mut harness = on_page();
        retype(&mut harness, "Version", typed);
        harness.state().host.memory.put("/p/meas/labcraft.toml", newer.as_str());
        settle(&mut harness);
        assert_eq!(value(&harness, "Version"), typed, "what is typed stays while it is typed");
        match leaves {
            "Enter" => press(&mut harness, Key::Enter),
            "Tab" => press(&mut harness, Key::Tab),
            _ => {
                let at = harness.get_by_role_and_label(Role::Tab, "main").rect().center();
                click_at(&mut harness, at, Modifiers::NONE);
            }
        }
        settle(&mut harness);
        assert_eq!((text_of(&harness, "/p/meas/labcraft.toml"), sent(&harness, "library.set_manifest")), (newer.clone(), 0), "{leaves}");
        assert_eq!(shows(&harness, "`3.0.0` is not written"), typed == "3.0.0", "{leaves}: {:?}", texts(&harness));
    }
}

/// A name refused keeps the keyboard, so that Escape gives the name back and another can be typed; one typed before the answer of the
/// name refused is written.
#[test]
fn a_name_refused_keeps_the_keyboard() {
    let mut harness = on_page();
    retype(&mut harness, "Name", "core");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(field(&harness, "Name").accesskit_node().is_focused());
    press(&mut harness, Key::Escape);
    steps(&mut harness, 2);
    assert_eq!(value(&harness, "Name"), "meas");
    assert!(!shows(&harness, "`core` is the name of a library of LabCraft"));
    *harness.state().host.hold.borrow_mut() = Some("library.rename");
    retype(&mut harness, "Name", "core");
    press(&mut harness, Key::Enter);
    retype(&mut harness, "Name", "probe");
    harness.state().host.release();
    *harness.state().host.hold.borrow_mut() = None;
    steps(&mut harness, 3);
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/probe/labcraft.toml"), MANIFEST.replace("name = \"meas\"", "name = \"probe\""));
}

/// `New library…` of the command palette is the field in the tree too; a call typed there has its parameters.
#[test]
fn the_palette_opens_the_field_of_a_new_library() {
    let mut harness = bench();
    from_palette(&mut harness, "New library");
    assert_eq!(sent(&harness, "library.create"), 0);
    harness.event(egui::Event::Text("supply".to_owned()));
    steps(&mut harness, 1);
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!(page_shown(&harness).as_deref(), Some("supply/labcraft.toml"));
    from_palette(&mut harness, "library.create {\"path\": \"station\"}");
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/station/labcraft.toml"), "name = \"station\"\nversion = \"0.1.0\"\n");
}

/// What the user does before a rename is answered waits for it: the folder is then the new one.
#[test]
fn what_follows_a_rename_goes_to_the_new_folder() {
    let mut harness = on_page();
    *harness.state().host.hold.borrow_mut() = Some("library.rename");
    retype(&mut harness, "Name", "gauge");
    press(&mut harness, Key::Tab);
    steps(&mut harness, 3);
    let at = private_box(&harness, "to_volts").0.center();
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 3);
    assert_eq!((sent(&harness, "library.rename"), sent(&harness, "library.set_private")), (1, 0));
    assert!(!private_box(&harness, "to_volts").1, "the box shows what was asked");
    harness.state().host.release();
    *harness.state().host.hold.borrow_mut() = None;
    settle(&mut harness);
    let expected = MANIFEST.replace("name = \"meas\"", "name = \"gauge\"").replace("private = [\"to_volts\"]\n", "");
    assert_eq!(text_of(&harness, "/p/gauge/labcraft.toml"), expected);
    assert!(!private_box(&harness, "to_volts").1);
}

/// Scenario 2, point 5: the folder, the manifest, every `use` and every call follow, in one step; the keyboard goes on from the page.
#[test]
fn a_library_renamed_on_its_page_keeps_its_tab() {
    let mut harness = on_page();
    retype(&mut harness, "Name", "gauge");
    press(&mut harness, Key::Tab);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/gauge/labcraft.toml"), MANIFEST.replace("name = \"meas\"", "name = \"gauge\""));
    assert_eq!(text_of(&harness, "/p/check_charger.lcf"), CHECK.replace("meas", "gauge"));
    assert_eq!(text_of(&harness, "/p/quick_look.lcf"), QUICK.replace("meas", "gauge"));
    assert_eq!(page_shown(&harness).as_deref(), Some("gauge/labcraft.toml"));
    assert!(has_tab(&harness, "gauge") && !has_tab(&harness, "meas"));
    assert_eq!((value(&harness, "Name"), value(&harness, "Version")), ("gauge".to_owned(), "1.2.0".to_owned()));
    assert!(field(&harness, "Description").accesskit_node().is_focused(), "Tab went to the next field, which kept the keyboard");
    undone(&mut harness);
    assert_eq!((all(&harness), page_shown(&harness).as_deref()), (before(), Some(PAGE)));
    // A name that is taken stays in the field, with why under it.
    retype(&mut harness, "Name", "core");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(shows(&harness, "`core` is the name of a library of LabCraft"), "{:?}", texts(&harness));
    assert_eq!((value(&harness, "Name"), all(&harness)), ("core".to_owned(), before()));
    shot(&mut harness, "library_name_taken");
}

/// Scenario 2, point 6.
#[test]
fn the_page_follows_its_manifest_and_one_that_does_not_read_opens_on_its_text() {
    let mut harness = on_page();
    let put = |harness: &mut Harness<'_, State>, text: &str| {
        harness.state().host.memory.put("/p/meas/labcraft.toml", text);
        settle(harness);
    };
    put(&mut harness, &MANIFEST.replace("1.2.0", "4.0.0"));
    assert_eq!(value(&harness, "Version"), "4.0.0");
    put(&mut harness, "name = ");
    assert!(shows(&harness, "This manifest does not read"), "{:?}", texts(&harness));
    let node = |harness: &Harness<'_, State>| {
        with_role(harness, "Text of meas/labcraft.toml", Role::MultilineTextInput).map(|node| node.accesskit_node().value())
    };
    assert!(node(&harness).is_none() && with_role(&harness, "Show the text", Role::Button).is_some(), "an open tab keeps its view");
    shot(&mut harness, "library_unread");
    put(&mut harness, MANIFEST);
    assert_eq!(value(&harness, "Version"), "1.2.0", "its page again");
    // Opened while it does not read: on its text, with why.
    let run = |harness: &mut Harness<'_, State>, id: &str| {
        harness.state().host.session.borrow_mut().execute(id, &json!({ "file": PAGE })).unwrap();
        steps(harness, 6);
    };
    run(&mut harness, "view.close_function");
    put(&mut harness, "name = ");
    run(&mut harness, "view.show_file");
    assert_eq!(node(&harness).flatten().as_deref(), Some("name = "), "on its text");
    assert!(shows(&harness, "This manifest does not read: "), "{:?}", texts(&harness));
    shot(&mut harness, "library_unread_text");
    put(&mut harness, MANIFEST);
    // The text is read only.
    harness.state().host.session.borrow_mut().execute("view.set_view", &json!({ "file": PAGE, "view": "text" })).unwrap();
    steps(&mut harness, 6);
    assert_eq!(node(&harness).flatten().as_deref(), Some(MANIFEST));
    with_role(&harness, "Text of meas/labcraft.toml", Role::MultilineTextInput).unwrap().click();
    harness.event(egui::Event::Text("x".to_owned()));
    steps(&mut harness, 3);
    assert_eq!((node(&harness).flatten().as_deref(), all(&harness)), (Some(MANIFEST), before()));
}

/// A library with no manifest has its page: the first field written makes one.
#[test]
fn a_library_without_a_manifest_gets_one_from_its_page() {
    let mut harness = harness(fake_with(&[("/p/psu/level.lcf", "labcraft 1\n\nfn level() -> (y: f64) {\n    y = 2.0\n}\n")]));
    super::types::show(&mut harness, "psu/labcraft.toml");
    assert_eq!((value(&harness, "Name"), value(&harness, "Version")), ("psu".to_owned(), String::new()));
    retype(&mut harness, "Version", "0.2.0");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert!(text_of(&harness, "/p/psu/labcraft.toml").contains("version = \"0.2.0\"\n"));
    undone(&mut harness);
    assert!(harness.state().host.memory.get("/p/psu/labcraft.toml").is_none());
    assert_eq!(page_shown(&harness).as_deref(), Some("psu/labcraft.toml"), "the page stays: the folder is a library");
}

/// Scenario 4: the box writes the list `private`, who calls a private function is under it, and the line of `Project` has a padlock.
#[test]
fn the_box_private_is_one_step_and_says_who_calls_it() {
    let mut harness = on_page();
    let who = "1 error: quick_look is outside meas";
    let locked = |harness: &Harness<'_, State>, name: &str| {
        let line = with_role(harness, name, Role::TreeItem).and_then(|node| node.accesskit_node().description());
        line.is_some_and(|means| means.starts_with("Private"))
    };
    assert!(shows(&harness, who) && private_box(&harness, "to_volts").1 && !private_box(&harness, "read_volts").1);
    assert!(locked(&harness, "to_volts") && !locked(&harness, "read_volts"));
    let (rect, _) = private_box(&harness, "to_volts");
    click_at(&mut harness, rect.center(), Modifiers::NONE);
    settle(&mut harness);
    // The last name of the list: its key goes with it.
    assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST.replace("private = [\"to_volts\"]\n", ""));
    assert!(!shows(&harness, who) && !private_box(&harness, "to_volts").1 && !locked(&harness, "to_volts"));
    undone(&mut harness);
    assert_eq!(all(&harness), before());
    assert!(shows(&harness, who) && private_box(&harness, "to_volts").1 && locked(&harness, "to_volts"), "undo ticks it again");
}

/// Scenario 4, point 3.
#[test]
fn problems_makes_a_private_name_public_in_one_step() {
    let mut harness = bench();
    let code = |harness: &Harness<'_, State>| {
        let view = harness.state().host.snapshot().view;
        view.report.iter().flat_map(|report| report.diagnostics()).filter(|found| found.code().as_str() == "LC2027").count()
    };
    assert_eq!(code(&harness), 1);
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::M);
    steps(&mut harness, 4);
    let offer = "Make to_volts public in meas";
    // The list has more lines than its panel shows.
    let at = harness.query_all_by_label_contains("LC2027").next().unwrap().rect().center();
    wheel_at(&mut harness, at, -200.0, Modifiers::NONE);
    shot(&mut harness, "library_public");
    harness.get_by_label(offer).click();
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/meas/labcraft.toml"), MANIFEST.replace("private = [\"to_volts\"]\n", ""));
    assert!(code(&harness) == 0 && harness.query_by_label(offer).is_none());
    undone(&mut harness);
    assert_eq!((all(&harness), code(&harness)), (before(), 1));
}

/// A click folds the line of a library, and two clicks, Enter and its menu open its page; the root of a project has none.
#[test]
fn the_line_of_a_library_opens_its_page() {
    let unfolded = |harness: &Harness<'_, State>| line(harness, "to_volts").is_some();
    let mut harness = bench();
    let at = line(&harness, "meas").unwrap().left_center() + egui::vec2(60.0, 0.0);
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 40);
    assert!(!unfolded(&harness) && page_shown(&harness).is_none(), "a click folds");
    click_at(&mut harness, at, Modifiers::NONE);
    steps(&mut harness, 40);
    press(&mut harness, Key::Enter);
    assert_eq!((page_shown(&harness).as_deref(), unfolded(&harness)), (Some(PAGE), true));
    assert_eq!(keyed(&harness), None, "the keyboard is in the tab");
    let mut harness = bench();
    double_click(&mut harness, at);
    steps(&mut harness, 4);
    assert_eq!((page_shown(&harness).as_deref(), unfolded(&harness)), (Some(PAGE), true), "two clicks leave the fold as it was");
    let mut harness = bench();
    open_menu(&mut harness, "meas");
    choose_entry(&mut harness, "Open its page Enter");
    assert_eq!(page_shown(&harness).as_deref(), Some(PAGE));
    open_menu(&mut harness, "p");
    assert!(find_entry(&harness, "Open its page Enter").is_none() && find_entry(&harness, "New library…").is_some());
}

/// The blocks of the page are those that the others see, with their band, and are asked no more once they are there.
#[test]
fn the_page_draws_the_blocks_as_another_library_does() {
    let mut harness = on_page();
    steps(&mut harness, 10);
    let asked = |harness: &Harness<'_, State>| -> Vec<_> {
        let sent = harness.state().host.sent.borrow();
        sent.iter().filter(|(id, _)| id == "functions.block").map(|(_, params)| params.clone()).collect()
    };
    let before = asked(&harness);
    let expected = json!({ "names": ["read_volts", "to_volts"], "file": "meas/read_volts.lcf", "outside": true });
    assert!(!before.is_empty() && before.iter().all(|params| *params == expected), "{before:?}");
    steps(&mut harness, 30);
    assert_eq!(asked(&harness), before);
}

/// A library opened alone has its page from the root line, and `Name` leaves its folder.
#[test]
fn a_library_opened_alone_is_renamed_where_it_is() {
    let mut harness = harness(fake_with(&[("/p/labcraft.toml", "name = \"bench\"\n")]));
    open_menu(&mut harness, "p");
    choose_entry(&mut harness, "Open its page Enter");
    settle(&mut harness);
    assert_eq!(page_shown(&harness).as_deref(), Some("labcraft.toml"));
    assert!(has_tab(&harness, "bench"));
    retype(&mut harness, "Name", "station");
    press(&mut harness, Key::Enter);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/labcraft.toml"), "name = \"station\"\n");
    assert!(has_tab(&harness, "station") && value(&harness, "Name") == "station");
}

/// The keyboard reads the page from the top to the bottom, and from left to right.
#[test]
fn the_keyboard_goes_through_the_page_in_order() {
    let mut harness = on_page();
    field(&harness, "Name").click();
    steps(&mut harness, 2);
    let focused = |harness: &Harness<'_, State>| {
        harness.query_all(egui_kittest::kittest::By::new().predicate(|node| node.is_focused())).last().and_then(|node| node.accesskit_node().label())
    };
    let mut order = Vec::new();
    for _ in 0..10 {
        press(&mut harness, Key::Tab);
        order.extend(focused(&harness));
    }
    let expected = [
        "Description",
        "Version",
        "Licence",
        "Blocks",
        "The colour of its blocks",
        "New function…",
        "read_volts",
        "Private: read_volts",
        "to_volts",
        "Private: to_volts",
    ];
    assert_eq!(order, expected);
}

/// A library of a thousand functions draws the lines that show, and no more.
#[test]
fn a_large_library_draws_what_shows() {
    let files: Vec<(String, String)> =
        (0..1000).map(|nth| (format!("/p/many/f{nth:04}.lcf"), format!("labcraft 1\n\nfn f{nth:04}() -> (y: f64) {{\n    y = 1.0\n}}\n"))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let mut harness = harness(fake_with(&files));
    super::types::show(&mut harness, "many/labcraft.toml");
    let boxes = harness
        .query_all_by_role(Role::CheckBox)
        .filter(|node| node.accesskit_node().label().is_some_and(|label| label.starts_with("Private: ")))
        .count();
    assert!((3..40).contains(&boxes), "{boxes}");
}

/// `Inspector` says its folder, what it calls and who calls it.
#[test]
fn the_inspector_says_who_uses_the_library() {
    let mut harness = on_page();
    shot(&mut harness, "library_inspector");
    for text in ["/p/meas", "No other library", "check_charger", "quick_look", "read_volts", "to_volts, which is private"] {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
}
