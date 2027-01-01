//! `library.describe` through the session (commands.md 6.7; points 3 and 6 of scenario 2, and scenario 4, of acceptance-0.10.0.md). The
//! values expected are worked out by hand from the texts below.

use super::members::project;
use super::*;
use crate::view::Opened;

const MANIFEST: &str = "name = \"meas\"\nversion = \"1.2.0\"\ndescription = \"Readings\"\nlicense = \"MIT\"\nprivate = [\"to_volts\", \"Range\"]\n\n[mask]\nband = \"MEAS\"\ncolor = \"#2F6F5E\"\n";
const TO_VOLTS: &str = "labcraft 1\n\n/// Gives the unit volt.\n///\n/// More of it.\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nuse core\nuse meas.raw\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    twice = meas.raw.twice(raw)\n    volts = to_volts(twice)\n}\n";
const TWICE: &str = "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = x\n}\n";
const RANGE: &str = "labcraft 1\n\n/// How far.\ntype Range = enum { Low, High }\n";
const CHECK: &str = "labcraft 1\n\nuse meas\n\nfn check_charger(raw: f64) -> (volts: f64) {\n    volts = meas.read_volts(raw)\n}\n";
/// Two calls of the private function and its private type: three errors, `LC2027` each.
const QUICK: &str = "labcraft 1\n\nuse meas\n\nfn quick_look(raw: f64, range: meas.Range) -> (volts: f64) {\n    once = meas.to_volts(raw)\n    volts = meas.to_volts(once)\n}\n";

fn bench() -> (Session, Arc<Memory>) {
    project(&[
        ("check_charger.lcf", CHECK),
        ("quick_look.lcf", QUICK),
        ("meas/labcraft.toml", MANIFEST),
        ("meas/to_volts.lcf", TO_VOLTS),
        ("meas/read_volts.lcf", READ_VOLTS),
        ("meas/Range.lct", RANGE),
        ("meas/raw/twice.lcf", TWICE),
    ])
}

fn described(session: &mut Session, folder: &str) -> Value {
    ok(session, "library.describe", json!({ "folder": folder }))
}

#[test]
fn a_library_says_its_head_what_it_holds_and_who_uses_it() {
    let (mut session, _) = bench();
    let said = described(&mut session, "meas");
    let expected = json!({
        "folder": "meas",
        "file": "meas/labcraft.toml",
        "name": "meas",
        "manifest": true,
        "text": MANIFEST,
        "unread": null,
        "version": "1.2.0",
        "description": "Readings",
        "license": "MIT",
        "band": "MEAS",
        "color": "#2F6F5E",
        "copied_from": null,
        "functions": [
            { "name": "read_volts", "file": "meas/read_volts.lcf", "doc": null, "private": false, "reads": true, "outside": [], "outside_count": 0 },
            { "name": "to_volts", "file": "meas/to_volts.lcf", "doc": "Gives the unit volt.", "private": true, "reads": true,
              "outside": [{ "function": "quick_look", "file": "quick_look.lcf", "errors": 2 }], "outside_count": 1 },
        ],
        "types": [
            { "name": "Range", "file": "meas/Range.lct", "doc": "How far.", "private": true, "reads": true,
              "outside": [{ "function": "quick_look", "file": "quick_look.lcf", "errors": 1 }], "outside_count": 1 },
        ],
        "uses": [{ "library": "meas.raw", "from": "project", "folder": "meas/raw" }],
        "used_by": [
            { "function": "check_charger", "file": "check_charger.lcf", "names": ["read_volts"], "private": [] },
            { "function": "quick_look", "file": "quick_look.lcf", "names": [], "private": ["Range", "to_volts"] },
        ],
        "truncated": false,
    });
    assert_eq!(said, expected);
}

/// The number of errors is that of `check`: what the page says and what `Problems` lists do not drift apart.
#[test]
fn the_errors_of_the_page_are_those_of_check() {
    let (mut session, _) = bench();
    let said = described(&mut session, "meas");
    let lists = ["functions", "types"].map(|list| said[list].as_array().cloned().unwrap_or_default()).concat();
    let errors: u64 =
        lists.iter().flat_map(|entry| entry["outside"].as_array().cloned().unwrap_or_default()).filter_map(|by| by["errors"].as_u64()).sum();
    let checked = ok(&mut session, "library.check", json!({}));
    let private = checked["diagnostics"].as_array().into_iter().flatten().filter(|found| found["code"] == "LC2027").count();
    assert_eq!((errors, private), (3, 3), "{checked}");
}

