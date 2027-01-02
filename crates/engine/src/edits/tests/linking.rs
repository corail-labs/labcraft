//! A library of another folder through the session (commands.md 6.7 and 9.12; scenarios 6 to 8 of acceptance-0.10.0.md): linked, copied,
//! found again and unlinked. The texts expected are written by hand from the documents, and no test leaves a file changed outside the
//! project.

use std::path::Path;

use super::library::{all, refused_with, refusing_in, undone_and_redone};
use super::members::project;
use super::*;

const TO_VOLTS: &str = "labcraft 1\n\nfn to_volts(raw: f64) -> (volts: f64) {\n    volts = raw\n}\n";
pub(super) const READ_VOLTS: &str =
    "labcraft 1\n\nuse meas.raw\n\nfn read_volts(raw: f64) -> (volts: f64) {\n    twice = meas.raw.twice(raw)\n    volts = to_volts(twice)\n}\n";
/// Its ends of lines are those of Windows, and a copy keeps them.
pub(super) const WITHIN: &str = "labcraft 1\r\n\r\nfn within(x: f64) -> (y: f64) {\r\n    y = x\r\n}\r\n";
pub(super) const TWICE: &str = "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = x\n}\n";
const MEAS: &str =
    "# ours\nname = \"meas\" # the bench\nversion = \"1.2.0\"\ndescription = \"Readings\"\nprivate = [\"to_volts\"]\n\n[mask]\nband = \"M\"\n";
/// The same once copied from `../bench_a/meas` into the project.
const MEAS_COPIED: &str = "# ours\nname = \"meas\" # the bench\nversion = \"1.2.0\"\ndescription = \"Readings\"\nprivate = [\"to_volts\"]\ncopied_from = { path = \"../../bench_a/meas\", version = \"1.2.0\" }\n\n[mask]\nband = \"M\"\n";
pub(super) const CHECK_SUPPLY: &str = "labcraft 1\n\nuse meas\n\nfn check_supply(raw: f64) -> (volts: f64) {\n    volts = meas.read_volts(raw)\n}\n";
pub(super) const LINK: &str = "[dependencies]\nmeas = { path = \"../bench_a/meas\" }\n";

/// A function `name` that calls `callee` of `library`.
pub(super) fn caller(name: &str, library: &str, callee: &str) -> String {
    format!("labcraft 1\n\nuse {library}\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = {library}.{callee}(x)\n}}\n")
}

pub(super) fn leaf(name: &str) -> String {
    TWICE.replace("twice", name)
}

/// `meas`, in `bench_a` beside the project, with what a copy does not take.
fn put_meas(memory: &Memory) {
    for (file, held) in [
        ("labcraft.toml", MEAS),
        ("read_volts.lcf", READ_VOLTS),
        ("to_volts.lcf", TO_VOLTS),
        ("within.lcf", WITHIN),
        ("raw/twice.lcf", TWICE),
        ("sim/empty.toml", ""),
        ("sim/notes.toml", "title = \"no simulation\"\n"),
        ("README.md", "# meas\n"),
        (".hidden.toml", ""),
        (".git/f.lcf", "labcraft 1\n"),
    ] {
        memory.put(format!("/bench_a/meas/{file}"), held);
    }
    memory.put_link("/bench_a/meas/linked.lcf", "/bench_a/other.lcf");
    memory.put("/bench_a/other.lcf", leaf("linked"));
}

/// The project `bench_b`, and `meas` outside it.
pub(super) fn bench_b(files: &[(&str, &str)]) -> (Session, Arc<Memory>) {
    let (session, memory) = project(&[&[("check_supply.lcf", CHECK_SUPPLY)], files].concat());
    put_meas(&memory);
    (session, memory)
}

/// Every file outside the project.
pub(super) fn outside(memory: &Memory) -> Vec<(PathBuf, u128, Vec<u8>)> {
    let files = memory.files("/").into_iter().filter(|(path, _)| !path.starts_with("/p"));
    files.map(|(path, modified)| (path.clone(), modified, memory.get(&path).unwrap_or_default())).collect()
}

/// The files of the project, by their paths from it.
fn files(memory: &Memory) -> Vec<String> {
    all(memory).0.iter().map(|(path, _)| path.strip_prefix("/p").unwrap().to_string_lossy().replace('\\', "/")).collect()
}

const ADD: fn() -> Value = || json!({ "from": "../bench_a/meas" });

fn copy() -> Value {
    json!({ "from": "../bench_a/meas", "mode": "copy" })
}

