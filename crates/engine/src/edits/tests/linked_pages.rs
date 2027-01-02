//! What the window knows of the libraries of other folders (ide.md 3 and 4; scenarios 6 to 8 of acceptance-0.10.0.md): the list of
//! `dependencies`, and the page of one, read only. The library is that of `linking.rs`; what is expected is worked out by hand from it.

use super::library::refused_with;
use super::linking::{LINK, TWICE, bench_b, chain, leaf, outside};
use super::*;
use crate::view::{LinkedLibrary, ListedLibrary, Opened};

const PAGE: &str = "<linked>/meas/labcraft.toml";

/// What `text = 3` is refused for (spec 4.3).
const NO_PATH: &str = "`text` must be a table, `text = { path = \"../bench_a/meas\" }`, and is integer (4.3)";

fn opened(files: &[(&str, &str)]) -> (Session, Arc<Memory>) {
    let (mut session, memory) = bench_b(files);
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    (session, memory)
}

fn remove(memory: &Memory, path: &str) {
    memory.remove_file(std::path::Path::new(path)).unwrap();
}

fn library(name: &str, path: Option<&str>, place: Option<&str>, version: Option<&str>) -> LinkedLibrary {
    let folder = format!("<linked>/{name}");
    LinkedLibrary {
        page: ListedLibrary { name: name.to_owned(), file: format!("{folder}/labcraft.toml"), folder, unread: None },
        path: path.map(str::to_owned),
        place: place.map(PathBuf::from),
        refused: None,
        version: version.map(str::to_owned),
    }
}

#[test]
fn the_window_lists_each_entry_of_dependencies_found_or_not() {
    // `core` is never read (`LC0110`), and `text` gives no path (`LC0108`).
    let manifest = "[dependencies]\ntext = 3\nmeas = { path = \"../bench_a/meas\" }\ngone = { path = \"../gone\" }\ncore = { path = \"../core\" }\n";
    let (mut session, memory) = opened(&[("labcraft.toml", manifest)]);
    let meas = library("meas", Some("../bench_a/meas"), Some("/bench_a/meas"), Some("1.2.0"));
    let no_path = LinkedLibrary { refused: Some(NO_PATH.to_owned()), ..library("text", None, None, None) };
    assert_eq!(session.view().linked, [library("gone", Some("../gone"), None, None), meas.clone(), no_path]);
    // Used or not, and as the folder is now.
    remove(&memory, "/p/check_supply.lcf");
    memory.put("/gone/f.lcf", TWICE.replace("twice", "f"));
    session.files_changed();
    assert_eq!(session.view().linked[..2], [library("gone", Some("../gone"), Some("/gone"), None), meas]);
    ok(&mut session, "library.copy_into_project", json!({ "names": ["meas"] }));
    session.files_changed();
    assert!(session.view().linked_of(PAGE).is_none() && session.view().library_of("meas/labcraft.toml").is_some());
}

/// An entry whose folder is there, but whose name the project has already: it is not "not found".
#[test]
fn an_entry_whose_name_is_taken_says_it() {
    let (session, _) = opened(&[("labcraft.toml", LINK), ("meas/f.lcf", &leaf("f"))]);
    let why = "`meas` is the name of a folder of the project too: one name is one library (4.3)";
    let taken = LinkedLibrary { refused: Some(why.to_owned()), ..library("meas", Some("../bench_a/meas"), None, None) };
    assert_eq!(session.view().linked, [taken]);
}

/// Scenario 6, points 3 and 4: the page is that of a library of the project, and nothing of it is written from here.
#[test]
fn the_page_of_a_linked_library_says_what_it_holds_where_it_is() {
    let (mut session, memory) = opened(&[("labcraft.toml", LINK)]);
    let there = outside(&memory);
    let said = ok(&mut session, "library.describe", json!({ "folder": "<linked>/meas" }));
    let member = |name: &str, private: bool| {
        let file = format!("<linked>/meas/{name}.lcf");
        json!({ "name": name, "file": file, "doc": null, "private": private, "reads": true, "outside": [], "outside_count": 0 })
    };
    assert_eq!((&said["folder"], &said["file"], &said["name"]), (&json!("<linked>/meas"), &json!(PAGE), &json!("meas")));
    assert_eq!((&said["version"], &said["description"], &said["band"]), (&json!("1.2.0"), &json!("Readings"), &json!("M")));
    assert!(said["text"].as_str().unwrap().starts_with("# ours\n"), "{said}");
    assert_eq!(said["functions"], json!([member("read_volts", false), member("to_volts", true), member("within", false)]));
    assert_eq!(said["used_by"], json!([{ "function": "check_supply", "file": "check_supply.lcf", "names": ["read_volts"], "private": [] }]));
    assert_eq!((&said["types"], &said["uses"], &said["truncated"]), (&json!([]), &json!([]), &json!(false)));
    // A private one that the project names.
    memory.put("/p/quick.lcf", "labcraft 1\n\nuse meas\n\nfn quick(raw: f64) -> (volts: f64) {\n    volts = meas.to_volts(raw)\n}\n");
    session.files_changed();
    let said = ok(&mut session, "library.describe", json!({ "folder": "<linked>/meas" }));
    assert_eq!(said["functions"][1]["outside"], json!([{ "function": "quick", "file": "quick.lcf", "errors": 1 }]));
    for folder in ["<linked>/other", "<linked>/meas/raw", "<linked>/", "<linked>/../bench_a"] {
        refused_with(&mut session, &memory, "library.describe", json!({ "folder": folder }), "path.not_found");
    }
    assert_eq!(outside(&memory), there);
}