/// Twelve more files call `to_volts`: ten are named, and the count says all thirteen. Of 201 libraries used, 200 and `truncated`.
#[test]
fn long_lists_are_cut_and_say_so() {
    let (mut session, memory) = bench();
    for nth in 0..12 {
        let text = format!("labcraft 1\n\nuse meas\n\nfn look_{nth:02}(raw: f64) -> (volts: f64) {{\n    volts = meas.to_volts(raw)\n}}\n");
        memory.put(format!("/p/look_{nth:02}.lcf"), text.as_str());
    }
    session.files_changed();
    let said = described(&mut session, "meas");
    let to_volts = &said["functions"][1];
    assert_eq!((to_volts["outside"].as_array().map(Vec::len), &to_volts["outside_count"]), (Some(10), &json!(13)));
    assert_eq!(said["truncated"], json!(false), "the count says it");
    let uses: String = (0..201).map(|nth| format!("use gone_{nth:03}\n")).collect();
    memory.put("/p/meas/many.lcf", format!("labcraft 1\n\n{uses}\nfn many() -> (y: f64) {{\n    y = 1.0\n}}\n").as_str());
    session.files_changed();
    let said = described(&mut session, "meas");
    assert_eq!((said["uses"].as_array().map(Vec::len), &said["truncated"]), (Some(200), &json!(true)));
    assert_eq!(said["uses"][0], json!({ "library": "gone_000", "from": "missing", "folder": null }));
}

#[test]
fn a_library_without_a_manifest_and_one_that_does_not_read_are_described() {
    let (mut session, memory) = bench();
    let said = described(&mut session, "meas/raw");
    assert_eq!((&said["name"], &said["manifest"], &said["unread"], &said["version"]), (&json!("raw"), &json!(false), &Value::Null, &Value::Null));
    assert_eq!(said["used_by"], json!([{ "function": "meas.read_volts", "file": "meas/read_volts.lcf", "names": ["twice"], "private": [] }]));
    memory.put("/p/meas/labcraft.toml", "name = ");
    memory.put("/p/meas/broken.lcf", "fn {");
    session.files_changed();
    let said = described(&mut session, "meas");
    assert!(said["unread"].as_str().is_some_and(|why| why.starts_with("it is not TOML: ")), "{said}");
    assert_eq!((&said["name"], &said["manifest"]), (&json!("meas"), &json!(true)));
    let broken =
        json!({ "name": "broken", "file": "meas/broken.lcf", "doc": null, "private": false, "reads": false, "outside": [], "outside_count": 0 });
    assert_eq!(said["functions"][0], broken);
    // One that `check` does not read, as it says it: the library is described all the same.
    memory.put("/p/meas/labcraft.toml", vec![0x6e, 0xff]);
    session.files_changed();
    let latin = described(&mut session, "meas");
    assert_eq!((&latin["unread"], &latin["manifest"], &latin["text"]), (&json!("it is not UTF-8"), &json!(true), &Value::Null));
    assert_eq!((&latin["functions"], &latin["name"]), (&said["functions"], &json!("meas")));
    memory.remove_file(std::path::Path::new("/p/meas/labcraft.toml")).unwrap();
    memory.put("/elsewhere.toml", "version = \"9.9.9\"\n");
    memory.put_link("/p/meas/labcraft.toml", "/elsewhere.toml");
    session.files_changed();
    let link = described(&mut session, "meas");
    assert_eq!((&link["unread"], &link["version"], &link["text"]), (&json!("a symbolic link is not followed"), &Value::Null, &Value::Null));
}

#[test]
fn a_copy_says_where_it_comes_from_as_the_project_sees_it() {
    let (mut session, memory) = bench();
    memory.put("/p/meas/labcraft.toml", "copied_from = { path = \"../../bench_a/meas\", version = \"1.2.0\" }\n");
    session.files_changed();
    assert_eq!(described(&mut session, "meas")["copied_from"], json!({ "path": "../bench_a/meas", "version": "1.2.0" }));
    memory.put("/p/meas/labcraft.toml", "copied_from = {}\n");
    session.files_changed();
    assert_eq!(described(&mut session, "meas")["copied_from"], json!({ "path": null, "version": null }));
}