/// Scenario 6, points 1 to 3.
#[test]
fn a_link_writes_its_entry_and_nothing_else() {
    let (mut session, memory) = bench_b(&[]);
    let (before, there) = (all(&memory), outside(&memory));
    let result = ok(&mut session, "library.add", ADD());
    assert_eq!(text(&memory, "/p/labcraft.toml"), LINK);
    assert_eq!(result["names"], json!({ "library": "meas", "path": "../bench_a/meas" }));
    assert_eq!(result["files"], json!([{ "file": "labcraft.toml", "revision": sha(LINK) }]));
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)));
    assert_eq!(files(&memory), ["check_supply.lcf", "labcraft.toml"]);
    undone_and_redone(&mut session, &memory, &before);
    // An absolute path gives the same entry, and what the manifest held stays.
    let held = "# ours\r\nversion = \"0.1.0\"\r\n";
    memory.put("/p/labcraft.toml", held);
    ok(&mut session, "library.add", json!({ "from": "/bench_a/meas", "mode": "link" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), format!("{held}\r\n{}", LINK.replace('\n', "\r\n")));
    assert_eq!(outside(&memory), there);
}

/// Scenario 7, points 1, 2 and 4.
#[test]
fn a_copy_is_a_folder_of_the_project_and_says_where_it_comes_from() {
    let (mut session, memory) = bench_b(&[("labcraft.toml", LINK)]);
    let (before, there) = (all(&memory), outside(&memory));
    let result = ok(&mut session, "library.copy_into_project", json!({ "names": ["meas"] }));
    assert_eq!(result["names"], json!({ "libraries": ["meas"] }));
    assert_eq!(result["left_out"], json!(["meas/sim/notes.toml"]), "it may be a simulation file with a mistake");
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)), "{result}");
    assert_eq!(
        files(&memory),
        [
            "check_supply.lcf",
            "meas/labcraft.toml",
            "meas/raw/twice.lcf",
            "meas/read_volts.lcf",
            "meas/sim/empty.toml",
            "meas/to_volts.lcf",
            "meas/within.lcf"
        ],
        "the manifest of the project held nothing else"
    );
    for (file, held) in [("read_volts.lcf", READ_VOLTS), ("to_volts.lcf", TO_VOLTS), ("within.lcf", WITHIN), ("raw/twice.lcf", TWICE)] {
        assert_eq!(text(&memory, &format!("/p/meas/{file}")), held);
    }
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), MEAS_COPIED);
    assert_eq!(text(&memory, "/p/check_supply.lcf"), CHECK_SUPPLY);
    let copied = all(&memory);
    undone_and_redone(&mut session, &memory, &before);
    // The same files from a copy made at once.
    ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    let result = ok(&mut session, "library.add", copy());
    assert_eq!(result["names"], json!({ "library": "meas", "folder": "meas", "libraries": ["meas"] }));
    assert_eq!(all(&memory), copied);
    // The copy can be changed, and the original does not follow.
    ok(&mut session, "node.add", json!({ "file": "meas/to_volts.lcf", "call": "core.abs" }));
    assert_eq!(outside(&memory), there);
}

#[test]
fn a_copy_without_a_manifest_gets_one_that_says_where_it_comes_from() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    ok(&mut session, "library.add", json!({ "from": "../shared/dsp", "mode": "copy" }));
    assert_eq!(text(&memory, "/p/dsp/labcraft.toml"), "copied_from = { path = \"../../shared/dsp\" }\n");
    assert_eq!(text(&memory, "/p/dsp/gain.lcf"), leaf("gain"));
    // A copy of a copy comes from the copy.
    memory.put("/shared/dsp/labcraft.toml", "copied_from = { version = \"1.0.0\" }\nversion = \"2.0.0\"\n");
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "library.add", json!({ "from": "../shared/dsp", "mode": "copy" }));
    assert_eq!(text(&memory, "/p/dsp/labcraft.toml"), "copied_from = { path = \"../../shared/dsp\", version = \"2.0.0\" }\nversion = \"2.0.0\"\n");
}

/// `meas` uses `dsp` by its own manifest, `lacks` uses `tools`, which the project gives it, and `filters` uses `dsp` too.
pub(super) fn chain() -> (Session, Arc<Memory>) {
    let (session, memory) = bench_b(&[]);
    memory.put("/bench_a/meas/labcraft.toml", "name = \"meas\"\n\n[dependencies]\ndsp = { path = \"../../shared/dsp\" }\n");
    memory.put("/bench_a/meas/smooth.lcf", caller("smooth", "dsp", "gain"));
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    memory.put("/shared/tools/turn.lcf", leaf("turn"));
    memory.put("/shared/lacks/f.lcf", caller("f", "tools", "turn"));
    memory.put("/shared/filters/labcraft.toml", "[dependencies]\ndsp = { path = \"../dsp\" }\n");
    memory.put("/shared/filters/low.lcf", caller("low", "dsp", "gain"));
    (session, memory)
}

