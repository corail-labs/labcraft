//! The libraries of other folders in the window (ide.md 3 and 4; scenarios 6 to 8 of acceptance-0.10.0.md): the group `Added libraries`,
//! the page read only, the dialog `Add library`, a copy in the place of a link, and what `Problems` offers for one that is not found. The
//! texts expected are written by hand from the documents.

use egui::accesskit::Role;
use egui_kittest::kittest::NodeT as _;
use labcraft_engine::Workspace as _;

use super::locked::execute;
use super::project_lines::{keyed, line, press};
use super::project_menu::{choose_entry, open_menu, texts};
use super::types::settle;
use super::*;

const LINK: &str = "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n";
const LOST: &str = "[dependencies]\nmeas = { path = \"../gone/meas\" }\n";
const MAIN: &str = "labcraft 1\n\nuse core\nuse meas\n\nfn main(x: f64) -> (y: f64) {\n    a = meas.within(x)\n    y = core.add(a, 1.0)\n}\n";
const ALONE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";
const WITHIN: &str = "labcraft 1\n\nuse core\n\n/// Near enough.\nfn within(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";
const MEAS: &str = "name = \"meas\"\nversion = \"0.1.0\"\ndescription = \"Voltage readings and limits for our benches\"\nprivate = [\"own\"]\n\n[mask]\nband = \"MEAS\"\ncolor = \"#2F6F5E\"\n";
const PAGE: &str = "<linked>/meas/labcraft.toml";
/// The line of `meas` in `Project`.
const MEAS_LINE: &str = "meas  0.1.0 · linked";
const OUTSIDE: [(&str, &str); 4] = [
    ("/bench_a/meas/labcraft.toml", MEAS),
    ("/bench_a/meas/within.lcf", WITHIN),
    ("/bench_a/meas/own.lcf", "labcraft 1\n\nfn own() -> () {}\n"),
    ("/bench_a/meas/Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n"),
];

fn bench_with(files: &[(&str, &str)]) -> Harness<'static, State> {
    let mut harness = harness(fake_with(&[&OUTSIDE, files].concat()));
    steps(&mut harness, 4);
    harness
}

fn bench() -> Harness<'static, State> {
    bench_with(&[("/p/labcraft.toml", LINK), ("/p/main.lcf", MAIN)])
}

/// A project that does not use `meas` yet.
fn before() -> Harness<'static, State> {
    bench_with(&[("/p/main.lcf", ALONE)])
}

fn there(harness: &Harness<'_, State>, path: &str) -> bool {
    harness.state().host.memory.get(path).is_some()
}

/// Nothing outside the project changed.
fn outside_as_it_was(harness: &Harness<'_, State>) -> bool {
    OUTSIDE.iter().all(|(path, text)| text_of(harness, path) == *text)
}

fn shows(harness: &Harness<'_, State>, text: &str) -> bool {
    texts(harness).iter().any(|shown| shown.contains(text))
}

/// What the status bar says.
fn announced(harness: &Harness<'_, State>, text: &str) -> bool {
    super::messages::announced(harness).iter().any(|said| said.contains(text))
}

fn sent_with(harness: &Harness<'_, State>, id: &str) -> usize {
    harness.state().host.sent.borrow().iter().filter(|(sent, _)| sent == id).count()
}

fn asked(harness: &mut Harness<'_, State>) -> Vec<Outward> {
    std::mem::take(&mut harness.state_mut().outward)
}

/// Gives the folder that the dialog of the system would.
fn choose_folder(harness: &mut Harness<'_, State>, folder: &str) {
    let chosen_for = asked(harness).into_iter().find_map(|outward| match outward {
        Outward::ChooseFolder(chosen_for) => Some(chosen_for),
        _ => None,
    });
    let state = harness.state_mut();
    state.ide.folder_chosen(&state.host, chosen_for.expect("a folder is asked for"), std::path::Path::new(folder));
}

fn button<'h>(harness: &'h Harness<'_, State>, name: &'h str) -> egui_kittest::Node<'h> {
    with_role(harness, name, Role::Button).unwrap_or_else(|| panic!("no button {name}: {:?}", texts(harness)))
}

fn has_button(harness: &Harness<'_, State>, name: &str) -> bool {
    with_role(harness, name, Role::Button).is_some()
}