#[test]
fn the_root_of_a_project_and_a_folder_of_nothing_are_no_library() {
    let (mut session, memory) = bench();
    memory.put_folder("/p/empty");
    session.files_changed();
    let error = refused(&mut session, &Author::User, "library.describe", json!({ "folder": "empty" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("folder")));
}

fn library(file: &str) -> Opened {
    Opened::Library(file.to_owned())
}

/// The bench shown in a window.
fn shown() -> (Session, Arc<Memory>) {
    let (mut session, memory) = bench();
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    (session, memory)
}

fn tab_of(session: &mut Session, at: usize) -> Value {
    ok(session, "view.get_state", json!({}))["windows"][0]["tabs"][at].clone()
}

/// Each folder that holds a program or a manifest has a page, and not the root of a project (ide.md 3).
#[test]
fn the_libraries_with_a_page_are_listed() {
    let (mut session, memory) = shown();
    let listed = |session: &Session| -> Vec<(String, String)> {
        session.view().libraries.iter().map(|listed| (listed.name.clone(), listed.file.clone())).collect()
    };
    let pair = |name: &str, file: &str| (name.to_owned(), file.to_owned());
    let of_bench = [pair("meas", "meas/labcraft.toml"), pair("raw", "meas/raw/labcraft.toml")];
    assert_eq!(listed(&session), of_bench);
    // One made empty has its line and its page at once; a folder of folders has none.
    ok(&mut session, "library.create", json!({ "path": "tools/supply" }));
    session.files_changed();
    assert_eq!(listed(&session), [&of_bench[..], &[pair("supply", "tools/supply/labcraft.toml")]].concat());
    ok(&mut session, "history.undo", json!({}));
    session.files_changed();
    assert_eq!(listed(&session), of_bench);
    // A name makes a library of the root (spec 4.2), and a manifest that does not read may hold one.
    memory.put("/p/labcraft.toml", "version = \"1.0.0\"\n");
    session.files_changed();
    assert_eq!(listed(&session), of_bench);
    for (manifest, name) in [("name = \"bench_a\"\n", "bench_a"), ("name = ", "p")] {
        memory.put("/p/labcraft.toml", manifest);
        session.files_changed();
        assert_eq!(listed(&session), [&[pair(name, "labcraft.toml")], &of_bench[..]].concat());
    }
}

/// What the window says of a name as it is typed is what `library.create` says of it, for all that the files of the project tell.
#[test]
fn a_name_judged_as_it_is_typed_is_judged_as_the_command_judges_it() {
    let (mut session, _) = bench();
    let files = ["check_charger.lcf", "meas/to_volts.lcf", "meas/raw/twice.lcf"];
    for path in ["meas", "Meas", "meas/raw", "meas/RAW", "core", "meas/core", "2nd", "a b", "supply", "meas/supply", "raw"] {
        let typed = crate::new_library_refused(path, files, ["scpi", "visa.sim"]);
        let refusal = session.execute("library.create", &json!({ "path": path })).err().map(|error| error.message);
        assert_eq!(typed, refusal, "{path}");
        assert_eq!(typed.is_none(), ["supply", "meas/supply", "raw"].contains(&path), "{path}");
    }
    for shipped in ["scpi", "visa"] {
        let refused = crate::new_library_refused(shipped, files, ["scpi", "visa.sim"]);
        assert_eq!(refused, Some(format!("`{shipped}` is the name of a library of LabCraft: choose another name")));
    }
}

/// The tab of a library is named by its manifest, there or not, as that of a type is by its file.
#[test]
fn a_library_opens_in_a_tab_named_by_its_manifest() {
    let (mut session, memory) = shown();
    let file = "meas/raw/labcraft.toml";
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": file })), json!({ "library": "raw", "file": file }));
    assert_eq!((session.view().main.tab(), session.view().main.drawing.is_none()), (Some(library(file)), true));
    let page = json!({ "kind": "library", "function": null, "file": file, "view": "page", "split": null, "divider": null });
    assert_eq!(tab_of(&mut session, 1), page);
    for (view, split) in [("diagram", None), ("type", None), ("page", Some("text"))] {
        let error = refused(&mut session, &Author::User, "view.set_view", json!({ "file": file, "view": view, "split": split }));
        assert_eq!(error.code, "params.invalid", "{view}");
    }
    for view in ["text", "page", "text"] {
        ok(&mut session, "view.set_view", json!({ "file": file, "view": view }));
        assert_eq!(tab_of(&mut session, 1)["view"], view);
    }
    // In its own window and back, on the view that it had.
    ok(&mut session, "view.detach", json!({ "file": file }));
    assert_eq!(session.view().detached.iter().map(|shown| shown.tab()).collect::<Vec<_>>(), [Some(library(file))]);
    ok(&mut session, "view.dock", json!({ "file": file }));
    assert_eq!(tab_of(&mut session, 1)["view"], "text");
    ok(&mut session, "view.close_function", json!({ "file": file }));
    assert_eq!(session.view().opened.len(), 1);
    // The root of a project has no page, and a manifest that does not read opens on its text.
    let error = refused(&mut session, &Author::User, "view.show_file", json!({ "file": "labcraft.toml" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("file")));
    memory.put("/p/meas/labcraft.toml", "name = ");
    session.files_changed();
    ok(&mut session, "view.show_file", json!({ "file": "meas/labcraft.toml" }));
    assert_eq!(tab_of(&mut session, 1)["view"], "text");
}

/// A rename takes the tab with it, and so do its undo and its redo: that of a library under it too (ide.md 4).
#[test]
fn the_tabs_of_a_library_renamed_follow_it() {
    let (mut session, _) = shown();
    for file in ["meas/labcraft.toml", "meas/raw/labcraft.toml"] {
        ok(&mut session, "view.show_file", json!({ "file": file }));
    }
    ok(&mut session, "view.set_view", json!({ "file": "meas/labcraft.toml", "view": "text" }));
    ok(&mut session, "view.detach", json!({ "file": "meas/labcraft.toml" }));
    let tabs = |session: &Session| (session.view().main.tab(), session.view().detached.first().and_then(|shown| shown.tab()));
    let before = (Some(library("meas/raw/labcraft.toml")), Some(library("meas/labcraft.toml")));
    let after = (Some(library("readings/raw/labcraft.toml")), Some(library("readings/labcraft.toml")));
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "readings" }));
    assert_eq!(tabs(&session), after);
    assert_eq!(ok(&mut session, "view.get_state", json!({}))["windows"][1]["tabs"][0]["view"], "text", "on the view it had");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(tabs(&session), before);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(tabs(&session), after);
}