#[test]
fn a_library_that_nothing_uses_is_described_too() {
    let (mut session, memory) = opened(&[("labcraft.toml", LINK)]);
    remove(&memory, "/p/check_supply.lcf");
    memory.put("/p/main.lcf", TWICE.replace("twice", "main"));
    session.files_changed();
    let said = ok(&mut session, "library.describe", json!({ "folder": "<linked>/meas" }));
    assert_eq!((said["functions"].as_array().unwrap().len(), &said["used_by"]), (3, &json!([])));
}

/// Its tab is there as long as its entry, also once its folder is gone.
#[test]
fn the_page_of_a_linked_library_has_a_tab() {
    let (mut session, memory) = opened(&[("labcraft.toml", LINK)]);
    assert_eq!(ok(&mut session, "view.show_file", json!({ "file": PAGE })), json!({ "library": "meas", "file": PAGE }));
    let page = Opened::Library(PAGE.to_owned());
    assert_eq!(session.view().main.tab().as_ref(), Some(&page));
    for file in ["labcraft.toml", "read_volts.lcf", "to_volts.lcf", "within.lcf", "raw/twice.lcf"] {
        remove(&memory, &format!("/bench_a/meas/{file}"));
    }
    session.files_changed();
    assert!(session.view().has_tab(&page) && session.view().linked_of(PAGE).is_some_and(|linked| linked.place.is_none()));
    refused_with(&mut session, &memory, "library.describe", json!({ "folder": "<linked>/meas" }), "path.not_found");
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    session.files_changed();
    assert!(!session.view().has_tab(&page) && session.view().linked.is_empty());
}

/// Its page, its types and its functions stay open when the link becomes a copy, and when undo gives the link back.
#[test]
fn the_tabs_of_a_library_follow_its_copy() {
    let (mut session, memory) = opened(&[("labcraft.toml", LINK)]);
    memory.put("/bench_a/meas/Range.lct", "labcraft 1\n\ntype Range = enum { Low, High }\n");
    session.files_changed();
    ok(&mut session, "view.show_function", json!({ "function": "check_supply" }));
    ok(&mut session, "view.show_file", json!({ "file": PAGE }));
    ok(&mut session, "view.show_file", json!({ "file": "<linked>/meas/Range.lct" }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.within" }));
    ok(&mut session, "view.show_file", json!({ "file": PAGE }));
    let tabs = |folder: &str| {
        let file = |name: &str| format!("{folder}meas/{name}");
        [
            Opened::Function("check_supply".to_owned()),
            Opened::Library(file("labcraft.toml")),
            Opened::Type(file("Range.lct")),
            Opened::Function("meas.within".to_owned()),
        ]
    };
    let shown = |session: &Session, folder: &str| {
        let view = session.view();
        assert!(tabs(folder).iter().all(|tab| view.has_tab(tab)), "{folder}: {:?}", view.opened);
        assert_eq!(view.main.tab(), Some(Opened::Library(format!("{folder}meas/labcraft.toml"))));
    };
    shown(&session, "<linked>/");
    ok(&mut session, "library.copy_into_project", json!({ "names": ["meas"] }));
    session.files_changed();
    shown(&session, "");
    ok(&mut session, "history.undo", json!({}));
    session.files_changed();
    shown(&session, "<linked>/");
    ok(&mut session, "history.redo", json!({}));
    session.files_changed();
    shown(&session, "");
}

/// What a linked library uses and its own manifest no longer finds is said missing, as what no manifest gives.
#[test]
fn a_library_says_what_it_lost() {
    let (mut session, memory) = chain();
    memory.put("/p/labcraft.toml", LINK);
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    let uses = |session: &mut Session| ok(session, "library.describe", json!({ "folder": "<linked>/meas" }))["uses"].clone();
    assert_eq!(uses(&mut session), json!([{ "library": "dsp", "from": "linked", "folder": "../shared/dsp" }]));
    remove(&memory, "/shared/dsp/gain.lcf");
    session.files_changed();
    assert_eq!(uses(&mut session), json!([{ "library": "dsp", "from": "missing", "folder": null }]));
}

/// A library that only another one names has no page: the project does not name it.
#[test]
fn a_library_that_another_one_brings_is_not_listed() {
    let (mut session, memory) = chain();
    memory.put("/p/labcraft.toml", LINK);
    session.with_window();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    assert_eq!(session.view().linked.iter().map(|linked| linked.page.name.as_str()).collect::<Vec<_>>(), ["meas"]);
    assert_eq!(session.view().errors, 0);
}