fn enabled(harness: &Harness<'_, State>, name: &str) -> bool {
    !button(harness, name).accesskit_node().is_disabled()
}

fn press_button(harness: &mut Harness<'_, State>, name: &str) {
    button(harness, name).click();
    steps(harness, 4);
}

fn problems(harness: &mut Harness<'_, State>) {
    harness.get_by_role_and_label(Role::Tab, "Problems").click();
    steps(harness, 4);
}

/// Opens the dialog by the menu of the root line, then types a folder in its field.
fn add_from(harness: &mut Harness<'_, State>, folder: &str) {
    open_menu(harness, "p");
    choose_entry(harness, "Add library…");
    type_folder(harness, folder);
}

/// `folder` typed in the field, which has the keyboard, and looked at once the keys stop.
fn type_folder(harness: &mut Harness<'_, State>, folder: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.event(egui::Event::Text(folder.to_owned()));
    steps(harness, 8);
}

#[test]
fn a_call_of_a_linked_library_opens_it_read_only() {
    let mut harness = bench();
    let (on_a, _) = canvas_element(&harness, "a, meas.within");
    click_at(&mut harness, on_a, Modifiers::NONE);
    harness.key_press(Key::F12);
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("meas.within"));
    assert!(harness.query_by_label_contains("A function of a library of another folder: read only").is_some());
    shot(&mut harness, "linked-function");
    let (on_y, _) = canvas_element(&harness, "y, core.abs");
    click_at(&mut harness, on_y, Modifiers::NONE);
    harness.key_press(Key::Delete);
    steps(&mut harness, 3);
    let wrote = |id: &str| id == "commands.batch" || id == "node.delete";
    assert!(!harness.state().host.sent.borrow().iter().any(|(id, _)| wrote(id)), "nothing is deleted there");
}

/// The group is there when the project has some, between the project and the shipped ones.
#[test]
fn the_tree_lists_the_libraries_of_other_folders() {
    assert!(line(&before(), "Added libraries").is_none());
    let mut harness = bench();
    let top = |name: &str| line(&harness, name).unwrap_or_else(|| panic!("no line {name}")).top();
    let tops = ["p", "main", "Added libraries", MEAS_LINE, "own", "within", "type Range", "Shipped libraries"].map(top);
    assert!(tops.is_sorted(), "{tops:?}");
    let own = with_role(&harness, "own", Role::TreeItem).unwrap();
    assert_eq!(own.accesskit_node().description().as_deref(), Some("Private: only its library can use it"));
    shot(&mut harness, "added-libraries");
    // A double click opens a function, read only, and its tab leads back to its line.
    let at = line(&harness, "within").unwrap().left_center() + egui::vec2(60.0, 0.0);
    super::constants::double_click(&mut harness, at);
    steps(&mut harness, 5);
    assert_eq!(harness.state().host.snapshot().view.main.function.as_deref(), Some("meas.within"));
    harness.state_mut().ide.ask("view.show_in_project");
    steps(&mut harness, 5);
    assert_eq!(keyed(&harness).as_deref(), Some("within"));
    // F2 and Delete on its line do nothing.
    for key in [Key::F2, Key::Delete] {
        press(&mut harness, key);
    }
    assert!(sent_with(&harness, "file.delete") == 0 && outside_as_it_was(&harness));
}

