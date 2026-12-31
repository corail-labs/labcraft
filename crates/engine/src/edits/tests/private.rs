//! The list `private` of a library through the session (spec 4.4, commands.md 6.2, 6.7 and 9.12): what `functions.list` says of
//! it, and the steps that keep it right. The texts expected are written by hand.

use super::members::project;
use super::*;

const MANIFEST: &str = "# ours\nname = \"meas\"\nprivate = [\n  \"to_volts\", # the counts\n  \"Range\",\n]\nversion = \"1.2.0\"\n";
const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
const READ_VOLTS: &str = "labcraft 1\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    volts = to_volts(raw)\n}\n";
const RANGE: &str = "labcraft 1\n\ntype Range = enum { Low, High }\n";
const CHECK: &str = "labcraft 1\n\nuse meas\n\nfn check_charger(raw: f64) -> (volts: f64) {\n    volts = meas.read_volts(raw)\n}\n";

fn bench() -> (Session, Arc<Memory>) {
    bench_with(MANIFEST)
}

fn bench_with(manifest: &str) -> (Session, Arc<Memory>) {
    project(&[
        ("check_charger.lcf", CHECK),
        ("meas/labcraft.toml", manifest),
        ("meas/to_volts.lcf", TO_VOLTS),
        ("meas/read_volts.lcf", READ_VOLTS),
        ("meas/Range.lct", RANGE),
    ])
}

/// Undo gives back every byte, and redo the step again.
fn undone_and_redone(session: &mut Session, memory: &Memory, after: &str) {
    ok(session, "history.undo", json!({}));
    assert_eq!(text(memory, "/p/meas/labcraft.toml"), MANIFEST);
    assert_eq!(text(memory, "/p/meas/to_volts.lcf"), TO_VOLTS);
    ok(session, "history.redo", json!({}));
    assert_eq!(text(memory, "/p/meas/labcraft.toml"), after);
    assert!(memory.get("/p/meas/to_volts.lcf").is_none());
    ok(session, "history.undo", json!({}));
    assert_eq!(text(memory, "/p/meas/labcraft.toml"), MANIFEST, "one step");
}

#[test]
fn the_list_of_functions_says_which_are_private() {
    let (mut session, _) = bench();
    let listed = ok(&mut session, "functions.list", json!({ "library": "meas" }));
    let said: Vec<(&str, &Value)> =
        listed["entries"].as_array().into_iter().flatten().filter_map(|entry| Some((entry["name"].as_str()?, &entry["private"]))).collect();
    assert_eq!(said, [("meas.Range", &json!(true)), ("meas.read_volts", &Value::Null), ("meas.to_volts", &json!(true))]);
}

#[test]
fn a_private_function_renamed_is_renamed_in_the_list_in_one_step() {
    let (mut session, memory) = bench();
    let result = ok(&mut session, "function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" }));
    let after = MANIFEST.replace("to_volts", "from_counts");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), after);
    assert!(text(&memory, "/p/meas/read_volts.lcf").contains("from_counts(raw)"));
    assert!(result["files"].as_array().is_some_and(|files| files.iter().any(|file| file["file"] == "meas/labcraft.toml")), "{result}");
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)), "{result}");
    undone_and_redone(&mut session, &memory, &after);
}

#[test]
fn a_private_type_renamed_is_renamed_in_the_list() {
    let (mut session, memory) = bench();
    ok(&mut session, "type.rename", json!({ "file": "meas/Range.lct", "name": "Span" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST.replace("Range", "Span"));
}

#[test]
fn a_private_function_deleted_leaves_the_list_in_one_step() {
    let (mut session, memory) = bench();
    ok(&mut session, "file.delete", json!({ "path": "meas/to_volts.lcf" }));
    let after = MANIFEST.replace("  \"to_volts\", # the counts\n", "");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), after);
    undone_and_redone(&mut session, &memory, &after);
}

#[test]
fn a_public_function_and_a_library_without_a_manifest_change_no_manifest() {
    let (mut session, memory) = bench();
    ok(&mut session, "function.rename", json!({ "file": "meas/read_volts.lcf", "name": "volts_of" }));
    ok(&mut session, "file.delete", json!({ "path": "check_charger.lcf" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
    assert!(memory.get("/p/labcraft.toml").is_none());
}

/// A copy in a file of another name (`LC2023`) goes or is renamed, and the function that it copies stays private.
#[test]
fn a_name_that_another_file_declares_stays_in_the_list() {
    let (mut session, memory) = bench();
    memory.put("/p/meas/copy.lcf", TO_VOLTS);
    ok(&mut session, "file.delete", json!({ "path": "meas/copy.lcf" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
}

#[test]
fn a_manifest_that_does_not_read_stops_the_step_when_it_holds_the_name() {
    let broken = "private = [\"to_volts\"\n";
    let (mut session, memory) = bench_with(broken);
    for (id, params) in
        [("function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" })), ("file.delete", json!({ "path": "meas/to_volts.lcf" }))]
    {
        let error = refused(&mut session, &Author::User, id, params);
        assert_eq!(error.code, "file.unparsed", "{}", error.message);
        assert!(error.message.contains("meas/labcraft.toml"), "{}", error.message);
        assert_eq!((text(&memory, "/p/meas/to_volts.lcf"), text(&memory, "/p/meas/labcraft.toml")), (TO_VOLTS.to_owned(), broken.to_owned()));
        assert_eq!(text(&memory, "/p/meas/read_volts.lcf"), READ_VOLTS);
    }
    // It says nothing of this one.
    ok(&mut session, "file.delete", json!({ "path": "meas/Range.lct" }));
}

/// `node.add` never proposes what the file cannot name, and proposes it inside.
#[test]
fn a_private_name_is_proposed_in_its_library_alone() {
    let (mut session, _) = bench();
    let near =
        |session: &mut Session, file: &str, call: &str| refused(session, &Author::User, "node.add", json!({ "file": file, "call": call })).expected;
    let outside = near(&mut session, "check_charger.lcf", "meas.to_volt");
    assert!(outside.iter().all(|name| !name.contains("to_volts")), "{outside:?}");
    assert_eq!(near(&mut session, "meas/read_volts.lcf", "meas.to_volt"), ["meas.to_volts"]);
}

/// The file that has the name may be the one that declares it, though it does not read now (R-22); and so for the file deleted.
#[test]
fn a_name_that_a_broken_file_may_declare_stays_in_the_list() {
    for (gone, broken) in [("copy", "to_volts"), ("to_volts", "to_volts")] {
        let (mut session, memory) = bench();
        memory.put("/p/meas/copy.lcf", TO_VOLTS);
        memory.put(format!("/p/meas/{broken}.lcf"), "labcraft 1\n\nfn to_volts(");
        ok(&mut session, "file.delete", json!({ "path": format!("meas/{gone}.lcf") }));
        assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST, "{gone} deleted");
    }
}

/// A second declaration keeps the old name in the list, the new one joins it, and undo gives back every byte, BOM and CRLF too.
#[test]
fn a_function_with_a_copy_renamed_keeps_both_private() {
    let manifest = "\u{feff}name = \"meas\"\r\nprivate = [\"to_volts\"] # ours\r\n";
    let (mut session, memory) = bench_with(manifest);
    memory.put("/p/meas/copy.lcf", TO_VOLTS);
    ok(&mut session, "function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" }));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), manifest.replace("\"to_volts\"", "\"to_volts\", \"from_counts\""));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), manifest);
}

