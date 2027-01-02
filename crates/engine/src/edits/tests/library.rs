//! The commands of a library through the session (commands.md 6.7, `library.*`; scenario 2 of acceptance-0.10.0.md): its folder, its
//! manifest and its name, in steps that undo gives back byte for byte, and that a refusal of the system never leaves half done. The
//! texts expected are written by hand from the documents.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::members::project;
use super::*;
use crate::workspace::{Entry, Metadata, Read};

const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const RANGE: &str = "labcraft 1\n\ntype Range = enum { Low, High }\n";
const MANIFEST: &str = "# ours\nname = \"meas\" # the bench\nversion = \"0.1.0\"\n\n[mask]\nband = \"MEAS\"\n";
/// A call, a reference, a type, a variant, a comment and a text: the last two say `meas` and name nothing.
const CHECK: &str = "labcraft 1\n\nuse core\nuse meas\nuse meas.raw\n\n// meas is the library.\nfn check_charger(\n    raw: f64,\n    range: meas.Range = meas.Range.Low,\n) -> (volts: f64, twice: f64, name: string) {\n    twice = meas.raw.twice(raw)\n    volts = core.call(meas.read_volts, raw)\n    name = \"meas.read_volts\"\n}\n";
/// Not canonical, and of no library: nothing touches it.
const QUICK: &str = "labcraft 1\n\nfn quick_look(meas: f64) -> (volts: f64) {\n  volts   = meas\n}\n";
/// A file of the sub-library names the library above it, and one of the library its sub-library.
const TWICE: &str = "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = x\n}\n";
const BOTH: &str = "labcraft 1\n\nuse meas.raw\n\nfn both(x: f64) -> (y: f64) {\n    y = meas.raw.twice(x)\n}\n";

fn bench() -> (Session, Arc<Memory>) {
    let found = project(&BENCH);
    found.1.put("/p/meas/photo.png", [0u8, 159, 146, 150]);
    found.1.put("/p/meas/.git/HEAD", "ref");
    found
}

const BENCH: [(&str, &str); 9] = [
    ("check_charger.lcf", CHECK),
    ("quick_look.lcf", QUICK),
    ("meas/labcraft.toml", MANIFEST),
    ("meas/to_volts.lcf", TO_VOLTS),
    ("meas/read_volts.lcf", READ_VOLTS),
    ("meas/both.lcf", BOTH),
    ("meas/Range.lct", RANGE),
    ("meas/raw/twice.lcf", TWICE),
    ("bench.toml", ""),
];

/// Every file of the project but what LabCraft keeps for itself, and every folder that holds nothing.
pub(super) fn all(memory: &Memory) -> (Vec<(PathBuf, Vec<u8>)>, Vec<PathBuf>) {
    let own = |path: &PathBuf| !path.starts_with("/p/.labcraft");
    let files = memory.files("/p").into_iter().map(|(path, _)| path).filter(own).map(|path| (path.clone(), memory.get(&path).unwrap_or_default()));
    (files.collect(), memory.empty_folders("/p").into_iter().filter(own).collect())
}

/// Undo gives back every byte and every folder, redo does the step again, and undo once more.
#[track_caller]
pub(super) fn undone_and_redone(session: &mut Session, memory: &Memory, before: &(Vec<(PathBuf, Vec<u8>)>, Vec<PathBuf>)) {
    let after = all(memory);
    let undone = ok(session, "history.undo", json!({}));
    assert_eq!(undone.get("kept_folders"), None);
    assert_eq!(all(memory), *before);
    ok(session, "history.redo", json!({}));
    assert_eq!(all(memory), after);
    ok(session, "history.undo", json!({}));
    assert_eq!(all(memory), *before, "one step");
}

#[track_caller]
pub(super) fn refused_with(session: &mut Session, memory: &Memory, id: &str, params: Value, code: &str) -> CommandError {
    let (before, steps) = (all(memory), session.history.len());
    let error = refused(session, &Author::User, id, params.clone());
    assert_eq!(error.code, code, "{id} {params}: {}", error.message);
    assert_eq!(all(memory), before, "{id} {params}");
    assert_eq!(session.history.len(), steps, "{id} {params}");
    error
}