/// Its page has what that of a library of the project has, and nothing that writes.
#[test]
fn the_page_of_a_linked_library_is_read_only() {
    let mut harness = bench();
    open_menu(&mut harness, MEAS_LINE);
    shot(&mut harness, "linked-menu");
    choose_entry(&mut harness, "Open its page Enter");
    steps(&mut harness, 6);
    assert_eq!(harness.state().host.snapshot().view.main.library.as_deref(), Some(PAGE));
    for text in ["library of another folder: read only", "../bench_a/meas", "Voltage readings and limits for our benches", "0.1.0", "Near enough."] {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
    shot(&mut harness, "linked-page");
    for role in [Role::TextInput, Role::CheckBox, Role::ColorWell] {
        let fields = ["Name", "Version", "Description", "Licence", "Blocks", "The colour of its blocks"];
        let writes = |label: &str| label.starts_with("Private") || fields.contains(&label);
        let found = harness.query_all_by_role(role).filter_map(|node| node.accesskit_node().label()).find(|label| writes(label));
        assert_eq!(found, None, "{role:?}");
    }
    assert!(!has_button(&harness, "New function…"));
    press_button(&mut harness, "Edit the original in its window");
    assert!(asked(&mut harness).contains(&Outward::EditOriginal(PathBuf::from("/bench_a/meas"))));
    // The text of its manifest.
    execute(&mut harness, "view.set_view", &json!({ "file": PAGE, "view": "text" }));
    steps(&mut harness, 4);
    let text = harness.query_all_by_role(Role::MultilineTextInput).filter_map(|node| node.accesskit_node().value()).any(|text| text == MEAS);
    assert!(text, "{:?}", texts(&harness));
    assert!(outside_as_it_was(&harness));
}

/// Scenario 6, point 1: what the library holds, then the link, and nothing else.
#[test]
fn the_dialog_shows_the_library_then_links_it() {
    let mut harness = before();
    open_menu(&mut harness, "p");
    choose_entry(&mut harness, "Add library…");
    assert!(!enabled(&harness, "Add"), "no folder yet");
    shot(&mut harness, "add-library-empty");
    press_button(&mut harness, "Choose…");
    choose_folder(&mut harness, "/bench_a/meas");
    steps(&mut harness, 6);
    for text in
        ["Voltage readings and limits for our benches", "0.1.0", "1 public function.", "A change made in that folder changes this project too"]
    {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
    shot(&mut harness, "add-library");
    assert!(text_of(&harness, "/p/main.lcf") == ALONE && !there(&harness, "/p/labcraft.toml"), "nothing is written before the click");
    button(&harness, "Add meas").click();
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/labcraft.toml"), LINK);
    assert!(!has_button(&harness, "Add meas"), "the dialog closes");
    assert_eq!(keyed(&harness).as_deref(), Some(MEAS_LINE), "its line has the keyboard");
    undo(&mut harness);
    settle(&mut harness);
    assert!(!there(&harness, "/p/labcraft.toml") && outside_as_it_was(&harness));
}

/// The command palette opens the dialog, and no form.
#[test]
fn the_dialog_opens_from_the_palette() {
    let mut harness = before();
    run_in_palette(&mut harness, "Add library");
    steps(&mut harness, 3);
    type_folder(&mut harness, "../bench_a/meas");
    assert!(enabled(&harness, "Add meas"), "{:?}", texts(&harness));
}

/// Scenario 7, point 1, by the dialog.
#[test]
fn the_dialog_copies_the_library() {
    let mut harness = before();
    add_from(&mut harness, "../bench_a/meas");
    harness.get_by_label("Copy into the project").click();
    steps(&mut harness, 2);
    press_button(&mut harness, "Add meas");
    steps(&mut harness, 2);
    assert!(announced(&harness, "Copied meas into the project"), "{:?}", texts(&harness));
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/meas/within.lcf"), WITHIN);
    assert_eq!(keyed(&harness).as_deref(), Some("meas"));
    assert!(outside_as_it_was(&harness));
}

/// Scenario 6, point 7: said before the click, the button greyed, and nothing is written.
#[test]
fn the_dialog_says_what_stops_a_library_before_the_click() {
    let leaf = "labcraft 1\n\nfn f() -> () {}\n";
    let dsp = "labcraft 1\n\nuse dsp\n\nfn f(x: f64) -> (y: f64) {\n    y = dsp.gain(x)\n}\n";
    for (folder, file, text, why) in [
        ("/none", "/other/f.lcf", leaf, "there is no folder"),
        ("/empty", "/empty/notes.txt", "", "the folder holds no library"),
        ("/all/core", "/all/core/f.lcf", leaf, "is the name of a library of LabCraft"),
        ("/all/filters", "/all/filters/f.lcf", dsp, "uses the library `dsp`, which it does not find here"),
    ] {
        let mut harness = before();
        harness.state().host.memory.put(file, text);
        add_from(&mut harness, folder);
        assert!(shows(&harness, why), "{folder}: {:?}", texts(&harness));
        let adds = harness.query_all_by_role(Role::Button).filter(|node| node.accesskit_node().label().is_some_and(|label| label == "Add"));
        assert!(adds.map(|add| add.accesskit_node().is_disabled()).eq([true]), "{folder}: the button is greyed");
        press(&mut harness, Key::Enter);
        assert_eq!(sent_with(&harness, "library.add"), 0, "{folder}");
        // The next folder does not keep what was said of this one.
        type_folder(&mut harness, "/bench_a/meas");
        assert!(!shows(&harness, why) && enabled(&harness, "Add meas"), "{folder}, then another: {:?}", texts(&harness));
        press(&mut harness, Key::Escape);
        assert!(!has_button(&harness, "Add meas") && !there(&harness, "/p/labcraft.toml"));
    }
    let mut harness = bench();
    add_from(&mut harness, "../bench_a/meas");
    assert!(shows(&harness, "is in the `dependencies` of the project already"), "{:?}", texts(&harness));
    shot(&mut harness, "add-library-stopped");
}

/// An answer for a folder given before is not shown for the next one.
#[test]
fn a_folder_typed_is_looked_at_once_the_keys_stop() {
    let mut harness = before();
    open_menu(&mut harness, "p");
    choose_entry(&mut harness, "Add library…");
    for letter in "../bench_a/meas".chars() {
        harness.event(egui::Event::Text(letter.to_string()));
        steps(&mut harness, 1);
    }
    let looked = sent_with(&harness, "library.look");
    assert!(looked <= 1, "{looked}: a folder is not looked at for each letter");
    steps(&mut harness, 40);
    assert!(enabled(&harness, "Add meas"), "{:?}", texts(&harness));
    harness.event(egui::Event::Text("x".to_owned()));
    steps(&mut harness, 1);
    assert!(!enabled(&harness, "Add") && !shows(&harness, "1 public function."), "what was said of `meas` goes at once");
}

/// The answer to a folder given before comes late: it is not shown for the next one, nor taken for an answer on the project as it is now.
#[test]
fn a_late_answer_is_of_its_own_folder() {
    let mut harness = before();
    *harness.state().host.hold.borrow_mut() = Some("library.look");
    add_from(&mut harness, "../bench_a/meas");
    type_folder(&mut harness, "../none");
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 8);
    assert!(shows(&harness, "there is no folder") && !shows(&harness, "1 public function."), "{:?}", texts(&harness));
    // The project changes while the folder is looked at.
    *harness.state().host.hold.borrow_mut() = Some("library.look");
    type_folder(&mut harness, "../bench_a/meas");
    let looked = sent_with(&harness, "library.look");
    harness.state().host.memory.put("/p/labcraft.toml", LINK);
    settle(&mut harness);
    *harness.state().host.hold.borrow_mut() = None;
    harness.state().host.release();
    steps(&mut harness, 8);
    assert_eq!(sent_with(&harness, "library.look"), looked + 1, "asked again");
    assert!(shows(&harness, "is in the `dependencies` of the project already"), "{:?}", texts(&harness));
}

/// A folder mended after it was refused is looked at again: chosen once more, or by Enter.
#[test]
fn a_folder_that_was_refused_is_looked_at_again() {
    let mut harness = before();
    add_from(&mut harness, "/late");
    assert!(shows(&harness, "there is no folder"), "{:?}", texts(&harness));
    harness.state().host.memory.put("/late/f.lcf", "labcraft 1\n\nfn f() -> () {}\n");
    press(&mut harness, Key::Enter);
    steps(&mut harness, 4);
    assert!(enabled(&harness, "Add late") && sent_with(&harness, "library.add") == 0, "{:?}", texts(&harness));
    harness.state().host.memory.remove_file(std::path::Path::new("/late/f.lcf")).unwrap();
    for there in [false, true] {
        if there {
            harness.state().host.memory.put("/late/f.lcf", "labcraft 1\n\nfn f() -> () {}\n");
        }
        press_button(&mut harness, "Choose…");
        choose_folder(&mut harness, "/late");
        steps(&mut harness, 4);
        assert_eq!(has_button(&harness, "Add late"), there, "{:?}", texts(&harness));
    }
}

/// What the session answers to `Add` once the dialog is closed, opened again or on another folder is said in the status bar, and nothing of it
/// in the dialog.
#[test]
fn a_late_refusal_is_said_outside_the_dialog() {
    let add = |harness: &mut Harness<'_, State>, gone: bool| {
        add_from(harness, "/bench_a/meas");
        *harness.state().host.hold.borrow_mut() = Some("library.add");
        if gone {
            for (path, _) in OUTSIDE {
                harness.state().host.memory.remove_file(std::path::Path::new(path)).unwrap();
            }
        }
        press_button(harness, "Add meas");
    };
    let why = "the folder holds no library";
    let mut harness = before();
    add(&mut harness, true);
    press(&mut harness, Key::Escape);
    harness.state().host.release();
    steps(&mut harness, 2);
    assert!(announced(&harness, why), "closed: {:?}", texts(&harness));

    let mut harness = before();
    harness.state().host.memory.put("/other/f.lcf", "labcraft 1\n\nfn f() -> () {}\n");
    add(&mut harness, true);
    with_role(&harness, "Folder of the library", Role::TextInput).unwrap().click();
    steps(&mut harness, 2);
    type_folder(&mut harness, "/other");
    harness.state().host.release();
    steps(&mut harness, 2);
    assert!(announced(&harness, why) && enabled(&harness, "Add other"), "another folder: {:?}", texts(&harness));
    let said = texts(&harness).iter().filter(|text| text.contains(why)).count();
    assert_eq!(said, super::messages::announced(&harness).iter().filter(|text| text.contains(why)).count(), "{:?}", texts(&harness));

    // Added at last, the dialog that was opened again stays.
    let mut harness = before();
    add(&mut harness, false);
    press(&mut harness, Key::Escape);
    add_from(&mut harness, "/other");
    harness.state().host.release();
    settle(&mut harness);
    assert!(text_of(&harness, "/p/labcraft.toml") == LINK && has_button(&harness, "Add"), "{:?}", texts(&harness));
    press(&mut harness, Key::Escape);
    steps(&mut harness, 3);
    assert_eq!(keyed(&harness).as_deref(), Some(MEAS_LINE), "its line has the keyboard once the dialog is closed");
}