fn add(session: &mut Session, from: &str) -> Value {
    ok(session, "library.add", json!({ "from": from }))
}

/// Scenario 6, point 8, and scenario 7, point 3.
#[test]
fn a_copy_takes_along_what_it_uses_of_other_folders() {
    let (mut session, memory) = chain();
    let there = outside(&memory);
    add(&mut session, "../bench_a/meas");
    let before = all(&memory);
    let result = ok(&mut session, "library.copy_into_project", json!({ "names": ["meas"] }));
    assert_eq!(result["names"], json!({ "libraries": ["dsp", "meas"] }));
    assert_eq!(result["summary"]["errors"], json!(0), "{result}");
    assert_eq!(text(&memory, "/p/meas/labcraft.toml"), "name = \"meas\"\ncopied_from = { path = \"../../bench_a/meas\" }\n");
    assert_eq!(text(&memory, "/p/dsp/labcraft.toml"), "copied_from = { path = \"../../shared/dsp\" }\n");
    undone_and_redone(&mut session, &memory, &before);

    // Another library uses `dsp` too: there would be two of that name.
    add(&mut session, "../shared/filters");
    let before = all(&memory);
    let error = refused_with(&mut session, &memory, "library.copy_into_project", json!({ "names": ["meas"] }), "name.taken");
    assert!(error.message.contains("filters"), "{}", error.message);
    assert_eq!(error.to_json()["error"]["needs"], json!(["filters"]));
    let result = ok(&mut session, "library.copy_into_project", json!({ "names": ["meas", "filters"] }));
    assert_eq!(result["names"], json!({ "libraries": ["dsp", "filters", "meas"] }));
    assert_eq!(result["summary"]["errors"], json!(0), "{result}");
    assert!(memory.get("/p/labcraft.toml").is_none());
    undone_and_redone(&mut session, &memory, &before);
    assert_eq!(outside(&memory), there);
}

/// A project never keeps half of what it needs: what it gives to a library by an entry of its own comes along, and so does its entry.
#[test]
fn a_copy_takes_along_what_the_project_gives_it() {
    let (mut session, memory) = chain();
    let error = refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/lacks" }), "library.missing");
    assert!(error.message.contains("`tools`") && error.message.contains("`../shared/tools`"), "{}", error.message);
    add(&mut session, "../shared/tools");
    add(&mut session, "../shared/lacks");
    let before = all(&memory);
    let error = refused_with(&mut session, &memory, "library.copy_into_project", json!({ "names": ["tools"] }), "name.taken");
    assert_eq!(error.to_json()["error"]["needs"], json!(["lacks"]));
    let result = ok(&mut session, "library.copy_into_project", json!({ "names": ["lacks"] }));
    assert_eq!((&result["names"], &result["diagnostics"]), (&json!({ "libraries": ["lacks", "tools"] }), &json!([])));
    assert!(memory.get("/p/labcraft.toml").is_none());
    undone_and_redone(&mut session, &memory, &before);
}