#[test]
fn a_library_is_made_with_its_name_and_its_version() {
    let (mut session, memory) = project(&[("quick_look.lcf", QUICK)]);
    let before = all(&memory);
    let result = ok(&mut session, "library.create", json!({ "path": "meas" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), "name = \"meas\"\nversion = \"0.1.0\"\n");
    assert_eq!(result["names"], json!({ "library": "meas", "folder": "meas" }));
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)));
    undone_and_redone(&mut session, &memory, &before);
    // A sub-library bears the name of its own folder (spec 4.2); the folders on the way are made, and go with it.
    ok(&mut session, "library.create", json!({ "path": "bench/meas/raw", "description": "Raw \"counts\"" }));
    assert_eq!(text(&memory, "/p/bench/meas/raw/labcraft.toml"), "name = \"raw\"\nversion = \"0.1.0\"\ndescription = 'Raw \"counts\"'\n");
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn undo_leaves_a_folder_where_something_was_put_since_and_says_so() {
    let (mut session, memory) = project(&[("quick_look.lcf", QUICK)]);
    ok(&mut session, "library.create", json!({ "path": "bench/meas" }));
    memory.put("/p/bench/notes.txt", "mine");
    let undone = ok(&mut session, "history.undo", json!({}));
    assert_eq!(undone["kept_folders"], json!(["bench"]));
    assert_eq!(text(&memory, "/p/bench/notes.txt"), "mine");
    assert!(memory.metadata(Path::new("/p/bench/meas")).is_err());
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/bench/meas/labcraft.toml"), "name = \"meas\"\nversion = \"0.1.0\"\n");
}

#[test]
fn a_library_is_not_made_under_a_name_that_is_taken_or_that_no_library_can_have() {
    let (mut session, memory) = bench();
    memory.put_folder("/p/their-bench");
    memory.put("/p/labcraft.toml", "[dependencies]\ndsp = { path = \"../nowhere\" }\n");
    for (path, code) in [
        ("meas", "path.exists"),
        (".", "path.exists"),
        ("Meas", "path.invalid"),
        ("Meas/other", "path.invalid"),
        ("quick_look.lcf", "path.invalid"),
        ("con", "path.invalid"),
        ("../out", "path.outside_project"),
        (".hidden", "path.outside_project"),
        ("dsp", "name.taken"),
        ("core", "name.taken"),
        ("two words", "name.invalid"),
        ("match", "name.invalid"),
        ("my-bench/other", "name.invalid"),
        ("their-bench/other", "name.invalid"),
        (".labcraft/other", "name.invalid"),
    ] {
        refused_with(&mut session, &memory, "library.create", json!({ "path": path }), code);
    }
}

#[test]
fn the_name_of_a_shipped_library_is_taken() {
    let manifest = "name = \"visa\"\nversion = \"0.1.0\"\n";
    let shipped = Shipped::new(vec![crate::ShippedLibrary { name: "visa", manifest, files: Vec::new(), simulations: Vec::new() }]);
    let memory = Arc::new(Memory::new());
    memory.put("/p/meas/to_volts.lcf", TO_VOLTS);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, Config { shipped, ..config(Vec::new()) }, false).unwrap_or_else(|error| panic!("{error:?}"));
    refused_with(&mut session, &memory, "library.create", json!({ "path": "visa" }), "name.taken");
    refused_with(&mut session, &memory, "library.rename", json!({ "folder": "meas", "name": "visa" }), "name.taken");
}

#[test]
fn a_manifest_keeps_all_that_is_not_changed() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    let given = json!({ "folder": "meas", "version": "1.2.0", "description": "Readings", "license": "MIT" });
    let result = ok(&mut session, "library.set_manifest", given.clone());
    let after = MANIFEST.replace("version = \"0.1.0\"\n", "version = \"1.2.0\"\ndescription = \"Readings\"\nlicense = \"MIT\"\n");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), after);
    assert_eq!(result["files"], json!([{ "file": "meas/labcraft.toml", "revision": sha(&after) }]));
    assert_eq!(ok(&mut session, "library.set_manifest", given)["step"], Value::Null, "nothing changes");
    undone_and_redone(&mut session, &memory, &before);
    ok(&mut session, "library.set_manifest", json!({ "folder": "meas", "version": null, "license": null }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST.replace("version = \"0.1.0\"\n", ""));
}