/// Scenario 7, points 1 and 4, by the menu of the line.
#[test]
fn a_link_becomes_a_copy_and_undo_gives_it_back() {
    let mut harness = bench();
    open_menu(&mut harness, MEAS_LINE);
    choose_entry(&mut harness, "Copy into the project");
    steps(&mut harness, 2);
    assert!(announced(&harness, "Copied meas into the project: it no longer follows ../bench_a/meas"), "{:?}", texts(&harness));
    settle(&mut harness);
    assert!(line(&harness, "Added libraries").is_none() && line(&harness, "meas").is_some() && !there(&harness, "/p/labcraft.toml"));
    assert_eq!((text_of(&harness, "/p/main.lcf"), text_of(&harness, "/p/meas/within.lcf")), (MAIN.to_owned(), WITHIN.to_owned()));
    undo(&mut harness);
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/labcraft.toml"), LINK);
    assert!(!there(&harness, "/p/meas/within.lcf") && outside_as_it_was(&harness));
}

/// Scenario 7, point 3: two libraries that use a third one are copied in one step.
#[test]
fn a_copy_that_another_library_needs_too_offers_to_copy_both() {
    let uses = |name: &str| format!("labcraft 1\n\nuse dsp\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = dsp.gain(x)\n}}\n");
    let (low, high) = (uses("low"), uses("high"));
    let mut harness = bench_with(&[
        ("/p/labcraft.toml", "[dependencies]\nfilters = { path = \"../filters\" }\ntools = { path = \"../tools\" }\n"),
        ("/p/main.lcf", ALONE),
        ("/dsp/gain.lcf", "labcraft 1\n\nfn gain(x: f64) -> (y: f64) {\n    y = x\n}\n"),
        ("/filters/labcraft.toml", "[dependencies]\ndsp = { path = \"../dsp\" }\n"),
        ("/filters/low.lcf", &low),
        ("/tools/labcraft.toml", "[dependencies]\ndsp = { path = \"../dsp\" }\n"),
        ("/tools/high.lcf", &high),
    ]);
    let copy = |harness: &mut Harness<'_, State>| {
        open_menu(harness, "filters  linked");
        choose_entry(harness, "Copy into the project");
        steps(harness, 4);
    };
    copy(&mut harness);
    assert!(shows(&harness, "A library that comes with filters is used by tools too"), "{:?}", texts(&harness));
    shot(&mut harness, "copy-both");
    press_button(&mut harness, "Cancel");
    // The dialog `Add library` says the way, for one that is not linked yet.
    harness.state().host.memory.put("/late/labcraft.toml", "[dependencies]\ndsp = { path = \"../dsp\" }\n");
    harness.state().host.memory.put("/late/low.lcf", low.as_str());
    add_from(&mut harness, "/late");
    let way = "A library that comes with late is used by filters and tools too. Link late first";
    assert!(shows(&harness, way) && enabled(&harness, "Add late"), "{:?}", texts(&harness));
    press(&mut harness, Key::Escape);
    assert!(!has_button(&harness, "Copy both") && !there(&harness, "/p/dsp/gain.lcf"));
    // The same from the command palette, by its name.
    run_in_palette(&mut harness, "library.copy_into_project {\"names\": [\"filters\"]}");
    steps(&mut harness, 4);
    press_button(&mut harness, "Copy both");
    settle(&mut harness);
    for file in ["/p/filters/low.lcf", "/p/tools/high.lcf", "/p/dsp/gain.lcf"] {
        assert!(there(&harness, file), "{file}");
    }
    undo(&mut harness);
    settle(&mut harness);
    assert!(!there(&harness, "/p/dsp/gain.lcf"), "one step");
}