/// Scenario 6, point 7.
#[test]
fn what_stops_a_library_is_said_before_anything_is_written() {
    let (mut session, memory) = chain();
    memory.put("/p/quick.lcf", leaf("quick"));
    memory.put("/p/held/f.lcf", leaf("f"));
    memory.put_folder("/shared/empty/deep");
    memory.put("/shared/held/f.lcf", leaf("f"));
    memory.put("/shared/core/f.lcf", leaf("f"));
    memory.put("/shared/two words/f.lcf", leaf("f"));
    memory.put("/shared/broken/labcraft.toml", "name = ");
    memory.put("/shared/nobody/f.lcf", caller("f", "unheard", "g"));
    memory.put("/shared/nowhere/labcraft.toml", "[dependencies]\ngone = { path = \"../gone\" }\n");
    memory.put("/shared/below/labcraft.toml", "name = \"below\"\n");
    memory.put("/shared/below/raw/f.lcf", caller("f", "unheard", "g"));
    memory.put("/shared/visa_like/labcraft.toml", "name = \"queue\"\n");
    memory.put("/p/extra.lcf", caller("extra", "held", "f"));
    let there = outside(&memory);
    for mode in ["link", "copy"] {
        for (from, code) in [
            ("../shared/empty", "params.invalid"),
            ("../shared", "params.invalid"),
            ("held", "params.invalid"),
            (".", "params.invalid"),
            ("../shared/held", "name.taken"),
            ("../shared/core", "name.taken"),
            ("../shared/visa_like", "name.taken"),
            ("../shared/two words", "name.invalid"),
            ("../shared/broken", "file.unparsed"),
            ("../shared/nobody", "library.missing"),
            ("../shared/nowhere", "library.missing"),
            ("../shared/below", "library.missing"),
            ("../shared/gone", "path.not_found"),
            ("../shared/dsp/gain.lcf", "path.invalid"),
            ("//server/share/meas", "path.invalid"),
        ] {
            refused_with(&mut session, &memory, "library.add", json!({ "from": from, "mode": mode }), code);
        }
    }
    add(&mut session, "../bench_a/meas");
    memory.put("/other/meas/f.lcf", leaf("f"));
    memory.put("/other/dsp/gain.lcf", leaf("gain"));
    for mode in ["link", "copy"] {
        // A second `meas`, and another `dsp` than the one that `meas` brings.
        refused_with(&mut session, &memory, "library.add", json!({ "from": "../other/meas", "mode": mode }), "name.taken");
        refused_with(&mut session, &memory, "library.add", json!({ "from": "../other/dsp", "mode": mode }), "name.taken");
    }
    // The same `dsp`: two manifests can name one folder (spec 4.3).
    assert_eq!(add(&mut session, "../shared/dsp")["summary"]["errors"], json!(0));
    let now: Vec<_> = outside(&memory).into_iter().filter(|(path, ..)| !path.starts_with("/other")).collect();
    assert_eq!(now, there);
}

/// A linked library does not see the folders of the project (cli.md 3), and a copy does.
#[test]
fn a_library_that_needs_a_folder_of_the_project_can_only_be_copied() {
    let (mut session, memory) = chain();
    memory.put("/p/tools/turn.lcf", leaf("turn"));
    let error = refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/lacks" }), "library.missing");
    assert!(error.message.contains("copy `lacks` instead"), "{}", error.message);
    let result = ok(&mut session, "library.add", json!({ "from": "../shared/lacks", "mode": "copy" }));
    assert_eq!((&result["names"]["libraries"], &result["diagnostics"]), (&json!(["lacks"]), &json!([])));
}

#[test]
fn a_sub_library_that_uses_the_one_above_it_says_to_add_that_one() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/bench_a/meas/raw/back.lcf", caller("back", "meas", "within"));
    memory.put("/bench_a/meas/read_volts.lcf", leaf("read_volts"));
    for mode in ["link", "copy"] {
        let error = refused_with(&mut session, &memory, "library.add", json!({ "from": "../bench_a/meas/raw", "mode": mode }), "library.missing");
        assert!(error.message.contains("add `../bench_a/meas` first"), "{}", error.message);
    }
    add(&mut session, "../bench_a/meas");
    assert_eq!(add(&mut session, "../bench_a/meas/raw")["summary"]["errors"], json!(0));
}

/// A file of a library without a `name` writes `use raw` for its sub-library, which means something only where it is the root.
#[test]
fn a_use_that_would_find_another_library_stops_it() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/shared/kit/f.lcf", caller("f", "raw", "g"));
    memory.put("/shared/kit/raw/g.lcf", leaf("g"));
    refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/kit" }), "library.missing");
    memory.put("/p/raw/g.lcf", leaf("g"));
    ok(&mut session, "library.check", json!({}));
    let error = refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/kit", "mode": "copy" }), "name.taken");
    assert!(error.message.contains("use raw"), "{}", error.message);
}

/// An entry comes before a `--lib-path` (cli.md 3), and so does a folder.
#[test]
fn a_library_of_a_lib_path_that_the_project_uses_is_not_hidden() {
    let memory = Arc::new(Memory::new());
    memory.put("/libs/dsp/gain.lcf", leaf("gain"));
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    memory.put("/p/main.lcf", caller("main", "dsp", "gain"));
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/libs")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    for mode in ["link", "copy"] {
        refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/dsp", "mode": mode }), "name.taken");
    }
}