#[test]
fn a_manifest_is_made_with_the_name_of_the_library_but_at_the_root() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    assert_eq!(ok(&mut session, "library.set_manifest", json!({ "folder": "meas/raw", "version": null }))["step"], Value::Null);
    ok(&mut session, "library.set_manifest", json!({ "folder": "meas/raw", "version": "1.0.0" }));
    assert_eq!(text(&memory, "/p/meas/raw/labcraft.toml"), "name = \"raw\"\nversion = \"1.0.0\"\n");
    undone_and_redone(&mut session, &memory, &before);
    ok(&mut session, "library.set_manifest", json!({ "folder": ".", "version": "1.0.0" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "version = \"1.0.0\"\n");
    ok(&mut session, "library.set_manifest", json!({ "folder": ".", "version": null }));
    assert!(memory.get("/p/labcraft.toml").is_none(), "nothing is left in it");
}

#[test]
fn a_manifest_that_cannot_be_written_is_refused() {
    let (mut session, memory) = bench();
    for version in ["1.2", "v1.2.0", "1.2.0-rc1", ""] {
        refused_with(&mut session, &memory, "library.set_manifest", json!({ "folder": "meas", "version": version }), "params.invalid");
    }
    refused_with(&mut session, &memory, "library.set_manifest", json!({ "folder": "nowhere", "version": "1.0.0" }), "path.not_found");
    let stale = json!({ "folder": "meas", "version": "1.0.0", "expected_revision": { "meas/labcraft.toml": sha("other") } });
    refused_with(&mut session, &memory, "library.set_manifest", stale, "file.stale");
    for broken in [&b"name = "[..], b"name = \"\xff\"\n"] {
        memory.put("/p/meas/labcraft.toml", broken);
        ok(&mut session, "library.check", json!({}));
        for (id, params) in [
            ("library.set_manifest", json!({ "folder": "meas", "version": "1.0.0" })),
            ("library.set_private", json!({ "folder": "meas", "name": "to_volts", "private": true })),
            ("library.set_private", json!({ "folder": "meas", "name": "to_volts", "private": false })),
            ("library.rename", json!({ "folder": "meas", "name": "volts" })),
        ] {
            refused_with(&mut session, &memory, id, params, "file.unparsed");
        }
    }
}

#[test]
fn a_name_becomes_private_and_public_again() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    let result = ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "read_volts", "private": true }));
    let after = MANIFEST.replace("version = \"0.1.0\"\n", "version = \"0.1.0\"\nprivate = [\"read_volts\"]\n");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), after);
    // What names it from outside is not changed, and `check` says so.
    let said: Vec<(&Value, &Value)> = result["diagnostics"].as_array().into_iter().flatten().map(|found| (&found["code"], &found["file"])).collect();
    assert_eq!(said, [(&json!("LC2027"), &json!("check_charger.lcf"))]);
    assert_eq!(text(&memory, "/p/check_charger.lcf"), CHECK);
    undone_and_redone(&mut session, &memory, &before);
    ok(&mut session, "history.redo", json!({}));
    ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "Range", "private": true }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), after.replace("\"]", "\", \"Range\"]"));
    ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "Range", "private": false }));
    let result = ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "read_volts", "private": false }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST, "the key goes with its last name");
    assert_eq!(result["summary"]["errors"], json!(0));
}

#[test]
fn only_a_name_of_the_library_becomes_private_and_any_can_leave_the_list() {
    let (mut session, memory) = bench();
    memory.put("/p/meas/it's.lcf", "labcraft 1\n\nfn its( {\n");
    for name in ["it's", "twice", "nothing", "check_charger", "../to_volts"] {
        refused_with(&mut session, &memory, "library.set_private", json!({ "folder": "meas", "name": name, "private": true }), "params.invalid");
    }
    memory.put("/p/meas/labcraft.toml", "private = [\"gone\"]\n");
    ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "gone", "private": false }));
    assert!(memory.get("/p/meas/labcraft.toml").is_none());
    // A file that does not read may declare what its name says (R-22).
    memory.put("/p/meas/broken.lcf", "labcraft 1\n\nfn broken( {\n");
    ok(&mut session, "library.set_private", json!({ "folder": "meas", "name": "broken", "private": true }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), "private = [\"broken\"]\n");
}