/// However many libraries need the same one, the buttons stay in the window.
#[test]
fn a_question_on_many_libraries_keeps_its_buttons() {
    let mut files = vec![("/dsp/gain.lcf".to_owned(), "labcraft 1\n\nfn gain(x: f64) -> (y: f64) {\n    y = x\n}\n".to_owned())];
    let mut manifest = "[dependencies]\n".to_owned();
    let long = "with_a_long_name_".repeat(5);
    for at in 0..60 {
        let name = format!("{long}{at}");
        manifest.push_str(&format!("{name} = {{ path = \"../{name}\" }}\n"));
        files.push((format!("/{name}/labcraft.toml"), "[dependencies]\ndsp = { path = \"../dsp\" }\n".to_owned()));
        files.push((format!("/{name}/f.lcf"), "labcraft 1\n\nuse dsp\n\nfn f(x: f64) -> (y: f64) {\n    y = dsp.gain(x)\n}\n".to_owned()));
    }
    files.extend([("/p/labcraft.toml".to_owned(), manifest), ("/p/main.lcf".to_owned(), ALONE.to_owned())]);
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let mut harness = bench_with(&files);
    open_menu(&mut harness, &format!("{long}0  linked"));
    choose_entry(&mut harness, "Copy into the project");
    steps(&mut harness, 4);
    let window = harness.ctx.content_rect();
    for name in ["Copy all 60", "Cancel"] {
        let at = button(&harness, name).rect();
        assert!(window.contains_rect(at), "{name}: {at:?} in {window:?}");
    }
}