/// The variants of a private enumeration cannot be written outside: the arm is `_`, and `check` has nothing to say (spec 4.4, 9.6).
#[test]
fn a_match_on_a_private_enumeration_has_one_arm_outside_its_library() {
    let of = "labcraft 1\n\nfn range_of(raw: f64) -> (range: Range) {\n    range = Range.Low\n}\n";
    let look = "labcraft 1\n\nuse meas\n\nfn look(raw: f64) -> () {\n    range = meas.range_of(raw)\n}\n";
    let inside = "labcraft 1\n\nfn inside(raw: f64) -> () {\n    range = range_of(raw)\n}\n";
    let (mut session, memory) = bench();
    memory.put("/p/meas/range_of.lcf", of);
    memory.put("/p/meas/inside.lcf", inside);
    memory.put("/p/look.lcf", look);
    let around = |file: &str| json!({ "file": file, "kind": "match", "selector": "range" });
    let result = ok(&mut session, "structure.surround", around("look.lcf"));
    let written = text(&memory, "/p/look.lcf");
    assert!(written.contains("_ => {") && !written.contains("Range"), "{written}");
    assert!(!result.to_string().contains("LC2027"), "{result}");
    ok(&mut session, "structure.surround", around("meas/inside.lcf"));
    assert!(text(&memory, "/p/meas/inside.lcf").contains("Range.Low => {"));
}

/// Scenario 4, point 6: a library of a `--lib-path` that keeps a name for itself does not list it.
#[test]
fn a_library_outside_the_project_does_not_list_what_is_private() {
    let memory = Arc::new(Memory::new());
    for (file, held) in [("labcraft.toml", MANIFEST), ("to_volts.lcf", TO_VOLTS), ("read_volts.lcf", READ_VOLTS), ("Range.lct", RANGE)] {
        memory.put(format!("/libs/meas/{file}"), held);
    }
    memory.put("/p/check_charger.lcf", CHECK);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/libs")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    let listed = ok(&mut session, "functions.list", json!({})).to_string();
    assert!(listed.contains("check_charger") && !listed.contains("to_volts"), "{listed}");
}

/// A manifest or a caller that cannot be written: the step is refused, and every file holds what it held.
#[test]
fn a_step_that_cannot_be_written_changes_nothing() {
    let renamed = ("function.rename", json!({ "file": "meas/to_volts.lcf", "name": "from_counts" }));
    let deleted = ("file.delete", json!({ "path": "meas/to_volts.lcf" }));
    for (locked, (id, params)) in
        [("/p/meas/labcraft.toml", renamed.clone()), ("/p/meas/read_volts.lcf", renamed), ("/p/meas/labcraft.toml", deleted)]
    {
        let (mut session, memory) = bench();
        memory.set_read_only(locked, true);
        let error = refused(&mut session, &Author::User, id, params);
        assert_eq!(error.code, "file.unwritable", "{id}: {}", error.message);
        assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST, "{id}");
        assert_eq!(text(&memory, "/p/meas/to_volts.lcf"), TO_VOLTS, "{id}");
        assert_eq!(text(&memory, "/p/meas/read_volts.lcf"), READ_VOLTS, "{id}");
        assert!(memory.get("/p/meas/from_counts.lcf").is_none(), "{id}");
    }
}

/// The history cannot keep a file over the limit: it gives back the list alone.
#[test]
fn a_file_too_large_deleted_gives_back_its_list() {
    let (_, memory) = bench();
    memory.put("/p/meas/to_volts.lcf", format!("{TO_VOLTS}// {}\n", "x".repeat(4096)));
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut small = config(Vec::new());
    small.limits.max_file_size = 2048;
    let mut session = Session::new(ws, small, false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "file.delete", json!({ "path": "meas/to_volts.lcf" }));
    assert!(!text(&memory, "/p/meas/labcraft.toml").contains("to_volts"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MANIFEST);
    assert!(memory.get("/p/meas/to_volts.lcf").is_none());
}