#[test]
fn a_rename_follows_every_name_and_undo_gives_every_byte_back() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    let result = ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "reading" }));
    let check = CHECK
        .replace("use meas", "use reading")
        .replace("meas.Range", "reading.Range")
        .replace("(meas.read", "(reading.read")
        .replace("= meas.raw", "= reading.raw");
    assert_eq!(text(&memory, "/p/check_charger.lcf"), check);
    assert_eq!(text(&memory, "/p/reading/both.lcf"), BOTH.replace("meas.raw", "reading.raw"));
    assert_eq!(text(&memory, "/p/reading/labcraft.toml"), MANIFEST.replace("\"meas\"", "\"reading\""));
    for (file, held) in [("read_volts.lcf", READ_VOLTS), ("to_volts.lcf", TO_VOLTS), ("Range.lct", RANGE), ("raw/twice.lcf", TWICE)] {
        assert_eq!(text(&memory, &format!("/p/reading/{file}")), held);
    }
    // What LabCraft does not read goes along, and what does not name the library is not written again.
    assert_eq!((memory.get("/p/reading/photo.png").map(|bytes| bytes.len()), text(&memory, "/p/reading/.git/HEAD").as_str()), (Some(4), "ref"));
    assert!(memory.metadata(Path::new("/p/meas")).is_err());
    assert_eq!(text(&memory, "/p/quick_look.lcf"), QUICK);
    assert_eq!(result["names"], json!({ "library": "reading", "folder": "reading" }));
    let written: Vec<&Value> = result["files"].as_array().into_iter().flatten().map(|file| &file["file"]).collect();
    assert_eq!(written, ["reading/labcraft.toml", "check_charger.lcf", "reading/both.lcf"]);
    assert_eq!((&result["summary"]["errors"], &result["diagnostics"]), (&json!(0), &json!([])));
    undone_and_redone(&mut session, &memory, &before);
    // Not a change from outside: the history holds the step alone.
    ok(&mut session, "library.check", json!({}));
    assert_eq!(session.history.len(), 1);
}

#[test]
fn a_sub_library_is_renamed_where_its_segment_stands() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    ok(&mut session, "library.rename", json!({ "folder": "meas/raw", "name": "counts" }));
    assert_eq!(text(&memory, "/p/check_charger.lcf"), CHECK.replace("meas.raw", "meas.counts"));
    assert_eq!(text(&memory, "/p/meas/both.lcf"), BOTH.replace("meas.raw", "meas.counts"));
    assert_eq!(text(&memory, "/p/meas/counts/twice.lcf"), TWICE);
    assert!(memory.get("/p/meas/counts/labcraft.toml").is_none(), "it had none");
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn a_library_opened_alone_keeps_its_folder() {
    let raw = "labcraft 1\n\nuse meas\n\nfn deep(x: f64) -> (y: f64) {\n    y = meas.to_volts(x)\n}\n";
    let (mut session, memory) = project(&[
        ("labcraft.toml", "name = \"meas\"\n"),
        ("to_volts.lcf", TO_VOLTS),
        ("both.lcf", BOTH),
        ("raw/twice.lcf", TWICE),
        ("down/deep.lcf", raw),
    ]);
    let before = all(&memory);
    let result = ok(&mut session, "library.rename", json!({ "folder": ".", "name": "reading" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "name = \"reading\"\n");
    assert_eq!(text(&memory, "/p/both.lcf"), BOTH.replace("meas.raw", "reading.raw"));
    assert_eq!(text(&memory, "/p/down/deep.lcf"), raw.replace("use meas", "use reading").replace("meas.to", "reading.to"));
    assert_eq!((&result["names"]["folder"], &result["summary"]["errors"]), (&json!("."), &json!(0)));
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn a_name_that_is_taken_refuses_the_rename_and_nothing_is_written() {
    let (mut session, memory) = bench();
    memory.put("/p/held/f.lcf", TWICE.replace("twice", "f"));
    // `use a.b` means `a/b`: the folder `a.b` bears a name that no `use` writes.
    memory.put("/p/a.b/f.lcf", TWICE.replace("twice", "f"));
    memory.put("/p/a/b/f.lcf", TWICE.replace("twice", "f"));
    memory.put("/p/labcraft.toml", "[dependencies]\ndsp = { path = \"../nowhere\" }\n");
    for (folder, name, code) in [
        // An output and an input of a file that it changes, and a function of its library (R-1).
        ("meas", "volts", "name.taken"),
        ("meas", "range", "name.taken"),
        ("meas", "quick_look", "name.taken"),
        ("meas", "dsp", "name.taken"),
        ("meas", "core", "name.taken"),
        ("meas", "held", "path.exists"),
        ("meas", "Held", "path.invalid"),
        ("meas", "nul", "path.invalid"),
        ("meas", "a.b", "name.invalid"),
        ("meas", "for", "name.invalid"),
        (".", "bench", "params.invalid"),
        ("nowhere", "there", "path.not_found"),
    ] {
        refused_with(&mut session, &memory, "library.rename", json!({ "folder": folder, "name": name }), code);
    }
    refused_with(&mut session, &memory, "library.rename", json!({ "folder": "a.b", "name": "c" }), "params.invalid");
    memory.put_folder("/p/plain");
    refused_with(&mut session, &memory, "library.rename", json!({ "folder": "plain", "name": "other" }), "params.invalid");
}

/// A `use` of a file of `meas.raw` that says `dsp` means the folder of the root: named `dsp`, `meas/raw` would be nearer (spec 4.2).
#[test]
fn a_name_that_would_make_a_use_find_another_library_is_taken() {
    let user = "labcraft 1\n\nuse dsp\n\nfn user(x: f64) -> (y: f64) {\n    y = dsp.f(x)\n}\n";
    let (mut session, memory) = project(&[
        ("dsp/f.lcf", &TWICE.replace("twice", "f")),
        ("meas/raw/labcraft.toml", "name = \"raw\"\n"),
        ("meas/raw/user.lcf", user),
        ("meas/other/g.lcf", &TWICE.replace("twice", "g")),
    ]);
    let error = refused_with(&mut session, &memory, "library.rename", json!({ "folder": "meas/raw", "name": "dsp" }), "name.taken");
    assert!(error.message.contains("use dsp"), "{}", error.message);
    // Nothing of `meas.other` says `dsp`: the same name is free there.
    let result = ok(&mut session, "library.rename", json!({ "folder": "meas/other", "name": "dsp" }));
    assert_eq!(result["summary"]["errors"], json!(0));
}

/// The same `use` when the manifest is made: the name would come before the folder of the root, so the manifest does not give it.
#[test]
fn a_manifest_is_made_without_a_name_that_would_hide_another_library() {
    let user = "labcraft 1\n\nuse dsp\n\nfn user(x: f64) -> (y: f64) {\n    y = dsp.f(x)\n}\n";
    let (mut session, memory) = project(&[("dsp/f.lcf", &TWICE.replace("twice", "f")), ("meas/dsp/user.lcf", user)]);
    let result = ok(&mut session, "library.set_manifest", json!({ "folder": "meas/dsp", "version": "1.0.0" }));
    assert_eq!(text(&memory, "/p/meas/dsp/labcraft.toml"), "version = \"1.0.0\"\n");
    assert_eq!(result["summary"]["errors"], json!(0));
}

/// A folder comes before a `--lib-path` (cli.md 3).
#[test]
fn a_library_of_a_lib_path_that_the_project_uses_is_not_hidden() {
    let main = "labcraft 1\n\nuse dsp\n\nfn main(x: f64) -> (y: f64) {\n    y = dsp.f(x)\n}\n";
    let memory = Arc::new(Memory::new());
    memory.put("/libs/dsp/f.lcf", TWICE.replace("twice", "f"));
    memory.put("/p/main.lcf", main);
    memory.put("/p/meas/to_volts.lcf", TO_VOLTS);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/libs")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    refused_with(&mut session, &memory, "library.create", json!({ "path": "dsp" }), "name.taken");
    refused_with(&mut session, &memory, "library.rename", json!({ "folder": "meas", "name": "dsp" }), "name.taken");
}

/// A path may have as many segments as its bytes allow; the name of a library has few.
#[test]
#[allow(clippy::disallowed_methods)]
fn a_long_path_costs_no_more_than_its_length() {
    let long = "labcraft 1\n\nuse meas\n\nfn long(x: f64) -> (y: f64, z: f64) {\n    y = meas.to_volts(x)\n    z = x".to_owned()
        + &".q".repeat(100_000)
        + "\n}\n";
    let (mut session, memory) = project(&[("long.lcf", &long), ("meas/to_volts.lcf", TO_VOLTS)]);
    let start = std::time::Instant::now();
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "reading" }));
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    assert!(text(&memory, "/p/long.lcf").contains("reading.to_volts(x)"));
}