/// Scenario 6, point 9: attached to a window or not, and whichever command carries the call.
#[test]
fn only_the_user_reads_a_folder_outside() {
    let (mut session, memory) = bench_b(&[("labcraft.toml", LINK)]);
    let agent = Author::Agent("claude".to_owned());
    for window in [false, true] {
        if window {
            session.with_window();
        }
        for (id, params) in [
            ("library.add", ADD()),
            ("library.add", json!({})),
            ("library.copy_into_project", json!({ "names": ["meas"] })),
            ("library.set_folder", json!({ "name": "meas", "from": "../bench_a/meas" })),
        ] {
            let before = all(&memory);
            assert_eq!(refused(&mut session, &agent, id, params.clone()).code, "agent.not_allowed", "{id}");
            let carried = json!({ "id": id, "params": params });
            assert_eq!(refused(&mut session, &agent, "commands.execute", carried.clone()).code, "agent.not_allowed", "{id}");
            for author in [&agent, &Author::User] {
                assert_eq!(refused(&mut session, author, "commands.batch", json!({ "commands": [carried] })).code, "params.invalid", "{id}");
            }
            assert_eq!(all(&memory), before);
        }
    }
    // What it can do is take a link away, and take that back.
    session.execute_as(&agent, "library.unlink", &json!({ "name": "meas" })).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(memory.get("/p/labcraft.toml").is_none());
    session.execute_as(&agent, "history.undo", &json!({})).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(text(&memory, "/p/labcraft.toml"), LINK);
}

/// Scenario 8, point 2.
#[test]
fn a_library_that_moved_gets_its_new_folder() {
    let gone = "version = \"0.1.0\"\n\n[dependencies]\nmeas = { path = \"../gone/meas\" } # ours\n";
    let (mut session, memory) = bench_b(&[("labcraft.toml", gone)]);
    memory.put("/shared/dsp/labcraft.toml", "name = \"dsp\"\n");
    memory.put("/bench_a/nameless/read_volts.lcf", leaf("read_volts"));
    let (before, there) = (all(&memory), outside(&memory));
    let set = |from: &str| json!({ "name": "meas", "from": from });
    refused_with(&mut session, &memory, "library.copy_into_project", json!({ "names": ["meas"] }), "library.missing");
    let error = refused_with(&mut session, &memory, "library.set_folder", set("../shared/dsp"), "params.invalid");
    assert!(error.message.contains("`dsp`"), "{}", error.message);
    refused_with(&mut session, &memory, "library.set_folder", set("../gone/meas"), "path.not_found");
    refused_with(&mut session, &memory, "library.set_folder", json!({ "name": "other", "from": "../bench_a/meas" }), "params.invalid");
    let result = ok(&mut session, "library.set_folder", set("../bench_a/meas"));
    assert_eq!(text(&memory, "/p/labcraft.toml"), gone.replace("../gone/meas", "../bench_a/meas"));
    assert_eq!(result["names"], json!({ "library": "meas", "path": "../bench_a/meas" }));
    assert_eq!(result["summary"]["errors"], json!(0), "{result}");
    assert_eq!(ok(&mut session, "library.set_folder", set("../bench_a/meas"))["step"], Value::Null, "it is there already");
    undone_and_redone(&mut session, &memory, &before);
    // A folder that gives no name is taken by the entry, as `check` takes it.
    assert_eq!(ok(&mut session, "library.set_folder", set("../bench_a/nameless"))["summary"]["errors"], json!(0));
    assert_eq!(outside(&memory), there);
}

#[test]
fn an_entry_goes_and_what_uses_it_is_said() {
    let (mut session, memory) = bench_b(&[("labcraft.toml", LINK)]);
    let (before, there) = (all(&memory), outside(&memory));
    let error = refused_with(&mut session, &memory, "library.unlink", json!({ "name": "mea" }), "params.invalid");
    assert_eq!(error.expected, ["meas"]);
    let result = ok(&mut session, "library.unlink", json!({ "name": "meas" }));
    assert!(memory.get("/p/labcraft.toml").is_none(), "nothing else was in it");
    let said: Vec<(&Value, &Value)> = result["diagnostics"].as_array().into_iter().flatten().map(|found| (&found["code"], &found["file"])).collect();
    assert_eq!(said, [(&json!("LC2004"), &json!("check_supply.lcf"))]);
    assert_eq!(text(&memory, "/p/check_supply.lcf"), CHECK_SUPPLY);
    undone_and_redone(&mut session, &memory, &before);
    assert_eq!(outside(&memory), there);
}

#[test]
fn a_manifest_that_cannot_be_written_is_refused() {
    let (mut session, memory) = bench_b(&[]);
    for (manifest, code) in [("version = ", "file.unparsed"), ("dependencies = [\"visa\"]\n", "file.unparsed")] {
        memory.put("/p/labcraft.toml", manifest);
        ok(&mut session, "library.check", json!({}));
        refused_with(&mut session, &memory, "library.add", ADD(), code);
    }
    memory.put("/p/labcraft.toml", LINK);
    let stale = json!({ "name": "meas", "expected_revision": { "labcraft.toml": sha("other") } });
    refused_with(&mut session, &memory, "library.unlink", stale, "file.stale");
}