/// An entry whose name the project has already is not said "not found": its page and its menu say why.
#[test]
fn a_library_whose_name_is_taken_says_it() {
    let mut harness = bench_with(&[("/p/labcraft.toml", LINK), ("/p/main.lcf", ALONE), ("/p/meas/within.lcf", WITHIN)]);
    open_menu(&mut harness, "meas  not linked");
    assert!(menu_entry(&harness, "Copy into the project").accesskit_node().is_disabled());
    choose_entry(&mut harness, "Open its page Enter");
    steps(&mut harness, 4);
    for text in ["The library meas is not linked:", "`meas` is the name of a folder of the project too: one name is one library"] {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
    assert!(!shows(&harness, "not found") && !has_button(&harness, "Choose its folder…"));
    // `Inspector` and `Help` say it too.
    for text in ["Not linked", "A library of another folder that this project cannot use now."] {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
    press_button(&mut harness, "Remove the link");
    settle(&mut harness);
    assert!(!there(&harness, "/p/labcraft.toml") && there(&harness, "/p/meas/within.lcf"));
}

/// Scenario 8, points 1 and 2: one error, what to do, and the two gestures.
#[test]
fn a_library_that_is_not_found_is_chosen_elsewhere_or_taken_out() {
    let lost = || {
        let mut harness = bench_with(&[("/p/labcraft.toml", LOST), ("/p/main.lcf", MAIN)]);
        // The panel has room for its problem, and what it offers.
        harness.state().host.memory.remove_file(std::path::Path::new("/p/broken.lcf")).unwrap();
        settle(&mut harness);
        harness
    };
    let mut harness = lost();
    assert!(line(&harness, "meas  not found").is_some());
    let report = harness.state().host.snapshot().view.report.clone().unwrap();
    let found = report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str());
    assert_eq!(found.collect::<Vec<_>>(), ["LC0109"], "`main`, which calls it, has no error of its own");
    problems(&mut harness);
    assert!(shows(&harness, "Ask whoever gave you this project for the folder meas, then choose it here."), "{:?}", texts(&harness));
    shot(&mut harness, "not-found");
    press_button(&mut harness, "Choose its folder…");
    // A folder that holds another library is refused, and the status bar says why.
    harness.state().host.memory.put("/other/labcraft.toml", "name = \"other\"\n");
    choose_folder(&mut harness, "/other");
    steps(&mut harness, 4);
    assert!(announced(&harness, "the library there is `other`, not `meas`: `library.add` adds it"), "{:?}", texts(&harness));
    assert_eq!(text_of(&harness, "/p/labcraft.toml"), LOST);
    press_button(&mut harness, "Choose its folder…");
    choose_folder(&mut harness, "/bench_a/meas");
    settle(&mut harness);
    assert_eq!(text_of(&harness, "/p/labcraft.toml"), LINK);
    assert!(harness.state().host.snapshot().view.errors == 0 && !has_button(&harness, "Choose its folder…"));

    let mut harness = lost();
    problems(&mut harness);
    press_button(&mut harness, "Remove the link");
    settle(&mut harness);
    assert!(!there(&harness, "/p/labcraft.toml") && line(&harness, "Added libraries").is_none());
}

/// The page of one that is not found says it too, with the same gestures, and follows the folder chosen.
#[test]
fn the_page_of_a_library_that_is_not_found_says_what_to_do() {
    let mut harness = bench_with(&[("/p/labcraft.toml", LOST), ("/p/main.lcf", MAIN)]);
    open_menu(&mut harness, "meas  not found");
    for entry in ["Copy into the project", "Edit the original in its window"] {
        assert!(menu_entry(&harness, entry).accesskit_node().is_disabled(), "{entry}: there is nothing there");
    }
    choose_entry(&mut harness, "Open its page Enter");
    steps(&mut harness, 4);
    for text in ["The library meas is not at ../gone/meas.", "Not found", "A library of another folder that this project cannot use now."] {
        assert!(shows(&harness, text), "{text}: {:?}", texts(&harness));
    }
    press_button(&mut harness, "Choose its folder…");
    choose_folder(&mut harness, "/bench_a/meas");
    settle(&mut harness);
    assert!(shows(&harness, "library of another folder: read only"), "{:?}", texts(&harness));
}

/// Scenario 6, point 6: said once, and a click opens the page; a library that only another one names has none.
#[test]
fn a_library_that_changed_while_the_project_was_closed_is_said() {
    let mut harness = bench();
    harness.state_mut().ide.libraries_changed(vec!["meas".to_owned()]);
    steps(&mut harness, 3);
    let said = "meas changed since you last opened this project. Open its page";
    assert!(announced(&harness, said), "{:?}", texts(&harness));
    shot(&mut harness, "changed");
    press_button(&mut harness, said);
    steps(&mut harness, 4);
    assert_eq!(harness.state().host.snapshot().view.main.library.as_deref(), Some(PAGE));
    assert!(!announced(&harness, said));
    harness.state_mut().ide.libraries_changed(vec!["dsp".to_owned()]);
    steps(&mut harness, 3);
    let said = "dsp changed since you last opened this project";
    assert!(announced(&harness, said) && !has_button(&harness, said));
}

/// On the web, where the page reads no folder of the disk, what needs one is greyed, and says why.
#[test]
fn the_page_of_the_web_offers_no_folder() {
    let mut harness = bench_with(&[("/p/labcraft.toml", LOST), ("/p/main.lcf", MAIN)]);
    harness.state_mut().start.in_memory = true;
    steps(&mut harness, 3);
    open_menu(&mut harness, "p");
    assert!(menu_entry(&harness, "Add library…").accesskit_node().is_disabled());
    press(&mut harness, Key::Escape);
    harness.state_mut().ide.ask("library.add");
    steps(&mut harness, 2);
    assert!(announced(&harness, "The web page cannot read a folder outside the project"), "{:?}", texts(&harness));
    problems(&mut harness);
    assert!(!has_button(&harness, "Choose its folder…") && has_button(&harness, "Remove the link"));
}