/// A category of errors that starts like the library is no name of it.
#[test]
fn a_category_and_a_value_are_left_alone() {
    let main = "labcraft 1\n\nuse errors\nuse meas\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    err = errors.raise_if(true, meas.overload, \"too much\", err: err)\n    y = meas.to_volts(x)\n}\n";
    let (mut session, memory) = project(&[("main.lcf", main), ("meas/to_volts.lcf", TO_VOLTS)]);
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "reading" }));
    let after = main.replace("use meas", "use reading").replace("meas.to_volts", "reading.to_volts");
    assert!(after.contains("meas.overload"));
    // The `use` lines are in their canonical order already: `errors`, then `reading`.
    assert_eq!(text(&memory, "/p/main.lcf"), after);
}

#[test]
fn a_file_that_does_not_read_and_names_the_library_stops_the_rename() {
    let (mut session, memory) = bench();
    memory.put("/p/broken.lcf", "labcraft 1\n\nuse meas\n\nfn broken( {\n");
    let error = refused_with(&mut session, &memory, "library.rename", json!({ "folder": "meas", "name": "reading" }), "file.unparsed");
    assert!(error.message.contains("broken.lcf"), "{}", error.message);
    memory.put("/p/broken.lcf", "labcraft 1\n\nfn broken( {\n");
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "reading" }));
}