/// In a project that has a name, the folder is `bench.meas`, and the files that write `meas` would lose it.
#[test]
fn a_copy_in_a_project_that_has_a_name_is_refused_when_its_files_use_it() {
    let named = format!("name = \"bench\"\n\n{LINK}");
    let (mut session, memory) = bench_b(&[("labcraft.toml", &named)]);
    let error = refused_with(&mut session, &memory, "library.copy_into_project", json!({ "names": ["meas"] }), "params.invalid");
    assert!(error.message.contains("`bench.meas`"), "{}", error.message);
}

/// Names that one system takes and another does not.
#[test]
fn a_copy_holds_only_names_that_every_system_can_hold() {
    for (one, two) in [("within.lcf", "Within.lcf"), ("raw/f.lcf", "Raw/g.lcf"), ("con.lcf", "x.lcf"), ("aux/f.lcf", "x.lcf")] {
        let (mut session, memory) = bench_b(&[]);
        for file in [one, two] {
            let name = file.rsplit('/').next().unwrap().trim_end_matches(".lcf");
            memory.put(format!("/bench_a/meas/{file}"), leaf(name));
        }
        refused_with(&mut session, &memory, "library.add", copy(), "path.invalid");
    }
    // What the project has under another case is in the way, on every system.
    let (mut session, memory) = bench_b(&[("Meas/f.lcf", &leaf("f"))]);
    refused_with(&mut session, &memory, "library.add", copy(), "name.taken");
    let (mut session, memory) = bench_b(&[]);
    memory.put_folder("/p/meas");
    refused_with(&mut session, &memory, "library.add", copy(), "name.taken");
}

#[test]
fn a_copy_that_undo_could_not_give_back_is_refused() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/bench_a/meas/large.lcf", vec![b'/'; (4 << 20) + 1]);
    refused_with(&mut session, &memory, "library.add", copy(), "file.too_large");
    memory.put("/bench_a/meas/large.lcf", leaf("large"));
    for index in 0..17 {
        // Comments, 68 MiB in all.
        memory.put(format!("/bench_a/meas/f{index}.lcf"), leaf(&format!("f{index}")) + &"//\n".repeat((4 << 20) / 3 - 100));
    }
    refused_with(&mut session, &memory, "library.add", copy(), "file.too_large");
}

/// A `.toml` that is no simulation file is not copied, and counts for nothing of what the copy may hold.
#[test]
fn what_a_copy_does_not_take_does_not_count() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/bench_a/meas/data/large.toml", vec![b'#'; (4 << 20) + 1]);
    for index in 0..17 {
        memory.put(format!("/bench_a/meas/data/d{index}.toml"), "x = 1\n".to_owned() + &"#".repeat((4 << 20) - 100));
    }
    ok(&mut session, "library.add", copy());
    assert!(files(&memory).iter().all(|file| !file.contains("data")));
}

/// Two names that one folder takes on Windows and on macOS.
#[test]
fn a_copy_brings_no_two_names_that_differ_by_their_case() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/shared/kit/labcraft.toml", "[dependencies]\ndsp = { path = \"../dsp\" }\nDSP = { path = \"../old/DSP\" }\n");
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    memory.put("/shared/old/DSP/gain.lcf", leaf("gain"));
    refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/kit", "mode": "copy" }), "name.taken");
}

/// `queue` of the language gives way to a library of the user (cli.md 3): a library that uses it would find another one.
#[test]
fn a_library_of_the_language_that_the_project_replaces_stops_it() {
    let uses = "labcraft 1\n\nuse queue\n\nfn f() -> () {}\n";
    let (mut session, memory) = bench_b(&[("queue/f.lcf", &leaf("f"))]);
    memory.put("/shared/acq/f.lcf", uses);
    let error = refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/acq", "mode": "copy" }), "name.taken");
    assert!(error.message.contains("use queue"), "{}", error.message);
    // A link does not see the folder.
    assert_eq!(add(&mut session, "../shared/acq")["diagnostics"], json!([]));

    let (mut session, memory) = bench_b(&[("labcraft.toml", "[dependencies]\nqueue = { path = \"../shared/mine\" }\n")]);
    memory.put("/shared/mine/f.lcf", leaf("f"));
    memory.put("/shared/acq/f.lcf", uses);
    refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/acq" }), "name.taken");
}