/// A library that undo takes away closes its tab, and Back passes over it.
#[test]
fn the_tab_of_a_library_that_goes_closes() {
    let (mut session, _) = shown();
    ok(&mut session, "library.create", json!({ "path": "supply" }));
    let from = json!({ "function": "check_charger" });
    ok(&mut session, "view.show_file", json!({ "file": "supply/labcraft.toml", "jump": from }));
    assert_eq!(ok(&mut session, "view.back", json!({})), json!({ "function": "check_charger" }));
    assert_eq!(ok(&mut session, "view.forward", json!({})), json!({ "file": "supply/labcraft.toml" }));
    ok(&mut session, "history.undo", json!({}));
    session.files_changed();
    assert_eq!((session.view().opened.len(), session.view().main.function.as_deref()), (1, Some("check_charger")));
    assert!(session.view().jumps.forward.is_empty());
}

/// A change of the user to the library in preview keeps its tab (ide.md 3).
#[test]
fn a_change_of_the_library_in_preview_keeps_its_tab() {
    for (command, params) in [
        ("library.set_manifest", json!({ "folder": "meas", "version": "1.3.0" })),
        ("library.set_private", json!({ "folder": "meas", "name": "read_volts", "private": true })),
        ("library.rename", json!({ "folder": "meas", "name": "readings" })),
    ] {
        let (mut session, _) = shown();
        ok(&mut session, "view.show_file", json!({ "file": "meas/labcraft.toml", "preview": true }));
        assert_eq!(session.view().preview, Some(library("meas/labcraft.toml")));
        ok(&mut session, command, params);
        assert_eq!(session.view().preview, None, "{command}");
    }
}