#[test]
fn a_change_of_case_alone_renames_the_folder() {
    let (mut session, memory) = bench();
    let before = all(&memory);
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "Meas" }));
    assert_eq!(text(&memory, "/p/Meas/labcraft.toml"), MANIFEST.replace("\"meas\"", "\"Meas\""));
    assert!(text(&memory, "/p/check_charger.lcf").contains("use Meas.raw"));
    undone_and_redone(&mut session, &memory, &before);
}

#[test]
fn the_name_that_it_has_already_makes_no_step() {
    let (mut session, _) = bench();
    assert_eq!(ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "meas" }))["step"], Value::Null);
}

#[test]
fn the_tabs_follow_a_library_through_undo_and_redo() {
    let (mut session, _) = bench();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.raw.twice" }));
    ok(&mut session, "view.show_file", json!({ "file": "meas/Range.lct" }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.read_volts" }));
    let shown = |session: &Session| {
        let view = session.view();
        (view.main.function.clone(), view.opened.clone())
    };
    let before = shown(&session);
    ok(&mut session, "library.rename", json!({ "folder": "meas", "name": "reading" }));
    let after = shown(&session);
    assert_eq!(after.0.as_deref(), Some("reading.read_volts"));
    for tab in [crate::view::Opened::Function("reading.raw.twice".to_owned()), crate::view::Opened::Type("reading/Range.lct".to_owned())] {
        assert!(after.1.contains(&tab), "{:?}", after.1);
    }
    assert_eq!(after.1.len(), before.1.len());
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(shown(&session), before);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(shown(&session), after);
}

#[test]
fn a_folder_moved_by_another_program_is_not_undone_over() {
    let (mut session, memory) = bench();
    ok(&mut session, "library.rename", json!({ "folder": "meas/raw", "name": "counts" }));
    memory.put("/p/meas/raw/notes.txt", "mine");
    refused_with(&mut session, &memory, "history.undo", json!({}), "file.stale");
}

#[test]
fn these_commands_do_not_go_in_a_batch() {
    let (mut session, memory) = bench();
    for (id, params) in [
        ("library.create", json!({ "path": "other" })),
        ("library.set_manifest", json!({ "folder": "meas", "version": "1.0.0" })),
        ("library.set_private", json!({ "folder": "meas", "name": "to_volts", "private": true })),
        ("library.rename", json!({ "folder": "meas", "name": "reading" })),
    ] {
        refused_with(&mut session, &memory, "commands.batch", json!({ "commands": [{ "id": id, "params": params }] }), "params.invalid");
    }
}

/// The memory, whose change number `refused` is refused by the system, as when another program holds the file.
pub(super) struct Refusing {
    memory: Arc<Memory>,
    changes: AtomicUsize,
    refused: AtomicUsize,
    /// Every change after that one is refused too.
    lasting: AtomicBool,
    /// Names are compared without their case, as on Windows and macOS.
    folds: bool,
}

impl Refusing {
    /// The path as the disk spells it.
    fn real(&self, path: &Path) -> PathBuf {
        let same = |found: &PathBuf| self.folds && found.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy());
        self.memory.files("/").into_iter().map(|(found, _)| found).find(same).unwrap_or_else(|| path.to_path_buf())
    }

    fn change(&self) -> io::Result<()> {
        let (change, refused) = (self.changes.fetch_add(1, Ordering::SeqCst) + 1, self.refused.load(Ordering::SeqCst));
        if change == refused || (self.lasting.load(Ordering::SeqCst) && change > refused) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(())
    }

    /// Every change after the one refused is refused too.
    pub(super) fn last(&self) {
        self.lasting.store(true, Ordering::SeqCst);
    }

    /// The next change number `at`, from 1, is refused; none for 0.
    pub(super) fn refuse(&self, at: usize) {
        self.changes.store(0, Ordering::SeqCst);
        self.refused.store(at, Ordering::SeqCst);
    }
}

impl Workspace for Refusing {
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.memory.canonicalize(&self.real(path))
    }
    fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
        self.memory.absolute(path)
    }
    fn current(&self) -> Option<PathBuf> {
        self.memory.current()
    }
    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.memory.metadata(&self.real(path))
    }
    fn link_metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.memory.link_metadata(&self.real(path))
    }
    fn read_dir(&self, path: &Path, each: &mut dyn FnMut(io::Result<Entry>)) -> io::Result<()> {
        self.memory.read_dir(path, each)
    }
    fn read(&self, path: &Path, max: u64) -> io::Result<Read> {
        self.memory.read(&self.real(path), max)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.change()?;
        self.memory.write(&self.real(path), bytes)
    }
    fn create_folders(&self, path: &Path) -> io::Result<()> {
        // One that is there already is no change.
        if self.memory.metadata(path).is_err() {
            self.change()?;
        }
        self.memory.create_folders(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.change()?;
        self.memory.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.change()?;
        self.memory.remove_file(&self.real(path))
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        self.memory.remove_folder(path)
    }
}