/// The folder that a `--lib-path` gives already holds the same files.
#[test]
fn a_library_of_a_lib_path_can_be_linked_or_copied_from_its_own_folder() {
    for mode in ["link", "copy"] {
        let memory = Arc::new(Memory::new());
        memory.put("/libs/dsp/gain.lcf", leaf("gain"));
        memory.put("/libs/dsp/raw/f.lcf", leaf("f"));
        memory.put("/p/main.lcf", caller("main", "dsp", "gain"));
        memory.put("/p/other.lcf", caller("other", "dsp.raw", "f"));
        let ws: Arc<dyn Workspace> = memory.clone();
        let mut session = Session::new(ws, config(vec![PathBuf::from("/libs")]), false).unwrap_or_else(|error| panic!("{error:?}"));
        let result = ok(&mut session, "library.add", json!({ "from": "/libs/dsp", "mode": mode }));
        assert_eq!(result["summary"]["errors"], json!(0), "{mode}: {result}");
    }
}

/// A link put in the place of the copy leads to the original: neither undo nor redo goes through it.
#[test]
fn undo_and_redo_never_write_through_a_link_to_the_original() {
    let (mut session, memory) = bench_b(&[]);
    ok(&mut session, "library.add", copy());
    ok(&mut session, "history.undo", json!({}));
    let there = outside(&memory);
    memory.put_link("/p/meas", "/bench_a/meas");
    assert_eq!(refused(&mut session, &Author::User, "history.redo", json!({})).code, "file.stale");
    assert_eq!(outside(&memory), there);

    // An ordinary edit in the copy, when the original has come to the same bytes.
    let (mut session, memory) = bench_b(&[]);
    ok(&mut session, "library.add", copy());
    ok(&mut session, "node.add", json!({ "file": "meas/to_volts.lcf", "call": "core.abs" }));
    memory.put("/bench_a/meas/to_volts.lcf", memory.get("/p/meas/to_volts.lcf").unwrap());
    let there = outside(&memory);
    memory.put_link("/p/meas", "/bench_a/meas");
    assert_eq!(refused(&mut session, &Author::User, "history.undo", json!({})).code, "file.stale");
    assert_eq!(outside(&memory), there);
}

/// Two sub-libraries that name two folders `dsp`: a copy would give both the same one.
#[test]
fn a_library_whose_own_manifests_give_one_name_to_two_folders_is_refused() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/shared/kit/f.lcf", leaf("f"));
    for (sub, place) in [("a", "one"), ("b", "two")] {
        memory.put(format!("/shared/kit/{sub}/labcraft.toml"), format!("[dependencies]\ndsp = {{ path = \"../../{place}/dsp\" }}\n"));
        memory.put(format!("/shared/kit/{sub}/f.lcf"), caller("f", "dsp", "gain"));
        memory.put(format!("/shared/{place}/dsp/gain.lcf"), leaf("gain"));
    }
    for mode in ["link", "copy"] {
        refused_with(&mut session, &memory, "library.add", json!({ "from": "../shared/kit", "mode": mode }), "name.taken");
    }
}

/// An entry named as a library that nothing replaces is never used: it goes, since its path would lead elsewhere from the copy.
#[test]
fn an_entry_that_is_never_used_does_not_stop_a_copy() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/shared/kit/f.lcf", leaf("f"));
    memory.put("/shared/kit/labcraft.toml", "version = \"1.0.0\"\n\n[dependencies]\ncore = { path = \"../dsp\" }\n");
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    let result = ok(&mut session, "library.add", json!({ "from": "../shared/kit", "mode": "copy" }));
    assert_eq!((&result["names"]["libraries"], &result["diagnostics"]), (&json!(["kit"]), &json!([])));
    let after = "version = \"1.0.0\"\ncopied_from = { path = \"../../shared/kit\", version = \"1.0.0\" }\n";
    assert_eq!(text(&memory, "/p/kit/labcraft.toml"), after);
}

/// What the original writes in a way that the copy cannot is said of the original.
#[test]
fn a_manifest_that_a_copy_cannot_write_names_the_original() {
    let (mut session, memory) = bench_b(&[]);
    memory.put("/bench_a/meas/labcraft.toml", "name = \"meas\"\n\n[copied_from]\nversion = \"1.0.0\"\n");
    let error = refused_with(&mut session, &memory, "library.add", copy(), "file.unparsed");
    assert!(error.message.contains("`../bench_a/meas/labcraft.toml`"), "{}", error.message);
}