pub(super) fn refusing() -> (Session, Arc<Memory>, Arc<Refusing>) {
    refusing_in(bench().1, false)
}

/// A session on the project of `memory`, whose changes can be refused.
pub(super) fn refusing_in(memory: Arc<Memory>, folds: bool) -> (Session, Arc<Memory>, Arc<Refusing>) {
    let (changes, refused) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let refusing = Arc::new(Refusing { memory: memory.clone(), changes, refused, lasting: AtomicBool::new(false), folds });
    let ws: Arc<dyn Workspace> = refusing.clone();
    (Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}")), memory, refusing)
}

/// A disk that refuses what gives the change back too: the error names what stays, and the session goes on with the files as they are.
#[test]
fn what_cannot_be_given_back_is_named() {
    let (mut session, memory, refusing) = refusing();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "meas.read_volts" }));
    // The folder is renamed and the manifest written; then nothing more.
    refusing.refuse(3);
    refusing.lasting.store(true, Ordering::SeqCst);
    let error = refused(&mut session, &Author::User, "library.rename", json!({ "folder": "meas", "name": "reading" }));
    assert_eq!(error.code, "file.unwritable");
    assert!(error.message.contains("`reading/labcraft.toml`") && error.message.contains("take its name `meas` back"), "{}", error.message);
    assert_eq!(text(&memory, "/p/reading/to_volts.lcf"), TO_VOLTS);
    refusing.lasting.store(false, Ordering::SeqCst);
    refusing.refuse(0);
    ok(&mut session, "library.check", json!({}));
    assert_eq!(session.history.len(), 0, "no write from outside");
    assert_eq!(session.view().main.function.as_deref(), Some("reading.read_volts"));
    // The way back is the same command.
    ok(&mut session, "library.rename", json!({ "folder": "reading", "name": "meas" }));
    assert_eq!(text(&memory, "/p/check_charger.lcf"), CHECK);
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
}

/// Each command, its undo and its redo, with each change refused in turn: all of it is given back, and it works the next time.
#[test]
fn a_change_that_the_system_refuses_leaves_nothing_half_done() {
    for (id, params, changes) in [
        // The folder and its manifest.
        ("library.create", json!({ "path": "bench/other" }), 2),
        // The folder, the manifest and two files.
        ("library.rename", json!({ "folder": "meas", "name": "reading" }), 4),
        ("commands.batch", documented(&["check_charger.lcf", "meas/both.lcf", "quick_look.lcf"]), 3),
        // The type and `check_charger`.
        ("type.rename_member", json!({ "file": "meas/Range.lct", "member": "Low", "name": "Least" }), 2),
        // The function and the call that names its input.
        ("signature.rename", json!({ "file": "meas/to_volts.lcf", "terminal": "input raw", "name": "counts" }), 2),
        ("function.extract", json!({ "file": "meas/read_volts.lcf", "nodes": ["volts"], "name": "step" }), 2),
        // The new file, its two callers, the list `private` and the old file.
        ("function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" }), 5),
        // The list `private` and the file.
        ("file.delete", json!({ "path": "meas/to_volts.lcf" }), 2),
        // The folder and its manifest, the type removed and written, and `check_charger`.
        ("library.move", json!({ "files": ["meas/Range.lct"], "folder": "limits", "create": true }), 5),
    ] {
        let makes_a_folder = id == "library.create" || params["create"] == json!(true);
        let memory = bench().1;
        memory.put("/p/meas/labcraft.toml", format!("private = [\"to_volts\"]\n{MANIFEST}"));
        memory.put("/p/meas/named.lcf", "labcraft 1\n\nfn named(x: f64) -> (y: f64) {\n    y = to_volts(raw: x)\n}\n");
        let (mut session, memory, refusing) = refusing_in(memory, false);
        let before = all(&memory);
        for at in 1..=changes {
            refusing.refuse(at);
            refused_with(&mut session, &memory, id, params.clone(), "file.unwritable");
        }
        refusing.refuse(changes + 1);
        ok(&mut session, id, params);
        let after = all(&memory);
        // Undo removes the folders it made without a word when they are empty: only its files count.
        let back = if makes_a_folder { changes - 1 } else { changes };
        for at in 1..=back {
            refusing.refuse(at);
            refused_with(&mut session, &memory, "history.undo", json!({}), "file.unwritable");
        }
        refusing.refuse(0);
        ok(&mut session, "history.undo", json!({}));
        assert_eq!(all(&memory), before, "{id}");
        for at in 1..=changes {
            refusing.refuse(at);
            refused_with(&mut session, &memory, "history.redo", json!({}), "file.unwritable");
        }
        refusing.refuse(0);
        ok(&mut session, "history.redo", json!({}));
        assert_eq!(all(&memory), after, "{id}");
        assert_eq!(session.history.len(), 1, "{id}: nothing was taken for a write from outside");
    }
}