/// A library that holds the project can be linked, and not copied into itself.
#[test]
fn a_library_that_holds_the_project_can_only_be_linked() {
    let memory = Arc::new(Memory::new());
    memory.put("/meas/labcraft.toml", "name = \"meas\"\n");
    memory.put("/meas/within.lcf", leaf("within"));
    memory.put("/meas/examples/demo/main.lcf", caller("main", "meas", "within"));
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { root: PathBuf::from("/meas/examples/demo"), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(refused(&mut session, &Author::User, "library.add", json!({ "from": "../..", "mode": "copy" })).code, "params.invalid");
    let result = add(&mut session, "../..");
    assert_eq!(text(&memory, "/meas/examples/demo/labcraft.toml"), "[dependencies]\nmeas = { path = \"../..\" }\n");
    assert_eq!(result["summary"]["errors"], json!(0), "{result}");
}

/// The manifest of the project says nothing of the library that holds it, whose entry is the one to mend.
#[test]
fn a_project_inside_a_library_mends_its_own_entry() {
    let memory = Arc::new(Memory::new());
    memory.put("/meas/within.lcf", leaf("within"));
    memory.put("/meas/demo/main.lcf", caller("main", "meas", "within"));
    memory.put("/meas/demo/labcraft.toml", "[dependencies]\nmeas = { path = \"../../gone\" }\ndsp = { path = \"../../gone\" }\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let config = Config { root: PathBuf::from("/meas/demo"), ..config(Vec::new()) };
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "library.set_folder", json!({ "name": "meas", "from": ".." }));
    let after = "[dependencies]\nmeas = { path = \"..\" }\ndsp = { path = \"../../gone\" }\n";
    assert_eq!(text(&memory, "/meas/demo/labcraft.toml"), after);
}

/// An entry of the project that goes through the folder renamed follows it.
#[test]
fn a_rename_follows_the_paths_of_dependencies() {
    let root = "[dependencies]\nraw = { path = \"libs/meas/raw\" } # ours\n";
    let other = "[dependencies]\nnear = { path = \"../libs/meas\" }\ndsp = { path = \"../../shared/dsp\" }\n";
    let (mut session, memory) = project(&[
        ("labcraft.toml", root),
        ("main.lcf", &caller("main", "raw", "twice")),
        ("libs/meas/raw/twice.lcf", TWICE),
        ("libs/meas/within.lcf", &leaf("within")),
        ("other/labcraft.toml", other),
        ("other/f.lcf", &caller("f", "near", "within")),
    ]);
    memory.put("/shared/dsp/gain.lcf", leaf("gain"));
    assert_eq!(ok(&mut session, "library.check", json!({}))["summary"]["errors"], json!(0));
    let before = all(&memory);
    let result = ok(&mut session, "library.rename", json!({ "folder": "libs/meas", "name": "volts" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), root.replace("libs/meas", "libs/volts"));
    assert_eq!(text(&memory, "/p/other/labcraft.toml"), other.replace("libs/meas", "libs/volts"));
    assert_eq!(result["summary"]["errors"], json!(0), "{result}");
    undone_and_redone(&mut session, &memory, &before);
}

/// Each command, its undo and its redo, with each change refused in turn: all of it is given back, and the original never changes.
#[test]
fn a_change_that_the_system_refuses_leaves_nothing_half_done() {
    let (_, memory) = chain();
    let there = outside(&memory);
    for (id, params, manifest) in [
        ("library.add", ADD(), ""),
        ("library.add", copy(), ""),
        ("library.copy_into_project", json!({ "names": ["meas"] }), LINK),
        ("library.set_folder", json!({ "name": "meas", "from": "../bench_a/meas" }), "[dependencies]\nmeas = { path = \"../gone\" }\n"),
        ("library.unlink", json!({ "name": "meas" }), LINK),
    ] {
        memory.put("/p/labcraft.toml", format!("version = \"0.1.0\"\n{manifest}"));
        let (mut session, memory, refusing) = refusing_in(memory.clone(), false);
        let before = all(&memory);
        // Refuses each change in turn, until the command makes fewer.
        let each = |session: &mut Session, id: &str, params: &Value| {
            for at in 1.. {
                refusing.refuse(at);
                let now = all(&memory);
                match session.execute(id, params) {
                    Ok(_) => return at,
                    Err(error) => assert_eq!((error.code, all(&memory)), ("file.unwritable", now), "{id}, change {at}"),
                }
                assert!(at < 100, "{id}");
            }
            0
        };
        assert!(each(&mut session, id, &params) > 1, "{id}");
        let after = all(&memory);
        each(&mut session, "history.undo", &json!({}));
        assert_eq!(all(&memory), before, "{id}");
        each(&mut session, "history.redo", &json!({}));
        assert_eq!(all(&memory), after, "{id}");
        refusing.refuse(0);
        ok(&mut session, "history.undo", json!({}));
        assert_eq!(all(&memory), before, "{id}");
        assert_eq!(outside(&memory), there, "{id}");
        assert!(memory.metadata(Path::new("/p/meas")).is_err());
    }
}