/// A batch that gives each of these functions a description.
fn documented(files: &[&str]) -> Value {
    let commands: Vec<Value> = files.iter().map(|file| json!({ "id": "function.set_doc", "params": { "file": file, "doc": "Ours" } })).collect();
    json!({ "commands": commands })
}

/// The error names the file refused, then the one that cannot be given back; the step is none, and the next one starts from the files
/// as they are.
#[test]
fn a_batch_names_what_cannot_be_given_back() {
    let (mut session, memory, refusing) = refusing();
    refusing.refuse(2);
    refusing.last();
    let error = refused(&mut session, &Author::User, "commands.batch", documented(&["check_charger.lcf", "quick_look.lcf"]));
    assert_eq!((error.code, error.parameter.as_deref()), ("file.unwritable", Some("file")));
    let (refused, lost) = error.message.split_once("could not be given back").unwrap_or_else(|| panic!("{}", error.message));
    assert!(refused.contains("`quick_look.lcf`") && !refused.contains("`check_charger.lcf`") && lost == ": `check_charger.lcf`", "{}", error.message);
    assert_eq!(text(&memory, "/p/quick_look.lcf"), QUICK);
    ok(&mut session, "library.check", json!({}));
    assert_eq!(session.history.len(), 0);
}

/// Where names are compared without their case, `To_volts.lcf` is the file `to_volts.lcf`: a rename of the case alone that is refused
/// at any of its changes, its undo or its redo never loses it.
#[test]
fn a_rename_of_the_case_alone_that_is_refused_keeps_the_file() {
    let (mut session, memory, refusing) = refusing_in(bench().1, true);
    // The old file, the new one and the caller.
    let (params, changes) = (json!({ "file": "meas/to_volts.lcf", "name": "To_volts" }), 3);
    for at in 1..=changes {
        refusing.refuse(at);
        refused_with(&mut session, &memory, "function.rename", params.clone(), "file.unwritable");
    }
    refusing.refuse(changes + 1);
    ok(&mut session, "function.rename", params);
    for id in ["history.undo", "history.redo"] {
        for at in 1..=changes {
            refusing.refuse(at);
            refused_with(&mut session, &memory, id, json!({}), "file.unwritable");
        }
        refusing.refuse(0);
        ok(&mut session, id, json!({}));
    }
    assert!(memory.get("/p/meas/To_volts.lcf").is_some() && memory.get("/p/meas/to_volts.lcf").is_none());
}

/// A rename reads every program of the project to update its uses: one over `--max-file-size` stops it, and the error names
/// that file, which the user did not name.
#[test]
fn a_rename_stopped_by_a_file_over_the_limit_names_that_file() {
    let (_, memory) = bench();
    memory.put("/p/big.lcf", format!("labcraft 1\n\nfn big() -> () {{}}\n// {}\n", "x".repeat(8192)));
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut limited = config(Vec::new());
    limited.limits.max_file_size = 4096;
    let mut session = Session::new(ws, limited, false).unwrap_or_else(|error| panic!("{error:?}"));
    for (id, params) in [
        ("function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" })),
        ("type.rename", json!({ "file": "meas/Range.lct", "name": "Span" })),
        ("type.rename_member", json!({ "file": "meas/Range.lct", "member": "Low", "name": "Least" })),
        ("signature.rename", json!({ "file": "meas/to_volts.lcf", "terminal": "input raw", "name": "counts" })),
        ("library.rename", json!({ "folder": "meas", "name": "visa" })),
    ] {
        let error = refused_with(&mut session, &memory, id, params, "file.too_large");
        assert!(error.message.contains("`big.lcf`"), "{id}: {}", error.message);
    }
}
