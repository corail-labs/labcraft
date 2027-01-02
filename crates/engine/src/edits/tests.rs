//! The editing commands through the session (commands.md 9.1 to 9.5): steps, revisions, batches, undo for the user and
//! for an agent. The texts expected are written by hand; a revision is worked out with `sha2`, not with `revision`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use labcraft_types::Limits;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::history::Author;
use crate::{CommandError, Config, Memory, Session, Shipped, Still, Workspace};

mod described;
mod entering;
mod entries;
mod given_names;
mod holes;
mod kept_entries;
mod library;
mod linked_files;
mod linked_pages;
mod linking;
mod looking;
mod members;
mod moving;
mod next_outputs;
mod notches;
mod outputs;
mod own_library;
mod private;
mod private_drawn;
mod search;
mod unknown_names;
mod uses;
mod variadic;

const START: &str = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
/// Not canonical: undo must give these bytes back.
const LOOSE: &str = "labcraft 1\n\nfn g(x: f64) -> (y: f64) {\n  y   =   x\n}\n";

/// The configuration of the tests, the project in `/p`, with these lib paths.
fn config(lib_paths: Vec<PathBuf>) -> Config {
    Config {
        root: PathBuf::from("/p"),
        lib_paths,
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    }
}

fn session() -> (Session, Arc<Memory>) {
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", START);
    memory.put("/p/g.lcf", LOOSE);
    memory.put("/p/notes.toml", "");
    let config = config(Vec::new());
    let ws: Arc<dyn Workspace> = memory.clone();
    (Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}")), memory)
}

#[track_caller]
fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {}", error.to_json()))
}

#[track_caller]
fn refused(session: &mut Session, author: &Author, id: &str, params: Value) -> CommandError {
    match session.execute_as(author, id, &params) {
        Ok(value) => panic!("{id}: an error expected, got {value}"),
        Err(error) => error,
    }
}

fn text(memory: &Memory, path: &str) -> String {
    String::from_utf8(memory.get(path).unwrap_or_default()).unwrap_or_default()
}

fn sha(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    format!("sha256:{}", digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

const ADDED: &str = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add()\n    y = x\n}\n";

#[test]
fn an_edit_writes_canonical_text_and_returns_its_step_and_revision() {
    let (mut session, memory) = session();
    let result = ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    assert_eq!(text(&memory, "/p/f.lcf"), ADDED);
    assert_eq!(result["step"], 1);
    assert_eq!(result["files"], json!([{ "file": "f.lcf", "revision": sha(ADDED) }]));
    assert_eq!(result["names"], json!({ "node": "sum" }));
    assert_eq!(result["renamed"], json!([]));
    // `sum` misses its two inputs, and `f.lcf` was written: its diagnostics are given.
    let codes: Vec<&str> = result["diagnostics"].as_array().into_iter().flatten().filter_map(|diagnostic| diagnostic["code"].as_str()).collect();
    assert_eq!(codes, ["LC2101"], "{result}");
    assert_eq!(result["summary"]["errors"], 1);
}

#[test]
fn undo_gives_back_every_byte_and_redo_replays() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "g.lcf", "call": "core.add" }));
    ok(&mut session, "constant.add", json!({ "file": "g.lcf", "value": "240 V" }));
    let after = text(&memory, "/p/g.lcf");
    let undone = ok(&mut session, "history.undo", json!({}));
    assert_eq!((undone["step"].clone(), undone["author"].clone(), undone["label"].clone()), (json!(2), json!("user"), json!("Add constant")));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/g.lcf"), LOOSE, "the text that was not canonical comes back byte for byte");
    assert_eq!(session.execute("history.undo", &json!({})).map_err(|error| error.code), Err("history.empty"));
    ok(&mut session, "history.redo", json!({}));
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/g.lcf"), after);
    assert_eq!(session.execute("history.redo", &json!({})).map_err(|error| error.code), Err("history.empty"));
}

/// The notice of an agent undoes the step it names, or nothing (ide.md 8).
#[test]
fn an_undo_of_a_step_named_undoes_it_only_while_it_is_the_last() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "g.lcf", "call": "core.add" }));
    ok(&mut session, "constant.add", json!({ "file": "g.lcf", "value": "240 V" }));
    let after = text(&memory, "/p/g.lcf");
    let error = refused(&mut session, &Author::User, "history.undo", json!({ "step": 1 }));
    assert_eq!(error.code, "file.stale");
    assert!(error.message.contains("not step 1"), "{}", error.message);
    assert_eq!(text(&memory, "/p/g.lcf"), after, "nothing changed");
    assert_eq!(ok(&mut session, "history.undo", json!({ "step": 2 }))["step"], json!(2));
}

#[test]
fn a_stale_revision_changes_nothing() {
    let (mut session, memory) = session();
    let error = refused(
        &mut session,
        &Author::User,
        "node.add",
        json!({ "file": "f.lcf", "call": "core.add", "expected_revision": { "f.lcf": sha("old") } }),
    );
    assert_eq!(error.code, "file.stale");
    assert!(error.message.contains(&sha(START)), "the current revision: {}", error.message);
    assert_eq!(text(&memory, "/p/f.lcf"), START);
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add", "expected_revision": { "f.lcf": sha(START) } }));
    assert_eq!(text(&memory, "/p/f.lcf"), ADDED);
}

/// Scenario 7: a write from outside is a step like any other.
#[test]
fn an_external_write_is_a_step_that_undo_goes_back_over() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    let outside = "labcraft 1\n\nfn f() -> () {}\n";
    memory.put("/p/f.lcf", outside);
    // An agent that read `f.lcf` before the write is refused, and told the revision now.
    let agent = Author::Agent("claude".to_owned());
    let stale = json!({ "file": "f.lcf", "value": "1", "expected_revision": { "f.lcf": sha(ADDED) } });
    let error = refused(&mut session, &agent, "constant.add", stale);
    assert_eq!(error.code, "file.stale");
    assert!(error.message.contains(&sha(outside)), "{}", error.message);
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!((listed["steps"][0]["step"].clone(), listed["steps"][0]["author"].clone()), (json!(2), json!("external")), "{listed}");
    assert_eq!(listed["steps"][0]["files"], json!(["f.lcf"]));
    // An agent never undoes it: it is not its own.
    assert_eq!(refused(&mut session, &agent, "history.undo", json!({})).code, "history.not_yours");
    let undone = ok(&mut session, "history.undo", json!({}));
    assert_eq!((undone["step"].clone(), undone["author"].clone()), (json!(2), json!("external")));
    assert_eq!(text(&memory, "/p/f.lcf"), ADDED, "undo gives back the bytes before the external write");
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), outside, "redo gives back those after it");
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), START);
}

#[test]
fn external_writes_of_a_burst_are_one_step_and_a_removal_is_one() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    ok(&mut session, "node.add", json!({ "file": "g.lcf", "call": "core.add" }));
    let g = text(&memory, "/p/g.lcf");
    // The clock of the tests never moves: every write is less than 1 s after the one before.
    memory.put("/p/f.lcf", "one");
    session.files_changed();
    memory.put("/p/f.lcf", "two");
    memory.remove_file(std::path::Path::new("/p/g.lcf")).unwrap_or_else(|error| panic!("{error}"));
    session.files_changed();
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!(listed["steps"].as_array().map(Vec::len), Some(3), "{listed}");
    assert_eq!((listed["steps"][0]["author"].clone(), listed["steps"][0]["files"].clone()), (json!("external"), json!(["f.lcf", "g.lcf"])));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/g.lcf")), (ADDED.to_owned(), g));
    // Written back to the bytes of the session: no step.
    memory.put("/p/f.lcf", "three");
    memory.put("/p/f.lcf", ADDED);
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!((listed["undo"].clone(), listed["redo"].clone()), (json!(2), json!(3)), "{listed}");
}

#[test]
fn an_external_write_to_a_file_the_session_never_wrote_is_a_step() {
    let (mut session, memory) = session();
    // The first command reads the files of the project, to follow them.
    ok(&mut session, "history.list", json!({}));
    memory.put("/p/g.lcf", "outside");
    memory.put("/p/h.lcf", "labcraft 1\n");
    // Not a file of the project that is followed: a folder whose name starts with `.`, and a file that is no program.
    memory.put("/p/.labcraft/x.lcf", "labcraft 1\n");
    memory.put("/p/notes.txt", "x");
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!(listed["steps"].as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!((listed["steps"][0]["author"].clone(), listed["steps"][0]["files"].clone()), (json!("external"), json!(["g.lcf", "h.lcf"])));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!((text(&memory, "/p/g.lcf"), memory.get("/p/h.lcf")), (LOOSE.to_owned(), None), "a file that appeared goes with undo");
}

#[test]
fn external_writes_more_than_1_s_apart_by_the_time_of_their_files_are_two_steps() {
    let (mut session, memory) = session();
    ok(&mut session, "history.list", json!({}));
    let second: u128 = 1_000_000_000;
    memory.put_modified("/p/f.lcf", "a", 5 * second);
    session.files_changed();
    // Seen together with the next one, 5 s later by the time of its file: a step of its own.
    memory.put_modified("/p/g.lcf", "b", 10 * second);
    memory.put_modified("/p/f.lcf", "c", 10 * second + second / 2);
    let listed = ok(&mut session, "history.list", json!({}));
    let files: Vec<Value> = listed["steps"].as_array().into_iter().flatten().map(|step| step["files"].clone()).collect();
    assert_eq!(files, [json!(["f.lcf", "g.lcf"]), json!(["f.lcf"])], "{listed}");
    // The time of a step is that of the session, whatever the times of its files.
    assert_eq!(listed["steps"][0]["time"], "1970-01-01T00:00:00.000000000Z");
}

#[test]
fn past_64_mib_kept_a_file_is_followed_with_no_step() {
    let memory = Arc::new(Memory::new());
    // 33 MiB each: the first fits in the 64 MiB, the second does not.
    let big = 33 << 20;
    memory.put("/p/a.lcf", vec![b'a'; big]);
    memory.put("/p/b.lcf", vec![b'b'; big]);
    let mut limits = Limits::default();
    limits.max_file_size = 100 << 20;
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits,
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "history.list", json!({}));
    memory.put("/p/b.lcf", "outside");
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]), "`b.lcf` is not kept: no step");
    memory.put("/p/a.lcf", "outside");
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!(listed["steps"][0]["files"], json!(["a.lcf"]), "{listed}");
}

#[test]
fn a_write_of_the_same_bytes_makes_no_step_and_keeps_redo() {
    let (mut session, _) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": START }));
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!((listed["undo"].clone(), listed["redo"].clone()), (Value::Null, json!(1)), "{listed}");
}

#[test]
fn a_file_over_the_limit_is_still_replaced_or_deleted_with_no_step() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/big.lcf", "x".repeat(200));
    memory.put("/p/other.lcf", "y".repeat(200));
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: {
            let mut limits = Limits::default();
            limits.max_file_size = 100;
            limits
        },
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 0,
    };
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "file.write", json!({ "path": "big.lcf", "text": "labcraft 1\n", "check": false }));
    ok(&mut session, "file.delete", json!({ "path": "other.lcf" }));
    assert_eq!((text(&memory, "/p/big.lcf"), memory.get("/p/other.lcf")), ("labcraft 1\n".to_owned(), None));
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]), "the history cannot keep what was there");
}

#[test]
fn the_commands_that_write_files_are_steps_of_their_author() {
    let (mut session, memory) = session();
    let agent = Author::Agent("claude".to_owned());
    let mut run = |id: &str, params: Value| session.execute_as(&agent, id, &params).unwrap_or_else(|error| panic!("{id}: {}", error.to_json()));
    run("file.write", json!({ "path": "f.lcf", "text": LOOSE.replace('g', "f") }));
    run("file.format", json!({ "path": "f.lcf" }));
    run("file.rename", json!({ "from": "f.lcf", "to": "lib/f.lcf" }));
    run("file.delete", json!({ "path": "g.lcf" }));
    run("file.write", json!({ "path": "new.lcf", "text": "labcraft 1\n" }));
    let listed = run("history.list", json!({}));
    let steps: Vec<(Value, Value)> =
        listed["steps"].as_array().into_iter().flatten().map(|step| (step["author"].clone(), step["files"].clone())).collect();
    let claude = json!("claude");
    assert_eq!(
        steps,
        [
            (claude.clone(), json!(["new.lcf"])),
            (claude.clone(), json!(["g.lcf"])),
            (claude.clone(), json!(["f.lcf", "lib/f.lcf"])),
            (claude.clone(), json!(["f.lcf"])),
            (claude, json!(["f.lcf"])),
        ],
        "no step signed `external`: the session wrote each file"
    );
    for _ in 0..5 {
        run("history.undo", json!({}));
    }
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/g.lcf")), (START.to_owned(), LOOSE.to_owned()));
    assert_eq!((memory.get("/p/lib/f.lcf"), memory.get("/p/new.lcf")), (None, None));
}

#[test]
fn a_batch_is_one_step_and_a_failure_writes_nothing() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.add" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "sum.a" } },
    ] });
    let result = ok(&mut session, "commands.batch", batch);
    let wired = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    sum = core.add(x)\n    y = x\n}\n";
    assert_eq!(text(&memory, "/p/f.lcf"), wired);
    assert_eq!(result["step"], 1);
    assert_eq!(result["commands"], json!([{ "names": { "node": "sum" }, "renamed": [] }, { "names": {}, "renamed": [] }]));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), START, "one undo takes all of it back");

    let failing = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.add" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "nothing", "to": "sum.a" } },
    ] });
    let error = refused(&mut session, &Author::User, "commands.batch", failing);
    assert_eq!((error.code, error.index), ("edit.unknown", Some(1)));
    assert_eq!(error.to_json()["error"]["index"], 1);
    assert_eq!(text(&memory, "/p/f.lcf"), START);
    for (item, code) in [
        (json!({ "id": "history.undo", "params": {} }), "params.invalid"),
        (json!({ "id": "commands.batch", "params": { "commands": [] } }), "params.invalid"),
        (json!({ "id": "node.add", "params": { "file": "f.lcf", "call": "core.add", "expected_revision": {} } }), "params.unknown"),
    ] {
        let error = refused(&mut session, &Author::User, "commands.batch", json!({ "commands": [item] }));
        assert_eq!((error.code, error.index), (code, Some(0)));
    }
}

/// `$i` names the node that an earlier command of the batch named (commands.md 6.7; decision of the owner, 2026-11-17):
/// quick insertion from a wire, one step, whatever name the node gets.
#[test]
fn a_command_of_a_batch_names_the_node_of_an_earlier_one() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    let batch = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.add" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "$0.a" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "$0", "to": "sum.b" } },
    ] });
    ok(&mut session, "commands.batch", batch);
    let wired = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    sum2 = core.add(x)\n    sum = core.add(b: sum2)\n    y = x\n}\n";
    assert_eq!(text(&memory, "/p/f.lcf"), wired);
    for (to, index) in [("$1.a", 0), ("$5.a", 1)] {
        let batch = json!({ "commands": [
            { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
            { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": to } },
        ] });
        let failing = if index == 0 { json!({ "commands": [batch["commands"][1].clone(), batch["commands"][0].clone()] }) } else { batch };
        let error = refused(&mut session, &Author::User, "commands.batch", failing);
        assert_eq!((error.code, error.index), ("params.invalid", Some(index)), "{to}");
    }
    // A command that named no node.
    let batch = json!({ "commands": [
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "sum2.b" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "$0.a" } },
    ] });
    assert_eq!(refused(&mut session, &Author::User, "commands.batch", batch).code, "params.invalid");
    // A `$i` is a whole name, once in each end: nothing else is replaced, so that a value never grows past two names.
    for to in ["sum2.b $0", "$0 $0", "$0abc.a", "$0_x", "$00.a"] {
        let batch = json!({ "commands": [
            { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
            { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": to } },
        ] });
        assert_eq!(refused(&mut session, &Author::User, "commands.batch", batch).code, "params.invalid", "{to}");
    }
    assert_eq!(text(&memory, "/p/f.lcf"), wired);
}

/// A node named by `$0` and folded into an output (notation 2.4) keeps its `$0` under its new name, though a later node
/// of the batch takes the name it had: worked out by hand from N-14 and spec 5.2.
#[test]
fn a_node_renamed_in_a_batch_keeps_its_earlier_name() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "$0", "to": "output y", "replace": true } },
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "$0" } },
    ] });
    ok(&mut session, "commands.batch", batch);
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs()\n    y = core.abs(x)\n}\n");
}

/// The `wire.route` right after a `wire.connect` that folded its value into an output (notation 2.4) names the wire by
/// the value it had: the wire with bends of commands.md 9.11 (#884). Past another command, the old name is no longer
/// read so, and a node that a later command gives that name is that node. Worked out by hand: the fold writes
/// `y = core.abs()`, the wire into the output is `y -> y` (spec 11), `abs` is the name `node.add` gives `core.abs` again
/// (N-14), and the lines go by name (spec 5.2).
#[test]
fn the_route_after_a_fold_names_the_wire_by_its_old_value() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "abs", "to": "output y", "replace": true } },
        { "id": "wire.route", "params": { "file": "f.lcf", "wire": "abs -> y", "via": [[40, 16]] } },
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "abs" } },
    ] });
    let result = ok(&mut session, "commands.batch", batch);
    assert_eq!(result["commands"][1]["renamed"], json!([{ "file": "f.lcf", "from": "abs", "to": "y" }]));
    assert_eq!(
        text(&memory, "/p/f.lcf"),
        "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs(x)\n    y = core.abs()\n}\n\nlayout {\n    wire y -> y via (40, 16)\n}\n"
    );
}

/// A `wire.connect` that gives an output a value which is not folded (an input of the function) renames the node that gave
/// it back (notation 2.4): the route right after it still names its own wire, `x -> y`. Worked out by hand: the old node
/// takes back `abs`, `y = x` binds the output and comes last (spec 5.2), its wire is `x -> y` (spec 11).
#[test]
fn a_route_after_a_connect_that_folds_nothing_keeps_its_wire() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.abs" }));
    ok(&mut session, "wire.connect", json!({ "file": "f.lcf", "from": "x", "to": "abs" }));
    ok(&mut session, "wire.connect", json!({ "file": "f.lcf", "from": "abs", "to": "output y", "replace": true }));
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n");
    let batch = json!({ "commands": [
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "x", "to": "output y", "replace": true } },
        { "id": "wire.route", "params": { "file": "f.lcf", "wire": "x -> y", "via": [[40, 16]] } },
    ] });
    ok(&mut session, "commands.batch", batch);
    assert_eq!(
        text(&memory, "/p/f.lcf"),
        "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    abs = core.abs(x)\n    y = x\n}\n\nlayout {\n    wire x -> y via (40, 16)\n}\n"
    );
}

/// Another command between the fold and the route: `neg` is no wire of the function any more, and nothing is written.
#[test]
fn a_route_past_another_command_does_not_name_the_folded_value() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.neg" } },
        { "id": "wire.connect", "params": { "file": "f.lcf", "from": "neg", "to": "output y", "replace": true } },
        { "id": "node.add", "params": { "file": "f.lcf", "call": "core.abs" } },
        { "id": "wire.route", "params": { "file": "f.lcf", "wire": "neg -> y", "via": [[40, 16]] } },
    ] });
    let error = refused(&mut session, &Author::User, "commands.batch", batch);
    assert_eq!((error.code, error.index), ("edit.unknown", Some(3)));
    assert_eq!(text(&memory, "/p/f.lcf"), START);
}

/// `node.add` with `into`, through the session and the shipped `core` (commands.md 6.7).
#[test]
fn a_node_goes_into_a_wire() {
    let (mut session, memory) = session();
    let result = ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.abs", "into": "x -> y" }));
    assert_eq!((result["names"]["node"].as_str(), result["renamed"][0]["to"].as_str()), (Some("y"), Some("y")), "{result}");
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n");
    // `core.not` takes no number: nothing is written.
    assert_eq!(
        refused(&mut session, &Author::User, "node.add", json!({ "file": "f.lcf", "call": "core.not", "into": "x -> y" })).code,
        "params.invalid"
    );
}

#[test]
fn an_agent_undoes_only_its_own_steps() {
    let (mut session, memory) = session();
    let agent = Author::Agent("claude".to_owned());
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    let error = refused(&mut session, &agent, "history.undo", json!({}));
    assert_eq!(error.code, "history.not_yours");
    assert!(error.message.contains("by user"), "{}", error.message);
    session.execute_as(&agent, "constant.add", &json!({ "file": "f.lcf", "value": "1" })).unwrap_or_else(|error| panic!("{error:?}"));
    session.execute_as(&agent, "history.undo", &json!({})).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(text(&memory, "/p/f.lcf"), ADDED);
    // The user undoes its own step; the agent cannot redo it.
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(refused(&mut session, &agent, "history.redo", json!({})).code, "history.not_yours");
    let listed = ok(&mut session, "history.list", json!({}));
    // Both steps are undone, the newest first; redo would replay the user's.
    assert_eq!(listed["steps"].as_array().map(Vec::len), Some(2), "{listed}");
    assert_eq!(listed["undo"], Value::Null);
    assert_eq!(listed["redo"], 1);
    assert_eq!((listed["steps"][0]["step"].clone(), listed["steps"][0]["author"].clone()), (json!(2), json!("claude")));
    assert_eq!((listed["steps"][1]["author"].clone(), listed["steps"][1]["files"].clone()), (json!("user"), json!(["f.lcf"])));
    assert_eq!(listed["steps"][1]["time"], "1970-01-01T00:00:00.000000000Z");
}

#[test]
fn commands_execute_runs_a_command_as_its_own_tool() {
    let (mut session, memory) = session();
    let result = ok(&mut session, "commands.execute", json!({ "id": "node.add", "params": { "file": "f.lcf", "call": "core.add" } }));
    assert_eq!(result["names"]["node"], "sum");
    assert_eq!(text(&memory, "/p/f.lcf"), ADDED);
    assert_eq!(refused(&mut session, &Author::User, "commands.execute", json!({ "id": "commands.batch" })).code, "params.invalid");
    assert_eq!(refused(&mut session, &Author::User, "commands.execute", json!({ "id": "nothing" })).code, "command.unknown");
}

#[test]
fn on_the_command_line_there_is_no_step_and_no_undo() {
    let (mut session, _) = session();
    session.for_command_line();
    let result = ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "core.add" }));
    assert_eq!(result["step"], Value::Null);
    assert_eq!(session.execute("history.undo", &json!({})).map_err(|error| error.code), Err("command.not_enabled"));
}

#[test]
fn an_editing_command_takes_a_function_file_of_the_project() {
    let (mut session, _) = session();
    let user = Author::User;
    assert_eq!(refused(&mut session, &user, "node.add", json!({ "file": "notes.toml", "call": "core.add" })).code, "path.invalid");
    assert_eq!(refused(&mut session, &user, "node.add", json!({ "file": "none.lcf", "call": "core.add" })).code, "path.not_found");
    assert_eq!(refused(&mut session, &user, "node.add", json!({ "file": "f.lcf", "call": "core.add", "into": "x -> z" })).code, "edit.unknown");
    assert_eq!(refused(&mut session, &user, "node.add", json!({ "file": "f.lcf", "call": "core.add", "at": [1] })).code, "params.invalid");
    assert_eq!(refused(&mut session, &user, "node.add", json!({ "file": "f.lcf", "call": "visa.nothing" })).code, "edit.unknown");
}

/// Two nodes named by their lines in one batch: each gets its label before the commands run, so that the label the first
/// one gets, which canonical form may move (spec 5.2), never makes the second line name another node (decision of the
/// owner, 2026-11-17, after the independent review).
#[test]
fn a_batch_names_by_their_labels_the_nodes_it_names_by_their_lines() {
    let (mut session, memory) = session();
    let unnamed = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    _ = core.add(x, 1.0)\n    _ = core.mul(x, 2.0)\n    y = x\n}\n";
    memory.put("/p/f.lcf", unnamed);
    let commands = json!([
        { "id": "node.place", "params": { "file": "f.lcf", "node": "@6", "at": [40, 40] } },
        { "id": "node.place", "params": { "file": "f.lcf", "node": "@7", "at": [200, 40] } },
    ]);
    let result = ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = text(&memory, "/p/f.lcf");
    assert!(after.contains("#add: _ = core.add(x, 1.0)") && after.contains("#mul: _ = core.mul(x, 2.0)"), "{after}");
    assert!(after.contains("    node #add at (40, 40)\n") && after.contains("    node #mul at (200, 40)\n"), "{after}");
    assert_eq!(result["commands"][0]["renamed"], json!([{ "file": "f.lcf", "from": "@6", "to": "#add" }]));
    assert_eq!(result["commands"][1]["renamed"], json!([{ "file": "f.lcf", "from": "@7", "to": "#mul" }]));
    assert_eq!(result["step"], 1);
}

/// Spec 11: `parts = w`, in an arm, only gives a wire a second name, so `node parts` is the entry of the constant. A batch gives
/// the constant its label before its commands run (commands.md 6.7): the entry follows the label, so that the move starts from its
/// place, and the size stays.
#[test]
fn the_entry_of_a_node_follows_the_label_that_a_batch_gives() {
    let (mut session, memory) = session();
    let program = |label: &str, entries: &str| {
        format!(
            "labcraft 1\n\nfn f(on: bool, w: string) -> (t: string) {{\n    {label}parts = \"CONF\"\n    t = match on {{\n        \
             true => {{\n            parts = w\n            yield parts\n        }}\n        false => yield parts\n    }}\n}}\n\n\
             layout {{\n{entries}}}\n"
        )
    };
    memory.put("/p/f.lcf", program("", "    node parts at (24, 40) size (96, 48)\n"));
    let commands = json!([
        { "id": "node.place", "params": { "file": "f.lcf", "node": "t", "at": [200, 40] } },
        { "id": "node.move", "params": { "file": "f.lcf", "nodes": ["@4"], "by": [8, 16] } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = program("#parts: ", "    node #parts at (32, 56) size (96, 48)\n    node t at (200, 40)\n");
    assert_eq!(text(&memory, "/p/f.lcf"), after);
}

/// Spec 11: the value of `m` goes to the output `y`, and by a second name, `k` in the arm or `z` in the body, to the node `y` of the arm.
/// The label of that node takes the entry of the wire into it, points kept (commands.md 6.7).
#[test]
fn the_route_into_a_node_follows_its_label_beside_an_output_of_its_name() {
    for (body, arm, value) in [("", "            k = m\n", "k"), ("    z = m\n", "", "z")] {
        let program = |label: &str, end: &str| {
            format!(
                "labcraft 1\n\nuse core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    m = core.abs(x)\n{body}    n = match c {{\n        true => {{\n{arm}            \
                 {label}y = core.neg({value})\n            yield y\n        }}\n        false => yield x\n    }}\n    y = m\n}}\n\n\
                 layout {{\n    wire {value} -> {end} via (304, 416)\n}}\n"
            )
        };
        let (mut session, memory) = session();
        memory.put("/p/f.lcf", program("", "y"));
        ok(&mut session, "node.set_label", json!({ "file": "f.lcf", "line": 10, "label": "q" }));
        assert_eq!(text(&memory, "/p/f.lcf"), program("#q: ", "#q"));
    }
}

/// Spec 11: a label makes no entry of a clean file name nothing, several wires (`LC5006`) or a wire that another entry names (`LC5007`).
/// The entry `wire v -> y` stays at the output when another one names that input of the node `y`, or when the node takes the value at two
/// inputs: two arguments, or a source and what crosses the edge of the `for`.
#[test]
fn a_label_leaves_a_clean_layout_clean_beside_an_output_of_its_name() {
    let one = "(x: f64, c: bool) -> (y: f64)";
    let several = "(x: [f64], c: bool) -> (y: [f64])";
    let source = "for i in z {\n                s = array.sum(z)\n                j = core.mul(i, s)\n                collect j\n            }";
    let mut wrong = Vec::new();
    for (case, signature, first, node, last, before, after) in [
        (
            "an input that another entry names",
            one,
            "    m = core.abs(x)\n    z = m\n",
            "core.neg(z)",
            "    y = m\n",
            "    wire z -> y via (16, 16)\n    wire z -> y.x via (8, 8)\n",
            "    wire z -> #q.x via (8, 8)\n    wire z -> y via (16, 16)\n",
        ),
        (
            "two arguments",
            one,
            "    m = core.abs(x)\n",
            "core.add(m, m)",
            "    w = m\n    y = w\n",
            "    wire m -> y via (16, 16)\n",
            "    wire m -> y via (16, 16)\n",
        ),
        (
            "a source that the body reads too",
            several,
            "    z = x\n",
            source,
            "    y = x\n",
            "    wire z -> y via (16, 16)\n",
            "    wire z -> y via (16, 16)\n",
        ),
    ] {
        let program = |label: &str, entries: &str| {
            format!(
                "labcraft 1\n\nuse array\nuse core\n\nfn f{signature} {{\n{first}    n = match c {{\n        true => {{\n            \
                 {label}y = {node}\n            yield y\n        }}\n        false => yield x\n    }}\n{last}}}\n\nlayout {{\n{entries}}}\n"
            )
        };
        let (mut session, memory) = session();
        let codes = |session: &mut Session| -> Vec<String> {
            let report = ok(session, "library.check", json!({}));
            let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == "f.lcf");
            found.filter_map(|found| found["code"].as_str()).map(str::to_owned).collect()
        };
        memory.put("/p/f.lcf", program("", before));
        let codes_before = codes(&mut session);
        let line = program("HERE", before).lines().position(|line| line.contains("HERE")).map(|at| at + 1);
        ok(&mut session, "node.set_label", json!({ "file": "f.lcf", "line": line, "label": "q" }));
        let (given, codes_after) = (text(&memory, "/p/f.lcf"), codes(&mut session));
        if given != program("#q: ", after) || !codes_before.is_empty() || !codes_after.is_empty() {
            wrong.push((case, codes_before, codes_after, given));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Commands.md 9.8: the wires between the nodes extracted keep their points in the new function, that of a value from outside, which
/// is an input there, included: `k -> d` and `m -> d` are both inside the `match`.
#[test]
fn a_function_extracted_keeps_the_routes_inside_its_structures() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = core.abs(x)\n    n = match c {\n        true => {\n            k = core.neg(m)\n            d = core.add(k, m)\n            yield d\n        }\n        false => yield m\n    }\n    y = core.neg(n)\n}\n\nlayout {\n    wire k -> d via (304, 416)\n    wire m -> d via (96, 480)\n}\n";
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": before, "check": false }));
    let result = ok(&mut session, "function.extract", json!({ "file": "f.lcf", "nodes": ["n"], "name": "part" }));
    assert!(result["diagnostics"].as_array().is_none_or(Vec::is_empty), "{result}");
    let part = text(&memory, "/p/part.lcf");
    let kept = |start: &str| part.lines().any(|line| line.trim_start().starts_with(start));
    assert!(kept("wire k -> d"), "the wire of a value made inside\n{part}");
    assert!(kept("wire m -> d"), "the wire of a value from outside, inside the structure\n{part}\nthe caller:\n{}", text(&memory, "/p/f.lcf"));
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

/// What `function.extract` of `nodes`, as `made`, leaves of the `wire` entries `entries` of `program`: the lines of the entries of the
/// caller, then those of the new function, each in the order of the text, and the codes that `check` then says of the entries, and its errors.
fn routes_extracted(program: &str, entries: &[&str], nodes: &Value) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut session, memory) = session();
    let lines: String = entries.iter().map(|entry| format!("    wire {entry}\n")).collect();
    memory.put("/p/h.lcf", format!("labcraft 1\n\n{program}\nlayout {{\n{lines}}}\n"));
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": nodes, "name": "made" }));
    let wires = |path: &str| text(&memory, path).lines().filter_map(|line| line.strip_prefix("    wire ")).map(str::to_owned).collect();
    let (caller, made) = (wires("/p/h.lcf"), wires("/p/made.lcf"));
    let report = ok(&mut session, "library.check", json!({}));
    let found = report["diagnostics"].as_array().into_iter().flatten().map(|found| (found["code"].as_str().unwrap_or_default(), &found["severity"]));
    let said = found.filter(|(code, severity)| code.starts_with("LC50") || **severity == "error").map(|(code, _)| code.to_owned()).collect();
    (caller, made, said)
}

/// Commands.md 9.8 and spec 11: the part of a wire inside a structure of the nodes goes to the new function, with its points as they are, in
/// the frame of the arm or of the loop, whether its value is made inside or comes from outside, which is an input there. It starts at the name
/// that the value has there, `err` in the error chain. The part that crosses the edge of the selection goes. The caller keeps no entry of a
/// wire that went, and each entry of its own, even that of a value whose name an arm of the nodes hides (R-3). A name that is that of an
/// output there, or that a line `v = w` of the nodes gave a wire a second time, names another wire now: its entry goes. So does `err -> s`
/// where the line `err = err2` gives the wire into the selector of `s` the name `err` too, and `err -> d.err`, which can name the input `err`
/// of a node `d` as well as the value `err` that crosses the edge of the other.
#[test]
fn the_routes_inside_a_structure_go_with_it_to_a_new_function() {
    let in_a_loop = "use core\n\nfn h(m: f64, xs: [f64]) -> (t: f64) {\n    t = for x in xs, carry s = m {\n        d = core.add(x, m)\n        next s = core.add(s, d)\n    }\n}\n";
    let nested = "use core\n\nfn h(m: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            o = match c {\n                true => {\n                    d = core.neg(m)\n                    yield d\n                }\n                false => yield m\n            }\n            yield o\n        }\n        false => yield 0.0\n    }\n}\n";
    let chain = "use time\n\nfn h(e: error, c: bool) -> (done: error) {\n    done = match c {\n        true => {\n            o = match c {\n                true => {\n                    d = time.wait(1 ms, err: e)\n                    yield d\n                }\n                false => yield none\n            }\n            yield o\n        }\n        false => yield none\n    }\n}\n";
    let of_one_name = "use core\n\nfn h(m: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            k = core.abs(m)\n            d = core.add(k, 1)\n            yield d\n        }\n        false => {\n            d = core.neg(m)\n            yield d\n        }\n    }\n}\n";
    let at_the_edge = "use core\n\nfn h(x: f64, c: bool) -> (t: f64) {\n    k = core.abs(x)\n    n = match c {\n        true => {\n            k = core.neg(x)\n            yield k\n        }\n        false => yield 1.0\n    }\n    t = core.add(n, k)\n}\n";
    let given_by_an_arm = "use core\n\nfn h(x: f64, c: bool) -> (n: f64) {\n    k = core.abs(x)\n    n = match c {\n        true => {\n            j = core.neg(x)\n            yield j\n        }\n        false => yield k\n    }\n}\n";
    // The arm yields `i`, or `b`, a second name of the value that the entry names `j`, or `e`.
    let by_a_second_name = given_by_an_arm.replace("            yield j\n", "            i = j\n            yield i\n");
    let error_by_a_second_name = chain.replace("d = time.wait(1 ms, err: e)", "b = e").replace("yield d", "yield b").replace("use time\n\n", "");
    let hidden = "use core\n\nfn h(x: f64, c: bool) -> (n: f64, z: f64) {\n    k = core.abs(x)\n    n = match c {\n        true => {\n            k = core.neg(x)\n            yield k\n        }\n        false => yield x\n    }\n    z = core.neg(k)\n}\n";
    let beside_a_node_of_its_name = "use time\n\nfn h(e: error, c: bool) -> (y: error) {\n    y = match c {\n        true => {\n            d = match c {\n                true => {\n                    d = time.wait(1 ms, err: e)\n                    yield d\n                }\n                false => yield none\n            }\n            yield d\n        }\n        false => yield none\n    }\n}\n";
    let given_twice = "use errors\n\nfn h(e: error, c: bool) -> (y: error) {\n    y = match c {\n        true => {\n            d = errors.merge(e, e)\n            yield d\n        }\n        false => yield none\n    }\n}\n";
    let given_by_a_line = "use time\n\nfn h(e: error, c: bool) -> (err: error) {\n    err = time.wait(1 ms, err: e)\n    seen = match c {\n        true => {\n            s = handle err {\n                ok => {\n                    d = time.wait(2 ms, err: e)\n                    yield d\n                }\n                _(other) => yield other\n            }\n            yield s\n        }\n        false => yield none\n    }\n}\n";
    let an_output_now =
        "use array\n\nfn h(xs: [f64]) -> (z: [f64]) {\n    k = for k in xs {\n        collect k\n    }\n    z = array.push(k, 1.0)\n}\n";
    let second_name_inside = "use core\n\nfn h(v: f64, w: f64, c: bool) -> (v: f64, z: f64) {\n    v = w\n    z = match c {\n        true => {\n            d = core.neg(w)\n            yield d\n        }\n        false => yield 0.0\n    }\n}\n";
    let second_name = "use core\n\nfn h(v: f64, w: f64) -> (v: f64, z: f64) {\n    v = w\n    z = core.neg(w)\n}\n";
    let mut wrong = Vec::new();
    for (case, program, entries, nodes, caller, made) in [
        (
            "a loop",
            in_a_loop,
            &["m -> d via (96, 480)", "m -> t.m via (8, 8)", "m -> t.s via (8, 16)"][..],
            json!(["t"]),
            &[][..],
            &["m -> d via (96, 480)"][..],
        ),
        (
            "a structure in a structure",
            nested,
            &["m -> d via (8, 8)", "m -> o via (24, 24)", "m -> o.m via (16, 16)", "m -> y.m via (32, 32)"],
            json!(["y"]),
            &[],
            &["m -> d via (8, 8)", "m -> o via (24, 24)", "m -> o.m via (16, 16)"],
        ),
        (
            "the error chain",
            chain,
            &["d -> o via (24, 24)", "e -> d via (8, 8)", "e -> o.e via (16, 16)", "o -> done via (32, 32)"],
            json!(["done"]),
            &[],
            &["d -> o via (24, 24)", "err -> d via (8, 8)", "err -> o.err via (16, 16)", "o -> err via (32, 32)"],
        ),
        (
            "two nodes of one name",
            of_one_name,
            &["k -> d via (8, 8)", "m -> d via (16, 16)"],
            json!(["y"]),
            &[],
            &["k -> d via (8, 8)", "m -> d via (16, 16)"],
        ),
        ("the edge of the selection", at_the_edge, &["k -> n via (8, 8)", "k -> t.b via (120, 40)"], json!(["n", "t"]), &[], &["k -> n via (8, 8)"]),
        ("the end of an arm", given_by_an_arm, &["k -> n via (8, 8)", "k -> n.k via (16, 16)"], json!(["n"]), &[], &["k -> n via (8, 8)"]),
        ("the end of an arm, by a second name", &by_a_second_name, &["j -> n via (8, 8)"], json!(["n"]), &[], &["j -> n via (8, 8)"]),
        ("the error chain, by a second name", &error_by_a_second_name, &["e -> o via (24, 24)"], json!(["done"]), &[], &["err -> o via (24, 24)"]),
        ("a hidden name", hidden, &["k -> n via (8, 8)", "k -> z via (200, 40)"], json!(["n"]), &["k -> z via (200, 40)"], &["k -> n via (8, 8)"]),
        ("an input of two nodes of one name", beside_a_node_of_its_name, &["e -> d.e via (8, 8)", "e -> d.err via (16, 16)"], json!(["y"]), &[], &[]),
        ("a value given twice", given_twice, &["e -> d via (8, 8)"], json!(["y"]), &[], &["err -> d via (8, 8)"]),
        (
            "a value given twice, by its places",
            given_twice,
            &["e -> d.errs.0 via (8, 8)", "e -> d.errs.1 via (16, 16)"],
            json!(["y"]),
            &[],
            &["err -> d.errs.0 via (8, 8)", "err -> d.errs.1 via (16, 16)"],
        ),
        (
            "the line `err = err2`",
            given_by_a_line,
            &["e -> d via (24, 24)", "e -> s via (8, 8)", "err -> s via (16, 16)"],
            json!(["err", "seen"]),
            &[],
            &["err -> d via (24, 24)", "err2 -> s via (16, 16)"],
        ),
        ("the line `err = err2`, for one entry", given_by_a_line, &["e -> s via (8, 8)"], json!(["err", "seen"]), &[], &[]),
        ("the name of a new output", an_output_now, &["k -> k via (8, 8)", "k -> z.array via (200, 40)"], json!(["k"]), &[], &[]),
        ("a second name that goes with the nodes", second_name_inside, &["v -> d via (8, 8)"], json!(["v", "z"]), &[], &["v -> d via (8, 8)"]),
        ("a second name", second_name, &["v -> z via (200, 40)"], json!(["v"]), &[], &[]),
    ] {
        let found = routes_extracted(program, entries, &nodes);
        let expected = (owned(caller), owned(made), Vec::new());
        if found != expected {
            wrong.push((case, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: an entry that names several wires of the new function (`LC5006`), or none, as by a second name that the caller alone gives its
/// value (`LC5004`), does not go there, and of two entries of one wire (`LC5007`) one goes.
#[test]
fn an_entry_that_names_no_one_wire_does_not_go_to_a_new_function() {
    let program = "use core\n\nfn h(m: f64, c: bool) -> (y: f64) {\n    y = match c {\n        true => {\n            d = core.mul(m, m)\n            e = core.neg(m)\n            s = core.add(d, e)\n            yield s\n        }\n        false => yield 0.0\n    }\n    z = m\n}\n";
    let mut wrong = Vec::new();
    for (entries, made) in [
        (&["m -> d via (8, 8)", "z -> e via (16, 16)"][..], &[][..]),
        (&["m -> d.a via (8, 8)", "m -> d.b via (16, 16)"], &["m -> d.a via (8, 8)", "m -> d.b via (16, 16)"]),
        (&["m -> d.a via (8, 8)", "m -> d.a via (16, 16)"], &["m -> d.a via (8, 8)"]),
        (&["m -> e via (8, 8)", "m -> e.x via (16, 16)"], &["m -> e via (8, 8)"]),
    ] {
        let found = routes_extracted(program, entries, &json!(["y"]));
        if found != (Vec::new(), owned(made), Vec::new()) {
            wrong.push((entries, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: an entry between two nodes extracted that names several wires (`LC5006`), or none (`LC5004`), stays as the file has it, and an
/// entry of one wire stays beside it, whichever of the two comes first. Each program runs many times: the order in which a set gives the
/// wires that an entry matches changes from one run to the next, and what the command writes does not.
#[test]
fn an_entry_that_names_no_one_wire_takes_the_place_of_no_other() {
    const RUNS: usize = 32;
    // `both` is a value of each arm, so `both -> n` names two wires, and `second` is a second name of the wire of the first arm. The entries
    // of a file are in the order of the names (spec 5.2), so each of the two entries comes first in one of the programs.
    let in_two_arms = |both: &str, second: &str| {
        format!(
            "use core\n\nfn h(x: f64, c: bool) -> (n: f64) {{\n    n = match c {{\n        true => {{\n            {both} = core.abs(x)\n            {second} = {both}\n            yield {second}\n        }}\n        false => {{\n            {both} = core.neg(x)\n            yield {both}\n        }}\n    }}\n}}\n"
        )
    };
    let (several_first, several_last) = (in_two_arms("a", "b"), in_two_arms("b", "a"));
    // The new function has no input, so `a` is its first value.
    let no_input =
        "use core\n\nfn h() -> (y: [f64]) {\n    a = core.abs(1.0)\n    y = for i in 0..3 {\n        d = core.neg(a)\n        collect d\n    }\n}\n";
    let mut wrong = Vec::new();
    for (program, nodes, entries, code) in [
        (several_first.as_str(), json!(["n"]), ["a -> n via (8, 8)", "b -> n via (16, 16)"], "LC5006"),
        (several_last.as_str(), json!(["n"]), ["a -> n via (8, 8)", "b -> n via (16, 16)"], "LC5006"),
        (no_input, json!(["a", "y"]), ["a -> d via (8, 8)", "a -> d.bogus via (16, 16)"], "LC5004"),
        (no_input, json!(["a", "y"]), ["a -> d.bogus via (8, 8)", "a -> d.x via (16, 16)"], "LC5004"),
    ] {
        let found: BTreeSet<_> = (0..RUNS).map(|_| routes_extracted(program, &entries, &nodes)).collect();
        if found != BTreeSet::from([(Vec::new(), owned(&entries), owned(&[code]))]) {
            wrong.push((program, entries, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The `until` of a `for` removed (commands.md 9.10) takes the routes of its wire with it (spec 11): the file checks clean,
/// with no entry left that names nothing (`LC5006`), and undo gives back every byte.
#[test]
fn an_until_removed_takes_its_routes_and_undo_gives_them_back() {
    let (mut session, memory) = session();
    let routed = "labcraft 1\n\nfn g(xs: [f64], stop: bool) -> (k: [f64]) {\n    k = for x in xs {\n        collect x\n        until stop\n    }\n}\n\nlayout {\n    wire stop -> k via (100, 200)\n    wire stop -> k.stop via (50, 60)\n}\n";
    ok(&mut session, "file.write", json!({ "path": "g.lcf", "text": routed, "check": false }));
    let result = ok(&mut session, "structure.remove_part", json!({ "file": "g.lcf", "structure": "k", "part": "until" }));
    assert!(result["diagnostics"].as_array().is_none_or(Vec::is_empty), "{result}");
    assert_eq!(
        text(&memory, "/p/g.lcf"),
        "labcraft 1\n\nfn g(xs: [f64], stop: bool) -> (k: [f64]) {\n    k = for x in xs {\n        collect x\n    }\n}\n"
    );
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/g.lcf"), routed);
}

/// `wire.route` writes the `wire … via` entry of a wire the drawing names, as one step; a wire that is not drawn is
/// refused (commands.md 6.7).
#[test]
fn a_wire_is_routed_through_its_points() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    y = core.abs(a)\n}\n";
    memory.put("/p/h.lcf", before);
    let result = ok(&mut session, "wire.route", json!({ "file": "h.lcf", "wire": "a -> y.x", "via": [[120, 16], [160, 16]] }));
    let after = format!("{before}\nlayout {{\n    wire a -> y via (120, 16) (160, 16)\n}}\n");
    assert_eq!(text(&memory, "/p/h.lcf"), after);
    assert_eq!(result["names"], json!({ "wire": "a -> y.x" }));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let author = Author::User;
    let unknown = refused(&mut session, &author, "wire.route", json!({ "file": "h.lcf", "wire": "x -> y", "via": [[1, 1]] }));
    assert_eq!((unknown.code, unknown.parameter.as_deref()), ("edit.unknown", Some("wire")));
    let empty = refused(&mut session, &author, "wire.route", json!({ "file": "h.lcf", "wire": "a -> y", "via": [] }));
    assert_eq!((empty.code, empty.parameter.as_deref()), ("params.invalid", Some("via")));
}

/// Commands.md 9.2: `d` is the name of two lines, so it names no node for a command, though the drawing finds the wire, whose node it
/// names by its line. `a -> @7.a`, the name in the drawing, routes that wire.
#[test]
fn a_wire_by_a_name_that_two_lines_have_is_ambiguous() {
    let program = |label: &str, twin: &str, layout: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    a = core.abs(x)\n    {label}d = core.add(a, 1.0)\n    \
             m = match c {{\n        true => {{\n            {twin}\n            yield d\n        }}\n        false => yield d\n    }}\n    \
             y = m\n}}\n{layout}"
        )
    };
    for (twin, id, params, parameter) in [
        ("d = x", "wire.route", json!({ "file": "f.lcf", "wire": "a -> d.a", "via": [[120, 96]] }), "wire"),
        ("#d: d = core.neg(x)", "layout.arrange", json!({ "file": "f.lcf", "wires": ["a -> d.a"] }), "wires"),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/f.lcf", program("", twin, ""));
        let result = session.execute(id, &params).map_err(|error| (error.code, error.parameter));
        assert_eq!(result, Err(("edit.ambiguous", Some(parameter.to_owned()))), "{id}");
    }
    let (mut session, memory) = session();
    memory.put("/p/f.lcf", program("", "d = x", ""));
    ok(&mut session, "wire.route", json!({ "file": "f.lcf", "wire": "a -> @7.a", "via": [[120, 96]] }));
    let after = program("#d: ", "d = x", "\nlayout {\n    wire a -> #d via (120, 96)\n}\n");
    assert_eq!(text(&memory, "/p/f.lcf"), after);
}

/// Each arm has a node `t`: on line 9, which reads the `w` of its arm, and in the other arm, among the lines `second`.
fn two_nodes_of_one_name(second: &str, entries: &str) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn f(x: f64, c: bool) -> (y: f64) {{\n    y = match c {{\n        true => {{\n            w = core.abs(x)\n            \
         t = core.add(w, 1)\n            yield t\n        }}\n        false => {{\n{second}            yield t\n        }}\n    }}\n}}\n\n\
         layout {{\n{entries}}}\n"
    )
}

/// The other arm of [`two_nodes_of_one_name`], where nothing is named `w`.
const WITHOUT_W: &str = "            t = core.neg(x)\n";

/// Spec 11: one wire matches `wire w -> t.a`, though each arm has a node `t`. "Arrange this wire" names it by the line of its node, as
/// the drawing does, and takes that entry away (docs/diagram-editing.md 2.4); that of `w` stays.
#[test]
fn a_wire_to_a_node_that_shares_its_name_is_arranged() {
    let (mut session, memory) = session();
    memory.put("/p/f.lcf", two_nodes_of_one_name(WITHOUT_W, "    node w at (40, 80)\n    wire w -> t.a via (160, 24)\n"));
    ok(&mut session, "layout.arrange", json!({ "file": "f.lcf", "wires": ["w -> @9.a"] }));
    assert_eq!(text(&memory, "/p/f.lcf"), two_nodes_of_one_name(WITHOUT_W, "    node w at (40, 80)\n"));
}

/// Commands.md 9.2: a name of several nodes names none for a command, whichever of them the value reaches. Spec 11: an entry that two
/// wires match, one in each arm, designates neither, so it goes with neither.
#[test]
fn a_name_of_two_nodes_names_none_and_an_entry_of_two_wires_stays() {
    let routed = "    wire w -> t.a via (160, 24)\n";
    let of_two_wires = "            w = core.neg(x)\n            t = core.add(w, 2)\n";
    for (second, entries, id, params, expected) in [
        (WITHOUT_W, routed, "wire.route", json!({ "wire": "w -> t.a", "via": [[160, 40]] }), Err(("edit.ambiguous", Some("wire")))),
        (WITHOUT_W, "    node w at (40, 80)\n", "layout.arrange", json!({ "wires": ["w -> t.a"] }), Err(("edit.ambiguous", Some("wires")))),
        (of_two_wires, routed, "layout.arrange", json!({ "wires": ["w -> @9.a"] }), Ok(())),
        (of_two_wires, routed, "layout.arrange", json!({ "wires": ["w -> @14.a"] }), Ok(())),
    ] {
        let (mut session, memory) = session();
        let before = two_nodes_of_one_name(second, entries);
        memory.put("/p/f.lcf", before.as_str());
        let mut params = params;
        params["file"] = json!("f.lcf");
        let result = session.execute(id, &params).map(|_| ()).map_err(|error| (error.code, error.parameter));
        assert_eq!(result, expected.map_err(|(code, parameter)| (code, parameter.map(str::to_owned))), "{id} {params}");
        assert_eq!(text(&memory, "/p/f.lcf"), before, "{id} {params}");
    }
}

/// `labcraft 1`, then `head` up to the line that opens a `match` of a `bool`, its two arms, and `tail`, the lines after the `match`. The
/// lines of an arm, its `yield` included, are parted by `; `.
fn with_two_arms(head: &str, first: &str, second: &str, tail: &str) -> String {
    let lines = |arm: &str| arm.split("; ").map(|line| format!("            {line}\n")).collect::<String>();
    let (first, second) = (lines(first), lines(second));
    format!("labcraft 1\n\n{head}\n        true => {{\n{first}        }}\n        false => {{\n{second}        }}\n    }}\n{tail}}}\n")
}

/// The lines of `wire` entries, in one order. An entry that gives no points gets some of its own, by its rank.
fn wire_lines(entries: &[&str]) -> Vec<String> {
    let line = |(rank, entry): (usize, &&str)| match entry.contains(" via ") {
        true => format!("    wire {entry}"),
        false => format!("    wire {entry} via ({}, {})", 304 + 8 * rank, 416 + 8 * rank),
    };
    let mut lines: Vec<String> = entries.iter().enumerate().map(line).collect();
    lines.sort();
    lines
}

/// What `check` says of `program` with the `wire` entries `entries`, then the lines of the entries that the command `id` leaves, in the
/// order of [`wire_lines`], and what `check` says of the file after it.
fn routes_after(program: &str, entries: &[&str], id: &str, params: Value) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut session, memory) = session();
    memory.put("/p/f.lcf", format!("{program}\nlayout {{\n{}\n}}\n", wire_lines(entries).join("\n")));
    let said = |session: &mut Session| -> Vec<String> {
        let report = ok(session, "library.check", json!({}));
        let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == "f.lcf");
        found.map(|found| format!("{}: {}", found["code"], found["message"])).collect()
    };
    let before = said(&mut session);
    ok(&mut session, id, params);
    let mut wires: Vec<String> = text(&memory, "/p/f.lcf").lines().filter(|line| line.starts_with("    wire ")).map(str::to_owned).collect();
    wires.sort();
    (before, wires, said(&mut session))
}

/// The commands that give the node on line `line`, whose line has the name `name`, the label of that name.
fn commands_that_label(line: u32, name: &str) -> [(&'static str, Value); 4] {
    let node = format!("@{line}");
    let place = json!({ "file": "f.lcf", "node": node, "at": [120, 80] });
    [
        ("node.set_label", json!({ "file": "f.lcf", "line": line, "label": name })),
        ("node.place", place.clone()),
        ("node.move", json!({ "file": "f.lcf", "nodes": [node], "by": [40, 40] })),
        ("commands.batch", json!({ "commands": [{ "id": "node.place", "params": place }] })),
    ]
}

/// The lines of a function up to the `match` that gives its output.
const ONE_MATCH: &str = "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    y = match c {";

/// What [`with_two_arms`] takes, but for the first arm, beside an output `y` whose array reads `m` at place 0.
const ARRAY_OF_AN_OUTPUT: (&str, &str, &str) = (
    "use core\n\nfn f(x: f64, c: bool) -> (y: [f64], z: f64) {\n    m = core.abs(x)\n    n = match c {",
    "v = core.neg(x); yield v",
    "    y = [m, 2.0]\n    z = n\n",
);

/// Spec 11: a `wire` entry designates the one wire that matches it, whichever of the nodes of the name that wire ends at. A label given
/// to a node takes the entries of the wires of that node and no others, whichever command gives the label, and a clean file stays clean.
/// Each row gives a function where several lines have one name, the entries before, and the entries after a label on the node of each line.
#[test]
fn a_label_takes_the_routes_of_the_wires_of_its_node_alone() {
    let mut wrong = Vec::new();
    for (case, name, program, before, labels) in [
        (
            "one node has the input",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "t = core.neg(x); yield t", ""),
            &["w -> t.a"][..],
            &[(9, &["w -> #t.a"][..]), (13, &["w -> t.a"])][..],
        ),
        (
            "one node reads the value, and the entry names no input",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "t = core.neg(x); yield t", ""),
            &["w -> t"],
            &[(9, &["w -> #t"]), (13, &["w -> t"])],
        ),
        (
            "each arm binds the value",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "w = core.neg(x); t = core.neg(w); yield t", ""),
            &["w -> t.a", "w -> t.x"],
            &[(9, &["w -> #t.a", "w -> t.x"]), (14, &["w -> t.a", "w -> #t.x"])],
        ),
        (
            "of two wires, an entry without an input designates the one to an input without a name",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "w = core.neg(x); t = [w, 1.0]; yield w", ""),
            &["w -> t"],
            &[(9, &["w -> t"]), (14, &["w -> #t"])],
        ),
        (
            "an array of an arm that has the name of an output, whose element has no name either",
            "y",
            with_two_arms(ARRAY_BESIDE.0, ARRAY_BESIDE.1, ARRAY_BESIDE.2, ARRAY_BESIDE.3),
            &["k -> y"],
            &[(9, &["k -> y"]), (14, &["k -> #y"])],
        ),
        (
            "a second name of the value, given in the arm",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); k = w; t = core.add(k, 1); yield t", "w = core.neg(x); t = core.neg(w); yield t", ""),
            &["w -> t.a", "w -> t.x"],
            &[(10, &["w -> #t.a", "w -> t.x"]), (15, &["w -> t.a", "w -> #t.x"])],
        ),
        (
            "a second name of the value, given outside",
            "t",
            with_two_arms(
                "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = core.abs(x)\n    z = m\n    y = match c {",
                "t = core.add(z, 1); yield t",
                "t = core.neg(x); yield t",
                "",
            ),
            &["m -> t.a"],
            &[(10, &["m -> #t.a"]), (14, &["m -> t.a"])],
        ),
        (
            "an argument by its name",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(1, b: w); yield t", "w = core.neg(x); t = core.add(w, 1); yield t", ""),
            &["w -> t.a", "w -> t.b"],
            &[(9, &["w -> t.a", "w -> #t.b"]), (14, &["w -> #t.a", "w -> t.b"])],
        ),
        (
            "elements of arrays by their places",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = [1.0, w]; yield w", "w = core.neg(x); t = [w, 1.0]; yield w", ""),
            &["w -> t.0", "w -> t.1"],
            &[(9, &["w -> t.0", "w -> #t.1"]), (14, &["w -> #t.0", "w -> t.1"])],
        ),
        (
            "values of a variadic parameter by their places",
            "t",
            with_two_arms(
                "use string\n\nfn f(x: string, c: bool) -> (y: string) {\n    y = match c {",
                "w = string.concat(x, \"a\"); t = string.concat(x, \"b\", w); yield t",
                "w = string.concat(x, \"c\"); t = string.concat(w, \"d\"); yield t",
                "",
            ),
            &["w -> t.parts.0", "w -> t.parts.2"],
            &[(9, &["w -> t.parts.0", "w -> #t.parts.2"]), (14, &["w -> #t.parts.0", "w -> t.parts.2"])],
        ),
        (
            "an order wire from a value",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.neg(x, after: w); yield t", "w = core.neg(x); t = core.abs(w); yield t", ""),
            &["w -> t.after", "w -> t.x"],
            &[(9, &["w -> #t.after", "w -> t.x"]), (14, &["w -> t.after", "w -> #t.x"])],
        ),
        (
            "an order wire from a label",
            "t",
            with_two_arms(ONE_MATCH, "#s: w = core.abs(x); t = core.neg(x, after: #s); yield t", "t = core.neg(x); yield t", ""),
            &["#s -> t.after"],
            &[(9, &["#s -> #t.after"]), (13, &["#s -> t.after"])],
        ),
        (
            "a loop, by its carry and by the other name of a value that crosses its edge",
            "t",
            with_two_arms(
                ONE_MATCH,
                "w = core.abs(x); k = w; t = for i in 0..3, carry s = 0.0 {;     a = core.add(k, s);     next s = a; }; yield t",
                "w = core.neg(x); t = core.neg(w); yield t",
                "",
            ),
            &["a -> t.s", "w -> t.w", "w -> t.x"],
            &[(10, &["a -> #t.s", "w -> #t.w", "w -> t.x"]), (18, &["a -> t.s", "w -> t.w", "w -> #t.x"])],
        ),
        (
            "a loop, by the order wire that enters it and the one that starts at a label in it",
            "t",
            with_two_arms(
                ONE_MATCH,
                "#s: w = core.abs(x); t = for i in 0..3, carry s = 0.0 {;     a = core.neg(w, after: #s);     #inc: next s = core.add(a, s); }; yield t",
                "t = core.neg(x); yield t",
                "",
            ),
            &["#inc -> t.s", "#s -> t"],
            &[(9, &["#inc -> #t.s", "#s -> #t"]), (16, &["#inc -> t.s", "#s -> t"])],
        ),
        (
            "a selector by its place",
            "t",
            with_two_arms(
                ONE_MATCH,
                "w = core.lt(x, 1); t = match w {;     true => yield x;     false => yield 2.0; }; yield t",
                "w = core.lt(x, 2); t = core.select(w, x, 1); yield t",
                "",
            ),
            &["w -> t.0", "w -> t.condition"],
            &[(9, &["w -> #t.0", "w -> t.condition"]), (17, &["w -> t.0", "w -> #t.condition"])],
        ),
        (
            "a unit that has the name of the value",
            "t",
            with_two_arms(ONE_MATCH, "s = core.abs(x); t = core.add(s, 1); yield t", "s = core.neg(x); t = core.with_unit(x, [s]); yield s", ""),
            &["s -> t"],
            &[(9, &["s -> #t"]), (14, &["s -> t"])],
        ),
        (
            "three nodes of the name",
            "t",
            with_two_arms(
                "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    g = core.abs(x)\n    t = core.neg(g)\n    z = core.abs(t)\n    y = match c {",
                "w = core.abs(z); t = core.add(w, 1); yield t",
                "w = core.abs(x); t = core.neg(w); yield t",
                "",
            ),
            &["g -> t.x", "w -> t.a", "w -> t.x"],
            &[
                (7, &["g -> #t.x", "w -> t.a", "w -> t.x"]),
                (12, &["g -> t.x", "w -> #t.a", "w -> t.x"]),
                (17, &["g -> t.x", "w -> t.a", "w -> #t.x"]),
            ],
        ),
        (
            "a node of the name that has a label",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); #q: t = core.add(w, 1); yield t", "v = core.abs(x); t = core.neg(v); yield t", ""),
            &["v -> t.x", "w -> #q.a"],
            &[(14, &["v -> #t.x", "w -> #q.a"])],
        ),
        (
            "a line of the name that only gives a new name",
            "t",
            with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "t = x; yield t", ""),
            &["w -> t"],
            &[(9, &["w -> #t"])],
        ),
        (
            "an output of the function that has the name too",
            "y",
            with_two_arms(
                "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = core.abs(x)\n    n = match c {",
                "k = m; y = core.neg(k); yield y",
                "j = m; y = core.add(j, x); yield y",
                "    y = m\n",
            ),
            &["j -> y.a", "k -> y"],
            &[(10, &["j -> y.a", "k -> y"]), (15, &["j -> #y.a", "k -> y"])],
        ),
        (
            "an output that takes by its name the value that one node reads",
            "y",
            with_two_arms(
                "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    m = core.abs(x)\n    n = match c {",
                "k = m; y = core.neg(k); yield y",
                "y = core.abs(x); yield y",
                "    y = m\n",
            ),
            &["m -> y"],
            &[(10, &["m -> y"]), (14, &["m -> y"])],
        ),
        (
            "an array of an output that reads the value at another place, by its other name",
            "y",
            with_two_arms(ARRAY_OF_AN_OUTPUT.0, "k = m; y = [1.0, k]; yield 1.0", ARRAY_OF_AN_OUTPUT.1, ARRAY_OF_AN_OUTPUT.2),
            &["k -> y.1"],
            &[(10, &["k -> #y.1"])],
        ),
        (
            "an array of an output that reads the value at one of two places, by its other name",
            "y",
            with_two_arms(ARRAY_OF_AN_OUTPUT.0, "k = m; y = [1.0, k]; yield 1.0", ARRAY_OF_AN_OUTPUT.1, ARRAY_OF_AN_OUTPUT.2),
            &["k -> y.0", "k -> y.1"],
            &[(10, &["k -> y.0", "k -> #y.1"])],
        ),
        (
            "an array of an output that reads the value at another place, by the same name",
            "y",
            with_two_arms(ARRAY_OF_AN_OUTPUT.0, "y = [1.0, m]; yield 1.0", ARRAY_OF_AN_OUTPUT.1, ARRAY_OF_AN_OUTPUT.2),
            &["m -> y.0", "m -> y.1"],
            &[(9, &["m -> y.0", "m -> #y.1"])],
        ),
        (
            "an array of an output that holds the value in an array, at another place",
            "y",
            with_two_arms(
                "use core\n\nfn f(x: f64, c: bool) -> (y: [[f64]], z: f64) {\n    m = core.abs(x)\n    n = match c {",
                "y = [[1.0], [2.0, m]]; yield 1.0",
                ARRAY_OF_AN_OUTPUT.1,
                "    y = [[1.0, m], [2.0]]\n    z = n\n",
            ),
            &["m -> y.0", "m -> y.1"],
            &[(9, &["m -> y.0", "m -> #y.1"])],
        ),
    ] {
        for (line, after) in labels {
            for (id, params) in commands_that_label(*line, name) {
                let found = routes_after(&program, before, id, params);
                if found != (Vec::new(), wire_lines(after), Vec::new()) {
                    wrong.push(format!("{case}, {id} of @{line}: {found:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `check` judges no entry of a function that has another error, here a hole. A label takes the routes of its node alone there too.
#[test]
fn a_label_takes_the_routes_of_its_node_in_a_function_with_a_hole() {
    let program = with_two_arms(
        "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    q = core.abs(?)\n    y = match c {",
        "w = core.abs(x); t = core.add(w, 1); yield t",
        "t = core.neg(x); yield t",
        "",
    );
    let mut wrong = Vec::new();
    for (line, after) in [(10, "w -> #t.a"), (14, "w -> t.a")] {
        for (id, params) in commands_that_label(line, "t") {
            let (before, wires, said) = routes_after(&program, &["w -> t.a"], id, params);
            if before.is_empty() || said != before || wires != wire_lines(&[after]) {
                wrong.push(format!("{id} of @{line}: {before:?}, {wires:?}, {said:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What [`with_two_arms`] takes for two nodes `y` that read `k`, a call and an array, beside an output `y`.
const ARRAY_BESIDE: (&str, &str, &str, &str) = (
    "use core\n\nfn f(x: f64, c: bool) -> (y: f64) {\n    n = match c {",
    "k = core.abs(x); y = core.add(k, 1); yield y",
    "k = core.neg(x); y = [k, 1.0]; yield k",
    "    y = n\n",
);

/// The line of an array in an arm binds a value of that arm, though an output has its name (R-3), so the array is a node, and the entry of
/// its wire names it by its label (spec 11). Under the old name, the entry would designate the wire of the other node.
#[test]
fn a_label_of_an_array_that_has_the_name_of_an_output_keeps_its_entry() {
    let program = with_two_arms(ARRAY_BESIDE.0, ARRAY_BESIDE.1, ARRAY_BESIDE.2, ARRAY_BESIDE.3);
    let mut wrong = Vec::new();
    for (id, params) in commands_that_label(14, "y") {
        let found = routes_after(&program, &["k -> y"], id, params);
        if found != (Vec::new(), wire_lines(&["k -> #y"]), Vec::new()) {
            wrong.push(format!("{id}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The place that `node.place` gives to an array of an arm stays in the file when an output has the name of the array. The array gets a
/// label, since the other arm has a node of that name (commands.md 9.2), and its entry names it by that label (spec 11).
#[test]
fn an_array_that_has_the_name_of_an_output_keeps_its_place() {
    let program = |array: &str| with_two_arms(ARRAY_BESIDE.0, ARRAY_BESIDE.1, &format!("k = core.neg(x); {array}; yield k"), ARRAY_BESIDE.3);
    let (mut session, memory) = session();
    memory.put("/p/f.lcf", program("y = [k, 1.0]"));
    ok(&mut session, "node.place", json!({ "file": "f.lcf", "node": "@14", "at": [120, 80] }));
    let placed = format!("{}\nlayout {{\n    node #y at (120, 80)\n}}\n", program("#y: y = [k, 1.0]"));
    assert_eq!(text(&memory, "/p/f.lcf"), placed);
}

/// Spec 11: `wire w -> t.a` matches a wire in each arm, so the entry designates neither (`LC5006`) and follows the label of neither node.
/// After the label, the name `t` designates the other node alone, so the entry designates the wire of that node.
#[test]
fn an_entry_of_two_wires_follows_the_label_of_neither_node() {
    let program = with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "w = core.neg(x); t = core.add(w, 2); yield t", "");
    let mut wrong = Vec::new();
    for line in [9, 14] {
        for (id, params) in commands_that_label(line, "t") {
            let (before, wires, after) = routes_after(&program, &["w -> t.a"], id, params);
            if !matches!(before.as_slice(), [one] if one.contains("LC5006")) || wires != wire_lines(&["w -> t.a"]) || !after.is_empty() {
                wrong.push(format!("{id} of @{line}: {before:?}, {wires:?}, {after:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each arm has a node `t`, which `layout` cannot name without a label. The entry of a wire into one of them follows the label that a
/// command gives that node, so that `wire.route` finds the entry to replace and `layout.arrange` the entry to remove (commands.md 6.7).
/// A batch gives the labels before its commands run. The entry of the other node stays.
#[test]
fn the_route_into_a_node_that_shares_its_name_follows_the_label_of_a_command() {
    let alone = with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "t = core.neg(x); yield t", "");
    let both = with_two_arms(ONE_MATCH, "w = core.abs(x); t = core.add(w, 1); yield t", "w = core.neg(x); t = core.neg(w); yield t", "");
    let place = |node: &str, at: [i32; 2]| json!({ "id": "node.place", "params": { "file": "f.lcf", "node": node, "at": at } });
    let route = |wire: &str| json!({ "id": "wire.route", "params": { "file": "f.lcf", "wire": wire, "via": [[160, 40]] } });
    let arrange = |wire: &str| json!({ "id": "layout.arrange", "params": { "file": "f.lcf", "wires": [wire] } });
    let mut wrong = Vec::new();
    for (case, program, before, commands, after) in [
        ("a wire is dragged", &alone, &["w -> t.a"][..], vec![route("w -> @9.a")], &["w -> #t via (160, 40)"][..]),
        ("a wire of the other node is dragged", &alone, &["w -> t.a"], vec![route("x -> @13.x")], &["w -> t.a", "x -> #t via (160, 40)"]),
        (
            "of two wires with an entry, one is dragged",
            &both,
            &["w -> t.a", "w -> t.x"],
            vec![route("w -> @9.a")],
            &["w -> #t via (160, 40)", "w -> t.x via (312, 424)"],
        ),
        ("a wire is arranged", &both, &["w -> t.a", "w -> t.x"], vec![arrange("w -> @9.a")], &["w -> t.x via (312, 424)"]),
        (
            "both nodes are placed",
            &both,
            &["w -> t.a", "w -> t.x"],
            vec![place("@9", [40, 40]), place("@14", [80, 80])],
            &["w -> #t.a", "w -> #t2.x"],
        ),
        (
            "one node is placed, and the wire of the other is dragged",
            &both,
            &["w -> t.a", "w -> t.x"],
            vec![place("@9", [40, 40]), route("w -> @14.x")],
            &["w -> #t.a", "w -> #t2 via (160, 40)"],
        ),
    ] {
        let batch = ("commands.batch", json!({ "commands": commands }));
        // A command that is alone runs outside a batch too, but for `layout.arrange`, which gives no label itself.
        let own = commands.first().filter(|one| commands.len() == 1 && one["id"] != "layout.arrange");
        let own = own.map(|one| ("wire.route", one["params"].clone()));
        for (id, params) in own.into_iter().chain([batch]) {
            let found = routes_after(program, before, id, params);
            if found != (Vec::new(), wire_lines(after), Vec::new()) {
                wrong.push(format!("{case}, {id}: {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A route between two nodes that a command puts in another frame stays, counted from the corner of that frame (commands.md 6.7 and 9.6),
/// and follows the label that the command gives to the node where it ends, whose name a node of the other arm has too.
#[test]
fn a_route_between_nodes_put_in_another_frame_follows_the_label() {
    let surround = json!({ "file": "f.lcf", "kind": "for", "over": "0..3", "nodes": ["w", "@9"] });
    let reframe = json!({ "file": "f.lcf", "nodes": ["w", "@9"], "at": [48, 88] });
    let mut wrong = Vec::new();
    for (id, params, given) in [("structure.surround", surround, "x"), ("node.reframe", reframe, "t")] {
        let first = format!("w = core.abs(x); t = core.add(w, 1); yield {given}");
        let program = with_two_arms(ONE_MATCH, &first, "t = core.neg(x); yield t", "");
        let (before, wires, after) = routes_after(&program, &["w -> t.a"], id, params);
        let kept = matches!(wires.as_slice(), [one] if one.starts_with("    wire w -> #t.a via ("));
        if !before.is_empty() || !kept || !after.is_empty() {
            wrong.push(format!("{id}: {before:?}, {wires:?}, {after:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A label asks for the callee of a call as the check resolves it. This test guards against a timeout: each arm calls a function of its own
/// in a library that the file does not use, and a search for such a function checks the project with that library. It asserts no bound
/// on the cost.
#[test]
fn a_label_beside_many_calls_that_nothing_resolves_is_linear() {
    let many = 1_000;
    let arms: String = (0..many)
        .map(|at| {
            let pattern = if at + 1 == many { "_".to_owned() } else { at.to_string() };
            format!("        {pattern} => {{\n            w = core.abs(x)\n            t = far.f{at}(w)\n            yield t\n        }}\n")
        })
        .collect();
    let entries: String = (0..many).map(|at| format!("    wire w -> t.a{at:04} via (8, 8)\n")).collect();
    let before =
        format!("labcraft 1\n\nuse core\n\nfn f(x: f64, n: i32) -> (y: f64) {{\n    y = match n {{\n{arms}    }}\n}}\n\nlayout {{\n{entries}}}\n");
    for (id, params) in commands_that_label(9, "t").into_iter().take(2) {
        let (mut session, memory) = session();
        memory.put("/p/f.lcf", before.as_str());
        ok(&mut session, id, params);
        let after = text(&memory, "/p/f.lcf");
        assert!(after.contains("            #t: t = far.f0(w)\n") && after.matches("    wire w -> t.a").count() == many, "{id}");
    }
}

/// The wires of `file` with `text` in its place, as the window would draw them: what `edit` asks the session.
fn wires_of(session: &mut Session, file: &str, text: &str) -> Vec<labcraft_edit::WireDrawn> {
    use labcraft_edit::Judge;
    let root = session.root.clone();
    session.checked(&root).unwrap();
    let kept = session.kept_root().unwrap();
    let memory = std::collections::BTreeMap::new();
    let judge = super::SessionJudge {
        session,
        kept: (&kept.checked).into(),
        memory: &memory,
        typed: Default::default(),
        drawn: Default::default(),
        with_use_known: Default::default(),
    };
    judge.wires(file, text)
}

fn on_path(path: &[(i64, i64)], (x, y): (i64, i64)) -> bool {
    path.windows(2).any(|pair| {
        let (a, b) = (pair[0], pair[1]);
        (a.0 == b.0 && a.0 == x && a.1.min(b.1) <= y && y <= a.1.max(b.1)) || (a.1 == b.1 && a.1 == y && a.0.min(b.0) <= x && x <= a.0.max(b.0))
    })
}

/// After a `node.move` that an agent asks for, a junction still lies on its trunk, as the session draws it (visual
/// notation 2.5; decision of the owner, 2026-11-17): the engine moves it in the same step.
#[test]
fn a_junction_follows_its_trunk_after_the_move_of_an_agent() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64, z: f64) {\n    a = core.neg(x)\n    b = core.abs(a)\n    y = core.neg(b)\n    z = core.abs(a)\n}\n";
    memory.put("/p/h.lcf", before);
    // A point of the trunk `a -> b.x` on a horizontal, on the grid of units of the frame (whose origin the paths count
    // from), past its start.
    let wires = wires_of(&mut session, "h.lcf", before);
    let trunk = wires.iter().find(|wire| wire.name == "a -> b.x").unwrap().clone();
    let (start, end) = trunk.path.windows(2).map(|pair| (pair[0], pair[1])).find(|(p, q)| p.1 == q.1 && (q.0 - p.0).abs() >= 300).unwrap();
    let junction = ((start.0.min(end.0) / 100 + 1) * 100, start.1);
    assert!(junction.1 % 100 == 0, "{trunk:?}");
    let via = json!([[junction.0 / 100, junction.1 / 100]]);
    ok(&mut session, "wire.route", json!({ "file": "h.lcf", "wire": "a -> z.x", "via": via }));
    // The agent moves `a` and `b` down together: the trunk between them keeps its shape, lower.
    let agent = Author::Agent("test".to_owned());
    session.execute_as(&agent, "node.move", &json!({ "file": "h.lcf", "nodes": ["a", "b"], "by": [0, 40] })).unwrap();
    let after = text(&memory, "/p/h.lcf");
    let first = after
        .lines()
        .find_map(|line| line.trim().strip_prefix("wire a -> z via (")?.split(')').next().map(str::to_owned))
        .unwrap_or_else(|| panic!("the branch keeps its junction: {after}"));
    let (x, y) = first.split_once(", ").map(|(x, y)| (x.parse::<i64>().unwrap() * 100, y.parse::<i64>().unwrap() * 100)).unwrap();
    let moved = wires_of(&mut session, "h.lcf", &after);
    let trunk = moved.iter().find(|wire| wire.name == "a -> b.x").unwrap();
    assert!(on_path(&trunk.path, (x, y)), "{first} off {trunk:?}\n{after}");
    // It moved with the trunk: where it was is no longer on it.
    assert_ne!((x, y), junction, "{after}");
    assert!(!on_path(&trunk.path, junction), "{trunk:?}");
}

/// A function with a value that two nodes read, and a constant (`c.b`) beside them.
const BRANCHED: &str = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64, z: f64, w: f64) {\n    a = g(x)\n    b = core.abs(a)\n    c = core.add(x, 0.0)\n    w = core.neg(c)\n    y = core.neg(b)\n    z = core.abs(a)\n}\n";

/// `BRANCHED` and the `g` that it calls, the wire to `z` a branch whose junction lies on its trunk.
fn branched() -> (Session, Arc<Memory>) {
    let (mut session, memory) = session();
    memory.put("/p/g.lcf", "labcraft 1\n\nuse core\n\nfn g(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n");
    memory.put("/p/h.lcf", BRANCHED);
    let wires = wires_of(&mut session, "h.lcf", BRANCHED);
    let trunk = wires.iter().find(|wire| wire.name == "a -> b.x").unwrap().clone();
    let (start, end) = trunk.path.windows(2).map(|pair| (pair[0], pair[1])).find(|(p, q)| p.1 == q.1 && (q.0 - p.0).abs() >= 300).unwrap();
    let via = json!([[start.0.min(end.0) / 100 + 1, start.1 / 100]]);
    ok(&mut session, "wire.route", json!({ "file": "h.lcf", "wire": "a -> z.x", "via": via }));
    (session, memory)
}

fn constant(value: usize) -> Value {
    json!({ "id": "input.set_constant", "params": { "file": "h.lcf", "to": "c.b", "value": format!("{value}.0"), "replace": true } })
}

/// Each command of a batch asks where the trunks were before it and are after it: the text after one is the text before
/// the next, so N commands draw N + 1 texts (architecture 12.3).
#[test]
fn a_batch_draws_the_text_between_two_commands_once() {
    let (mut session, memory) = branched();
    let commands: Vec<Value> = (1..=6).map(constant).collect();
    let before = super::DRAWN.get();
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    assert_eq!(super::DRAWN.get() - before, 7);
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains("c = core.add(x, 6.0)") && after.contains("wire a -> z via ("), "{after}");
}

/// A command on another file between two of `h.lcf` can change what `h.lcf` draws, here the block of `g`: the text that
/// both read is drawn again, and the batch writes what the commands write one at a time.
#[test]
fn a_batch_draws_a_file_again_once_another_file_changed() {
    let taller = json!({ "id": "block.set_size", "params": { "file": "g.lcf", "top": 12, "left": 12 } });
    let commands = [constant(1), taller, constant(2)];
    let (mut session, memory) = branched();
    let before = super::DRAWN.get();
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    assert_eq!(super::DRAWN.get() - before, 3, "`h.lcf` before and after the first, and before the last: its junction left the trunk");
    let (mut alone, one_by_one) = branched();
    for command in &commands {
        ok(&mut alone, command["id"].as_str().unwrap(), command["params"].clone());
    }
    for file in ["/p/g.lcf", "/p/h.lcf"] {
        assert_eq!(text(&memory, file), text(&one_by_one, file));
    }
}

/// An open branch's junction follows its trunk through the session (notation 2.4, 2.5): the drawing of the session gives
/// the open wire of the body that binds its value, so after `node.move` of its trunk the first point of the open wire
/// is on the moved trunk, and no longer where it was.
#[test]
fn an_open_branch_junction_follows_its_trunk_through_the_session() {
    let (mut session, memory) = session();
    let plain = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64, z: f64) {\n    a = core.neg(x)\n    b = core.abs(a)\n    y = core.neg(b)\n    z = core.abs(a)\n}\n";
    memory.put("/p/h.lcf", plain);
    let wires = wires_of(&mut session, "h.lcf", plain);
    let trunk = wires.iter().find(|wire| wire.name == "a -> b.x").unwrap().clone();
    let (start, end) = trunk.path.windows(2).map(|pair| (pair[0], pair[1])).find(|(p, q)| p.1 == q.1 && (q.0 - p.0).abs() >= 300).unwrap();
    let junction = ((start.0.min(end.0) / 100 + 1) * 100, start.1);
    assert!(junction.1 % 100 == 0, "{trunk:?}");
    let before = format!(
        "{plain}\nlayout {{\n    wire a -> ? via ({}, {}) at ({}, {})\n}}\n",
        junction.0 / 100,
        junction.1 / 100,
        junction.0 / 100,
        junction.1 / 100 + 4
    );
    memory.put("/p/h.lcf", before.clone());
    let agent = Author::Agent("test".to_owned());
    session.execute_as(&agent, "node.move", &json!({ "file": "h.lcf", "nodes": ["a", "b"], "by": [0, 40] })).unwrap();
    let after = text(&memory, "/p/h.lcf");
    let first = after
        .lines()
        .find_map(|line| line.trim().strip_prefix("wire a -> ? via (")?.split(')').next().map(str::to_owned))
        .unwrap_or_else(|| panic!("the open branch keeps its junction: {after}"));
    let (x, y) = first.split_once(", ").map(|(x, y)| (x.parse::<i64>().unwrap() * 100, y.parse::<i64>().unwrap() * 100)).unwrap();
    let moved = wires_of(&mut session, "h.lcf", &after);
    let trunk = moved.iter().find(|wire| wire.name == "a -> b.x").unwrap();
    assert!(on_path(&trunk.path, (x, y)), "{first} off {trunk:?}\n{after}");
    assert_ne!((x, y), junction, "{after}");
}

/// The fields in place of M1 step 4b through the session: each a step that undo reverses, the template read by the
/// check of the session (commands.md 6.7, 9.1).
#[test]
fn the_fields_in_place_are_steps_of_history() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\nuse string\n\nfn h(x: f64) -> (y: f64, t: string) {\n    a = core.mul(x, 2.0)\n    t = string.format(\"{v}\", v: a)\n    y = core.add(a, 1.0)\n}\n";
    memory.put("/p/h.lcf", before);
    ok(&mut session, "input.set_constant", json!({ "file": "h.lcf", "to": "y.b", "value": "5.0", "replace": true }));
    let renamed = ok(&mut session, "value.rename", json!({ "file": "h.lcf", "value": "a", "name": "doubled" }));
    assert_eq!(renamed["names"], json!({ "value": "doubled" }));
    ok(&mut session, "node.set_template", json!({ "file": "h.lcf", "node": "t", "template": "\"{v} and {u}\"" }));
    let after = "labcraft 1\n\nuse core\nuse string\n\nfn h(x: f64) -> (y: f64, t: string) {\n    doubled = core.mul(x, 2.0)\n    t = string.format(\"{v} and {u}\", v: doubled)\n    y = core.add(doubled, 5.0)\n}\n";
    assert_eq!(text(&memory, "/p/h.lcf"), after);
    let author = Author::User;
    let bad = refused(&mut session, &author, "node.set_template", json!({ "file": "h.lcf", "node": "t", "template": "\"{v\"" }));
    assert_eq!((bad.code, bad.parameter.as_deref()), ("params.invalid", Some("template")));
    let line = refused(&mut session, &author, "node.set_label", json!({ "file": "h.lcf", "line": 0, "label": "#a" }));
    assert_eq!((line.code, line.parameter.as_deref()), ("params.invalid", Some("line")));
    for _ in 0..3 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// `node.set_unit` through the session (commands.md 6.7, acceptance-0.8.0.md, scenario 4, point 6): `with_unit` inserted,
/// `V` chosen, `raw` wired gives `core.with_unit(raw, [V])` and no `LC2101`, which the real check judges; a text that is no
/// unit is refused with the message of `check`; `null` takes the unit away and `check` gives `LC2101`. Each is one step,
/// and undo gives back each byte of a text that was not canonical.
#[test]
fn the_unit_of_a_with_unit_is_a_step_of_history() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(raw: f64) -> (y: f64) {\n  y   =   raw\n}\n";
    memory.put("/p/h.lcf", before);
    let codes = |result: &Value| -> Vec<String> {
        result["diagnostics"].as_array().into_iter().flatten().filter_map(|diagnostic| diagnostic["code"].as_str().map(str::to_owned)).collect()
    };
    let added = ok(&mut session, "node.add", json!({ "file": "h.lcf", "call": "core.with_unit" }));
    let node = added["names"]["node"].as_str().unwrap_or_default().to_owned();
    let set = ok(&mut session, "node.set_unit", json!({ "file": "h.lcf", "node": node, "unit": "V" }));
    assert!(text(&memory, "/p/h.lcf").contains(&format!("    {node} = core.with_unit(?, [V])\n")), "{}", text(&memory, "/p/h.lcf"));
    // Only the hole of its value is left (9.1): the unit is given.
    assert_eq!(codes(&set), ["LC2101"], "{set}");
    let wired = ok(&mut session, "wire.connect", json!({ "file": "h.lcf", "from": "raw", "to": format!("{node}.x") }));
    assert!(text(&memory, "/p/h.lcf").contains(&format!("    {node} = core.with_unit(raw, [V])\n")), "{}", text(&memory, "/p/h.lcf"));
    assert!(!codes(&wired).iter().any(|code| code == "LC2101"), "{wired}");
    let author = Author::User;
    let bad = refused(&mut session, &author, "node.set_unit", json!({ "file": "h.lcf", "node": node, "unit": "Vx" }));
    assert_eq!((bad.code, bad.parameter.as_deref()), ("params.invalid", Some("unit")));
    assert!(bad.message.contains("unknown unit `Vx`"), "{}", bad.message);
    let other = refused(&mut session, &author, "node.set_unit", json!({ "file": "h.lcf", "node": node, "unit": 5 }));
    assert_eq!((other.code, other.parameter.as_deref()), ("params.invalid", Some("unit")));
    let taken = ok(&mut session, "node.set_unit", json!({ "file": "h.lcf", "node": node, "unit": null }));
    assert!(text(&memory, "/p/h.lcf").contains(&format!("    {node} = core.with_unit(raw)\n")), "{}", text(&memory, "/p/h.lcf"));
    assert_eq!(codes(&taken), ["LC2101"], "{taken}");
    let undone = ok(&mut session, "history.undo", json!({}));
    assert_eq!(undone["label"], json!("Set unit"));
    assert!(text(&memory, "/p/h.lcf").contains(&format!("    {node} = core.with_unit(raw, [V])\n")));
    for _ in 0..3 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/h.lcf"), before, "byte for byte");
}

/// `node.set_types` and `node.add` with type arguments through the session (commands.md 9.10): what the real check knows of
/// the primitives of A.5 judges the call, and undo gives back each byte. The texts are written by hand from spec 3.5.
#[test]
fn the_type_arguments_of_a_call_are_steps_of_history() {
    let (mut session, memory) = session();
    let before = "labcraft 1

use queue

fn h() -> (q: queue<f64>, err: error) {
    r, e = queue.new(capacity: 4)
    q = r
    err = e
}
";
    memory.put("/p/h.lcf", before);
    ok(&mut session, "node.set_types", json!({ "file": "h.lcf", "node": "r", "types": ["f64[A]"] }));
    let typed = "labcraft 1

use queue

fn h() -> (q: queue<f64>, err: error) {
    r, e = queue.new<f64[A]>(capacity: 4)
    q = r
    err = e
}
";
    assert_eq!(text(&memory, "/p/h.lcf"), typed);
    ok(&mut session, "node.add", json!({ "file": "h.lcf", "call": "notifier.new<bool>", "name": "stop" }));
    assert!(
        text(&memory, "/p/h.lcf").contains(
            "use notifier
"
        ) && text(&memory, "/p/h.lcf").contains(
            "    stop = notifier.new<bool>()
"
        )
    );
    let author = Author::User;
    let many = refused(&mut session, &author, "node.set_types", json!({ "file": "h.lcf", "node": "r", "types": ["f64", "bool"] }));
    assert_eq!((many.code, many.parameter.as_deref()), ("params.invalid", Some("types")));
    let none = refused(&mut session, &author, "node.set_types", json!({ "file": "h.lcf", "node": "r", "types": null }));
    assert_eq!((none.code, none.parameter.as_deref()), ("params.invalid", Some("types")));
    let plain = refused(&mut session, &author, "node.add", json!({ "file": "h.lcf", "call": "time.now<f64>" }));
    assert_eq!((plain.code, plain.parameter.as_deref()), ("params.invalid", Some("call")));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), typed);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// Copy and paste of M1 step 4c through the session: a copy writes nothing and is no step, a paste is one step that undo
/// reverses (commands.md 6.7). The texts are worked out by hand from commands.md 9.1, notation 2.6 and spec 5.2.
#[test]
fn a_copy_writes_nothing_and_a_paste_is_one_step() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    b = core.add(a, 1.0)\n    y = b\n}\n\nlayout {\n    node a at (40, 40)\n    node b at (140, 60)\n}\n";
    memory.put("/p/h.lcf", before);
    let copied = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["a", "b"] }));
    let fragment = "labcraft 1\n\nuse core\n\nfn clipboard() -> () {\n    a = core.mul(?, 2.0)\n    b = core.add(a, 1.0)\n}\n\nlayout {\n    node a at (0, 0)\n    node b at (100, 20)\n}\n";
    assert_eq!(copied, json!({ "text": fragment }));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    assert_eq!(ok(&mut session, "history.list", json!({}))["steps"], json!([]));
    let author = Author::User;
    let batch = json!({ "commands": [{ "id": "fragment.copy", "params": { "file": "h.lcf", "nodes": ["a"] } }] });
    assert_eq!(refused(&mut session, &author, "commands.batch", batch).code, "params.invalid");

    let pasted = ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": fragment, "at": [200, 0] }));
    assert_eq!(pasted["names"], json!({ "nodes": ["a2", "b2"] }));
    assert_eq!(pasted["renamed"], json!([{ "file": "h.lcf", "from": "a", "to": "a2" }, { "file": "h.lcf", "from": "b", "to": "b2" }]));
    let after = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    a2 = core.mul(?, 2.0)\n    b = core.add(a, 1.0)\n    b2 = core.add(a2, 1.0)\n    y = b\n}\n\nlayout {\n    node a at (40, 40)\n    node a2 at (200, 0)\n    node b at (140, 60)\n    node b2 at (300, 20)\n}\n";
    assert_eq!(text(&memory, "/p/h.lcf"), after);
    let inside = refused(&mut session, &author, "fragment.paste", json!({ "file": "h.lcf", "text": fragment, "at": [0, 0], "inside": "m" }));
    // `m` names no structure of the function.
    assert_eq!((inside.code, inside.parameter.as_deref()), ("edit.unknown", Some("inside")));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// What a paste renames is of its fragment: a `$i` of a batch keeps naming the node that command `i` added
/// (commands.md 6.7, `commands.batch` and `fragment.paste`).
#[test]
fn a_paste_in_a_batch_leaves_the_names_of_the_earlier_commands() {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    y = x\n}\n");
    let fragment = "labcraft 1\n\nuse core\n\nfn g() -> () {\n    sum = core.add(1.0, 2.0)\n}\n";
    let commands = json!([
        { "id": "node.add", "params": { "file": "h.lcf", "call": "core.add" } },
        { "id": "fragment.paste", "params": { "file": "h.lcf", "text": fragment, "at": [0, 0] } },
        { "id": "wire.connect", "params": { "file": "h.lcf", "from": "x", "to": "$0.a" } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    sum = core.add(x)\n    sum2 = core.add(1.0, 2.0)\n    y = x\n}\n";
    assert_eq!(text(&memory, "/p/h.lcf"), after);
}

/// Where each node of `file` with `text` is in the frame of the function, by its name, as the window would draw it; `b` is
/// a node of that frame.
fn absolute_of(session: &mut Session, file: &str, text: &str) -> std::collections::BTreeMap<String, (i64, i64)> {
    use labcraft_edit::Judge;
    let root = session.root.clone();
    session.checked(&root).unwrap();
    let kept = session.kept_root().unwrap();
    let memory = std::collections::BTreeMap::new();
    let judge = super::SessionJudge {
        session,
        kept: (&kept.checked).into(),
        memory: &memory,
        typed: Default::default(),
        drawn: Default::default(),
        with_use_known: Default::default(),
    };
    let places = judge.places(file, text);
    // In the frame of the function: the place of a node of the body, less where it is on the canvas.
    let origin =
        places.iter().find(|place| place.name == "b").map(|place| (place.absolute.x - place.at.x, place.absolute.y - place.at.y)).unwrap_or_default();
    places.into_iter().map(|place| (place.name, (place.absolute.x - origin.0, place.absolute.y - origin.1))).collect()
}

/// Surrounding moves nothing on the screen: each node keeps where the drawing had it, counted in its new frame, whatever
/// the frame of the arm takes for its header and tabs (commands.md 9.6). A selector of the wrong type is refused, as the
/// type that the check gives it says.
#[test]
fn a_structure_surrounds_its_nodes_where_they_are() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64, ok: bool) -> (y: f64) {\n    a = core.neg(x)\n    b = core.abs(a)\n    y = core.abs(b)\n}\n\nlayout {\n    node a at (40, 80)\n    node b at (200, 120)\n}\n";
    memory.put("/p/h.lcf", before);
    let was = std::collections::BTreeMap::from([("a".to_owned(), (40, 80)), ("b".to_owned(), (200, 120))]);
    let result = ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "kind": "match", "selector": "ok", "nodes": ["a", "b"] }));
    assert_eq!(result["names"]["structure"], "b");
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains("b = match ok {\n        true => {\n            a = core.neg(x)\n            b2 = core.abs(a)\n            yield b2\n        }\n        false => yield ?\n    }"), "{after}");
    assert!(after.contains("    node a at (0, 0)\n") && after.contains("    node b2 at (160, 40)\n"), "{after}");
    let now = absolute_of(&mut session, "h.lcf", &after);
    assert_eq!((now.get("a"), now.get("b2")), (was.get("a"), was.get("b")), "{after}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let author = Author::User;
    let float = refused(&mut session, &author, "structure.surround", json!({ "file": "h.lcf", "kind": "match", "selector": "x", "nodes": ["a"] }));
    assert_eq!((float.code, float.parameter.as_deref()), ("wire.type_mismatch", Some("selector")));
    assert!(float.message.contains("`f64`"), "{}", float.message);
}

/// `structure.surround` changes no value that a node reads (commands.md 9.6): `check` finds no error but the hole of the new structure.
/// The nodes read the input `err`, or `v`, that has the name of their output (R-2), and an `e1` of an arm that hides the error that enters a
/// loop (R-3); an `events` outside waits on the notifier surrounded (6.5). Around the notifier, a `for` gives an array, which the arm
/// outside does not take (`LC4011`).
#[test]
fn a_structure_leaves_each_node_the_value_that_it_reads() {
    let close = "use time\n\nfn h(err: error) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n";
    let same = "use core\n\nfn h(v: f64, x: f64) -> (v: f64, w: f64) {\n    v = core.abs(x)\n    w = core.add(v, 1)\n}\n";
    let hide = "use time\n\nfn h(ok: bool) -> (err: error) {\n    e1 = time.wait(1 s)\n    e2 = match ok {\n        true => {\n            e1 = time.wait(2 s)\n            e3 = time.wait(1 s, err: e1)\n            yield e3\n        }\n        false => yield e1\n    }\n    err = e2\n}\n";
    let notify = "use notifier\n\nfn h() -> () {\n    quit = notifier.new(initial: false)\n    _ = loop {\n        stop = events {\n            quit(q) => yield q\n            timeout 1 s => yield false\n        }\n        until stop\n    }\n}\n";
    let around_a_hole = |nodes: &[&str]| json!({ "file": "h.lcf", "kind": "match", "selector": "?", "nodes": nodes });
    for (before, params, written, code) in [
        (close, around_a_hole(&["err"]), "            err2 = time.wait(1 s, err: err)\n            yield err2\n", "LC2101"),
        (
            same,
            around_a_hole(&["v", "w"]),
            "            abs = core.abs(x)\n            sum = core.add(v, 1)\n            yield (abs, sum)\n",
            "LC2101",
        ),
        (
            hide,
            json!({ "file": "h.lcf", "kind": "loop", "nodes": ["e2"] }),
            "                e3 = time.wait(1 s, err: e1)\n                yield e3\n            }\n            false => yield err2\n",
            "LC2101",
        ),
        (notify, around_a_hole(&["quit"]), "            quit2 = notifier.new(initial: false)\n            yield quit2\n", "LC2101"),
        (
            notify,
            json!({ "file": "h.lcf", "kind": "for", "over": "0..3", "nodes": ["quit"] }),
            "        quit2 = notifier.new(initial: false)\n        collect quit2\n",
            "LC4011",
        ),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", format!("labcraft 1\n\n{before}"));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        ok(&mut session, "structure.surround", params);
        let after = text(&memory, "/p/h.lcf");
        assert!(after.contains(written), "{after}");
        let report = ok(&mut session, "library.check", json!({}));
        let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["severity"] == "error");
        assert_eq!(found.map(|found| found["code"].as_str().unwrap_or_default()).collect::<Vec<_>>(), [code], "{after}");
    }
}

/// Moving a node into an arm (`node.reframe`), into a new structure that looks at an input (`structure.surround`) and into a new function
/// (`function.extract`) leaves each node the value that it reads: the input `v`, `ok` or `err` that has the name of an output (spec R-2), and
/// the notifier that an arm of an `events` waits on (6.5), whether the notifier or the `events` goes, unless a value of the loop hides that
/// notifier (R-3). The inputs of a new function are in the order of the text (commands.md 9.8).
#[test]
fn a_node_that_changes_its_frame_leaves_each_node_the_value_that_it_reads() {
    let own = "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (v: f64, y: f64) {\n    v = core.add(v, 1)\n    y = match ok {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield x\n    }\n}\n";
    let beside = "use core\n\nfn h(v: f64, x: f64, ok: bool) -> (v: f64, w: f64, y: f64) {\n    v = core.abs(x)\n    w = core.add(v, 1)\n    y = match ok {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield x\n    }\n}\n";
    let close = "use time\n\nfn h(x: f64, ok: bool, err: error) -> (y: f64, err: error) {\n    err = time.wait(1 s, err: err)\n    y = match ok {\n        true => yield x\n        false => yield 0.0\n    }\n}\n";
    let selector = "use core\n\nfn h(ok: bool, x: f64) -> (ok: bool, y: f64) {\n    ok = core.lt(x, 1)\n    y = core.abs(x)\n}\n";
    let handled = "use time\n\nfn h(err: error) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n";
    let waits =
        |first: &str, arms: &str| format!("    #wait: _ = loop {{\n{first}        stop = events {{\n{arms}        }}\n        until stop\n    }}\n");
    let on_quit = waits("", "            quit(q) => yield q\n            timeout 1 s => yield false\n");
    let on_its_own = waits("        quit = notifier.new(initial: true)\n", "            quit(q) => yield q\n");
    let on_two = waits("", "            quit(q) => yield q\n            timeout d => yield x\n            other => yield y\n")
        .replace("        until stop\n", "        z = notifier.latest(quit)\n        until stop\n");
    let made = "    #q: quit = notifier.new(initial: false)\n";
    let function = |signature: &str, lines: &str| format!("use notifier\n\nfn h{signature} {{\n{lines}}}\n");
    let notify = function("() -> ()", &format!("{made}{on_quit}"));
    let unlabelled = notify.replace("#q: ", "").replace("#wait: ", "");
    let both = function("() -> ()", &format!("{made}    e = notifier.send(quit, true)\n{on_quit}"));
    let hidden = function("() -> ()", &format!("{made}{on_its_own}"));
    let ordered = function("(d: duration, x: bool, y: bool, other: notifier<bool>) -> ()", &format!("{made}{on_two}"));
    let given = function("(quit: notifier<bool>) -> (quit: notifier<bool>)", &format!("{made}{on_quit}"));
    let into_y = |nodes: &[&str]| json!({ "file": "h.lcf", "nodes": nodes, "inside": "y", "arm": "true" });
    let as_made = |nodes: &[&str]| json!({ "file": "h.lcf", "nodes": nodes, "name": "made" });
    let around = |kind: &str, name: &str| json!({ "file": "h.lcf", "kind": kind, "selector": name, "nodes": [name] });
    let mut wrong = Vec::new();
    for (case, before, id, params, written, codes) in [
        ("own", own, "node.reframe", into_y(&["v"]), "            sum = core.add(v, 1)\n", &["LC2101"][..]),
        ("beside", beside, "node.reframe", into_y(&["v", "w"]), "            sum = core.add(v, 1)\n", &["LC2101", "LC2101"]),
        ("close", close, "node.reframe", into_y(&["err"]), "            err2 = time.wait(1 s, err: err)\n", &["LC2101"]),
        ("selector", selector, "structure.surround", around("match", "ok"), "    ok = match ok {\n", &["LC2101"]),
        ("handled", handled, "structure.surround", around("handle", "err"), "    err = handle err {\n", &[]),
        ("notify", notify.as_str(), "function.extract", as_made(&["#q"]), "    quit = made()\n", &[]),
        ("unlabelled", unlabelled.as_str(), "function.extract", as_made(&["quit"]), "    quit = made()\n", &[]),
        ("both", both.as_str(), "function.extract", as_made(&["#q"]), "    quit = made()\n", &[]),
        ("hidden outside", hidden.as_str(), "function.extract", as_made(&["#q"]), "    #made: made()\n", &[]),
        ("waits", notify.as_str(), "function.extract", as_made(&["#wait"]), "    #made: made(quit)\n", &[]),
        ("together", notify.as_str(), "function.extract", as_made(&["#q", "#wait"]), "    #made: made()\n", &[]),
        ("hidden inside", hidden.as_str(), "function.extract", as_made(&["#wait"]), "    #made: made()\n", &[]),
        ("ordered", ordered.as_str(), "function.extract", as_made(&["#wait"]), "    #made: made(quit, d, x, other, y)\n", &[]),
        ("given", given.as_str(), "function.extract", as_made(&["#q", "#wait"]), "    quit = made(quit)\n", &[]),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", format!("labcraft 1\n\n{before}"));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{case}: {report}");
        let given = session.execute(id, &params).map_err(|error| error.to_json().to_string());
        let after = text(&memory, "/p/h.lcf");
        let report = ok(&mut session, "library.check", json!({}));
        let found: Vec<String> = report["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|found| found["severity"] == "error")
            .map(|found| found["code"].as_str().unwrap_or_default().to_owned())
            .collect();
        if !after.contains(written) || found != codes {
            wrong.push(format!("=== {case}: {id}, errors {found:?}\n{given:?}\n{after}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A wire out of a loop takes the value out as a carry of its type, which the check gives, or as a `last` (commands.md
/// 6.7, `through`); a part of a structure is one step, undone at once.
#[test]
fn a_wire_out_of_a_loop_carries_its_type() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (y: f64) {\n    _ = for v in xs {\n        w = core.abs(v)\n    }\n    y = 0.0\n}\n";
    memory.put("/p/h.lcf", before);
    let author = Author::User;
    let out = refused(&mut session, &author, "wire.connect", json!({ "file": "h.lcf", "from": "w", "to": "output y", "replace": true }));
    assert_eq!(out.code, "wire.out_of_scope");
    ok(&mut session, "wire.connect", json!({ "file": "h.lcf", "from": "w", "to": "output y", "replace": true, "through": "carry" }));
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains("    y = for v in xs, carry w2: f64 = ? {\n        w = core.abs(v)\n        next w2 = w\n    }\n"), "{after}");
    let bad = refused(&mut session, &author, "wire.connect", json!({ "file": "h.lcf", "from": "w", "to": "output y", "through": "first" }));
    assert_eq!((bad.code, bad.parameter.as_deref()), ("params.invalid", Some("through")));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    // A carry of an `error` starts from `none`, not from a hole (decision of the owner, 2026-11-18).
    let errors = "labcraft 1\n\nuse time\n\nfn w(err: error = none) -> (out: error) {\n    _ = loop {\n        e = time.wait(1 s, err: err)\n        until true\n    }\n    out = err\n}\n";
    memory.put("/p/w.lcf", errors);
    ok(&mut session, "wire.connect", json!({ "file": "w.lcf", "from": "e", "to": "output out", "replace": true, "through": "carry" }));
    let after = text(&memory, "/p/w.lcf");
    assert!(
        after.contains("    out = loop carry e2 = none {\n        e = time.wait(1 s, err: err)\n        next e2 = e\n        until true\n    }\n"),
        "{after}"
    );
    // A `last` takes no initial value (spec 6.2, #211).
    ok(&mut session, "wire.connect", json!({ "file": "h.lcf", "from": "w", "to": "output y", "replace": true, "through": "last" }));
    let after = text(&memory, "/p/h.lcf");
    assert!(
        after.contains(
            "    y = for v in xs {
        w = core.abs(v)
        last w
    }
"
        ),
        "{after}"
    );
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let added = ok(&mut session, "structure.add_collect", json!({ "file": "h.lcf", "structure": "@6", "value": "w" }));
    assert_eq!(added["names"]["output"], "w2");
    assert!(text(&memory, "/p/h.lcf").contains("    w2 = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n"));
}

/// A part of a loop changes kind in one step (commands.md 6.7, `structure.set_passage`, #215): a `last` becomes a carry of
/// the type that the check gives its value, written by hand from that row; undo restores the text.
#[test]
fn a_part_of_a_loop_changes_kind_in_one_step() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(xs: [f64]) -> (y: f64) {\n    m = for v in xs {\n        w = core.abs(v)\n        last w\n    }\n    y = m\n}\n";
    memory.put("/p/h.lcf", before);
    let changed = ok(&mut session, "structure.set_passage", json!({ "file": "h.lcf", "structure": "m", "part": "last m", "to": "carry" }));
    assert_eq!(changed["names"]["output"], "m");
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains("    m = for v in xs, carry m: f64 = ? {\n        w = core.abs(v)\n        next m = w\n    }\n    y = m\n"), "{after}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let author = Author::User;
    let bad = refused(&mut session, &author, "structure.set_passage", json!({ "file": "h.lcf", "structure": "m", "part": "last m", "to": "first" }));
    assert_eq!((bad.code, bad.parameter.as_deref()), ("params.invalid", Some("to")));
}

/// `frame.resize` through the session: it writes the entry of the structure, a size under what the drawing says the
/// frame holds is refused with that least size in the message, and exactly that size is accepted (commands.md
/// `frame.resize`). The least is read from the message and checked against the rule (one unit less in either direction
/// is refused, the least itself is not), never typed in from the output of a run.
#[test]
fn a_frame_is_resized_and_a_size_under_its_content_is_refused_with_the_least() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nfn h(v: [f64]) -> (ys: [f64]) {\n    ys = for x in v {\n        collect x\n    }\n}\n";
    memory.put("/p/h.lcf", before);
    // Large enough for any content of this loop (the limit of a coordinate is 1_000_000).
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [900, 700] }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{before}\nlayout {{\n    frame ys size (900, 700)\n}}\n"));
    // Again: one entry.
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [901, 701] }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{before}\nlayout {{\n    frame ys size (901, 701)\n}}\n"));
    let agent = Author::Agent("test".to_owned());
    let error = refused(&mut session, &agent, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [1, 1] }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("size")));
    let least = error.message.split("least size is [").nth(1).and_then(|rest| rest.split(']').next()).unwrap_or_else(|| panic!("{}", error.message));
    let (w, h) = least.split_once(", ").map(|(w, h)| (w.parse::<i64>().unwrap(), h.parse::<i64>().unwrap())).unwrap();
    assert!(w > 1 && h > 1, "{least}");
    refused(&mut session, &agent, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [w - 1, h] }));
    refused(&mut session, &agent, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [w, h - 1] }));
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": [w, h] }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{before}\nlayout {{\n    frame ys size ({w}, {h})\n}}\n"));
    // The frame of the function, without `inside`.
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "size": [900, 700] }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{before}\nlayout {{\n    frame size (900, 700)\n    frame ys size ({w}, {h})\n}}\n"));
    // `size: null` removes an entry ("Remove the fixed size"), the last one the section; a missing `size` is `params.missing` (commands.md, section 2).
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "inside": "ys", "size": null }));
    assert_eq!(text(&memory, "/p/h.lcf"), format!("{before}\nlayout {{\n    frame size (900, 700)\n}}\n"));
    ok(&mut session, "frame.resize", json!({ "file": "h.lcf", "size": null }));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    let error = refused(&mut session, &agent, "frame.resize", json!({ "file": "h.lcf" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.missing", Some("size")));
}

// The function itself (commands.md 6.7, "Functions, signatures and types").

#[test]
fn a_new_function_is_one_step_that_undo_removes() {
    let (mut session, memory) = session();
    let result = ok(&mut session, "function.create", json!({ "path": "tools/check.lcf", "doc": "Checks a channel." }));
    let made = "labcraft 1\n\n/// Checks a channel.\nfn check() -> () {}\n";
    assert_eq!(text(&memory, "/p/tools/check.lcf"), made);
    assert_eq!(result["step"], 1);
    assert_eq!(result["files"], json!([{ "file": "tools/check.lcf", "revision": sha(made) }]));
    assert_eq!(result["names"], json!({ "function": "check" }));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(memory.get("/p/tools/check.lcf"), None);
    let agent = Author::Agent("claude".to_owned());
    assert_eq!(refused(&mut session, &agent, "function.create", json!({ "path": "f.lcf" })).code, "path.exists");
    assert_eq!(refused(&mut session, &agent, "function.create", json!({ "path": "Notes.lct" })).code, "path.invalid");
    assert_eq!(refused(&mut session, &agent, "function.create", json!({ "path": "2nd.lcf" })).code, "name.invalid");
    let batch = json!({ "commands": [{ "id": "function.create", "params": { "path": "h.lcf" } }] });
    assert_eq!(refused(&mut session, &agent, "commands.batch", batch).code, "params.invalid");
    assert_eq!(memory.get("/p/h.lcf"), None);
}

/// The coordinates of the `node NAME at (x, y)` entry of a text.
fn entry(text: &str, name: &str) -> (i64, i64) {
    let rest = text.split(&format!("    node {name} at (")).nth(1).unwrap_or_else(|| panic!("no entry for {name}: {text}"));
    let (x, rest) = rest.split_once(", ").unwrap();
    let y = rest.split_once(')').unwrap().0;
    (x.parse().unwrap(), y.parse().unwrap())
}

/// Three nodes become a function of their own (commands.md 9.8, scenario 9 of acceptance-m1.md): what they read from
/// outside its inputs, what is read outside its output, named as the values; the call where the nodes were, the nodes
/// apart as they were; one step over both files, which undo takes back. The texts are written by hand from 9.8.
#[test]
fn nodes_become_a_function_and_a_call_in_their_place() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(v: f64[V], low: f64[V], high: f64[V]) -> (ok: bool) {\n    above = core.ge(v, low)\n    below = core.le(v, high)\n    in_range = core.and(above, below)\n    ok = in_range\n}\n\nlayout {\n    node above at (40, 80)\n    node below at (40, 160)\n    node in_range at (120, 120)\n}\n";
    memory.put("/p/h.lcf", before);
    let result = ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["above", "below", "in_range"], "name": "in_limits" }));
    assert_eq!(result["names"], json!({ "function": "in_limits", "file": "in_limits.lcf", "node": "in_range" }));
    let caller = "labcraft 1\n\nuse core\n\nfn h(v: f64[V], low: f64[V], high: f64[V]) -> (ok: bool) {\n    in_range = in_limits(v, low, high)\n    ok = in_range\n}\n\nlayout {\n    node in_range at (40, 80)\n}\n";
    assert_eq!(text(&memory, "/p/h.lcf"), caller);
    let made = text(&memory, "/p/in_limits.lcf");
    let (x, y) = entry(&made, "above");
    let expected = format!(
        "labcraft 1\n\nuse core\n\nfn in_limits(v: f64[V], low: f64[V], high: f64[V]) -> (in_range: bool) {{\n    above = core.ge(v, low)\n    below = core.le(v, high)\n    in_range = core.and(above, below)\n}}\n\nlayout {{\n    node above at ({x}, {y})\n    node below at ({x}, {})\n    node in_range at ({}, {})\n}}\n",
        y + 80,
        x + 80,
        y + 40
    );
    assert_eq!(made, expected);
    // The new file first: it is written before the caller.
    assert_eq!(result["files"], json!([{ "file": "in_limits.lcf", "revision": sha(&made) }, { "file": "h.lcf", "revision": sha(caller) }]));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
    assert_eq!(memory.get("/p/in_limits.lcf"), None);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!((text(&memory, "/p/h.lcf"), text(&memory, "/p/in_limits.lcf")), (caller.to_owned(), made));
}

/// One error that enters and one that leaves become the `err` of the new function, the last on each side; the caller
/// still binds its own names (commands.md 9.8, 9.6). A name that is taken or is no name, and a batch, are refused.
#[test]
fn the_error_chain_becomes_err_and_a_taken_name_is_refused() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse time\n\nfn w(err: error = none) -> (err: error) {\n    e1 = time.wait(1 s, err: err)\n    e2 = time.wait(2 s, err: e1)\n    err = time.wait(3 s, err: e2)\n}\n";
    memory.put("/p/w.lcf", before);
    let agent = Author::Agent("claude".to_owned());
    let taken = refused(&mut session, &agent, "function.extract", json!({ "file": "w.lcf", "nodes": ["e1"], "name": "f" }));
    assert_eq!((taken.code, taken.parameter.as_deref()), ("name.taken", Some("name")));
    let library = refused(&mut session, &agent, "function.extract", json!({ "file": "w.lcf", "nodes": ["e1"], "name": "time" }));
    assert_eq!(library.code, "name.taken");
    // A value of the caller: the call would read as that value (as for `function.rename`).
    let value = refused(&mut session, &agent, "function.extract", json!({ "file": "w.lcf", "nodes": ["e1"], "name": "e2" }));
    assert_eq!(value.code, "name.taken");
    let invalid = refused(&mut session, &agent, "function.extract", json!({ "file": "w.lcf", "nodes": ["e1"], "name": "2nd" }));
    assert_eq!(invalid.code, "name.invalid");
    let batch = json!({ "commands": [{ "id": "function.extract", "params": { "file": "w.lcf", "nodes": ["e1"], "name": "g2" } }] });
    assert_eq!(refused(&mut session, &agent, "commands.batch", batch).code, "params.invalid");
    assert_eq!(text(&memory, "/p/w.lcf"), before);
    let result = ok(&mut session, "function.extract", json!({ "file": "w.lcf", "nodes": ["e1", "e2"], "name": "wait_twice" }));
    assert_eq!(result["names"]["node"], "e2");
    // The nodes were placed automatically: the call is fixed where the drawing had them, and so are they in the new
    // function, which the drawing gives (9.8); their places are checked by the test above, on entries written by hand.
    let caller = text(&memory, "/p/w.lcf");
    let (x, y) = entry(&caller, "e2");
    assert_eq!(
        caller,
        format!(
            "labcraft 1\n\nuse time\n\nfn w(err: error = none) -> (err: error) {{\n    e2 = wait_twice(err: err)\n    err = time.wait(3 s, err: e2)\n}}\n\nlayout {{\n    node e2 at ({x}, {y})\n}}\n"
        )
    );
    let made = text(&memory, "/p/wait_twice.lcf");
    let body = "labcraft 1\n\nuse time\n\nfn wait_twice(err: error = none) -> (err: error) {\n    e1 = time.wait(1 s, err: err)\n    err = time.wait(2 s, err: e1)\n}\n";
    assert!(made.starts_with(body), "{made}");
    // The entry of the node that gave `e2` follows its new name.
    let (e1, err) = (entry(&made, "e1"), entry(&made, "err"));
    assert!(err.0 > e1.0, "{made}");
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    // An error that leaves and that the nodes read too is given by a line `err = e2`: renamed, its reader would read the
    // input `err` (R-2).
    let read = "labcraft 1\n\nuse time\n\nfn r(err: error = none) -> (err: error) {\n    e1 = time.wait(1 s, err: err)\n    e2 = time.wait(2 s, err: e1)\n    e3 = time.wait(3 s, err: e2)\n    err = e2\n}\n";
    memory.put("/p/r.lcf", read);
    ok(&mut session, "function.extract", json!({ "file": "r.lcf", "nodes": ["e1", "e2", "e3"], "name": "three" }));
    let caller = text(&memory, "/p/r.lcf");
    assert!(
        caller.starts_with("labcraft 1\n\nuse time\n\nfn r(err: error = none) -> (err: error) {\n    e2 = three(err: err)\n    err = e2\n}\n"),
        "{caller}"
    );
    let made = text(&memory, "/p/three.lcf");
    let body = "labcraft 1\n\nuse time\n\nfn three(err: error = none) -> (err: error) {\n    e1 = time.wait(1 s, err: err)\n    e2 = time.wait(2 s, err: e1)\n    e3 = time.wait(3 s, err: e2)\n    err = e2\n}\n";
    assert!(made.starts_with(body), "{made}");
    // A node that reads the input `err` and binds the output of its name (R-2): the input enters, the output leaves.
    let both = "labcraft 1\n\nuse time\n\nfn m(err: error = none) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n";
    memory.put("/p/m.lcf", both);
    ok(&mut session, "function.extract", json!({ "file": "m.lcf", "nodes": ["err"], "name": "once" }));
    let caller = text(&memory, "/p/m.lcf");
    assert!(caller.starts_with("labcraft 1\n\nuse time\n\nfn m(err: error = none) -> (err: error) {\n    err = once(err: err)\n}\n"), "{caller}");
    let made = text(&memory, "/p/once.lcf");
    assert!(
        made.starts_with("labcraft 1\n\nuse time\n\nfn once(err: error = none) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n"),
        "{made}"
    );
    // A text not in canonical form: the types are those of its canonical form, which the command writes.
    let loose = "labcraft 1\n\nuse core\n\nfn n(x: f64) -> (y: f64) {\n    y = core.add(a, 1.0)\n    a = core.mul(x, 2.0)\n}\n";
    memory.put("/p/n.lcf", loose);
    ok(&mut session, "function.extract", json!({ "file": "n.lcf", "nodes": ["y"], "name": "plus_one" }));
    let caller = text(&memory, "/p/n.lcf");
    assert!(
        caller.starts_with("labcraft 1\n\nuse core\n\nfn n(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = plus_one(a)\n}\n"),
        "{caller}"
    );
    let made = text(&memory, "/p/plus_one.lcf");
    assert!(made.starts_with("labcraft 1\n\nuse core\n\nfn plus_one(a: f64) -> (y: f64) {\n    y = core.add(a, 1.0)\n}\n"), "{made}");
}

/// Commands.md 9.8: a node that reads a panel element is `params.invalid`, since the elements belong to their call (spec 8.2) and the node
/// would reach others in the new function (Q-24). An arm of an `events` hears the button `stop` of this panel (spec 6.5), so the loop that
/// holds that `events` stays, and nothing is written.
#[test]
fn an_events_that_hears_a_panel_element_stays_with_the_function_of_its_panel() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nfn h() -> () {\n    #wait: _ = loop {\n        halt = events {\n            stop => yield true\n            timeout 1 s => yield false\n        }\n        until halt\n    }\n}\n\npanel {\n    control stop: button\n}\n";
    memory.put("/p/h.lcf", before);
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!(report["summary"]["errors"], 0, "{report}");
    let given = session.execute("function.extract", &json!({ "file": "h.lcf", "nodes": ["#wait"], "name": "made" }));
    let made = text(&memory, "/p/made.lcf");
    assert_eq!(given.map_err(|error| (error.code, error.parameter)), Err(("params.invalid", Some("nodes".to_owned()))), "{made}");
    assert_eq!((text(&memory, "/p/h.lcf"), made), (before.to_owned(), String::new()));
}

/// Commands.md 9.8: an input is a value that the nodes read and that is bound outside them. The node `a` reads the `k` of its arm, which
/// hides the `k` outside (spec R-3), so the new function has the inputs `ok` and `x` alone.
#[test]
fn a_value_that_an_arm_hides_is_no_input_of_a_function_made_of_the_match() {
    let (mut session, memory) = session();
    let function = |head: &str, lines: &str| format!("labcraft 1\n\nuse core\n\nfn {head} {{\n{lines}}}\n");
    let of_y = "    y = match ok {\n        true => {\n            k = core.neg(x)\n            a = core.add(k, 1)\n            yield a\n        }\n        false => yield x\n    }\n";
    let caller = |y: &str| function("h(x: f64, ok: bool) -> (y: f64, z: f64)", &format!("    k = core.abs(x)\n{y}    z = core.abs(k)\n"));
    memory.put("/p/h.lcf", caller(of_y));
    let report = ok(&mut session, "library.check", json!({}));
    assert_eq!(report["summary"]["errors"], 0, "{report}");
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["y"], "name": "made" }));
    // The places in `layout` come from the drawing, and say nothing of the inputs.
    let without_layout = |path: &str| text(&memory, path).split("\nlayout {").next().unwrap_or_default().to_owned();
    let after = (caller("    y = made(ok, x)\n"), function("made(ok: bool, x: f64) -> (y: f64)", of_y));
    assert_eq!((without_layout("/p/h.lcf"), without_layout("/p/made.lcf")), after);
}

/// Commands.md 9.8, "The error chain", when the error that leaves has the name `err`, or that of the error that enters. A carry is
/// "another value of the new function" that bears `err`: the errors keep their names. An error that leaves and "the nodes also read" is
/// "given by a line `err = e2`, since a reader of `err` reads the input (R-2)": it takes a name of its own. An input and an output
/// that share a name (R-2) become `err` on each side.
#[test]
fn the_reads_of_err_in_a_function_made_of_nodes_keep_their_value() {
    let program = |uses: &str, head: &str, lines: &str| format!("labcraft 1\n\nuse {uses}\n\nfn {head} {{\n{lines}}}\n");
    let of_carry = "    err = loop carry err = e {\n        next err = time.wait(1 ms, err: e)\n        until true\n    }\n";
    let of_yield =
        "    x, err = array.get([5.5, 0.25], 4, err: e)\n    seen = match ok {\n        true => yield err\n        false => yield none\n    }\n";
    let own_name = "    x, err2 = array.get([5.5, 0.25], 4, err: err)\n    seen = match ok {\n        true => yield err2\n        false => yield none\n    }\n    err = err2\n";
    // The library, the function with its nodes, those extracted, the call in their place, and the new function.
    let rows = [
        ("time", "h(e: error) -> (err: error)", of_carry, json!(["err"]), "    err = made(e)\n", "made(e: error) -> (err: error)", of_carry),
        (
            "array",
            "h(e: error, ok: bool) -> (x: f64, err: error)",
            of_yield,
            json!(["x", "seen"]),
            "    x, err = made(ok, err: e)\n",
            "made(ok: bool, err: error = none) -> (x: f64, err: error)",
            own_name,
        ),
        (
            "time",
            "h(e: error) -> (e: error)",
            "    e = time.wait(1 ms, err: e)\n",
            json!(["e"]),
            "    e = made(err: e)\n",
            "made(err: error = none) -> (err: error)",
            "    err = time.wait(1 ms, err: err)\n",
        ),
    ];
    let mut wrong = Vec::new();
    for (uses, head, lines, nodes, call, made_head, made_lines) in rows {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", program(uses, head, lines));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        let given = session.execute("function.extract", &json!({ "file": "h.lcf", "nodes": nodes, "name": "made" }));
        // The places in `layout` come from the drawing, and say nothing of the names.
        let without_layout = |path: &str| text(&memory, path).split("\nlayout {").next().unwrap_or_default().to_owned();
        let (caller, made) = (without_layout("/p/h.lcf"), without_layout("/p/made.lcf"));
        if (&caller, &made) != (&program(uses, head, call), &program(uses, made_head, made_lines)) {
            wrong.push(format!("{nodes} of {head}: {:?}\n{caller}\n{made}", given.err()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 9.8 and spec R-23: whatever holds an `events` with an arm on an element of the panel or on an element parameter stays,
/// beside an arm on a notifier too, and nothing is written. The notifier that an `events` waits on is an input of the new function, in a
/// function that has a panel too.
#[test]
fn a_function_made_of_an_events_takes_a_notifier_and_no_element() {
    let waits = |arms: &str| {
        format!(
            "    #wait: _ = loop {{\n        halt = events {{\n{arms}            timeout 1 s => yield false\n        }}\n        until halt\n    }}\n"
        )
    };
    let (notifier, element) = ("            quit(q) => yield q\n", "            stop => yield true\n");
    let nested = |lines: &str| {
        let lines: String = lines.lines().map(|line| format!("        {line}\n")).collect();
        format!("    #m: _ = match c {{\n        true => {{\n{lines}        }}\n        false => {{\n        }}\n    }}\n")
    };
    let panel = "\npanel {\n    control stop: button\n}\n";
    let (of_panel, of_caller) = ("c: bool, quit: notifier<bool>", "c: bool, quit: notifier<bool>, stop: element bool");
    let mut wrong = Vec::new();
    for (case, inputs, lines, panel, node, call) in [
        ("an element", of_panel, waits(element), panel, "#wait", None),
        ("a notifier and an element", of_panel, waits(&format!("{notifier}{element}")), panel, "#wait", None),
        ("an element in an arm", of_panel, nested(&waits(element)), panel, "#m", None),
        ("an element parameter", of_caller, waits(element), "", "#wait", None),
        ("a notifier", of_panel, waits(notifier), panel, "#wait", Some("    #made: made(quit)\n")),
        ("a notifier in an arm", of_panel, nested(&waits(notifier)), panel, "#m", Some("    #made: made(c, quit)\n")),
    ] {
        let (mut session, memory) = session();
        let program = |lines: &str| format!("labcraft 1\n\nfn h({inputs}) -> () {{\n{lines}}}\n{panel}");
        let before = program(&lines);
        memory.put("/p/h.lcf", before.as_str());
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{case}: {report}");
        let given = session.execute("function.extract", &json!({ "file": "h.lcf", "nodes": [node], "name": "made" }));
        let refused = given.err().map(|error| (error.code, error.parameter));
        let (caller, made) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"));
        let caller = caller.split("\nlayout {").next().unwrap_or_default().to_owned();
        let expected = match call {
            None => (Some(("params.invalid", Some("nodes".to_owned()))), before, true),
            Some(call) => (None, program(call), false),
        };
        if (&refused, &caller, made.is_empty()) != (&expected.0, &expected.1, expected.2) {
            wrong.push(format!("=== {case}: {refused:?}\n{caller}\n{made}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 9.8 and spec R-3: a value is an input when a node, or what the node holds, reads that value, by an operand, an `after:` or the
/// start of a carry, and not when each of them that reads the name sees a value of the nodes: `k`, of a line, a clause or a carry.
#[test]
fn a_name_that_the_nodes_hide_is_an_input_where_it_is_read_outside_what_hides_it() {
    let arms = |first: &str, second: &str| format!("match ok {{\n        true => {{\n{first}        }}\n        false => yield {second}\n    }}\n");
    let own = "            k = core.neg(x)\n";
    let mut wrong = Vec::new();
    for (case, y, structure, call, made) in [
        ("read in the other arm", "f64", arms("            k = core.neg(1.0)\n            yield k\n", "k"), "ok, k", "ok: bool, k: f64"),
        (
            "a hidden `after:`",
            "f64",
            arms(&format!("{own}            a = core.abs(x, after: k)\n            yield a\n"), "x"),
            "ok, x",
            "ok: bool, x: f64",
        ),
        ("an `after:`", "f64", arms("            a = core.abs(x, after: k)\n            yield a\n", "x"), "ok, x, k", "ok: bool, x: f64, k: f64"),
        ("a clause", "[f64]", "for k in xs {\n        a = core.abs(k)\n        collect a\n    }\n".to_owned(), "xs", "xs: [f64]"),
        ("the start of a carry", "f64", "loop carry k = k {\n        next k = core.neg(k)\n        until true\n    }\n".to_owned(), "k", "k: f64"),
    ] {
        let (mut session, memory) = session();
        let function = |head: &str, lines: &str| format!("labcraft 1\n\nuse core\n\nfn {head} {{\n{lines}}}\n");
        let caller = |given: &str| {
            let lines = format!("    k = core.abs(x)\n    y = {given}    z = core.abs(k)\n");
            function(&format!("h(x: f64, xs: [f64], ok: bool) -> (y: {y}, z: f64)"), &lines)
        };
        memory.put("/p/h.lcf", caller(&structure));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{case}: {report}");
        ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["y"], "name": "made" }));
        // The places in `layout` come from the drawing, and say nothing of the inputs.
        let without_layout = |path: &str| text(&memory, path).split("\nlayout {").next().unwrap_or_default().to_owned();
        let found = (without_layout("/p/h.lcf"), without_layout("/p/made.lcf"));
        let expected = (caller(&format!("made({call})\n")), function(&format!("made({made}) -> (y: {y})"), &format!("    y = {structure}")));
        if found != expected {
            wrong.push(format!("=== {case}\n{}\n{}", found.0, found.1));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 9.8, "The error chain": only what reads the error that enters reads `err`, not what reads a value that has its name in an arm
/// (R-3), and the line `err = e2` comes only when a node reads the error that leaves, not a notifier of a loop that has its name. An `after:`
/// reads an error too, the one that enters or the one that leaves, alone or beside another node. `renamed` lists what took another name.
#[test]
fn the_errors_of_a_function_made_of_nodes_leave_the_values_of_their_names() {
    let in_an_arm = |a: &str, done: &str| {
        format!(
            "    a = time.wait(1 ms, err: {a})\n    {done} = match ok {{\n        true => {{\n            e = time.wait(2 ms)\n            yield e\n        \
             }}\n        false => yield a\n    }}\n"
        )
    };
    let waits = "    #wait: _ = loop {\n        e2 = notifier.new(initial: false)\n        stop = events {\n            e2(q) => yield q\n            timeout 1 s => yield false\n        }\n        until stop\n    }\n";
    let after = "    done = time.wait(1 ms, err: e2)\n";
    let mut wrong = Vec::new();
    for (uses, head, lines, nodes, call, made_head, made_lines, renamed) in [
        (
            "use time",
            "h(e: error, ok: bool) -> (done: error)",
            in_an_arm("e", "done"),
            json!(["a", "done"]),
            "    done = made(ok, err: e)\n".to_owned(),
            "made(ok: bool, err: error = none) -> (err: error)",
            in_an_arm("err", "err"),
            json!([{ "file": "made.lcf", "from": "done", "to": "err" }, { "file": "made.lcf", "from": "e", "to": "err" }]),
        ),
        (
            "use notifier\nuse time",
            "h(e1: error) -> (done: error)",
            format!("    #first: e2 = time.wait(1 ms, err: e1)\n{after}{waits}"),
            json!(["#first", "#wait"]),
            format!("    e2 = made(err: e1)\n{after}"),
            "made(err: error = none) -> (err: error)",
            format!("    #first: err = time.wait(1 ms, err: err)\n{waits}"),
            json!([{ "file": "made.lcf", "from": "e2", "to": "err" }, { "file": "made.lcf", "from": "e1", "to": "err" }]),
        ),
        (
            "use core\nuse time",
            "h(e: error, x: f64) -> (done: error, y: f64)",
            "    done = time.wait(1 ms, err: e)\n    y = core.abs(x, after: e)\n".to_owned(),
            json!(["done", "y"]),
            "    y, done = made(x, err: e)\n".to_owned(),
            "made(x: f64, err: error = none) -> (y: f64, err: error)",
            "    err = time.wait(1 ms, err: err)\n    y = core.abs(x, after: err)\n".to_owned(),
            json!([{ "file": "made.lcf", "from": "done", "to": "err" }, { "file": "made.lcf", "from": "e", "to": "err" }]),
        ),
        (
            "use core\nuse time",
            "h(e: error, x: f64) -> (err: error, y: f64)",
            "    err = time.wait(1 ms, err: e)\n    y = core.abs(x, after: err)\n    z = time.wait(2 ms, err: err)\n".to_owned(),
            json!(["err", "y", "z"]),
            "    y, err = made(x, err: e)\n".to_owned(),
            "made(x: f64, err: error = none) -> (y: f64, err: error)",
            "    err2 = time.wait(1 ms, err: err)\n    y = core.abs(x, after: err2)\n    z = time.wait(2 ms, err: err2)\n    err = err2\n".to_owned(),
            json!([{ "file": "made.lcf", "from": "err", "to": "err2" }, { "file": "made.lcf", "from": "e", "to": "err" }]),
        ),
        (
            "use core\nuse time",
            "h(e: error, x: f64) -> (err: error, y: f64)",
            "    err = time.wait(1 ms, err: e)\n    y = core.abs(x, after: err)\n".to_owned(),
            json!(["err", "y"]),
            "    y, err = made(x, err: e)\n".to_owned(),
            "made(x: f64, err: error = none) -> (y: f64, err: error)",
            "    err2 = time.wait(1 ms, err: err)\n    y = core.abs(x, after: err2)\n    err = err2\n".to_owned(),
            json!([{ "file": "made.lcf", "from": "err", "to": "err2" }, { "file": "made.lcf", "from": "e", "to": "err" }]),
        ),
    ] {
        let (mut session, memory) = session();
        let program = |uses: &str, head: &str, lines: &str| format!("labcraft 1\n\n{uses}\n\nfn {head} {{\n{lines}}}\n");
        memory.put("/p/h.lcf", program(uses, head, &lines));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        let given = ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": nodes, "name": "made" }));
        // The places in `layout` come from the drawing, and say nothing of the names.
        let without_layout = |path: &str| text(&memory, path).split("\nlayout {").next().unwrap_or_default().to_owned();
        let found = (without_layout("/p/h.lcf"), without_layout("/p/made.lcf"));
        // The `use` lines of the caller stay (9.8).
        if found != (program(uses, head, &call), program(uses, made_head, &made_lines)) || given["renamed"] != renamed {
            wrong.push(format!("=== {nodes}: {}\n{}\n{}", given["renamed"], found.0, found.1));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 9.8 and spec 11: the entries of `layout` follow the errors that take another name in the new function, and no others do: in
/// `err = loop carry err = e`, where the errors keep their names, the wire of `e` inside the loop does too. In `e = time.wait(1 ms, err: e)`,
/// `wire e -> e` names the wire from the node to the output, and `wire e -> e.err` the one from the input (R-2).
#[test]
fn the_entries_of_a_function_made_of_nodes_follow_its_errors() {
    let of_carry = "use time\n\nfn h(e: error) -> (err: error) {\n    err = loop carry err = e {\n        #w: next err = time.wait(1 ms, err: e)\n        until true\n    }\n}\n\nlayout {\n    node #w at (24, 40)\n    node err at (40, 80)\n    wire e -> #w via (8, 48)\n    wire e -> err.err via (8, 96)\n}\n";
    let of_yield = "use array\n\nfn h(e: error, ok: bool) -> (x: f64, err: error) {\n    x, err = array.get([5.5, 0.25], 4, err: e)\n    seen = match ok {\n        true => yield err\n        false => yield none\n    }\n}\n\nlayout {\n    node seen at (240, 120)\n    node x at (40, 80)\n    wire e -> x.err via (8, 96)\n    wire err -> seen via (16, 24)\n    wire err -> seen.err via (200, 160)\n}\n";
    let of_one_name = "use time\n\nfn h(e: error) -> (e: error) {\n    e = time.wait(1 ms, err: e)\n}\n\nlayout {\n    node e at (40, 80) view standard\n    wire e -> e via (200, 120)\n    wire e -> e.err via (8, 96)\n}\n";
    let mut wrong = Vec::new();
    for (before, nodes, caller, corner, made, renamed) in [
        (
            of_carry,
            json!(["err"]),
            "    node err at (40, 80)\n",
            "err",
            &["node #w at (24, 40)", "node err at [0, 0]", "wire e -> #w via (8, 48)"][..],
            &[][..],
        ),
        (
            of_yield,
            json!(["x", "seen"]),
            "    node x at (40, 80)\n",
            "x",
            &["node seen at [200, 40]", "node x at [0, 0]", "wire err2 -> seen via (16, 24)", "wire err2 -> seen.err2 via [160, 80]"],
            &[("err", "err2"), ("e", "err")],
        ),
        (
            of_one_name,
            json!(["e"]),
            "    node e at (40, 80)\n",
            "err",
            &["node err at [0, 0] view standard", "wire err -> err via [160, 40]"],
            &[("e", "err")],
        ),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", format!("labcraft 1\n\n{before}"));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        let given = match session.execute("function.extract", &json!({ "file": "h.lcf", "nodes": nodes, "name": "made" })) {
            Ok(given) => given,
            Err(error) => {
                wrong.push(format!("=== {nodes}: {}", error.to_json()));
                continue;
            }
        };
        let layout = |path: &str| text(&memory, path).split_once("\nlayout {\n").map(|(_, layout)| layout.trim_end_matches("}\n").to_owned());
        // The drawing of the new function gives the place of its corner, which `[x, y]` is counted from.
        let made_text = text(&memory, "/p/made.lcf");
        let (x, y) = entry(&made_text, corner);
        let placed = |line: &&str| match line.split_once('[').zip(line.split_once(']')) {
            Some(((start, _), (inner, end))) => {
                let (dx, dy) = inner.split_once('[').and_then(|(_, point)| point.split_once(", ")).unwrap();
                format!("    {start}({}, {}){end}\n", x + dx.parse::<i64>().unwrap(), y + dy.parse::<i64>().unwrap())
            }
            None => format!("    {line}\n"),
        };
        let made: String = made.iter().map(placed).collect();
        let renamed: Vec<Value> = renamed.iter().map(|(from, to)| json!({ "file": "made.lcf", "from": from, "to": to })).collect();
        let found = (layout("/p/h.lcf"), layout("/p/made.lcf"));
        let report = ok(&mut session, "library.check", json!({}));
        let said = report["diagnostics"].as_array().into_iter().flatten();
        let said: Vec<&str> = said.filter_map(|found| found["code"].as_str()).filter(|code| code.starts_with("LC50")).collect();
        if found != (Some(caller.to_owned()), Some(made)) || given["renamed"] != json!(renamed) || !said.is_empty() {
            wrong.push(format!("=== {nodes}: {} {said:?}\n{}\n{made_text}", given["renamed"], text(&memory, "/p/h.lcf")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A function of `v`, with nothing to import, from which a node is extracted.
const ADDS: &str = "labcraft 1\n\nuse core\n\nfn v(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";

/// In the library of `folder` (`""`, the root, or `tools/`), which holds `v.lcf` and `f.lcf`: a node of `v` extracted
/// as `name`, a new function `name` and `f` renamed `name` are each `name.taken`, and nothing is written.
#[track_caller]
fn taken_by_an_import(session: &mut Session, memory: &Memory, folder: &str, name: &str) {
    let user = Author::User;
    let (v, f) = (format!("/p/{folder}v.lcf"), format!("/p/{folder}f.lcf"));
    let before = (text(memory, &v), text(memory, &f));
    let extracted = refused(session, &user, "function.extract", json!({ "file": format!("{folder}v.lcf"), "nodes": ["y"], "name": name }));
    assert_eq!((extracted.code, extracted.parameter.as_deref()), ("name.taken", Some("name")), "{}", extracted.message);
    let created = refused(session, &user, "function.create", json!({ "path": format!("{folder}{name}.lcf") }));
    assert_eq!((created.code, created.parameter.as_deref()), ("name.taken", Some("path")), "{}", created.message);
    let renamed = refused(session, &user, "function.rename", json!({ "file": format!("{folder}f.lcf"), "name": name }));
    assert_eq!((renamed.code, renamed.parameter.as_deref()), ("name.taken", Some("name")), "{}", renamed.message);
    // One message for the three, as R-1 gives one reason.
    assert_eq!((&extracted.message, &created.message), (&renamed.message, &renamed.message));
    assert_eq!(memory.get(format!("/p/{folder}{name}.lcf")), None);
    assert_eq!((text(memory, &v), text(memory, &f)), before);
}

/// A function cannot bear the name of a library that any file of its library imports (R-1, #339): `u.lcf` imports
/// `time`, so no function of the root may be named `time`, whether extracted, created or renamed; nothing is written. The
/// folder `tools` is a library of its own, whose files import nothing: there the name is free.
#[test]
fn a_name_that_another_file_of_the_library_imports_is_taken() {
    let (mut session, memory) = called();
    memory.put("/p/u.lcf", "labcraft 1\n\nuse time\n\nfn u(err: error = none) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n");
    memory.put("/p/v.lcf", ADDS);
    taken_by_an_import(&mut session, &memory, "", "time");
    assert_eq!(text(&memory, "/p/main.lcf"), CALLER);
    ok(&mut session, "function.create", json!({ "path": "tools/time.lcf" }));
    assert_eq!(text(&memory, "/p/tools/time.lcf"), "labcraft 1\n\nfn time() -> () {}\n");
}

/// The same inside a sub-library, whose own file `a.lcf` imports `time` (R-1): the root, whose files import nothing, is
/// another library, where the name is free.
#[test]
fn a_name_that_a_file_of_a_sub_library_imports_is_taken_there_alone() {
    let (mut session, memory) = called();
    memory.put("/p/tools/a.lcf", "labcraft 1\n\nuse time\n\nfn a(err: error = none) -> (err: error) {\n    err = time.wait(1 s, err: err)\n}\n");
    memory.put("/p/tools/v.lcf", ADDS);
    memory.put("/p/tools/f.lcf", CALLED);
    taken_by_an_import(&mut session, &memory, "tools/", "time");
    ok(&mut session, "function.create", json!({ "path": "time.lcf" }));
    assert_eq!(text(&memory, "/p/time.lcf"), "labcraft 1\n\nfn time() -> () {}\n");
}

/// Names are compared normalized (R-20): `use café`, written composed (NFC), takes `café` written decomposed (NFD), an
/// `e` and a combining acute accent, which is the same name.
#[test]
fn a_name_that_a_file_imports_is_taken_whatever_its_normalization() {
    let (mut session, memory) = called();
    memory.put("/p/caf\u{e9}/x.lcf", "labcraft 1\n\nfn x() -> () {}\n");
    memory.put("/p/u.lcf", "labcraft 1\n\nuse caf\u{e9}\n\nfn u() -> () {}\n");
    memory.put("/p/v.lcf", ADDS);
    taken_by_an_import(&mut session, &memory, "", "cafe\u{301}");
}

/// A project of `f` and a caller `main`, which names the input `gain` of `f`.
fn called() -> (Session, Arc<Memory>) {
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", CALLED);
    memory.put("/p/main.lcf", CALLER);
    let config = config(Vec::new());
    let ws: Arc<dyn Workspace> = memory.clone();
    (Session::new(ws, config, false).unwrap_or_else(|error| panic!("{error:?}")), memory)
}

const CALLED: &str = "labcraft 1\n\nfn f(x: f64, gain: f64 = 1) -> (y: f64) {\n    y = x\n}\n";
const CALLER: &str = "labcraft 1\n\nfn main(k: f64) -> (r: f64) {\n    r = f(k, gain: 2)\n}\n";

#[test]
fn an_input_renamed_renames_the_calls_of_the_project_in_one_step() {
    let (mut session, memory) = called();
    let result = ok(&mut session, "signature.rename", json!({ "file": "f.lcf", "terminal": "input gain", "name": "scale" }));
    let function = "labcraft 1\n\nfn f(x: f64, scale: f64 = 1) -> (y: f64) {\n    y = x\n}\n";
    let caller = "labcraft 1\n\nfn main(k: f64) -> (r: f64) {\n    r = f(k, scale: 2)\n}\n";
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/main.lcf")), (function.to_owned(), caller.to_owned()));
    assert_eq!(result["step"], 1);
    assert_eq!(result["files"], json!([{ "file": "f.lcf", "revision": sha(function) }, { "file": "main.lcf", "revision": sha(caller) }]));
    assert_eq!(result["names"], json!({ "terminal": "input scale" }));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/main.lcf")), (CALLED.to_owned(), CALLER.to_owned()), "one undo takes both back");
}

#[test]
fn a_rename_stops_at_a_caller_that_does_not_parse() {
    let (mut session, memory) = called();
    memory.put("/p/broken.lcf", "labcraft 1\n\nfn broken() -> () {\n    r = f(1, gain: \n}\n");
    let error = refused(&mut session, &Author::User, "signature.rename", json!({ "file": "f.lcf", "terminal": "input gain", "name": "scale" }));
    assert_eq!(error.code, "file.unparsed");
    assert!(error.message.contains("broken.lcf"), "{}", error.message);
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/main.lcf")), (CALLED.to_owned(), CALLER.to_owned()));
}

/// A later command of a batch sees the signature that an earlier one changed in another file (commands.md 9.1, "applied
/// in order"; issue #562). The text is worked out by hand: `b` follows `a`, which `y` takes by position, so `wire.connect`
/// writes it by position too (spec 5.2, as `core.add(x)` above).
#[test]
fn a_command_of_a_batch_sees_a_signature_changed_earlier_in_it() {
    let memory = Arc::new(Memory::new());
    let callee = "labcraft 1\n\nfn g(a: f64) -> (r: f64) {\n    r = a\n}\n";
    let caller = "labcraft 1\n\nfn main(x: f64) -> (z: f64) {\n    w = g(x)\n    y = g(x)\n    z = y\n}\n";
    memory.put("/p/g.lcf", callee);
    memory.put("/p/main.lcf", caller);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    // The second wire is judged as the first, `g.lcf` unchanged in between.
    let batch = json!({ "commands": [
        { "id": "signature.add", "params": { "file": "g.lcf", "terminal": "input b", "type": "f64" } },
        { "id": "wire.connect", "params": { "file": "main.lcf", "from": "x", "to": "y.b" } },
        { "id": "wire.connect", "params": { "file": "main.lcf", "from": "x", "to": "w.b" } },
    ] });
    let result = ok(&mut session, "commands.batch", batch);
    assert_eq!(text(&memory, "/p/g.lcf"), "labcraft 1\n\nfn g(a: f64, b: f64) -> (r: f64) {\n    r = a\n}\n");
    assert_eq!(text(&memory, "/p/main.lcf"), "labcraft 1\n\nfn main(x: f64) -> (z: f64) {\n    w = g(x, x)\n    y = g(x, x)\n    z = y\n}\n");
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!((text(&memory, "/p/g.lcf"), text(&memory, "/p/main.lcf")), (callee.to_owned(), caller.to_owned()), "one undo takes both back");
}

/// What the check says of a file to another (issue #562): its `use` and its signature change it; its body and its
/// `layout`, which a `node.move` writes, do not.
#[test]
fn the_interface_of_a_file_is_its_use_and_its_declaration() {
    let limits = Limits::default();
    let start =
        "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = a\n}\n\nlayout {\n    node a at (40, 40)\n}\n";
    let interface = |text: &str| super::interface(text.as_bytes(), &limits);
    for same in [start.replace("(40, 40)", "(56, 40)"), start.replace("core.mul(x, 2.0)", "core.add(x, 1.0)")] {
        assert_eq!(interface(&same), interface(start), "{same}");
    }
    for other in
        [start.replace("x: f64)", "x: f64, k: f64)"), start.replace("use core\n", "use core\nuse math\n"), start.replace("(y: f64)", "(y: f32)")]
    {
        assert_ne!(interface(&other), interface(start), "{other}");
    }
}

/// A file that an earlier command of a batch changed and a later one gave back its text is seen as it is then: `h`
/// gains `c`, `g` gains `b`, `h` loses `c`; the wire to `z.c` names an input that no longer is (issue #562).
#[test]
fn a_file_of_a_batch_changed_back_is_seen_as_it_is_now() {
    let memory = Arc::new(Memory::new());
    let caller = "labcraft 1\n\nfn main(x: f64) -> (r: f64) {\n    y = g(x)\n    z = h(x)\n    r = y\n}\n";
    memory.put("/p/g.lcf", "labcraft 1\n\nfn g(a: f64) -> (r: f64) {\n    r = a\n}\n");
    memory.put("/p/h.lcf", "labcraft 1\n\nfn h(a: f64) -> (r: f64) {\n    r = a\n}\n");
    memory.put("/p/main.lcf", caller);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    let batch = json!({ "commands": [
        { "id": "signature.add", "params": { "file": "h.lcf", "terminal": "input c", "type": "f64" } },
        { "id": "signature.add", "params": { "file": "g.lcf", "terminal": "input b", "type": "f64" } },
        { "id": "signature.remove", "params": { "file": "h.lcf", "terminal": "input c" } },
        { "id": "wire.connect", "params": { "file": "main.lcf", "from": "x", "to": "z.c" } },
    ] });
    let error = refused(&mut session, &Author::User, "commands.batch", batch);
    assert_eq!((error.code, error.index), ("edit.unknown", Some(3)), "{}", error.to_json());
    assert_eq!(text(&memory, "/p/main.lcf"), caller);
}

#[test]
fn a_new_required_input_shows_its_callers_unwired() {
    let (mut session, memory) = called();
    let result = ok(&mut session, "signature.add", json!({ "file": "f.lcf", "terminal": "input offset", "type": "f64" }));
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\nfn f(x: f64, gain: f64 = 1, offset: f64) -> (y: f64) {\n    y = x\n}\n");
    assert_eq!(text(&memory, "/p/main.lcf"), CALLER, "callers are not changed");
    let unwired: Vec<(&str, &str)> = result["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|diagnostic| Some((diagnostic["file"].as_str()?, diagnostic["code"].as_str()?)))
        .collect();
    assert!(unwired.contains(&("main.lcf", "LC2101")), "{result}");
    let error = refused(&mut session, &Author::User, "signature.add", json!({ "file": "f.lcf", "terminal": "x", "type": "f64" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("terminal")));
}

#[test]
fn the_documentation_type_and_default_are_steps() {
    let (mut session, memory) = called();
    ok(&mut session, "function.set_doc", json!({ "file": "f.lcf", "doc": "Scales x." }));
    ok(&mut session, "signature.set_type", json!({ "file": "f.lcf", "terminal": "input x", "type": "f64[V]" }));
    ok(&mut session, "signature.set_type", json!({ "file": "f.lcf", "terminal": "output y", "type": "f64[V]" }));
    ok(&mut session, "signature.set_default", json!({ "file": "f.lcf", "terminal": "input gain", "default": null }));
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\n/// Scales x.\nfn f(x: f64[V], gain: f64) -> (y: f64[V]) {\n    y = x\n}\n");
    ok(&mut session, "signature.remove", json!({ "file": "f.lcf", "terminal": "input gain" }));
    assert_eq!(text(&memory, "/p/f.lcf"), "labcraft 1\n\n/// Scales x.\nfn f(x: f64[V]) -> (y: f64[V]) {\n    y = x\n}\n");
    for _ in 0..5 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/f.lcf"), CALLED);
}

/// Commands.md 6.7 and 6.1: the description is one step, `functions.list` gives it with `docs` alone, the signature never
/// holds it, and undo takes it away.
#[test]
fn a_description_is_a_step_that_functions_list_gives_with_docs() {
    let (mut session, memory) = called();
    let bare = ok(&mut session, "functions.list", json!({ "filter": "f", "library": "" }));
    ok(&mut session, "signature.set_doc", json!({ "file": "f.lcf", "terminal": "input x", "doc": "What to scale.\nIn volts." }));
    ok(&mut session, "signature.set_doc", json!({ "file": "f.lcf", "terminal": "output y", "doc": "Scaled." }));
    assert_eq!(
        text(&memory, "/p/f.lcf"),
        "labcraft 1\n\nfn f(\n    /// What to scale.\n    /// In volts.\n    x: f64,\n    gain: f64 = 1,\n) -> (\n    /// Scaled.\n    y: f64,\n) {\n    y = x\n}\n"
    );
    assert_eq!(text(&memory, "/p/main.lcf"), CALLER, "callers are not changed");
    assert_eq!(ok(&mut session, "functions.list", json!({ "filter": "f", "library": "" })), bare, "nothing more without `docs`");
    let listed = ok(&mut session, "functions.list", json!({ "filter": "f", "library": "", "docs": true }));
    let entry = listed["entries"].as_array().into_iter().flatten().find(|entry| entry["name"] == "f").cloned().unwrap_or_default();
    assert_eq!(entry["signature"], "fn f(x: f64, gain: f64 = 1) -> (y: f64)");
    assert_eq!(
        (&entry["inputs"][0]["doc"], entry["inputs"][1].get("doc"), &entry["outputs"][0]["doc"]),
        (&json!("What to scale.\nIn volts."), None, &json!("Scaled."))
    );
    let error = refused(&mut session, &Author::User, "signature.set_doc", json!({ "file": "f.lcf", "terminal": "x", "doc": "" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("terminal")));
    for _ in 0..2 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/f.lcf"), CALLED);
}

/// Spec 4 and 4.1, commands.md 6.1 and 6.7: the descriptions of an external function are listed, and written in its text
/// only.
#[test]
fn the_descriptions_of_an_external_function_are_read_and_not_written() {
    let (mut session, memory) = called();
    let external = "labcraft 1\n\nextern python(module: \"a\", function: \"g\")\nfn g(\n    /// What to send.\n    x: f64,\n) -> (\n    /// What went wrong.\n    err: error,\n)\n";
    memory.put("/p/g.lcf", external);
    let listed = ok(&mut session, "functions.list", json!({ "filter": "g", "library": "", "docs": true }));
    let entry = listed["entries"].as_array().into_iter().flatten().find(|entry| entry["name"] == "g").cloned().unwrap_or_default();
    assert_eq!((&entry["inputs"][0]["doc"], &entry["outputs"][0]["doc"]), (&json!("What to send."), &json!("What went wrong.")));
    let error = refused(&mut session, &Author::User, "signature.set_doc", json!({ "file": "g.lcf", "terminal": "input x", "doc": "Other." }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("file")));
    assert_eq!(text(&memory, "/p/g.lcf"), external);
}

/// Commands.md 9.8: the new function has no description, though its input has the name of one that has, and the caller keeps
/// its own.
#[test]
fn a_function_extracted_has_no_description() {
    let (mut session, memory) = called();
    let head = "labcraft 1\n\nuse core\n\nfn h(\n    /// What to double.\n    x: f64,\n) -> (\n    /// Twice that.\n    y: f64,\n) {\n";
    memory.put("/p/h.lcf", format!("{head}    y = core.add(x, x)\n}}\n").as_str());
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["y"], "name": "twice" }));
    assert_eq!(text(&memory, "/p/twice.lcf").lines().filter(|line| line.contains("///")).count(), 0);
    assert!(text(&memory, "/p/twice.lcf").contains("fn twice(x: f64) -> (y: f64) {"), "{}", text(&memory, "/p/twice.lcf"));
    assert!(text(&memory, "/p/h.lcf").starts_with(&format!("{head}    y = twice(x)\n")), "{}", text(&memory, "/p/h.lcf"));
}

#[test]
fn a_terminal_moved_writes_its_entry_and_arrange_takes_it_away() {
    // commands.md 6.7, `terminal.move`; spec 11: `output y at 40`. "Remove the fixed position" is `layout.arrange`.
    let (mut session, memory) = called();
    let result = ok(&mut session, "terminal.move", json!({ "file": "f.lcf", "terminal": "output y", "y": 40 }));
    let moved = "labcraft 1\n\nfn f(x: f64, gain: f64 = 1) -> (y: f64) {\n    y = x\n}\n\nlayout {\n    output y at 40\n}\n";
    assert_eq!(text(&memory, "/p/f.lcf"), moved);
    assert_eq!(result["names"], json!({ "terminal": "output y" }));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "layout.arrange", json!({ "file": "f.lcf", "terminals": ["output y"] }));
    assert_eq!(text(&memory, "/p/f.lcf"), CALLED);
    let error = refused(&mut session, &Author::User, "terminal.move", json!({ "file": "f.lcf", "terminal": "input y", "y": 40 }));
    assert_eq!((error.code, error.parameter.as_deref()), ("edit.unknown", Some("terminal")));
    let error = refused(&mut session, &Author::User, "terminal.move", json!({ "file": "f.lcf", "terminal": "output y", "y": 4.5 }));
    assert_eq!(error.code, "params.invalid");
}

#[test]
fn a_function_renamed_moves_its_file_and_renames_its_callers_in_one_step() {
    // commands.md 6.7, `function.rename`: the file of the function is named after it (R-22), and `main` calls it.
    let (mut session, memory) = called();
    let result = ok(&mut session, "function.rename", json!({ "file": "f.lcf", "name": "scale" }));
    let function = "labcraft 1\n\nfn scale(x: f64, gain: f64 = 1) -> (y: f64) {\n    y = x\n}\n";
    let caller = "labcraft 1\n\nfn main(k: f64) -> (r: f64) {\n    r = scale(k, gain: 2)\n}\n";
    assert!(memory.get("/p/f.lcf").is_none(), "the old file goes");
    assert_eq!((text(&memory, "/p/scale.lcf"), text(&memory, "/p/main.lcf")), (function.to_owned(), caller.to_owned()));
    assert_eq!(result["names"], json!({ "function": "scale", "file": "scale.lcf" }));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "history.undo", json!({}));
    assert!(memory.get("/p/scale.lcf").is_none());
    assert_eq!((text(&memory, "/p/f.lcf"), text(&memory, "/p/main.lcf")), (CALLED.to_owned(), CALLER.to_owned()), "one undo takes all back");
    // A name whose file exists, a name of no function, and a type file.
    let error = refused(&mut session, &Author::User, "function.rename", json!({ "file": "f.lcf", "name": "main" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("path.exists", Some("name")));
    let error = refused(&mut session, &Author::User, "function.rename", json!({ "file": "f.lcf", "name": "two words" }));
    assert_eq!(error.code, "name.invalid");
    let error = refused(
        &mut session,
        &Author::User,
        "commands.batch",
        json!({ "commands": [{ "id": "function.rename", "params": { "file": "f.lcf", "name": "g" } }] }),
    );
    assert_eq!(error.code, "params.invalid");
}

#[test]
fn a_function_alone_in_an_array_is_renamed_but_not_a_unit_or_a_value_of_its_name() {
    // commands.md 6.7, `function.rename`; R-5: `[V]` is an array of one function, a unit or an array of one value. The lines are in the order of spec 5.2 (`v`, `y`).
    let (mut session, memory) = called();
    memory.put("/p/V.lcf", "labcraft 1\n\nfn V(x: f64) -> (y: f64) {\n    y = x\n}\n");
    memory.put("/p/first.lcf", "labcraft 1\n\nfn first(all: [fn(f64) -> (f64)], x: f64) -> (y: f64) {\n    y = x\n}\n");
    let user = "labcraft 1\n\nuse core\n\nfn user(x: f64) -> (y: f64, v: f64[V]) {\n    v = core.with_unit(x, [V])\n    y = first([V], x)\n}\n";
    memory.put("/p/user.lcf", user);
    let held = "labcraft 1\n\nfn held(V: f64) -> (y: [f64]) {\n    y = [V]\n}\n";
    memory.put("/p/held.lcf", held);
    let result = ok(&mut session, "function.rename", json!({ "file": "V.lcf", "name": "g" }));
    assert_eq!(text(&memory, "/p/user.lcf"), user.replace("first([V], x)", "first([g], x)"));
    assert_eq!(text(&memory, "/p/held.lcf"), held, "`V` is a value there");
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/user.lcf"), user, "one undo takes all back");
}

#[test]
fn a_type_made_then_renamed_renames_its_uses() {
    // commands.md 6.7, `type.create` and `type.rename`; spec 3.2.
    let (mut session, memory) = called();
    let result =
        ok(&mut session, "type.create", json!({ "path": "Reading.lct", "definition": "struct { value: f64, ok: bool }", "doc": "A reading." }));
    assert_eq!(text(&memory, "/p/Reading.lct"), "labcraft 1\n\n/// A reading.\ntype Reading = struct { value: f64, ok: bool }\n");
    assert_eq!(result["names"], json!({ "type": "Reading" }));
    let error = refused(&mut session, &Author::User, "type.create", json!({ "path": "Reading.lct", "definition": "bool" }));
    assert_eq!(error.code, "path.exists");
    let error = refused(&mut session, &Author::User, "type.create", json!({ "path": "Other.lct", "definition": "struct {" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("definition")));
    let error = refused(&mut session, &Author::User, "type.create", json!({ "path": "Other.lcf", "definition": "bool" }));
    assert_eq!(error.code, "path.invalid");
    memory.put("/p/user.lcf", "labcraft 1\n\nfn user(r: Reading) -> (v: f64) {\n    v = r.value\n}\n");
    let result = ok(&mut session, "type.rename", json!({ "file": "Reading.lct", "name": "Sample" }));
    assert_eq!(text(&memory, "/p/Sample.lct"), "labcraft 1\n\n/// A reading.\ntype Sample = struct { value: f64, ok: bool }\n");
    assert_eq!(text(&memory, "/p/user.lcf"), "labcraft 1\n\nfn user(r: Sample) -> (v: f64) {\n    v = r.value\n}\n");
    assert!(memory.get("/p/Reading.lct").is_none());
    assert_eq!(result["names"], json!({ "type": "Sample", "file": "Sample.lct" }));
    assert_eq!(result["summary"]["errors"], 0, "{result}");
}

#[test]
fn a_type_renamed_in_a_panel_default_is_undone_back_to_its_bytes() {
    // commands.md 6.7, `type.rename`: the default of a panel element is a use of the type, and undo gives it back.
    let (mut session, memory) = called();
    memory.put("/p/Verdict.lct", "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n");
    let panel = "labcraft 1\n\nfn show() -> () {}\n\npanel {\n    control wanted: dropdown(default: Verdict.Pass)\n}\n";
    memory.put("/p/panel.lcf", panel);
    ok(&mut session, "type.rename", json!({ "file": "Verdict.lct", "name": "Outcome" }));
    assert_eq!(text(&memory, "/p/panel.lcf"), panel.replace("Verdict", "Outcome"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/panel.lcf"), panel, "undo gives back every byte");
    assert_eq!(text(&memory, "/p/Verdict.lct"), "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n");
}

#[test]
fn the_tab_of_a_function_renamed_follows_its_name_through_undo_and_redo() {
    // Decision of the owner, 2026-11-19: the tab follows the rename, its undo and its redo.
    let (mut session, _) = called();
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_function", json!({ "function": "f" }));
    let shown = |session: &Session| session.view.published().main.function.clone();
    ok(&mut session, "function.rename", json!({ "file": "f.lcf", "name": "scale" }));
    session.view.settle();
    assert_eq!(shown(&session).as_deref(), Some("scale"));
    ok(&mut session, "history.undo", json!({}));
    session.view.settle();
    assert_eq!(shown(&session).as_deref(), Some("f"));
    ok(&mut session, "history.redo", json!({}));
    session.view.settle();
    assert_eq!(shown(&session).as_deref(), Some("scale"));
}

/// The tab of a type renamed follows its file, through undo and redo, as that of a function does (#360).
#[test]
fn the_tab_of_a_type_renamed_follows_its_file_through_undo_and_redo() {
    let (mut session, memory) = called();
    memory.put("/p/Reading.lct", "labcraft 1\n\ntype Reading = f64\n");
    ok(&mut session, "view.open", json!({ "folder": "." }));
    ok(&mut session, "view.show_file", json!({ "file": "Reading.lct" }));
    let shown = |session: &Session| {
        let view = session.view.published();
        (view.main.type_file.clone(), view.opened.iter().filter_map(|tab| tab.type_file().map(str::to_owned)).collect::<Vec<_>>())
    };
    let at = |file: &str| (Some(file.to_owned()), vec![file.to_owned()]);
    ok(&mut session, "type.rename", json!({ "file": "Reading.lct", "name": "Sample" }));
    session.view.settle();
    assert_eq!(shown(&session), at("Sample.lct"));
    ok(&mut session, "history.undo", json!({}));
    session.view.settle();
    assert_eq!(shown(&session), at("Reading.lct"));
    ok(&mut session, "history.redo", json!({}));
    session.view.settle();
    assert_eq!(shown(&session), at("Sample.lct"));
}

/// `bytes`, a primitive added after M0, gives way to a folder `bytes` of the project (`docs/cli.md`, section 3, rule 1):
/// `node.add` takes the function of the folder, and refuses one the folder does not have, as for any library; with no such
/// folder, it adds the primitive. `functions.list` lists only what a call would find.
#[test]
fn a_folder_bytes_replaces_the_primitive_for_node_add_and_functions_list() {
    let (mut session, memory) = session();
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "bytes.from_u16" }));
    assert!(text(&memory, "/p/f.lcf").contains("    data, _ = bytes.from_u16()\n"), "{}", text(&memory, "/p/f.lcf"));
    memory.put("/p/f.lcf", START);
    memory.put("/p/bytes/len.lcf", "labcraft 1\n\nfn len() -> (n: i32) {\n    n = 2\n}\n");
    let refused = session.execute("node.add", &json!({ "file": "f.lcf", "call": "bytes.from_u16" })).unwrap_err();
    assert_eq!(refused.code, "edit.unknown");
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "bytes.len" }));
    assert!(text(&memory, "/p/f.lcf").contains("    n = bytes.len()\n"), "{}", text(&memory, "/p/f.lcf"));
    let listed = ok(&mut session, "functions.list", json!({ "filter": "bytes.len" }));
    let signatures: Vec<&str> = listed["entries"].as_array().unwrap().iter().filter_map(|entry| entry["signature"].as_str()).collect();
    assert_eq!(signatures, ["fn bytes.len() -> (n: i32)"]);
}

/// The same for a library `bytes` of a `--lib-path`, which replaces the primitive once a file uses it (rule 3 before rule
/// 4); and a file that already uses the primitive keeps it.
#[test]
fn a_library_bytes_of_a_lib_path_replaces_the_primitive_too() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", "labcraft 1\n\nuse bytes\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n");
    memory.put("/p/g.lcf", START.replace("fn f(", "fn g(").as_str());
    memory.put("/lib/bytes/len.lcf", "labcraft 1\n\nfn len() -> (n: i32) {\n    n = 2\n}\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws.clone(), config(vec![PathBuf::from("/lib")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    for file in ["f.lcf", "g.lcf"] {
        let refused = session.execute("node.add", &json!({ "file": file, "call": "bytes.from_u16" })).unwrap_err();
        assert_eq!(refused.code, "edit.unknown", "{file}");
    }
    let listed = ok(&mut session, "functions.list", json!({ "filter": "bytes.len" }));
    let signatures: Vec<&str> = listed["entries"].as_array().unwrap().iter().filter_map(|entry| entry["signature"].as_str()).collect();
    // The primitive is not listed; nor is the library of the `--lib-path`, as for any of them (commands.md 6.1 lists the
    // primitives, the shipped libraries and the project).
    assert_eq!(signatures, [] as [&str; 0]);
    // Without the `--lib-path`, `use bytes` is the primitive.
    let mut session = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "node.add", json!({ "file": "f.lcf", "call": "bytes.from_u16" }));
    assert!(text(&memory, "/p/f.lcf").contains("    data, _ = bytes.from_u16()\n"), "{}", text(&memory, "/p/f.lcf"));
}

#[test]
fn an_outline_is_written_and_null_removes_it() {
    // commands.md, `block.set_outline`: the items in canonical form; `null` removes the section.
    let (mut session, memory) = session();
    ok(&mut session, "block.set_outline", json!({ "file": "f.lcf", "outline": "template d" }));
    assert_eq!(text(&memory, "/p/f.lcf"), format!("{START}\noutline {{\n    template d\n}}\n"));
    ok(&mut session, "block.set_outline", json!({ "file": "f.lcf", "outline": null }));
    assert_eq!(text(&memory, "/p/f.lcf"), START);
    // Items that close the section and open another one are refused.
    let agent = Author::Agent("test".to_owned());
    let error = refused(
        &mut session,
        &agent,
        "block.set_outline",
        json!({ "file": "f.lcf", "outline": "template d\n}\n\nicon 32 {\n    line (2, 2) (30, 30)" }),
    );
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("outline")));
    assert_eq!(text(&memory, "/p/f.lcf"), START);
}

// `library.set_mask` (commands.md 6.7, spec 11.3). The texts expected are written by hand from them.

#[test]
fn set_mask_makes_the_manifest_with_the_table_alone() {
    let (mut session, memory) = session();
    assert_eq!(memory.get("/p/labcraft.toml"), None);
    let result = ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "DMM", "color": "#2F6F9F" }));
    let manifest = "[mask]\nband = \"DMM\"\ncolor = \"#2F6F9F\"\n";
    assert_eq!(text(&memory, "/p/labcraft.toml"), manifest);
    assert_eq!(result["step"], 1);
    assert_eq!(result["files"], json!([{ "file": "labcraft.toml", "revision": sha(manifest) }]));
    // In a sub-folder, the manifest is that folder's.
    memory.put("/p/sub/h.lcf", START);
    ok(&mut session, "library.set_mask", json!({ "folder": "sub", "band_place": "above" }));
    assert_eq!(text(&memory, "/p/sub/labcraft.toml"), "[mask]\nband_place = \"above\"\n");
}

#[test]
fn set_mask_writes_a_field_into_an_existing_manifest_and_keeps_the_rest() {
    let (mut session, memory) = session();
    memory.put("/p/labcraft.toml", "# the driver\nname = \"p\"\n\n[mask]\nband = \"D\" # short\n");
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "DMM", "stroke": "#1e4f73" }));
    // The field written again keeps its place and its comment, the new one goes at the end; the case of a colour is kept.
    assert_eq!(text(&memory, "/p/labcraft.toml"), "# the driver\nname = \"p\"\n\n[mask]\nband = \"DMM\" # short\nstroke = \"#1e4f73\"\n");
}

#[test]
fn set_mask_writes_an_outline_as_a_literal_multi_line_string() {
    let (mut session, memory) = session();
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "outline": "template d" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "[mask]\noutline = '''\ntemplate d\n'''\n");
}

#[test]
fn set_mask_removes_a_field_with_null_and_the_table_when_it_is_empty() {
    let (mut session, memory) = session();
    memory.put("/p/labcraft.toml", "name = \"p\"\n\n[mask]\nband = \"D\"\ncolor = \"#2F6F9F\"\n");
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": null }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "name = \"p\"\n\n[mask]\ncolor = \"#2F6F9F\"\n");
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "color": null }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "name = \"p\"\n");
}

/// commands.md 6.7: a manifest with nothing left in it goes; one that the command made goes with its last field.
#[test]
fn set_mask_removes_a_manifest_left_empty() {
    let (mut session, memory) = session();
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "A" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "[mask]\nband = \"A\"\n");
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": null }));
    assert_eq!(memory.get("/p/labcraft.toml"), None);
}

/// commands.md 6.7: the rest of the manifest is kept as written, its byte order mark too; a `band` with a control
/// character is refused (spec 11.3).
#[test]
fn set_mask_keeps_a_byte_order_mark_and_refuses_a_control_character_in_band() {
    let (mut session, memory) = session();
    memory.put("/p/labcraft.toml", "\u{feff}name = \"p\"\n");
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "A" }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "\u{feff}name = \"p\"\n\n[mask]\nband = \"A\"\n");
    for band in ["a\u{7}", "a\u{85}b", "a\u{2028}b"] {
        let error = refused(&mut session, &Author::User, "library.set_mask", json!({ "folder": ".", "band": band }));
        assert_eq!(error.code, "params.invalid", "{band:?}");
    }
}

/// commands.md 6.7: `library.set_mask` writes a manifest, and does not go in a batch.
#[test]
fn set_mask_does_not_go_in_a_batch() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [{ "id": "library.set_mask", "params": { "folder": ".", "band": "A" } }] });
    assert_eq!(refused(&mut session, &Author::User, "commands.batch", batch).code, "params.invalid");
    assert_eq!(memory.get("/p/labcraft.toml"), None);
}

/// A control character other than a tab cannot be in a literal TOML string (TOML 1.0, "Literal strings"): refused as
/// a value, not as a manifest that cannot be written.
#[test]
fn set_mask_refuses_an_outline_that_a_literal_string_cannot_hold() {
    let (mut session, _) = session();
    let params = json!({ "folder": ".", "outline": "template d // \u{7}" });
    assert_eq!(refused(&mut session, &Author::User, "library.set_mask", params).code, "params.invalid");
}

#[test]
fn set_mask_refuses_what_the_mask_refuses() {
    let (mut session, memory) = session();
    let long = "x".repeat(65);
    let cases = [
        json!({ "folder": ".", "color": "#12345" }),
        json!({ "folder": ".", "fill": "red" }),
        json!({ "folder": ".", "stroke": 5 }),
        json!({ "folder": ".", "band_place": "left" }),
        json!({ "folder": ".", "band": "" }),
        json!({ "folder": ".", "band": long }),
        json!({ "folder": ".", "band": "a\nb" }),
        // What `block.set_outline` refuses: two templates, a `round` outside 1 to 16, text that does not read.
        json!({ "folder": ".", "outline": "template d\ntemplate block" }),
        json!({ "folder": ".", "outline": "path (0, 0) (w, 0) round 17 (w, h)" }),
        json!({ "folder": ".", "outline": "nonsense here" }),
    ];
    for params in cases {
        let error = refused(&mut session, &Author::User, "library.set_mask", params.clone());
        assert_eq!(error.code, "params.invalid", "{params}: {}", error.message);
        assert_eq!(memory.get("/p/labcraft.toml"), None, "nothing written for {params}");
    }
    // The same outline is refused by `block.set_outline` too.
    let error = refused(&mut session, &Author::User, "block.set_outline", json!({ "file": "f.lcf", "outline": "template d\ntemplate block" }));
    assert_eq!(error.code, "params.invalid");
}

#[test]
fn set_mask_honours_an_expected_revision_naming_the_manifest() {
    let (mut session, memory) = session();
    let manifest = "name = \"p\"\n";
    memory.put("/p/labcraft.toml", manifest);
    let error = refused(
        &mut session,
        &Author::User,
        "library.set_mask",
        json!({ "folder": ".", "band": "A", "expected_revision": { "labcraft.toml": sha("old") } }),
    );
    assert_eq!(error.code, "file.stale");
    assert!(error.message.contains(&sha(manifest)), "{}", error.message);
    assert_eq!(text(&memory, "/p/labcraft.toml"), manifest);
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "A", "expected_revision": { "labcraft.toml": sha(manifest) } }));
    assert_eq!(text(&memory, "/p/labcraft.toml"), "name = \"p\"\n\n[mask]\nband = \"A\"\n");
}

#[test]
fn set_mask_needs_a_folder_that_exists_and_inside_the_project() {
    let (mut session, _) = session();
    let missing = refused(&mut session, &Author::User, "library.set_mask", json!({ "folder": "nowhere", "band": "A" }));
    assert_eq!((missing.code, missing.parameter.as_deref()), ("path.not_found", Some("folder")));
    let outside = refused(&mut session, &Author::User, "library.set_mask", json!({ "folder": "../q", "band": "A" }));
    assert_eq!(outside.code, "path.outside_project");
}

#[test]
fn undo_of_set_mask_restores_the_manifest_and_redo_writes_it_again() {
    let (mut session, memory) = session();
    let before = "name = \"p\"\n";
    memory.put("/p/labcraft.toml", before);
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "A" }));
    let after = text(&memory, "/p/labcraft.toml");
    assert_eq!(after, "name = \"p\"\n\n[mask]\nband = \"A\"\n");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/labcraft.toml"), before);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/labcraft.toml"), after);
    // Made from nothing, undo removes the manifest again.
    let (mut session, memory) = self::session();
    ok(&mut session, "library.set_mask", json!({ "folder": ".", "band": "A" }));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(memory.get("/p/labcraft.toml"), None);
}

#[test]
fn another_command_still_refuses_the_manifest_as_a_file() {
    let (mut session, memory) = session();
    memory.put("/p/labcraft.toml", "name = \"p\"\n");
    let error = refused(&mut session, &Author::User, "node.add", json!({ "file": "labcraft.toml", "call": "core.add" }));
    assert_eq!(error.code, "path.outside_project");
    // Nor can `expected_revision` of another command name it.
    let error = refused(
        &mut session,
        &Author::User,
        "node.add",
        json!({ "file": "f.lcf", "call": "core.add", "expected_revision": { "labcraft.toml": sha("name = \"p\"\n") } }),
    );
    assert_eq!(error.code, "path.outside_project");
    assert_eq!(text(&memory, "/p/labcraft.toml"), "name = \"p\"\n");
}

const NAMED: &str = "labcraft 1

use core

fn f(a: f64, b: f64) -> (out: f64) {
    v = core.add(a, b)
    out = core.neg(v)
}

layout {
    node v at (40, 80)
    wire v -> out via (120, 80)
}
";

/// `NAMED` with `v` renamed in the body only, as an agent writes it (it never writes `layout`).
fn renamed_in_the_body() -> String {
    NAMED.replace("    v = core.add", "    voltage = core.add").replace("core.neg(v)", "core.neg(voltage)")
}

/// By hand from spec 11: the old name replaced by the new one in the entries of `layout`, nothing else changed.
const FOLLOWED: &str = "labcraft 1

use core

fn f(a: f64, b: f64) -> (out: f64) {
    voltage = core.add(a, b)
    out = core.neg(voltage)
}

layout {
    node voltage at (40, 80)
    wire voltage -> out via (120, 80)
}
";

/// Scenario 7, point 4: a rename made outside keeps the place of the node, in the step of the external write.
#[test]
fn a_rename_written_outside_keeps_the_entries_of_its_node_in_the_same_step() {
    let (mut session, memory) = session();
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": NAMED, "check": false }));
    memory.put("/p/f.lcf", renamed_in_the_body());
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), FOLLOWED, "the session wrote the entries again");
    assert_eq!((listed["steps"][0]["author"].clone(), listed["steps"][0]["step"].clone()), (json!("external"), json!(2)), "{listed}");
    session.files_changed();
    let listed = ok(&mut session, "history.list", json!({}));
    assert_eq!(listed["steps"].as_array().map(Vec::len), Some(2), "its own write is no second step: {listed}");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), NAMED, "undo gives back both the text and the layout");
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), FOLLOWED);
}

/// `file.write` and `text.save` write the entries of the rename too, `text.save` giving the revision of what it wrote; on
/// the command line, with no history, `file.write` still does.
#[test]
fn a_rename_written_by_a_command_keeps_the_entries_of_its_node() {
    let (mut session, memory) = session();
    session.with_window();
    let agent = Author::Agent("claude".to_owned());
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": NAMED, "check": false }));
    let written = session.execute_as(&agent, "file.write", &json!({ "path": "f.lcf", "text": renamed_in_the_body(), "check": false }));
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(text(&memory, "/p/f.lcf"), FOLLOWED);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), NAMED);
    let saved = ok(&mut session, "text.save", json!({ "path": "f.lcf", "text": renamed_in_the_body() }));
    assert_eq!((saved["written"].clone(), saved["revision"].clone()), (json!(true), json!(sha(FOLLOWED))));
    assert_eq!(text(&memory, "/p/f.lcf"), FOLLOWED);
    let (mut session, memory) = self::session();
    session.for_command_line();
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": NAMED, "check": false }));
    ok(&mut session, "file.write", json!({ "path": "f.lcf", "text": renamed_in_the_body(), "check": false }));
    assert_eq!(text(&memory, "/p/f.lcf"), FOLLOWED);
}

/// `count` of `input.add_value` (commands.md): 1 when absent, a whole number from 1 to 256; another is `params.invalid`,
/// and writes nothing.
#[test]
fn add_value_takes_a_count_from_1_to_256() {
    let (mut session, memory) = session();
    let array = "labcraft 1

fn f(x: f64) -> (y: [f64]) {
    k = [x]
    y = k
}
";
    memory.put("/p/f.lcf", array);
    for count in [json!(0), json!(257), json!(2.5), json!("2"), json!(-1)] {
        let error = refused(&mut session, &Author::User, "input.add_value", json!({ "file": "f.lcf", "to": "k", "count": count }));
        assert_eq!(error.code, "params.invalid", "{count}");
    }
    assert_eq!(text(&memory, "/p/f.lcf"), array);
    ok(&mut session, "input.add_value", json!({ "file": "f.lcf", "to": "k" }));
    assert_eq!(text(&memory, "/p/f.lcf"), array.replace("[x]", "[x, ?]"));
    ok(&mut session, "input.add_value", json!({ "file": "f.lcf", "to": "k", "count": 256 }));
    assert_eq!(text(&memory, "/p/f.lcf").matches('?').count(), 257);
}

/// `constant.set` and `structure.add_yield` through the session (commands.md 6.7, #380): one step each, `names.output`
/// for the yield, and undo gives the text back. Written by hand from those rows, spec 5.1 and 6.1, and N-14 (`x2`).
#[test]
fn a_named_constant_is_set_and_a_yield_added_in_one_step_each() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nfn k(ok: bool, x: f64) -> () {\n    limit = 240 V\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    memory.put("/p/k.lcf", before);
    let set = ok(&mut session, "constant.set", json!({ "file": "k.lcf", "constant": "limit", "value": "250 V" }));
    assert_eq!(set["step"], 1);
    let set_text = "labcraft 1\n\nfn k(ok: bool, x: f64) -> () {\n    limit = 250 V\n    #m: _ = match ok {\n        true => {\n        }\n        false => {\n        }\n    }\n}\n";
    assert_eq!(text(&memory, "/p/k.lcf"), set_text);
    let added = ok(&mut session, "structure.add_yield", json!({ "file": "k.lcf", "structure": "#m", "arm": "true", "value": "x" }));
    assert_eq!(added["names"]["output"], "x2");
    assert_eq!(
        text(&memory, "/p/k.lcf"),
        "labcraft 1\n\nfn k(ok: bool, x: f64) -> () {\n    limit = 250 V\n    #m: x2 = match ok {\n        true => yield x\n        false => yield ?\n    }\n}\n"
    );
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/k.lcf"), set_text);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/k.lcf"), before);
    let author = Author::User;
    let error = refused(&mut session, &author, "constant.set", json!({ "file": "k.lcf", "constant": "limit", "value": "?" }));
    assert_eq!(error.code, "params.invalid");
    let error = refused(&mut session, &author, "structure.add_yield", json!({ "file": "k.lcf", "structure": "limit", "arm": "_", "value": "x" }));
    assert_eq!(error.code, "params.invalid");
}

/// #474, scenario 1 of the 0.5.0 acceptance: a variant of a library that the file does not import, given to an input,
/// brings its `use` line in the same step (commands.md 9.2, "A library that a command imports"), so `check` has no error,
/// and one undo takes both away. Written by hand from commands.md 6.7 and 9.2 and spec 4 (`lib.Type.Variant`).
#[test]
fn a_constant_of_a_library_not_imported_brings_its_use_and_one_undo_takes_both() {
    let (mut session, memory) = session();
    memory.put("/p/serial/StopBits.lct", "labcraft 1\n\ntype StopBits = enum { One, Two }\n");
    memory.put(
        "/p/visa/set_serial.lcf",
        "labcraft 1\n\nuse serial\n\nfn set_serial(stop_bits: serial.StopBits) -> (done: bool) {\n    done = true\n}\n",
    );
    let before = "labcraft 1\n\nuse visa\n\nfn s() -> (done: bool) {\n    done = visa.set_serial()\n}\n";
    memory.put("/p/s.lcf", before);
    let set = ok(&mut session, "input.set_constant", json!({ "file": "s.lcf", "to": "done.stop_bits", "value": "serial.StopBits.Two" }));
    assert_eq!(
        text(&memory, "/p/s.lcf"),
        "labcraft 1\n\nuse serial\nuse visa\n\nfn s() -> (done: bool) {\n    done = visa.set_serial(serial.StopBits.Two)\n}\n"
    );
    assert_eq!(set["summary"]["errors"], 0, "{set}");
    assert_eq!(set["renamed"], json!([]));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/s.lcf"), before);
    assert_eq!(session.execute("history.undo", &json!({})).map_err(|error| error.code), Err("history.empty"));
}

/// #474, rule B (decision of the owner, 2026-12-03): a library of a lib path that no file uses yet is known too, so its
/// constant brings its `use`; a path whose first name names no library known is written as it is. By hand, from
/// commands.md 9.2 and 6.7 (`constant.add`, its name `constant`, numbered when taken: N-14).
#[test]
fn a_constant_of_a_library_of_a_lib_path_brings_its_use_and_an_unknown_one_none() {
    let memory = Arc::new(Memory::new());
    let before = "labcraft 1\n\nfn s(x: f64) -> (y: f64) {\n    y = x\n}\n";
    memory.put("/p/s.lcf", before);
    memory.put("/lib/serial/StopBits.lct", "labcraft 1\n\ntype StopBits = enum { One, Two }\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/lib")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "constant.add", json!({ "file": "s.lcf", "value": "q.T.V" }));
    assert_eq!(text(&memory, "/p/s.lcf"), "labcraft 1\n\nfn s(x: f64) -> (y: f64) {\n    constant = q.T.V\n    y = x\n}\n");
    let added = ok(&mut session, "constant.add", json!({ "file": "s.lcf", "value": "serial.StopBits.Two" }));
    assert_eq!(
        text(&memory, "/p/s.lcf"),
        "labcraft 1\n\nuse serial\n\nfn s(x: f64) -> (y: f64) {\n    constant = q.T.V\n    constant2 = serial.StopBits.Two\n    y = x\n}\n"
    );
    assert_eq!(added["names"]["node"], "constant2");
}

/// #474: the library of a constant is the longest prefix of its path that names one, a sub-library that no file uses
/// yet included: `a.b.T.V` with `a.b` under a lib path gives `use a.b`, not `use a` (commands.md 9.2, spec 4: `use a.b`
/// imports the sub-library `b` of `a`). By hand, from those and `constant.add` (6.7).
#[test]
fn a_constant_of_a_sub_library_of_a_lib_path_brings_the_use_of_the_sub_library() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/s.lcf", "labcraft 1\n\nfn s(x: f64) -> (y: f64) {\n    y = x\n}\n");
    memory.put("/lib/a/b/T.lct", "labcraft 1\n\ntype T = enum { V, W }\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/lib")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    let added = ok(&mut session, "constant.add", json!({ "file": "s.lcf", "value": "a.b.T.V" }));
    assert_eq!(text(&memory, "/p/s.lcf"), "labcraft 1\n\nuse a.b\n\nfn s(x: f64) -> (y: f64) {\n    constant = a.b.T.V\n    y = x\n}\n");
    assert_eq!(added["summary"]["errors"], 0, "{added}");
}

/// The codes of the errors that `check` gives on the whole project.
#[track_caller]
fn error_codes(session: &mut Session) -> Vec<String> {
    let report = ok(session, "library.check", json!({}));
    let errors = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["severity"] == "error");
    errors.map(|found| found["code"].as_str().unwrap_or_default().to_owned()).collect()
}

/// `type.create` gives a file that names a type of another library its `use` line, which spec 4 ("Scope") asks for, as
/// `type.set_alias` does for the same type (commands.md 6.7). By hand, from those and spec 5.2: the `use` line comes before
/// the documentation, and a type of the library of the file is named alone, with no `use`.
#[test]
fn a_new_type_that_names_a_library_brings_its_use() {
    let project = [("driver/Mode.lct", "labcraft 1\n\ntype Mode = enum { Fast, Slow }\n"), ("a/b/Gain.lct", "labcraft 1\n\ntype Gain = f64\n")];
    for (ty, library) in [("driver.Mode", "driver"), ("a.b.Gain", "a.b")] {
        let (mut session, memory) = bench(&project);
        memory.put("/p/Alias.lct", "labcraft 1\n\ntype Alias = bool\n");
        ok(&mut session, "type.set_alias", json!({ "file": "Alias.lct", "type": ty }));
        assert_eq!(text(&memory, "/p/Alias.lct"), format!("labcraft 1\n\nuse {library}\n\ntype Alias = {ty}\n"));
        assert_eq!(error_codes(&mut session), [""; 0], "{ty}");
    }
    let (mut session, memory) = bench(&project);
    ok(&mut session, "type.create", json!({ "path": "driver/Alias.lct", "definition": "Mode" }));
    assert_eq!(text(&memory, "/p/driver/Alias.lct"), "labcraft 1\n\ntype Alias = Mode\n");
    assert_eq!(error_codes(&mut session), [""; 0]);

    let mut wrong = Vec::new();
    for (path, definition, doc, after) in [
        ("Alias.lct", "driver.Mode", "", "use driver\n\ntype Alias = driver.Mode\n"),
        ("Alias.lct", "a.b.Gain", "", "use a.b\n\ntype Alias = a.b.Gain\n"),
        ("Alias.lct", "[driver.Mode]", "How fast.", "use driver\n\n/// How fast.\ntype Alias = [driver.Mode]\n"),
        ("Step.lct", "struct { mode: driver.Mode }", "", "use driver\n\ntype Step = struct { mode: driver.Mode }\n"),
        ("driver/Alias.lct", "a.b.Gain", "", "use a.b\n\ntype Alias = a.b.Gain\n"),
    ] {
        let (mut session, memory) = bench(&project);
        ok(&mut session, "type.create", json!({ "path": path, "definition": definition, "doc": doc }));
        let (given, codes) = (text(&memory, &format!("/p/{path}")), error_codes(&mut session));
        if given != format!("labcraft 1\n\n{after}") || !codes.is_empty() {
            wrong.push(format!("=== `{definition}` in {path}, errors {codes:?}\n{given}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A library of a lib path that no file uses yet is known too, to a file that is not written yet, as in
/// `a_constant_of_a_library_of_a_lib_path_brings_its_use_and_an_unknown_one_none`.
#[test]
fn a_new_type_that_names_a_library_of_a_lib_path_brings_its_use_and_an_unknown_one_none() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/One.lct", "labcraft 1\n\ntype One = bool\n");
    memory.put("/lib/a/b/Gain.lct", "labcraft 1\n\ntype Gain = f64\n");
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(vec![PathBuf::from("/lib")]), false).unwrap_or_else(|error| panic!("{error:?}"));
    ok(&mut session, "type.create", json!({ "path": "Alias.lct", "definition": "a.b.Gain" }));
    assert_eq!(text(&memory, "/p/Alias.lct"), "labcraft 1\n\nuse a.b\n\ntype Alias = a.b.Gain\n");
    ok(&mut session, "type.create", json!({ "path": "Other.lct", "definition": "q.Gain" }));
    assert_eq!(text(&memory, "/p/Other.lct"), "labcraft 1\n\ntype Other = q.Gain\n");
}

/// A type of a sub-library written in a signature or a carry brings the `use` of the sub-library: `use a.b` for `a.b.Gain`,
/// not `use a` (spec 4, "Scope"; commands.md 6.7 and 9.2), as `type.add_member` does for the same type. `LIB` stands for
/// the library: each row is run first with `power`, a library of one name, then with `a.b`. By hand, from those rows, spec
/// 5.2 and N-14 (`gain2`, the carry that takes `gain` out of its loop).
#[test]
fn a_type_of_a_sub_library_in_a_signature_or_a_carry_brings_the_use_of_the_sub_library() {
    const GAIN: &str = "labcraft 1\n\ntype Gain = enum { Low, High }\n";
    const LEAVES: &str = "fn f() -> (y: bool) {\n    _ = loop {\n        gain = pick()\n        until true\n    }\n    y = is_low()\n}\n";
    const LAST: &str =
        "fn f() -> (y: bool) {\n    gain2 = loop {\n        gain = pick()\n        last gain\n        until true\n    }\n    y = is_low(gain2)\n}\n";
    const CARRIED: &str = "use LIB\n\nfn f() -> (y: bool) {\n    gain2 = loop carry gain2: LIB.Gain = ? {\n        gain = pick()\n        next gain2 = gain\n        until true\n    }\n    y = is_low(gain2)\n}\n";
    let project = [("power/Gain.lct", GAIN), ("a/b/Gain.lct", GAIN), ("a/level.lcf", "labcraft 1\n\nfn level(x: f64) -> () {}\n")];

    let (mut session, memory) = bench(&project);
    memory.put("/p/Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n");
    ok(&mut session, "type.add_member", json!({ "file": "Step.lct", "name": "gain", "type": "a.b.Gain" }));
    assert_eq!(text(&memory, "/p/Step.lct"), "labcraft 1\n\nuse a.b\n\ntype Step = struct { low: f64, gain: a.b.Gain }\n");
    assert_eq!(error_codes(&mut session), [""; 0]);

    for library in ["power", "a.b"] {
        let ty = format!("{library}.Gain");
        let written = |text: &str| format!("labcraft 1\n\n{}", text.replace("LIB", library));
        let mut wrong = Vec::new();
        for (file, before, id, mut params, after) in [
            (
                "f.lcf",
                "fn f(x: f64) -> () {}\n",
                "signature.set_type",
                json!({ "terminal": "input x", "type": ty }),
                "use LIB\n\nfn f(x: LIB.Gain) -> () {}\n",
            ),
            (
                "f.lcf",
                "fn f(x: f64) -> () {}\n",
                "signature.add",
                json!({ "terminal": "input gain", "type": ty }),
                "use LIB\n\nfn f(x: f64, gain: LIB.Gain) -> () {}\n",
            ),
            // Inside the arguments of a type.
            (
                "f.lcf",
                "fn f(x: f64) -> () {}\n",
                "signature.set_type",
                json!({ "terminal": "input x", "type": format!("queue<{ty}>") }),
                "use LIB\n\nfn f(x: queue<LIB.Gain>) -> () {}\n",
            ),
            // In a file of `a`, where `use a` is the library that uses itself.
            (
                "a/level.lcf",
                "fn level(x: f64) -> () {}\n",
                "signature.set_type",
                json!({ "terminal": "input x", "type": ty }),
                "use LIB\n\nfn level(x: LIB.Gain) -> () {}\n",
            ),
            (
                "a/level.lcf",
                "fn level(x: f64) -> () {}\n",
                "signature.add",
                json!({ "terminal": "input gain", "type": ty }),
                "use LIB\n\nfn level(x: f64, gain: LIB.Gain) -> () {}\n",
            ),
            // The `use` that the type needs is there: nothing to add.
            (
                "f.lcf",
                "use LIB\n\nfn f(x: f64, gain: LIB.Gain) -> () {}\n",
                "signature.set_type",
                json!({ "terminal": "input x", "type": ty }),
                "use LIB\n\nfn f(x: LIB.Gain, gain: LIB.Gain) -> () {}\n",
            ),
            (
                "f.lcf",
                "fn f() -> () {\n    #l: _ = loop {\n        until true\n    }\n}\n",
                "structure.add_carry",
                json!({ "structure": "#l", "name": "gain", "type": ty }),
                "use LIB\n\nfn f() -> () {\n    #l: gain = loop carry gain: LIB.Gain = ? {\n        until true\n    }\n}\n",
            ),
            ("f.lcf", LEAVES, "wire.connect", json!({ "from": "gain", "to": "y.gain", "through": "carry" }), CARRIED),
            ("f.lcf", LAST, "structure.set_passage", json!({ "structure": "gain2", "part": "last gain2", "to": "carry" }), CARRIED),
        ] {
            let (mut session, memory) = bench(&project);
            memory.put("/p/pick.lcf", written("use LIB\n\nfn pick() -> (gain: LIB.Gain) {\n    gain = LIB.Gain.Low\n}\n"));
            memory.put("/p/is_low.lcf", written("use LIB\n\nfn is_low(gain: LIB.Gain) -> (low: bool) {\n    low = true\n}\n"));
            memory.put(format!("/p/{file}"), written(before));
            params["file"] = json!(file);
            ok(&mut session, id, params);
            let (given, codes) = (text(&memory, &format!("/p/{file}")), error_codes(&mut session));
            // A carry that starts from a hole has errors of its own (`LC2101`, `LC4003`): only those of a `use` count.
            if given != written(after) || codes.iter().any(|code| ["LC2004", "LC2005", "LC2021"].contains(&code.as_str())) {
                wrong.push(format!("=== {id} in {file}, errors {codes:?}\n{given}"));
            }
        }
        assert!(wrong.is_empty(), "types of `{library}`:\n{}", wrong.join("\n"));
    }
}

/// Commands.md 9.11: `constant.add` and `constant.set` take a function reference too (`measure = one`, spec 4): `f`, a
/// function of the same library, bare; `core.add`, of another library, qualified, with its `use` (9.2). One step each, and
/// undo gives back the text that was not canonical, byte for byte. A bare name that is no function stays refused: the
/// input `x`, a value, and a name of nothing. By hand, from those rows, spec 4, 5.1 and 5.2, and N-14 (`constant`).
#[test]
fn a_named_constant_takes_a_function_reference() {
    let (mut session, memory) = session();
    let added = ok(&mut session, "constant.add", json!({ "file": "g.lcf", "value": "f" }));
    let referred = "labcraft 1\n\nfn g(x: f64) -> (y: f64) {\n    constant = f\n    y = x\n}\n";
    assert_eq!(text(&memory, "/p/g.lcf"), referred);
    assert_eq!(added["names"]["node"], "constant");
    assert_eq!(added["summary"]["errors"], 0, "{added}");
    ok(&mut session, "constant.set", json!({ "file": "g.lcf", "constant": "constant", "value": "core.add" }));
    assert_eq!(text(&memory, "/p/g.lcf"), "labcraft 1\n\nuse core\n\nfn g(x: f64) -> (y: f64) {\n    constant = core.add\n    y = x\n}\n");
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/g.lcf"), referred);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/g.lcf"), LOOSE);
    let author = Author::User;
    for value in ["x", "nowhere"] {
        let error = refused(&mut session, &author, "constant.add", json!({ "file": "g.lcf", "value": value }));
        assert_eq!(error.code, "params.invalid", "{value}");
    }
    assert_eq!(text(&memory, "/p/g.lcf"), LOOSE);
}

/// Commands.md 9.11 (decision of the owner, 2026-12-17): `input.set_constant` and `signature.set_default` take a function
/// reference too, a function of the same library bare, with the judge of the session: `core.call(f, x)` becomes
/// `core.call(g, x)`, and the default of `m` is `f`, each one step, and the check finds no error. By hand from 9.11, 6.7
/// and spec 4, 5.2.
#[test]
fn a_constant_on_an_input_and_a_default_take_a_function_reference() {
    let (mut session, memory) = session();
    let calls = "labcraft 1\n\nuse core\n\nfn h(x: f64, m: fn(f64) -> (f64)) -> (y: f64) {\n    y = core.call(f, x)\n}\n";
    ok(&mut session, "file.write", json!({ "path": "h.lcf", "text": calls }));
    let set = ok(&mut session, "input.set_constant", json!({ "file": "h.lcf", "to": "y.function", "value": "g", "replace": true }));
    assert_eq!(text(&memory, "/p/h.lcf"), calls.replace("core.call(f, x)", "core.call(g, x)"));
    assert_eq!(set["summary"]["errors"], 0, "{set}");
    let set = ok(&mut session, "signature.set_default", json!({ "file": "h.lcf", "terminal": "input m", "default": "f" }));
    let both = calls.replace("core.call(f, x)", "core.call(g, x)").replace("m: fn(f64) -> (f64))", "m: fn(f64) -> (f64) = f)");
    assert_eq!(text(&memory, "/p/h.lcf"), both);
    assert_eq!(set["summary"]["errors"], 0, "{set}");
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), calls);
}

// The panel (commands.md 6.7, "The panel"; spec 10, 11.5). The texts expected are written by hand from them: canonical
// form puts the controls, then the indicators by name, and the `element` entries by name (spec 5.2); a place goes to the
// nearest point of the grid of 8.

#[test]
fn the_panel_is_edited_by_commands_and_undo_gives_back_every_byte() {
    let (mut session, memory) = session();
    // (3, 5) goes to (0, 8).
    let added = ok(&mut session, "panel.add", json!({ "file": "g.lcf", "kind": "numeric", "direction": "control", "name": "x", "at": [3, 5] }));
    assert_eq!(added["names"], json!({ "element": "x" }));
    let added = ok(&mut session, "panel.add", json!({ "file": "g.lcf", "kind": "led", "direction": "indicator" }));
    assert_eq!(added["names"], json!({ "element": "led" }));
    ok(&mut session, "panel.add", json!({ "file": "g.lcf", "kind": "chart", "direction": "indicator", "name": "trend" }));
    ok(&mut session, "panel.set_argument", json!({ "file": "g.lcf", "element": "led", "argument": "label", "value": "\"Alarm\"" }));
    // A JSON number is written as it is.
    ok(&mut session, "panel.set_argument", json!({ "file": "g.lcf", "element": "trend", "argument": "history", "value": 200 }));
    // `x` is fixed at (0, 8), 48 high: the free ones go from 64, `led` (48 high) then `trend` at (0, 120). (300, 100) goes
    // to (304, 104), above the least size of a `chart`, (120, 96).
    ok(&mut session, "panel.resize", json!({ "file": "g.lcf", "element": "trend", "size": [300, 100] }));
    // `x` shows the input: they are renamed together.
    let renamed = ok(&mut session, "panel.rename", json!({ "file": "g.lcf", "element": "x", "name": "gain" }));
    assert_eq!(renamed["names"], json!({ "element": "gain" }));
    let edited = "labcraft 1\n\nfn g(gain: f64) -> (y: f64) {\n    y = gain\n}\n\npanel {\n    control gain: numeric\n    indicator led: led(label: \"Alarm\")\n    indicator trend: chart(history: 200)\n}\n\nlayout {\n    element gain at (0, 8)\n    element trend at (0, 120) size (304, 104)\n}\n";
    assert_eq!(text(&memory, "/p/g.lcf"), edited);
    let freed = "labcraft 1\n\nfn g(gain: f64) -> (y: f64) {\n    y = gain\n}\n\npanel {\n    control gain: numeric\n    indicator trend: chart(history: 200)\n}\n";
    ok(&mut session, "panel.free", json!({ "file": "g.lcf", "elements": ["gain", "trend"] }));
    ok(&mut session, "panel.set_kind", json!({ "file": "g.lcf", "element": "led", "kind": "switch" }));
    ok(&mut session, "panel.delete", json!({ "file": "g.lcf", "elements": ["led"] }));
    assert_eq!(text(&memory, "/p/g.lcf"), freed);
    for _ in 0..10 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/g.lcf"), LOOSE, "the text that was not canonical comes back byte for byte");
    assert_eq!(session.execute("history.undo", &json!({})).map_err(|error| error.code), Err("history.empty"));
}

#[test]
fn a_batch_of_panel_commands_is_one_step() {
    let (mut session, memory) = session();
    let batch = json!({ "commands": [
        { "id": "panel.add", "params": { "file": "f.lcf", "kind": "switch", "direction": "control", "name": "stop" } },
        { "id": "panel.set_argument", "params": { "file": "f.lcf", "element": "stop", "argument": "label", "value": "\"Stop\"" } },
        { "id": "panel.move", "params": { "file": "f.lcf", "elements": ["stop"], "by": [16, 0] } },
    ] });
    let result = ok(&mut session, "commands.batch", batch);
    assert_eq!(result["step"], 1);
    let after = format!("{START}\npanel {{\n    control stop: switch(label: \"Stop\")\n}}\n\nlayout {{\n    element stop at (16, 0)\n}}\n");
    assert_eq!(text(&memory, "/p/f.lcf"), after);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), START, "one undo takes all of it back");
}

#[test]
fn the_parameters_of_the_panel_commands_are_judged() {
    let (mut session, memory) = session();
    let user = Author::User;
    let error = refused(&mut session, &user, "panel.add", json!({ "file": "f.lcf", "kind": "numeric" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.missing", Some("direction")));
    let error = refused(&mut session, &user, "panel.add", json!({ "file": "f.lcf", "kind": "numeric", "direction": "sideways" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("direction")));
    let error = refused(&mut session, &user, "panel.add", json!({ "file": "f.lcf", "kind": "led", "direction": "control" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("direction")));
    ok(&mut session, "panel.add", json!({ "file": "f.lcf", "kind": "button", "direction": "control", "name": "go" }));
    let error = refused(&mut session, &user, "panel.set_argument", json!({ "file": "f.lcf", "element": "go", "argument": "mode", "value": {} }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("value")));
    let error = refused(&mut session, &user, "panel.set_kind", json!({ "file": "f.lcf", "element": "go", "kind": "switch", "direction": "up" }));
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("direction")));
    let error = refused(&mut session, &user, "panel.move", json!({ "file": "f.lcf", "elements": ["stop"], "by": [8, 8] }));
    assert_eq!(error.code, "edit.unknown");
    // `null` on a free element: nothing to remove, nothing written.
    let before = text(&memory, "/p/f.lcf");
    ok(&mut session, "panel.resize", json!({ "file": "f.lcf", "element": "go", "size": null }));
    assert_eq!(text(&memory, "/p/f.lcf"), before);
}

#[test]
fn a_default_that_names_a_library_not_imported_brings_its_use() {
    // commands.md 9.2: the constant `serial.StopBits.Two` of the library `serial` of the project adds `use serial`.
    let (mut session, memory) = session();
    memory.put("/p/serial/StopBits.lct", "labcraft 1\n\ntype StopBits = enum { One, Two }\n");
    ok(&mut session, "panel.add", json!({ "file": "f.lcf", "kind": "dropdown", "direction": "control", "name": "stop_bits" }));
    ok(&mut session, "panel.set_argument", json!({ "file": "f.lcf", "element": "stop_bits", "argument": "default", "value": "serial.StopBits.Two" }));
    let after = "labcraft 1\n\nuse serial\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n\npanel {\n    control stop_bits: dropdown(default: serial.StopBits.Two)\n}\n";
    assert_eq!(text(&memory, "/p/f.lcf"), after);
    // A JSON number with an exponent goes as a text.
    let error = refused(
        &mut session,
        &Author::User,
        "panel.set_argument",
        json!({ "file": "f.lcf", "element": "stop_bits", "argument": "label", "value": 1e300 }),
    );
    assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("value")));
}

/// The `Judge` of the session describes the `element` of `ui.get` and `ui.set` as an element parameter, as appendix A
/// declares it (#549): no wire and no constant gives it, and the text stays as it was.
#[test]
fn the_element_of_ui_get_and_ui_set_takes_no_wire_and_no_constant() {
    const UI: &str = "labcraft 1\n\nuse ui\n\nfn f(x: bool) -> (pressed: bool, shown: bool) {\n    pressed = ui.get(halt)\n    shown = ui.set(lamp, x)\n}\n\npanel {\n    control halt: button\n    indicator lamp: led\n}\n";
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", UI);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    for to in ["pressed.element", "shown.element"] {
        for (id, params) in [
            ("wire.connect", json!({ "file": "f.lcf", "from": "x", "to": to, "replace": true })),
            ("input.set_constant", json!({ "file": "f.lcf", "to": to, "value": "true", "replace": true })),
        ] {
            let error = refused(&mut session, &Author::User, id, params);
            assert_eq!(error.code, "params.invalid", "{id} {to}: {}", error.to_json());
            assert!(error.message.contains("element parameter"), "{id} {to}: {}", error.message);
        }
    }
    assert_eq!(text(&memory, "/p/f.lcf"), UI);
    // `panel.rename` learns from the same `Judge` where the element is named.
    ok(&mut session, "panel.rename", json!({ "file": "f.lcf", "element": "halt", "name": "stop" }));
    ok(&mut session, "panel.rename", json!({ "file": "f.lcf", "element": "lamp", "name": "light" }));
    let renamed = "labcraft 1\n\nuse ui\n\nfn f(x: bool) -> (pressed: bool, shown: bool) {\n    pressed = ui.get(stop)\n    shown = ui.set(light, x)\n}\n\npanel {\n    control stop: button\n    indicator light: led\n}\n";
    assert_eq!(text(&memory, "/p/f.lcf"), renamed);
}

/// The `Judge` of the session describes the parameters of kind *unit* and *category* as appendix A declares them: no wire
/// gives one, the text staying as it was, and `input.set_constant` still writes a category (commands.md 6.7).
#[test]
fn the_unit_and_the_category_of_a_primitive_take_no_wire() {
    const CALLS: &str = "labcraft 1\n\nuse core\nuse errors\n\nfn f(raw: f64, volts: f64[V], late: bool) -> (made: error, n: f64, raised: error, v: f64[V]) {\n    made = errors.make(io.timeout)\n    n = core.unitless(volts, [V])\n    raised = errors.raise_if(late, io.timeout)\n    v = core.with_unit(raw, [V])\n}\n";
    let memory = Arc::new(Memory::new());
    memory.put("/p/f.lcf", CALLS);
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut session = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    for (to, takes) in [("v.unit", "`[V]`"), ("n.unit", "`[V]`"), ("made.category", "`io.timeout`"), ("raised.category", "`io.timeout`")] {
        let wire = json!({ "file": "f.lcf", "from": "raw", "to": to, "replace": true, "accept_mismatch": true });
        let error = refused(&mut session, &Author::User, "wire.connect", wire);
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("to")), "{to}: {}", error.to_json());
        assert!(error.message.contains(takes), "{to}: {}", error.message);
    }
    assert_eq!(text(&memory, "/p/f.lcf"), CALLS);
    ok(&mut session, "input.set_constant", json!({ "file": "f.lcf", "to": "made.category", "value": "io.closed", "replace": true }));
    assert_eq!(text(&memory, "/p/f.lcf"), CALLS.replace("errors.make(io.timeout)", "errors.make(io.closed)"));
}

// Element parameters (#525, spec 10.1): `input.set_element`, `signature.add` and `signature.set_type` with `element T`.

const WAIT_FOR: &str = "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool) -> (n: i32) {\n    halt = ui.get(stop)\n    n = 0\n}\n";
const MAIN: &str = "labcraft 1\n\nfn main(x: bool) -> (n: i32) {\n    r = wait_for(halt)\n    n = r\n}\n\npanel {\n    control gain: numeric(default: 1.5)\n    control halt: button\n    indicator lamp: led\n}\n";
const READER: &str = "labcraft 1\n\nuse ui\n\nfn reader(x: bool) -> (p: bool, s: bool) {\n    p = ui.get(go)\n    s = ui.set(lamp, x)\n}\n\npanel {\n    control go: switch\n    control halt: button\n    indicator lamp: led\n}\n";
const SHOWN: &str = "labcraft 1\n\nfn shown(x: bool) -> (y: bool) {\n    y = x\n}\n\npanel {\n    control x: switch\n}\n";

fn bench(files: &[(&str, &str)]) -> (Session, Arc<Memory>) {
    let memory = Arc::new(Memory::new());
    for (name, text) in files {
        memory.put(format!("/p/{name}"), *text);
    }
    let ws: Arc<dyn Workspace> = memory.clone();
    (Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}")), memory)
}

/// Rule: `input.set_element` writes the name of an element of the panel as the argument of an element parameter, and it
/// is one step: undo gives the bytes back, redo replays. Expected text by hand: only `halt` becomes `lamp` (a `led`,
/// which says no type, takes the `bool` of `stop`, rule 4 of 10).
#[test]
fn input_set_element_writes_a_name_and_undo_and_redo_replay_it() {
    let (mut session, memory) = bench(&[("wait_for.lcf", WAIT_FOR), ("main.lcf", MAIN)]);
    let result = ok(&mut session, "input.set_element", json!({ "file": "main.lcf", "to": "r.stop", "element": "lamp" }));
    let after = MAIN.replace("wait_for(halt)", "wait_for(lamp)");
    assert_eq!(text(&memory, "/p/main.lcf"), after);
    assert_eq!(result["step"], 1);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/main.lcf"), MAIN);
    assert_eq!(text(&memory, "/p/wait_for.lcf"), WAIT_FOR);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/main.lcf"), after);
}

/// Rule: a name that is neither an element nor a value is `LC2010`, a value is `LC5023`, an element of another type is
/// `LC5024` (spec 10.1: `gain` has `default: 1.5`, so `f64`, not `bool`): `params.invalid` with the code in the message,
/// the file unchanged. `x` is a value of `main`, no element of the panel.
#[test]
fn input_set_element_refuses_what_check_would_find_wrong_with_the_code() {
    let (mut session, memory) = bench(&[("wait_for.lcf", WAIT_FOR), ("main.lcf", MAIN)]);
    for (element, code) in [("nothing", "LC2010"), ("x", "LC5023"), ("gain", "LC5024")] {
        let error = refused(&mut session, &Author::User, "input.set_element", json!({ "file": "main.lcf", "to": "r.stop", "element": element }));
        assert_eq!(error.code, "params.invalid", "{element}: {}", error.to_json());
        assert!(error.message.contains(code), "{element}: {}", error.message);
        assert_eq!(text(&memory, "/p/main.lcf"), MAIN, "{element}");
    }
    // An `element` that is no name, and an input that is no element parameter.
    for element in ["1x", "a.b"] {
        let error = refused(&mut session, &Author::User, "input.set_element", json!({ "file": "main.lcf", "to": "r.stop", "element": element }));
        assert_eq!((error.code, error.parameter.as_deref()), ("params.invalid", Some("element")), "{element}");
    }
    assert_eq!(text(&memory, "/p/main.lcf"), MAIN);
}

/// Rule: the first argument of `ui.get` and `ui.set` is an element parameter: `input.set_element` names another element
/// there, and `null` makes it the hole `?` in its place. Expected texts by hand.
#[test]
fn input_set_element_works_on_ui_get_and_ui_set() {
    let (mut session, memory) = bench(&[("reader.lcf", READER)]);
    ok(&mut session, "input.set_element", json!({ "file": "reader.lcf", "to": "p.element", "element": "halt" }));
    let first = READER.replace("ui.get(go)", "ui.get(halt)");
    assert_eq!(text(&memory, "/p/reader.lcf"), first);
    ok(&mut session, "input.set_element", json!({ "file": "reader.lcf", "to": "s.element", "element": null }));
    assert_eq!(text(&memory, "/p/reader.lcf"), first.replace("ui.set(lamp, x)", "ui.set(?, x)"));
    // A hole is no element to clear.
    let error = refused(&mut session, &Author::User, "input.set_element", json!({ "file": "reader.lcf", "to": "s.element", "element": null }));
    assert_eq!(error.code, "params.invalid");
}

/// Rule: `signature.add` with `element T` adds an element parameter; undo and redo. A name an element of the panel has is
/// `LC5001`: refused, the file unchanged. Expected text by hand (the parameter goes last).
#[test]
fn signature_add_with_element_t_is_one_step_and_a_name_of_the_panel_is_lc5001() {
    let (mut session, memory) = bench(&[("reader.lcf", READER)]);
    let error =
        refused(&mut session, &Author::User, "signature.add", json!({ "file": "reader.lcf", "terminal": "input halt", "type": "element bool" }));
    assert_eq!(error.code, "params.invalid");
    assert!(error.message.contains("LC5001"), "{}", error.message);
    assert_eq!(text(&memory, "/p/reader.lcf"), READER);
    ok(&mut session, "signature.add", json!({ "file": "reader.lcf", "terminal": "input stop", "type": "element bool" }));
    let after = READER.replace("fn reader(x: bool)", "fn reader(x: bool, stop: element bool)");
    assert_eq!(text(&memory, "/p/reader.lcf"), after);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/reader.lcf"), READER);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/reader.lcf"), after);
}

/// Rule: `signature.set_type` with `element T` makes an input an element parameter (one step, undo and redo); an input
/// that an element of the panel names is `LC5001`. Expected text by hand.
#[test]
fn signature_set_type_to_element_t_is_one_step_and_a_name_of_the_panel_is_lc5001() {
    let (mut session, memory) = bench(&[("reader.lcf", READER), ("shown.lcf", SHOWN)]);
    let error =
        refused(&mut session, &Author::User, "signature.set_type", json!({ "file": "shown.lcf", "terminal": "input x", "type": "element bool" }));
    assert_eq!(error.code, "params.invalid");
    assert!(error.message.contains("LC5001"), "{}", error.message);
    assert_eq!(text(&memory, "/p/shown.lcf"), SHOWN);
    ok(&mut session, "signature.set_type", json!({ "file": "reader.lcf", "terminal": "input x", "type": "element bool" }));
    let after = READER.replace("fn reader(x: bool)", "fn reader(x: element bool)");
    assert_eq!(text(&memory, "/p/reader.lcf"), after);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/reader.lcf"), READER);
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(text(&memory, "/p/reader.lcf"), after);
}

const LIMITS: &str = "labcraft 1

use core

fn limits(reading: f64[V], low: f64[V] = 220.0 V) -> (above: bool, below: bool) {
    above = core.ge(reading, low)
    below = core.le(reading, low)
}
";

/// Rule: `signature.update_readers` finishes a change of kind in one step, both ways (commands.md 6.7). Expected texts by hand from
/// spec 5.2 and 10.1: one `ui.get` that both readers take, then none.
#[test]
fn signature_update_readers_reads_an_element_through_one_node_and_a_value_through_its_wires() {
    let (mut session, memory) = bench(&[("limits.lcf", LIMITS)]);
    let update = json!({ "file": "limits.lcf", "terminal": "input reading" });
    assert_eq!(ok(&mut session, "signature.update_readers", update.clone())["step"], Value::Null, "read as its type says already");
    ok(&mut session, "signature.set_type", json!({ "file": "limits.lcf", "terminal": "input reading", "type": "element f64[V]" }));
    let locked = text(&memory, "/p/limits.lcf");
    let result = ok(&mut session, "signature.update_readers", update.clone());
    assert_eq!(result["names"]["node"], "reading_now");
    let through = LIMITS
        .replace("use core\n", "use core\nuse ui\n")
        .replace("reading: f64[V]", "reading: element f64[V]")
        .replace("    above =", "    reading_now = ui.get(reading)\n    above =")
        .replace("core.ge(reading,", "core.ge(reading_now,")
        .replace("core.le(reading,", "core.le(reading_now,");
    assert_eq!(text(&memory, "/p/limits.lcf"), through);
    assert_eq!(result["summary"]["errors"], 0);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/limits.lcf"), locked);
    ok(&mut session, "history.redo", json!({}));
    ok(&mut session, "signature.set_type", json!({ "file": "limits.lcf", "terminal": "input reading", "type": "f64[V]" }));
    let result = ok(&mut session, "signature.update_readers", update);
    assert_eq!(result["summary"]["errors"], 0);
    assert_eq!(text(&memory, "/p/limits.lcf"), LIMITS.replace("use core\n", "use core\nuse ui\n"));
    let error = refused(&mut session, &Author::User, "signature.update_readers", json!({ "file": "limits.lcf", "terminal": "output above" }));
    assert_eq!(error.code, "params.invalid");
}

/// Rule: a `ui.get` that goes gives its `after:` to what read it or waited for it, by its value or its label, through another such node too;
/// what cannot take it refuses the command, which names the node, and the file stays (commands.md 6.7). Lines expected by hand.
#[test]
fn signature_update_readers_keeps_the_order_of_a_node_that_goes_or_refuses() {
    let program = |lines: &str| {
        format!("labcraft 1\n\nuse core\nuse time\nuse ui\n\nfn f(x: f64, on: bool) -> (y: f64) {{\n    e1 = time.wait(5 s)\n{lines}}}\n")
    };
    let update = json!({ "file": "f.lcf", "terminal": "input x" });
    let kept: [(&str, &[&str]); 6] = [
        ("    level = ui.get(x, after: e1)\n    y = core.neg(level)\n", &["    y = core.neg(x, after: e1)\n"]),
        // By the label, and by the value alone.
        (
            "    #get: level = ui.get(x, after: e1)\n    e2 = time.wait(1 s, after: #get)\n    e3 = time.wait(2 s, after: level)\n    y = core.neg(1.0)\n",
            &["    e2 = time.wait(1 s, after: e1)\n", "    e3 = time.wait(2 s, after: e1)\n"],
        ),
        // Added to what the reader waits for, once.
        (
            "    e2 = time.wait(1 s)\n    level = ui.get(x, after: (e1, e2))\n    y = core.neg(level, after: e2)\n",
            &["    y = core.neg(x, after: (e2, e1))\n"],
        ),
        // Through a second node, and into an arm.
        ("    a = ui.get(x, after: e1)\n    b = ui.get(x, after: a)\n    y = core.neg(b)\n", &["    y = core.neg(x, after: e1)\n"]),
        (
            "    level = ui.get(x, after: e1)\n    y = match on {\n        true => {\n            a = core.neg(level)\n            yield a\n        }\n        false => yield 1.0\n    }\n",
            &["            a = core.neg(x, after: e1)\n"],
        ),
        // No order to keep: nothing waits for an input.
        ("    level = ui.get(x)\n    y = core.neg(1.0, after: level)\n", &["    y = core.neg(1.0)\n"]),
    ];
    for (lines, expected) in kept {
        let (mut session, memory) = bench(&[("f.lcf", program(lines).as_str())]);
        let result = ok(&mut session, "signature.update_readers", update.clone());
        let after = text(&memory, "/p/f.lcf");
        assert_eq!(result["summary"]["errors"], 0, "{after}");
        assert!(!after.contains("ui.get") && expected.iter().all(|line| after.contains(line)), "{after}");
    }
    let refusals = [
        // An output, a `yield` and a selector have no `after:`.
        ("`y`", "    y = ui.get(x, after: e1)\n"),
        ("`level`", "    level = ui.get(x, after: e1)\n    y = match on {\n        true => yield level\n        false => yield 1.0\n    }\n"),
        // `e1` is another value where the node is read.
        (
            "`#get`",
            "    #get: level = ui.get(x, after: e1)\n    y = match on {\n        true => {\n            e1 = core.neg(level)\n            yield e1\n        }\n        false => yield 1.0\n    }\n",
        ),
    ];
    for (node, lines) in refusals {
        let before = program(lines);
        let (mut session, memory) = bench(&[("f.lcf", before.as_str())]);
        let error = refused(&mut session, &Author::User, "signature.update_readers", update.clone());
        assert!(error.code == "params.invalid" && error.message.starts_with(node), "{lines}: {} {}", error.code, error.message);
        assert_eq!(text(&memory, "/p/f.lcf"), before);
    }
}

/// Rule: a node `ui.get` that gives an output, or beside another value with the name of the input, leaves a second name, which has no entry
/// of a node in `layout`; with an element of the panel of that name, nothing changes. An input that only an `after:` names is read through a
/// node too (commands.md 6.7). Expected texts by hand.
#[test]
fn signature_update_readers_leaves_a_line_a_node_of_the_panel_and_takes_an_after_alone() {
    let update = json!({ "file": "f.lcf", "terminal": "input x" });
    let updated = |before: &str| {
        let (mut session, memory) = bench(&[("f.lcf", before)]);
        let result = ok(&mut session, "signature.update_readers", update.clone());
        (text(&memory, "/p/f.lcf"), result)
    };
    let output = "labcraft 1\n\nuse ui\n\nfn f(x: f64) -> (y: f64) {\n    y = ui.get(x)\n}\n";
    let (after, result) = updated(&format!("{output}\nlayout {{\n    node y at (80, 40)\n}}\n"));
    assert!(after.contains("    y = x\n") && !after.contains("node y"), "{after}");
    assert_eq!((&result["summary"]["errors"], &result["summary"]["warnings"]), (&json!(0), &json!(0)), "{after}");

    let carry = "labcraft 1\n\nuse core\nuse ui\n\nfn f(x: f64) -> (y: f64) {\n    level = ui.get(x)\n    y = for i in 0..3, carry x = level {\n        next x = core.add(x, level)\n    }\n}\n";
    let (after, result) = updated(carry);
    assert_eq!(after, carry.replace("ui.get(x)", "x"), "`x` is the carry inside the loop");
    assert_eq!(result["summary"]["errors"], 0);

    let panel = format!("{output}\npanel {{\n    control x: numeric\n}}\n");
    assert_eq!(updated(&panel).0, panel);

    let after_alone = "labcraft 1\n\nuse core\nuse ui\n\nfn f(x: element f64) -> (y: f64) {\n    y = core.neg(1.0, after: x)\n}\n";
    let (after, result) = updated(after_alone);
    assert_eq!(after, after_alone.replace("    y = core.neg(1.0, after: x)", "    x_now = ui.get(x)\n    y = core.neg(1.0, after: x_now)"));
    assert_eq!(result["summary"]["errors"], 0);
}

/// Rule: `commands.batch` is one step (one undo gives back both files), and a failing command rolls the whole batch back
/// (commands.md 9.1). The batch makes `stop` of the callee an element parameter, and names another element in the
/// `ui.get` of a third file; the callers of `wait_for` are not changed (decision 84). Expected texts by hand.
#[test]
fn a_batch_of_set_type_and_set_element_is_one_step_and_a_failure_writes_nothing() {
    let callee = "labcraft 1

fn wait_for(stop: bool) -> (n: i32) {
    n = 0
}
";
    let caller = "labcraft 1

fn main(x: bool) -> (n: i32) {
    r = wait_for(x)
    n = r
}

panel {
    control halt: button
}
";
    let (mut session, memory) = bench(&[("wait_for.lcf", callee), ("main.lcf", caller), ("reader.lcf", READER)]);
    let set_type = json!({ "id": "signature.set_type", "params": { "file": "wait_for.lcf", "terminal": "input stop", "type": "element bool" } });
    let failing = json!({ "commands": [
        set_type.clone(),
        { "id": "wire.connect", "params": { "file": "main.lcf", "from": "nothing", "to": "r.stop" } },
    ] });
    // The second command sees `stop` as the first left it, an element parameter, which no wire gives (commands.md,
    // `wire.connect`; issue #562).
    let error = refused(&mut session, &Author::User, "commands.batch", failing);
    assert_eq!((error.code, error.index), ("params.invalid", Some(1)));
    assert_eq!((text(&memory, "/p/wait_for.lcf"), text(&memory, "/p/main.lcf")), (callee.to_owned(), caller.to_owned()));
    let batch = json!({ "commands": [
        set_type,
        { "id": "input.set_element", "params": { "file": "reader.lcf", "to": "p.element", "element": "halt" } },
    ] });
    let result = ok(&mut session, "commands.batch", batch);
    assert_eq!(result["step"], 1);
    let callee_after = callee.replace("stop: bool", "stop: element bool");
    let reader_after = READER.replace("ui.get(go)", "ui.get(halt)");
    let files = |memory: &Memory| (text(memory, "/p/wait_for.lcf"), text(memory, "/p/main.lcf"), text(memory, "/p/reader.lcf"));
    assert_eq!(files(&memory), (callee_after.clone(), caller.to_owned(), reader_after.clone()));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(files(&memory), (callee.to_owned(), caller.to_owned(), READER.to_owned()));
    ok(&mut session, "history.redo", json!({}));
    assert_eq!(files(&memory), (callee_after, caller.to_owned(), reader_after));
}

/// Rule (#525, decision of the owner, 2026-12-05): the inspector turns an input with a default into an element parameter
/// in one `commands.batch`, the default removed first, since an element parameter has none (spec 14.2); one undo gives
/// the bytes back. Expected text by hand: `stop: bool = false` becomes `stop: element bool`.
#[test]
fn an_input_with_a_default_becomes_an_element_parameter_in_one_step() {
    let before = "labcraft 1\n\nfn f(stop: bool = false) -> (y: bool) {\n    y = stop\n}\n";
    let (mut session, memory) = bench(&[("f.lcf", before)]);
    let commands = json!([
        { "id": "signature.set_default", "params": { "file": "f.lcf", "terminal": "input stop", "default": null } },
        { "id": "signature.set_type", "params": { "file": "f.lcf", "terminal": "input stop", "type": "element bool" } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands, "label": "Make an element parameter" }));
    assert_eq!(text(&memory, "/p/f.lcf"), before.replace("stop: bool = false", "stop: element bool"));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/f.lcf"), before);
}

/// Scenario 9 of `docs/acceptance-0.7.0.md`, point 2 and 3, by commands: the three loops of a bench made step by step, a
/// queue and a notifier with their types, a `for` with its `until`, an `events` with three sources, each step written
/// incomplete with its holes (commands.md 9.1, 9.6, 9.10). After each step the text is canonical (the formatter of
/// `labcraft-format` gives it back as it is) and the diagram draws the function. The final text is worked out by hand from
/// spec 5.2 (lines by name among those ready, the source `quit` read by its loop, `until` last) and N-14 (`loop_node2`).
#[test]
fn three_loops_are_made_step_by_step_and_each_step_is_canonical_and_drawn() {
    let (mut session, memory) = session();
    memory.put("/p/bench.lcf", "labcraft 1\n\nfn bench(count: i32) -> () {\n}\n\npanel {\n    control stop: button\n}\n");
    let steps: [(&str, Value); 12] = [
        // From the `Palette`, Escape at the list of types: no type yet (`LC3019`), then "Type…".
        ("node.add", json!({ "file": "bench.lcf", "call": "queue.new", "name": "readings" })),
        ("node.set_types", json!({ "file": "bench.lcf", "node": "readings", "types": ["f64"] })),
        // Its type chosen at the drop.
        ("node.add", json!({ "file": "bench.lcf", "call": "notifier.new<bool>", "name": "quit" })),
        // The loop that makes the values, until a hole.
        ("structure.surround", json!({ "file": "bench.lcf", "kind": "for", "over": "0..count" })),
        ("structure.add_until", json!({ "file": "bench.lcf", "structure": "#for_node" })),
        ("node.add", json!({ "file": "bench.lcf", "call": "queue.enqueue", "inside": "#for_node" })),
        ("wire.connect", json!({ "file": "bench.lcf", "from": "readings", "to": "err.queue" })),
        // The loop of the panel, which waits for `stop`, `quit` or a time not given yet.
        ("structure.surround", json!({ "file": "bench.lcf", "kind": "loop" })),
        ("structure.surround", json!({ "file": "bench.lcf", "kind": "events", "arm": "stop", "inside": "#loop_node" })),
        ("structure.add_arm", json!({ "file": "bench.lcf", "structure": "#events_node", "patterns": "quit(q)" })),
        ("structure.add_arm", json!({ "file": "bench.lcf", "structure": "#events_node", "patterns": "timeout ?" })),
        // The loop that takes the values.
        ("structure.surround", json!({ "file": "bench.lcf", "kind": "loop" })),
    ];
    let drawn = |session: &mut Session| {
        let report = ok(session, "diagram.svg", json!({ "folder": ".", "functions": ["bench"], "theme": "light" }));
        assert_eq!(report["diagrams"][0]["drawn"].as_bool(), Some(true), "{report}");
    };
    for (id, params) in steps {
        ok(&mut session, id, params);
        let now = text(&memory, "/p/bench.lcf");
        let formatted = labcraft_format::format(now.as_bytes(), &mut labcraft_types::Interner::default(), &Limits::default());
        assert_eq!(formatted.text.as_deref(), Some(now.as_str()), "{id}");
        drawn(&mut session);
    }
    ok(&mut session, "node.add", json!({ "file": "bench.lcf", "call": "queue.dequeue", "inside": "#loop_node2" }));
    ok(&mut session, "wire.connect", json!({ "file": "bench.lcf", "from": "readings", "to": "value.queue" }));
    drawn(&mut session);
    let made = "labcraft 1

use notifier
use queue

fn bench(count: i32) -> () {
    quit = notifier.new<bool>()
    #loop_node: _ = loop {
        #events_node: _ = events {
            stop => {
            }
            quit(q) => {
            }
            timeout ? => {
            }
        }
        until ?
    }
    readings, _ = queue.new<f64>()
    #for_node: _ = for i in 0..count {
        err = queue.enqueue(readings)
        until ?
    }
    #loop_node2: _ = loop {
        value, _ = queue.dequeue(readings)
        until ?
    }
}

panel {
    control stop: button
}
";
    assert_eq!(text(&memory, "/p/bench.lcf"), made);
    // Each command is one step: undo goes back over all of them.
    for _ in 0..14 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/bench.lcf"), "labcraft 1\n\nfn bench(count: i32) -> () {\n}\n\npanel {\n    control stop: button\n}\n");
}

/// The drawing of `file` with `text`, as a command of the session judges it.
fn drawn(session: &mut Session, file: &str, text: &str) -> Arc<labcraft_diagram::Drawing> {
    let root = session.root.clone();
    session.checked(&root).unwrap();
    let kept = session.kept_root().unwrap();
    let memory = std::collections::BTreeMap::new();
    let judge = super::SessionJudge {
        session,
        kept: (&kept.checked).into(),
        memory: &memory,
        typed: Default::default(),
        drawn: Default::default(),
        with_use_known: Default::default(),
    };
    judge.drawing(file, text).unwrap()
}

const GAINED: &str = "labcraft 1\n\nuse core\n\nfn h(raw: f64, offset: f64) -> (high: bool) {\n    gained = core.mul(raw, 2.0)\n    value = core.add(gained, offset)\n    high = core.gt(value, 5.0)\n}\n\nlayout {\n    node gained at (160, 160)\n    node high at (520, 160)\n    node value at (320, 168)\n}\n";

/// The structures that the tool of two points draws, and the `kind` of each.
const STRUCTURES: [(labcraft_diagram::StructureKind, &str); 5] = [
    (labcraft_diagram::StructureKind::Match, "match"),
    (labcraft_diagram::StructureKind::Handle, "handle"),
    (labcraft_diagram::StructureKind::For, "for"),
    (labcraft_diagram::StructureKind::Loop, "loop"),
    (labcraft_diagram::StructureKind::Events, "events"),
];

/// The head of a structure drawn by its corners (notation 2.7): a hole, or for an `events` a `timeout`.
fn starts_from_a_hole(params: &mut Value) {
    match params["kind"].as_str() {
        Some("match" | "handle") => params["selector"] = json!("?"),
        Some("for") => params["over"] = json!("?"),
        Some("events") => params["arm"] = json!("timeout 1 s"),
        _ => {}
    }
}

/// Scenario 3 of acceptance-0.8.0.md: what the tool of two points previews is what `structure.surround` writes
/// (architecture 15.2), the nodes do not move, the frame holds them, and undo gives the text back.
#[test]
fn a_structure_drawn_by_two_corners_is_written_as_previewed() {
    let mut differ = Vec::new();
    // Around the two nodes with room, with none above, from a corner in the middle of `gained`, and around `value` alone.
    let corners = [((96, 48), (456, 280)), ((136, 152), (400, 216)), ((176, 40), (448, 320)), ((272, 72), (440, 296))];
    // With the open wires of both nodes too, whose ends the frame holds (commands.md 9.11): one under them, one on their right.
    let left_open =
        format!("{}    wire gained -> ? via (216, 232) at (240, 264)\n    wire value -> ? at (480, 264)\n}}\n", GAINED.strip_suffix("}\n").unwrap());
    for ((structure, kind), given) in STRUCTURES.into_iter().flat_map(|each| [(each, GAINED), (each, left_open.as_str())]) {
        for (from, to) in corners {
            let (mut session, memory) = session();
            memory.put("/p/h.lcf", given);
            let before = drawn(&mut session, "h.lcf", given);
            let (ox, oy) = before.bodies[0].origin;
            let point = |(x, y): (i64, i64)| (ox + x * 100, oy + y * 100);
            let head = labcraft_diagram::Head::of_a_hole(structure, &BTreeSet::new());
            let seen = labcraft_diagram::surrounding(&before, &head, 0, point(from), point(to)).unwrap();
            let (at, size) = (seen.at(), seen.size());
            let names: Vec<&str> = seen.nodes.iter().map(|&node| before.placed[node].name.as_str()).collect();
            let alone = from == corners[3].0;
            assert_eq!(names.len(), if alone { 1 } else { 2 }, "{names:?}");
            let mut params = json!({ "file": "h.lcf", "kind": kind, "nodes": names, "at": [at.0, at.1], "size": [size.0, size.1] });
            starts_from_a_hole(&mut params);
            let result = ok(&mut session, "structure.surround", params);
            let after = text(&memory, "/p/h.lcf");
            let written = (result["names"]["at"].clone(), result["names"]["size"].clone());
            if written != (json!([at.0, at.1]), json!([size.0, size.1])) {
                differ.push(format!("{kind} {from:?} {to:?}: previewed {at:?} {size:?}, written {written:?}"));
            }
            let drawing = drawn(&mut session, "h.lcf", &after);
            let (ox, oy) = drawing.bodies[0].origin;
            let stands = |name: &str| {
                let node = drawing.placed.iter().find(|placed| placed.name == name).unwrap_or_else(|| panic!("no {name}: {after}"));
                ((node.x - ox) / 100, (node.y + node.over - oy) / 100)
            };
            // `value` gives its output, so it takes a name of its own inside; alone, `gained` stays outside.
            assert_eq!((stands("gained"), stands("value2"), stands("high")), ((160, 160), (320, 168), (520, 160)), "{kind} {from:?}: {after}");
            // The ends stay where they were too.
            let ends: Vec<(i64, i64)> = drawing
                .groups
                .iter()
                .filter(|group| group.wire.as_ref().is_some_and(|wire| wire.left_open.is_some()))
                .flat_map(|group| &group.shapes)
                .filter_map(|shape| match shape {
                    labcraft_diagram::Shape::Circle { x, y, .. } => Some(((x - ox) / 100, (y - oy) / 100)),
                    _ => None,
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let wanted: &[(i64, i64)] = if given == GAINED { &[] } else { &[(240, 264), (480, 264)] };
            assert_eq!(ends, wanted, "{kind} {from:?}: {after}");
            let at = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
            assert_eq!(labcraft_diagram::short_of(&drawing, at), (0, 0), "{kind} {from:?}: {after}");
            let least = drawing.placed[at].least;
            assert!(least.0 <= size.0 * 100 && least.1 <= size.1 * 100, "{kind} {from:?}: {least:?} {size:?} {after}");
            ok(&mut session, "history.undo", json!({}));
            assert_eq!(text(&memory, "/p/h.lcf"), given);
        }
    }
    assert_eq!(differ, Vec::<String>::new());
}

/// Scenario 3, point 3: on the empty canvas, each structure is placed at its default size; `check` says the hole alone, and
/// nothing for an `events`.
#[test]
fn an_empty_structure_is_drawn_at_its_default_size() {
    for (structure, kind) in STRUCTURES {
        let codes: &[&str] = if kind == "events" { &[] } else { &["LC2101"] };
        let (mut session, memory) = session();
        let before = text(&memory, "/p/f.lcf");
        let mut params = json!({ "file": "f.lcf", "kind": kind, "at": [40, 80], "size": [160, 96] });
        starts_from_a_hole(&mut params);
        let result = ok(&mut session, "structure.surround", params);
        assert_eq!((&result["names"]["at"], &result["names"]["outputs"]), (&json!([40, 80]), &json!([])), "{kind}");
        let found: Vec<&str> = result["diagnostics"].as_array().unwrap().iter().map(|found| found["code"].as_str().unwrap()).collect();
        assert_eq!(found, codes, "{kind}");
        let after = text(&memory, "/p/f.lcf");
        let (w, h) = (result["names"]["size"][0].as_i64().unwrap(), result["names"]["size"][1].as_i64().unwrap());
        assert!(after.contains(&format!("    frame #{kind}_node size ({w}, {h})\n    node #{kind}_node at (40, 80)\n")), "{after}");
        let drawing = drawn(&mut session, "f.lcf", &after);
        let head = labcraft_diagram::Head::of_a_hole(structure, &BTreeSet::new());
        let seen = labcraft_diagram::surrounding(&drawing, &head, 0, (100_000, 0), (116_000, 9_600)).unwrap();
        assert_eq!((seen.nodes.as_slice(), seen.size()), (&[][..], (w, h)), "{kind}: the preview of an empty one");
        ok(&mut session, "history.undo", json!({}));
        assert_eq!(text(&memory, "/p/f.lcf"), before);
    }
}

/// Two corners on one spot, away from every node: the least that the structure needs, as it is written.
#[test]
fn a_structure_drawn_on_one_spot_is_written_as_previewed() {
    for (structure, kind) in STRUCTURES {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", GAINED);
        let drawing = drawn(&mut session, "h.lcf", GAINED);
        let (ox, oy) = drawing.bodies[0].origin;
        let corner = (ox + 80_000, oy + 40_000);
        let head = labcraft_diagram::Head::of_a_hole(structure, &BTreeSet::new());
        let seen = labcraft_diagram::surrounding(&drawing, &head, 0, corner, corner).unwrap();
        let (at, size) = (seen.at(), seen.size());
        let mut params = json!({ "file": "h.lcf", "kind": kind, "at": [at.0, at.1], "size": [size.0, size.1] });
        starts_from_a_hole(&mut params);
        let result = ok(&mut session, "structure.surround", params);
        assert_eq!((&result["names"]["at"], &result["names"]["size"]), (&json!([at.0, at.1]), &json!([size.0, size.1])), "{kind}");
    }
}

/// The same for a structure chosen from a wire (notation 2.7): its head is longer, and its tabs are those of its arms.
#[test]
fn a_structure_drawn_on_a_wire_is_written_as_previewed() {
    use labcraft_diagram::StructureKind::{Events, For, Handle, Match};
    let before = GAINED
        .replace("offset: f64)", "offset: f64, a_boolean_of_a_long_name: bool, fault: error, readings: [f64], level_of_the_tank: notifier<f64>)");
    let cases = [
        (Match, "match", "selector", "a_boolean_of_a_long_name", "match a_boolean_of_a_long_name", &["true", "false"][..]),
        (Handle, "handle", "selector", "fault", "handle fault", &["ok", "other"]),
        (For, "for", "over", "readings", "for reading in readings", &[]),
        (Events, "events", "arm", "level_of_the_tank(x)", "events", &["level_of_the_tank(x)"]),
    ];
    for (kind, word, key, reads, title, tabs) in cases {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", before.as_str());
        let drawing = drawn(&mut session, "h.lcf", &before);
        let head = labcraft_diagram::Head {
            kind,
            title: title.to_owned(),
            tabs: tabs.iter().map(|&tab| tab.to_owned()).collect(),
            channel: kind == Events,
            unit: None,
            dimensions: 0,
        };
        // Far from the nodes, from a corner to itself: what the head needs.
        let (ox, oy) = drawing.bodies[0].origin;
        let corner = (ox + 80_000, oy + 40_000);
        let seen = labcraft_diagram::surrounding(&drawing, &head, 0, corner, corner).unwrap();
        let (at, size) = (seen.at(), seen.size());
        let mut params = json!({ "file": "h.lcf", "kind": word, "at": [at.0, at.1], "size": [size.0, size.1] });
        params[key] = json!(reads);
        let result = ok(&mut session, "structure.surround", params);
        let written = (&result["names"]["at"], &result["names"]["size"]);
        assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{word}: {}", text(&memory, "/p/h.lcf"));
    }
}

/// The head of a `for` and of a `handle` that start from a hole, previewed as the tool of two points previews them, is the one
/// that the command writes, and so is their size (notation 2.7, "The preview is the frame itself"). By hand from commands.md
/// 9.6 and N-14: the element of the `for` is `item`, `item2` in a function that has an input `item`; the last arm of the
/// `handle` binds `other`, `other2` in a function that has an input `other`, and its tab says that name alone (notation 5.2).
#[test]
fn a_for_and_a_handle_drawn_on_a_hole_have_the_head_previewed() {
    use labcraft_diagram::StructureKind::{For, Handle};
    let numbered = GAINED.replace("offset: f64)", "offset: f64, item: f64, other: f64)");
    let taken = BTreeSet::from(["item".to_owned(), "other".to_owned()]);
    let cases = [
        (GAINED, BTreeSet::new(), Handle, "handle ?", &["ok", "other"][..], "_(other) => {"),
        (numbered.as_str(), taken.clone(), Handle, "handle ?", &["ok", "other2"], "_(other2) => {"),
        (GAINED, BTreeSet::new(), For, "for item in ?", &[], "#for_node: _ = for item in ? {"),
        (numbered.as_str(), taken, For, "for item2 in ?", &[], "#for_node: _ = for item2 in ? {"),
    ];
    for (before, taken, kind, title, tabs, line) in cases {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", before);
        let drawing = drawn(&mut session, "h.lcf", before);
        let head = labcraft_diagram::Head::of_a_hole(kind, &taken);
        let (ox, oy) = drawing.bodies[0].origin;
        let corner = (ox + 80_000, oy + 40_000);
        let seen = labcraft_diagram::surrounding(&drawing, &head, 0, corner, corner).unwrap();
        let (at, size) = (seen.at(), seen.size());
        let mut params = json!({ "file": "h.lcf", "kind": kind.keyword(), "at": [at.0, at.1], "size": [size.0, size.1] });
        starts_from_a_hole(&mut params);
        let result = ok(&mut session, "structure.surround", params);
        let after = text(&memory, "/p/h.lcf");
        assert!(after.contains(&format!("_ = {title} {{")) && after.contains(&format!(" {line}")), "written, {line}: {after}");
        assert_eq!(head.title, title, "previewed, beside what is written: {after}");
        assert_eq!(head.tabs, tabs, "previewed, beside what is written: {after}");
        let written = (&result["names"]["at"], &result["names"]["size"]);
        assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{title}: {after}");
    }
}

/// The size of a `for` chosen from a wire, previewed from a corner to itself with the title that the window gives it, is the
/// one written where the name of its element is taken. By hand from commands.md 9.6 and N-14: `reading` is taken, so the title
/// written is `for reading2 in readings`. The title alone sets the width: 12 on each side and 6.02 a character at the size of
/// 10 (1233 / 2048 of it), so 168.5 for its 24 characters, 176 on the grid of 8; the 23 of `for reading in readings` would
/// take 162.5, 168.
#[test]
fn a_for_drawn_on_a_wire_has_the_size_previewed_when_its_element_is_numbered() {
    let before = GAINED.replace("offset: f64)", "offset: f64, reading: f64, readings: [f64])");
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before.as_str());
    let drawing = drawn(&mut session, "h.lcf", &before);
    // What `on_a_wire` of the window makes of the wire of `readings`.
    let taken = BTreeSet::from(["reading".to_owned(), "readings".to_owned()]);
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "reading2 in readings", &[], &taken);
    let (ox, oy) = drawing.bodies[0].origin;
    let corner = (ox + 80_000, oy + 40_000);
    let seen = labcraft_diagram::surrounding(&drawing, &head, 0, corner, corner).unwrap();
    let (at, size) = (seen.at(), seen.size());
    assert_eq!(size.0, 176);
    let params = json!({ "file": "h.lcf", "kind": "for", "over": "readings", "at": [at.0, at.1], "size": [size.0, size.1] });
    let result = ok(&mut session, "structure.surround", params);
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains(&format!("    #for_node: _ = {} {{", head.title)), "{after}");
    let written = (&result["names"]["at"], &result["names"]["size"]);
    assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{after}");
}

/// The size of a `for` around one node, where the name of its element sets the width, not its title. By hand from notation 2.1
/// and 2.2: from the left edge, 16 to the names of the terminals, past their squares, the widest name, 8, the channel of the
/// wire of `a`, 16, and the half terminal of `b` outside its block, 3; the block starts there, on the grid of 8; then its 40, the
/// half terminal of its output, 3, and a channel of 16; a character is 6.02 wide (1233 / 2048 of the size of 10).
/// - From a hole, `item` taken: `item2` is 30.1 wide, so the block starts at 73.1, 80 on the grid, and the frame takes 139, 144
///   on the grid. The word `item`, 24.08, would give 67.08, 72, then 131, 136. The title `for item2 in ?` takes 108.29.
/// - From the wire of `xs`: `x` is 6.02 wide, as `a`, so 49.02, 56, then 115, 120, where the word `item` would give 136. The
///   title `for x in xs` takes 90.23.
///
/// The block where it stands asks for less, 104: from 120, 35 left of its 160 on the grid, to 224, its right edge, 200, then 3
/// and 16.
#[test]
fn a_for_drawn_around_a_node_has_the_width_that_the_name_of_its_element_needs() {
    let before = "labcraft 1\n\nfn h(a: f64, item: f64, xs: [f64]) -> () {\n    b = g(a)\n}\n\nlayout {\n    node b at (160, 160)\n}\n";
    let taken = BTreeSet::from(["a", "b", "item", "xs"].map(str::to_owned));
    let of_a_hole = labcraft_diagram::Head::of_a_hole(labcraft_diagram::StructureKind::For, &taken);
    let on_a_wire = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "x in xs", &[], &taken);
    for (head, over, title, width) in [(of_a_hole, "?", "for item2 in ?", 144), (on_a_wire, "xs", "for x in xs", 120)] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", before);
        let drawing = drawn(&mut session, "h.lcf", before);
        let (ox, oy) = drawing.bodies[0].origin;
        let seen = labcraft_diagram::surrounding(&drawing, &head, 0, (ox + 17_600, oy + 4_000), (ox + 17_600, oy + 40_000)).unwrap();
        let names: Vec<&str> = seen.nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect();
        let (at, size) = (seen.at(), seen.size());
        assert_eq!((names.as_slice(), at.0, size.0), (&["b"][..], 120, width), "{title}");
        let params = json!({ "file": "h.lcf", "kind": "for", "over": over, "nodes": names, "at": [at.0, at.1], "size": [size.0, size.1] });
        let result = ok(&mut session, "structure.surround", params);
        let after = text(&memory, "/p/h.lcf");
        assert!(after.contains(&format!(" = {title} {{")), "{title}: {after}");
        let written = (&result["names"]["at"], &result["names"]["size"]);
        assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{title}: {after}");
        // The frame asks for no less: the size previewed is the least that holds the node.
        let drawing = drawn(&mut session, "h.lcf", &after);
        let least = drawing.placed.iter().find(|placed| !placed.holds.is_empty()).unwrap().least;
        assert_eq!(least.0, width * 100, "{title}: {after}");
    }
}

/// The size of a `match` around one node counts its selector in its title alone: the arm has no terminal of that name. By hand
/// from notation 2.1, 2.2 and 5.2: 12 to the name `a`, 6.02 wide, 8, the channel of its wire, 16, and the half terminal of `b`
/// outside its block, 3, are 45.02, so the block starts at 48 on the grid of 8; its 40, the half terminal of its output, 3, and a
/// channel of 16 make the arm 107, 112 on the grid; with 16 on each side, 144. The name `step`, 24.08, as a terminal would give
/// 63.08, 64, then 123, 128, and 160 in all. The title `match step` takes less than the arm: 12 on each side, the mark, 12, and
/// 4 after it, and 60.21, so 100.21; the tab `other` too, 86.1: 12 on each side, 30.1 with 4 on each side, and 24 for the `+`.
#[test]
fn a_match_drawn_around_a_node_does_not_count_its_selector_as_a_terminal() {
    let before = "labcraft 1\n\nfn h(a: f64, step: i32) -> () {\n    b = g(a)\n}\n\nlayout {\n    node b at (160, 160)\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    let drawing = drawn(&mut session, "h.lcf", before);
    let taken = BTreeSet::from(["a", "b", "step"].map(str::to_owned));
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::Match, "step", &[], &taken);
    let (ox, oy) = drawing.bodies[0].origin;
    let seen = labcraft_diagram::surrounding(&drawing, &head, 0, (ox + 17_600, oy + 4_000), (ox + 17_600, oy + 40_000)).unwrap();
    let names: Vec<&str> = seen.nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect();
    let (at, size) = (seen.at(), seen.size());
    assert_eq!((names.as_slice(), size.0), (&["b"][..], 144));
    let params = json!({ "file": "h.lcf", "kind": "match", "selector": "step", "nodes": names, "at": [at.0, at.1], "size": [size.0, size.1] });
    let result = ok(&mut session, "structure.surround", params);
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains(&format!(" = {} {{", head.title)), "{after}");
    let written = (&result["names"]["at"], &result["names"]["size"]);
    assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{after}");
    // The command keeps a size that is too large: the least that holds the node is what the preview must not go past.
    let drawing = drawn(&mut session, "h.lcf", &after);
    let least = drawing.placed.iter().find(|placed| !placed.holds.is_empty()).unwrap().least;
    assert_eq!(least.0, 14_400, "{after}");
}

/// What enters a `handle` by its selector, and is read in its arms too, goes down from its header to its name: a vertical, which the
/// margin holds though an arm binds a value (notation 2.2). The name of the element of a `for` over an array of two dimensions, itself an
/// array, starts 4 further. The preview counts both.
#[test]
fn a_structure_drawn_where_a_value_enters_by_its_header_or_an_array_by_its_edge_is_written_as_previewed() {
    use labcraft_diagram::StructureKind::{For, Handle};
    let handle = labcraft_diagram::Head::on(Handle, "e", &[], &BTreeSet::new());
    let row = labcraft_diagram::Head { dimensions: 1, ..labcraft_diagram::Head::on(For, "row in rows", &[], &BTreeSet::new()) };
    for (head, signature, over, line) in [(handle, "e: error", "e", "    b = said(e)\n"), (row, "a: f64, rows: [f64; 2]", "rows", "    b = g(a)\n")] {
        let before = format!("labcraft 1\n\nfn h({signature}) -> () {{\n{line}}}\n\nlayout {{\n    node b at (160, 160)\n}}\n");
        let AroundB { after, previewed, written, width, least } = around_b(&before, &head, over);
        assert_eq!((written, least), (previewed, width), "{after}");
    }
}

/// The margin of a `match` is wider for the brackets of an array that enters it: the square and its terminal reach 19 inside the edge with
/// three dimensions, past the 16 where the first vertical stands (notation 2.2), so the arm starts at 32, not at 24. The preview counts it,
/// and so does it where a line names the array: it is the least that holds the node.
#[test]
fn a_match_drawn_around_a_node_that_reads_an_array_is_written_as_previewed() {
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::Match, "step", &[], &BTreeSet::new());
    let rows = [
        ("[f64]", "    b = take1(a)\n"),
        ("[f64; 2]", "    b = take2(a)\n"),
        ("[f64; 3]", "    b = take3(a)\n"),
        ("[f64; 3]", "    k = a\n    b = take3(k)\n"),
    ];
    for (ty, lines) in rows {
        let before = format!("labcraft 1\n\nfn h(a: {ty}, step: i32) -> () {{\n{lines}}}\n\nlayout {{\n    node b at (160, 160)\n}}\n");
        let AroundB { after, previewed, written, width, least } = around_b(&before, &head, "step");
        assert_eq!((written, least), (previewed, width), "{after}");
    }
}

/// A structure drawn around the node `b`, as it is previewed and as it is written.
struct AroundB {
    /// The text written.
    after: String,
    /// The corner and the size, in units.
    previewed: Value,
    written: Value,
    /// The width previewed, and the least that holds the node, since the command keeps a size that is too large.
    width: i64,
    least: i64,
}

/// [`around_b`], written where it is previewed and at the size previewed: the text written, the width previewed, and the least.
#[track_caller]
fn a_for_around_b(before: &str, head: &labcraft_diagram::Head, over: &str) -> (String, i64, i64) {
    let AroundB { after, previewed, written, width, least } = around_b(before, head, over);
    assert_eq!(written, previewed, "written, beside what is previewed: {after}");
    (after, width, least)
}

/// A structure of head `head`, over `over`, drawn around `b`, a node of the function `h` of `before` placed at (160, 160), between two
/// corners over its block alone. `before` checks without a diagnostic.
#[track_caller]
fn around_b(before: &str, head: &labcraft_diagram::Head, over: &str) -> AroundB {
    let (mut session, memory) = session();
    memory.put("/p/make.lcf", "labcraft 1\n\nfn make(a: [f64]) -> (xs: [f64]) {\n    xs = a\n}\n");
    memory.put("/p/Limits.lct", "labcraft 1\n\ntype Limits = struct { low: f64[V] }\n");
    memory.put("/p/volts.lcf", "labcraft 1\n\nfn volts(x: f64[V]) -> (y: f64[V]) {\n    y = x\n}\n");
    memory.put("/p/ratio.lcf", "labcraft 1\n\nfn ratio(x: f64[mV/V]) -> (y: f64[mV/V]) {\n    y = x\n}\n");
    memory.put("/p/said.lcf", "labcraft 1\n\nfn said(e: error) -> (y: f64) {\n    y = 0.0\n}\n");
    for (name, ty) in [("take1", "[f64]"), ("take2", "[f64; 2]"), ("take3", "[f64; 3]")] {
        let taken = format!("labcraft 1\n\nfn {name}(a: {ty}) -> (y: f64) {{\n    y = 0.0\n}}\n");
        memory.put(format!("/p/{name}.lcf"), taken.as_str());
    }
    memory.put("/p/h.lcf", before);
    let report = ok(&mut session, "library.check", json!({}));
    let found: Vec<&Value> = report["diagnostics"].as_array().unwrap().iter().filter(|found| found["file"] == "h.lcf").collect();
    assert!(found.is_empty(), "{before}{found:?}");
    let drawing = drawn(&mut session, "h.lcf", before);
    let (ox, oy) = drawing.bodies[0].origin;
    let seen = labcraft_diagram::surrounding(&drawing, head, 0, (ox + 17_600, oy + 4_000), (ox + 17_600, oy + 30_000)).unwrap();
    let names: Vec<&str> = seen.nodes.iter().map(|&node| drawing.placed[node].name.as_str()).collect();
    assert_eq!(names, ["b"]);
    let (at, size) = (seen.at(), seen.size());
    let reads = if head.kind == labcraft_diagram::StructureKind::For { "over" } else { "selector" };
    let mut params = json!({ "file": "h.lcf", "kind": head.kind.keyword(), "nodes": names, "at": [at.0, at.1], "size": [size.0, size.1] });
    params[reads] = json!(over);
    let result = ok(&mut session, "structure.surround", params);
    let after = text(&memory, "/p/h.lcf");
    let least = drawn(&mut session, "h.lcf", &after).placed.iter().find(|placed| !placed.holds.is_empty() && placed.body == 0).unwrap().least;
    AroundB {
        after,
        previewed: json!([[at.0, at.1], [size.0, size.1]]),
        written: json!([result["names"]["at"], result["names"]["size"]]),
        width: size.0,
        least: least.0 / 100,
    }
}

/// The size of a `for` around one node counts the unit that the terminal of its element shows, which the type of its array
/// writes. By hand from notation 2.1 and 2.2: a character is 6.02 wide at the size of 10 (1233 / 2048 of it) and 5.42 at 9, the
/// size of a unit. From the left edge, 16, the label of the element, 8, the channel of the wire of `a`, 16, and the half terminal
/// of `b`, 3, give where the block starts, on the grid of 8; then come its 40, the half terminal of its output, 3, and a channel
/// of 16, on the grid again.
/// - `x [V]` is 6.02, 4 and 16.26 wide, 26.28: 69.28, 72, then 131, 136.
/// - `x [mm/m]`, since `mV/V` has no name and an element is a name of the body, which no type writes (spec 3.3), is 6.02, 4 and 32.51 wide, 42.53: 85.53, 88,
///   then 147, 152.
///
/// The name `x` alone would give 49.02, 56, then 115, 120.
#[test]
fn a_for_drawn_on_a_wire_around_a_node_counts_the_unit_of_its_element() {
    let taken = BTreeSet::from(["a", "b", "xs"].map(str::to_owned));
    for (written, shown, wanted) in [("V", "V", 136), ("mV/V", "mm/m", 152)] {
        let before =
            format!("labcraft 1\n\nfn h(a: f64, xs: [f64[{written}]]) -> () {{\n    b = g(a)\n}}\n\nlayout {{\n    node b at (160, 160)\n}}\n");
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", before.as_str());
        let drawing = drawn(&mut session, "h.lcf", &before);
        let xs = drawing.ports.iter().find(|port| port.frame && !port.input && port.caption == "xs").unwrap();
        assert_eq!(drawing.types[xs.ty.unwrap()], format!("[f64[{written}]]"));
        let mut head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "x in xs", &[], &taken);
        head.unit = Some(shown.to_owned());
        let (after, width, least) = a_for_around_b(&before, &head, "xs");
        assert!(after.contains(" = for x in xs {"), "{after}");
        assert_eq!((width, least), (wanted, wanted), "{after}");
    }
}

/// The size of a `for` around one node that reads a wire by a second name counts the notch of that name. By hand as above: 16, the
/// 6.02 of `x` or of `k`, 8, 16 and 3 are 49.02, so the block starts at 56; then come its 40, 3 and 16, 115, so 120 on the grid of 8. The
/// notch written shows what the line of `k` reads, `a`, as wide. No notch would leave out the channel of 16: 33.02, 40, then 99, 104.
#[test]
fn a_for_drawn_around_a_node_that_reads_a_second_name_is_written_as_previewed() {
    let before = "labcraft 1\n\nfn h(a: f64, xs: [f64]) -> () {\n    k = a\n    b = g(k)\n}\n\nlayout {\n    node b at (160, 160)\n}\n";
    let taken = BTreeSet::from(["a", "b", "k", "xs"].map(str::to_owned));
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "x in xs", &[], &taken);
    let (after, width, least) = a_for_around_b(before, &head, "xs");
    assert!(after.contains(" = for x in xs {") && after.contains("    k = a\n"), "{after}");
    assert_eq!((width, least), (120, 120), "{after}");
}

/// The preview of a `for` around one node has the size of the frame written, whatever a line names what crosses its edge (notation 2.7, "The
/// preview is the frame itself"): the notch of a second name shows what its line reads, shorter or longer than that name, with the unit of
/// the value. A line reads too: in the structure surrounded, what enters; outside, what the node gives. `tight`: the width previewed is the
/// least that holds the node too, since the command keeps a preview that is too large; not where the pill of a field stands before the
/// node, which goes out to the edge with its wire, nor where the node is a structure or gives its value.
#[test]
fn a_for_drawn_where_a_line_names_what_crosses_it_is_written_as_previewed() {
    let match_b = "    b = match on {\n        true => {\n            k = ambient_level\n            t = g(k)\n            yield t\n        }\n        false => yield 0.0\n    }\n";
    let rows = [
        ("ambient_level: f64", "    k = ambient_level\n    b = g(k)\n", true),
        ("a: f64", "    ambient_level = a\n    b = g(ambient_level)\n", true),
        ("a: f64[V]", "    k = a\n    b = volts(k)\n", true),
        ("limits: Limits", "    k = limits.low\n    b = volts(k)\n", false),
        ("on: bool, ambient_level: f64", match_b, false),
        ("a: f64", "    b = g(a)\n    k = b\n    c = g(k)\n", false),
        // The units as the types write them (spec 3.3): an input enters by its name, what the call gives leaves by the name of the line.
        ("a: f64[mV/V]", "    k = a\n    b = ratio(k)\n", true),
        ("a: f64[mV/V]", "    b = ratio(a)\n    c = ratio(b)\n", false),
    ];
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "x in xs", &[], &BTreeSet::new());
    let mut differ = Vec::new();
    for (signature, lines, tight) in rows {
        let before = format!("labcraft 1\n\nfn h({signature}, xs: [f64]) -> () {{\n{lines}}}\n\nlayout {{\n    node b at (160, 160)\n}}\n");
        let AroundB { after, previewed, written, width, least } = around_b(&before, &head, "xs");
        if written != previewed || least > width || (tight && least != width) {
            differ.push(format!("previewed {previewed}, written {written}, at least {least} wide: {after}"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// A `for` over an output without a name, around one node: the command names the output first, and the title and the size are
/// those previewed. By hand from commands.md 9.6 and N-14: `xs` is taken, so the output is `xs2`, which has no final `s`, and the
/// element is `item`, 24.08 wide. From the left edge, 16, that name, 8, the channel of the wire of `a`, 16, and the half terminal
/// of `b`, 3, are 67.08, so the block starts at 72 on the grid of 8; its 40, the half terminal of its output, 3, and a channel of
/// 16 make 131, 136 on the grid.
#[test]
fn a_for_drawn_on_an_output_without_a_name_around_a_node_is_written_as_previewed() {
    let before = "labcraft 1\n\nfn h(a: f64, xs: [f64]) -> () {\n    b = g(a)\n    #n: _ = make(xs)\n}\n\nlayout {\n    node #n at (160, 400)\n    node b at (160, 160)\n}\n";
    let taken = BTreeSet::from(["a", "b", "n", "xs"].map(str::to_owned));
    let head = labcraft_diagram::Head::on(labcraft_diagram::StructureKind::For, "item in xs2", &[], &taken);
    let (after, width, least) = a_for_around_b(before, &head, "#n.xs");
    assert!(after.contains(&format!(" = {} {{", head.title)) && after.contains(" xs2 = make(xs)\n"), "{after}");
    assert_eq!((width, least), (136, 136), "{after}");
}

/// `structure.surround` on `err.err`, the output of a node that has the name `err`, as an input of the function has: by hand from
/// commands.md 9.6, only an output without a name gets one, so the node keeps its line and the `handle` is written on `err`.
#[test]
fn a_handle_on_an_output_that_has_a_name_gives_it_no_other() {
    let before = "labcraft 1\n\nuse time\n\nfn h(err: error = none) -> (err: error) {\n    err = time.wait(3 s, err: err)\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", before);
    ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "kind": "handle", "selector": "err.err" }));
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains(" = handle err {") && after.contains("    err = time.wait(3 s, err: err)\n"), "{after}");
}

/// A structure chosen from a wire and drawn around nodes with open wires: it holds their ends as previewed, and they go with
/// their nodes (commands.md 9.11); the open wire of the value that its head reads, an input, stays outside.
#[test]
fn a_structure_drawn_on_a_wire_takes_the_open_wires_of_its_nodes() {
    use labcraft_diagram::StructureKind::{For, Match};
    let given = GAINED.replace("offset: f64)", "offset: f64, on: bool, readings: [f64])").replace(
        "    node value at (320, 168)\n",
        "    node value at (320, 168)\n    wire gained -> ? via (216, 232) at (240, 264)\n    wire on -> ? at (40, 400)\n    wire value -> ? at (480, 264)\n",
    );
    let cases =
        [(Match, "match", "selector", "on", "match on", &["true", "false"][..]), (For, "for", "over", "readings", "for reading in readings", &[])];
    for (kind, word, key, reads, title, tabs) in cases {
        for (from, to) in [((96, 48), (456, 280)), ((136, 152), (400, 216))] {
            let (mut session, memory) = session();
            memory.put("/p/h.lcf", given.as_str());
            let before = drawn(&mut session, "h.lcf", &given);
            let head = labcraft_diagram::Head {
                kind,
                title: title.to_owned(),
                tabs: tabs.iter().map(|&tab| tab.to_owned()).collect(),
                channel: false,
                unit: None,
                dimensions: 0,
            };
            let (ox, oy) = before.bodies[0].origin;
            let point = |(x, y): (i64, i64)| (ox + x * 100, oy + y * 100);
            let seen = labcraft_diagram::surrounding(&before, &head, 0, point(from), point(to)).unwrap();
            let (at, size) = (seen.at(), seen.size());
            let names: Vec<&str> = seen.nodes.iter().map(|&node| before.placed[node].name.as_str()).collect();
            let mut params = json!({ "file": "h.lcf", "kind": word, "nodes": names, "at": [at.0, at.1], "size": [size.0, size.1] });
            params[key] = json!(reads);
            let result = ok(&mut session, "structure.surround", params);
            let after = text(&memory, "/p/h.lcf");
            let written = (&result["names"]["at"], &result["names"]["size"]);
            assert_eq!(written, (&json!([at.0, at.1]), &json!([size.0, size.1])), "{word} {from:?}: {after}");
            // The value that the structure gives takes a name of its own inside, and its open wire with it.
            for wire in ["    wire gained -> ? via (", "    wire on -> ? at (40, 400)\n", "    wire value2 -> ? at ("] {
                assert_eq!(after.matches(wire).count(), 1, "{word} {from:?}: {wire} in {after}");
            }
            assert_eq!(after.matches(" -> ? ").count(), 3, "{word} {from:?}: {after}");
            ok(&mut session, "history.undo", json!({}));
            assert_eq!(text(&memory, "/p/h.lcf"), given, "{word} {from:?}");
        }
    }
}

/// Scenarios 9 and 11 of acceptance-0.8.0.md: the texts of the arms of an `events`, by commands alone. A number comes with its
/// value, a button without; a value taken away leaves a hole where it was read, and its wires leave `layout` with it
/// (commands.md 6.7, 9.1). By hand from spec 5.2 and 6.5; `check` says the holes alone.
#[test]
fn the_arms_of_an_events_come_and_lose_their_value_by_commands() {
    let (mut session, memory) = session();
    let layout = "\nlayout {\n    node seen at (40, 40)\n    wire v -> ? at (200, 120)\n}\n";
    let program = |arms: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn bench() -> (seen: f64) {{\n    seen = events {{\n{arms}    }}\n}}\n\npanel {{\n    control gain: numeric(default: 0.0)\n    control stop: button\n    control voltage: numeric(default: 0.0)\n}}\n"
        )
    };
    let first =
        |head: &str, read: &str| format!("        {head} => {{\n            twice = core.mul({read}, 2.0)\n            yield twice\n        }}\n");
    let before = format!("{}{layout}", program(&first("voltage(v)", "v")));
    memory.put("/p/bench.lcf", before.as_str());
    let on = |more: Value| {
        let mut params = json!({ "file": "bench.lcf", "structure": "seen" });
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        params
    };
    let more = ["gain(x)", "stop", "timeout 1 s"];
    let mut arms = first("voltage(v)", "v");
    for arm in more {
        let result = ok(&mut session, "structure.add_arm", on(json!({ "patterns": arm })));
        assert_eq!(result["names"]["arm"], json!(arm));
        arms.push_str(&format!("        {arm} => yield ?\n"));
        assert_eq!(text(&memory, "/p/bench.lcf"), format!("{}{layout}", program(&arms)));
    }
    ok(&mut session, "structure.set_patterns", on(json!({ "arm": "voltage(v)", "patterns": "voltage" })));
    let without = program(&arms.replace(&first("voltage(v)", "v"), &first("voltage", "?")));
    assert_eq!(text(&memory, "/p/bench.lcf"), format!("{without}\nlayout {{\n    node seen at (40, 40)\n}}\n"));
    let report = ok(&mut session, "library.check", json!({}));
    let found: Vec<&str> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|found| found["file"] == "bench.lcf")
        .filter_map(|found| found["code"].as_str())
        .collect();
    assert_eq!(found, ["LC2101"; 4], "{report}");
    for _ in 0..4 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/bench.lcf"), before);
}

/// The first wire of a `match` with the arm `_` alone (commands.md 9.11), one batch: an open wire of that arm stays in it, and
/// the open wire of the value wired stays too.
#[test]
fn the_first_wire_of_a_match_keeps_the_open_wires() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> () {\n    #m: _ = match ? {\n        _ => {\n            a = core.neg(x)\n        }\n    }\n}\n\nlayout {\n    node #m at (40, 40)\n    wire a -> ? at (200, 120)\n    wire on -> ? at (40, 300)\n}\n";
    memory.put("/p/h.lcf", before);
    let commands = json!([
        { "id": "wire.connect", "params": { "file": "h.lcf", "from": "on", "to": "#m" } },
        { "id": "structure.set_patterns", "params": { "file": "h.lcf", "structure": "#m", "arm": "_", "patterns": "true" } },
        { "id": "structure.add_arm", "params": { "file": "h.lcf", "structure": "#m", "patterns": "false" } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = before
        .replace("match ? {", "match on {")
        .replace("        _ => {", "        true => {")
        .replace("            a = core.neg(x)\n        }\n", "            a = core.neg(x)\n        }\n        false => {\n        }\n");
    assert_eq!(text(&memory, "/p/h.lcf"), after);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// Commands.md 9.6, "An output without a name": `node.output` gives it one (N-14), and the arms are those of its type;
/// empty, and around a node that reads it.
#[test]
fn a_structure_starts_from_an_output_that_has_no_name() {
    let (mut session, memory) = session();
    memory.put(
        "/p/both.lcf",
        "labcraft 1\n\nuse core\n\nfn both(x: f64) -> (low: bool, high: bool) {\n    low = core.lt(x, 1.0)\n    high = core.gt(x, 2.0)\n}\n",
    );
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> () {\n    a = core.neg(x)\n    low, _ = both(x)\n}\n";
    let arms =
        |first: &str| format!("    #match_node: _ = match high {{\n        true => {{\n{first}        }}\n        false => {{\n        }}\n    }}\n");
    for (nodes, after) in [
        (json!([]), format!("    a = core.neg(x)\n    low, high = both(x)\n{}}}\n", arms(""))),
        (json!(["a"]), format!("    low, high = both(x)\n{}}}\n", arms("            a = core.neg(x)\n"))),
    ] {
        memory.put("/p/h.lcf", before);
        ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "kind": "match", "selector": "low.high", "nodes": nodes }));
        let found = text(&memory, "/p/h.lcf");
        let body = found.split("\nlayout {").next().unwrap();
        assert_eq!(body, format!("labcraft 1\n\nuse core\n\nfn h(x: f64) -> () {{\n{after}"), "{nodes}");
    }
    // A file written by hand, its blank lines and its lines out of order: the type is that of the value all the same.
    let by_hand = "labcraft 1\nuse core\n\n\n\nfn h(x: f64) -> () {\n\n    b = core.neg(a)\n\n\n    a = core.neg(x)\n    low, _ = both(x)\n}\n";
    memory.put("/p/h.lcf", by_hand);
    ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "kind": "match", "selector": "low.high" }));
    let found = text(&memory, "/p/h.lcf");
    assert!(found.contains(&arms("")), "{found}");
    // The source of an `events`, as a wire from that output chooses it.
    memory.put(
        "/p/watch.lcf",
        "labcraft 1\n\nuse core\n\nfn watch(x: notifier<f64>) -> (count: f64, level: notifier<f64>) {\n    count = core.neg(1.0)\n    level = x\n}\n",
    );
    memory.put("/p/h.lcf", "labcraft 1\n\nfn h(x: notifier<f64>) -> () {\n    count, _ = watch(x)\n}\n");
    ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "kind": "events", "arm": "count.level(x2)" }));
    let found = text(&memory, "/p/h.lcf");
    let waits = "    count, level = watch(x)\n    #events_node: _ = events {\n        level(x2) => {\n        }\n    }\n";
    assert!(found.contains(waits), "{found}");
    // Neither an output of the node nor a node: refused, about the parameter given.
    memory.put("/p/h.lcf", before);
    for (selector, code) in [("low.none", "edit.unknown"), ("x.low", "params.invalid")] {
        let params = json!({ "file": "h.lcf", "kind": "match", "selector": selector });
        let error = refused(&mut session, &Author::User, "structure.surround", params);
        assert_eq!((error.code, error.parameter.as_deref()), (code, Some("selector")), "{selector}");
    }
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// Scenario 3, point 5: nodes that cannot go in, and nothing is written.
#[test]
fn a_structure_that_cannot_hold_its_nodes_writes_nothing() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\nuse time\n\nfn h(x: f64) -> (y: f64, err: error) {\n    #first: e1 = time.wait(1 s)\n    a = core.neg(x)\n    b = core.abs(a)\n    err = time.wait(2 s, after: #first)\n    y = core.add(a, b)\n}\n";
    memory.put("/p/h.lcf", before);
    let author = Author::User;
    let mut asked = |nodes: Value| {
        let params = json!({ "file": "h.lcf", "kind": "match", "selector": "?", "nodes": nodes, "at": [0, 0], "size": [400, 200] });
        let error = refused(&mut session, &author, "structure.surround", params);
        (error.code, error.message)
    };
    let waited = asked(json!(["#first"]));
    assert!(waited.0 == "params.invalid" && waited.1.contains("R-17"), "{waited:?}");
    // `b`, between `a` and `y`, reads the one and is read by the other.
    assert_eq!(asked(json!(["a", "y"])).0, "wire.cycle");
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// Scenario 3, point 4, and 11: the first wire of a `match` on a hole and the arms that it brings, in one batch, so one
/// step; the nodes of `_` stay in the first.
#[test]
fn the_first_wire_of_a_match_brings_its_arms() {
    let (mut session, memory) = session();
    memory.put("/p/Mode.lct", "labcraft 1\n\ntype Mode = enum {\n    Fast\n    Slow\n}\n");
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool, mode: Mode) -> (y: f64) {\n    y = match ? {\n        _ => {\n            a = core.neg(x)\n            yield a\n        }\n    }\n}\n";
    memory.put("/p/h.lcf", before);
    let after = |selector: &str, first: &str, second: &str| {
        before
            .replace("match ?", &format!("match {selector}"))
            .replace("        _ =>", &format!("        {first} =>"))
            .replace("        }\n    }\n", &format!("        }}\n        {second} => yield ?\n    }}\n"))
    };
    for (selector, first, second) in [("on", "true", "false"), ("mode", "Mode.Fast", "Mode.Slow")] {
        let commands = json!([
            { "id": "wire.connect", "params": { "file": "h.lcf", "from": selector, "to": "y.0" } },
            { "id": "structure.set_patterns", "params": { "file": "h.lcf", "structure": "y", "arm": "_", "patterns": first } },
            { "id": "structure.add_arm", "params": { "file": "h.lcf", "structure": "y", "patterns": second } },
        ]);
        ok(&mut session, "commands.batch", json!({ "commands": commands }));
        assert_eq!(text(&memory, "/p/h.lcf"), after(selector, first, second));
        ok(&mut session, "history.undo", json!({}));
        assert_eq!(text(&memory, "/p/h.lcf"), before);
    }
}

/// A corner far past the nodes goes back to hold them (commands.md 9.6), and so does one that leaves out the waypoint of a
/// wire that goes in with them; the size grows by as much.
#[test]
fn a_corner_past_the_nodes_goes_back_to_hold_them() {
    let (mut session, memory) = session();
    let wired =
        GAINED.replace("    node value at (320, 168)\n", "    node value at (320, 168)\n    wire gained -> value.a via (80, 144) (80, 136)\n");
    for (before, at) in [(GAINED.to_owned(), [900_000, 900_000]), (wired, [136, 40])] {
        memory.put("/p/h.lcf", before.as_str());
        let params = json!({ "file": "h.lcf", "kind": "match", "selector": "?", "nodes": ["gained", "value"], "at": at, "size": [320, 240] });
        let result = ok(&mut session, "structure.surround", params);
        let after = text(&memory, "/p/h.lcf");
        let (x, y) = (result["names"]["at"][0].as_i64().unwrap(), result["names"]["at"][1].as_i64().unwrap());
        let (w, h) = (result["names"]["size"][0].as_i64().unwrap(), result["names"]["size"][1].as_i64().unwrap());
        assert!(after.contains(&format!("node value at ({x}, {y})\n")) && after.contains(&format!("frame value size ({w}, {h})\n")), "{after}");
        // Its other corner stays.
        assert!(x + w >= at[0] + 320 && y + h >= at[1] + 240, "{at:?}: {after}");
        let drawing = drawn(&mut session, "h.lcf", &after);
        let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
        assert_eq!(labcraft_diagram::short_of(&drawing, structure), (0, 0), "{after}");
        let (left, ox) = (drawing.placed[structure].x, drawing.bodies[0].origin.0);
        let node = drawing.placed.iter().find(|placed| placed.name == "gained").unwrap();
        assert_eq!((node.x - ox) / 100, 160, "{after}");
        assert!(left < node.x && (!before.contains("via") || left <= ox + 8_000), "{after}");
    }
}

/// A node is found in the drawing by its line, whatever names it: a label, which the drawing gives after the name of the line,
/// or a name that two arms bear. It does not move, with a corner and a size or without, and the size holds it.
#[test]
fn a_node_with_a_label_or_a_name_of_two_arms_stays_where_it_is() {
    let labelled = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> () {\n    #q: a = core.neg(x)\n}\n\nlayout {\n    node #q at (160, 160)\n}\n";
    let twice = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> () {\n    #m: _ = match on {\n        true => {\n            a = core.neg(x)\n        }\n        false => {\n            #b: a = core.abs(x)\n        }\n    }\n}\n\nlayout {\n    node #b at (160, 160)\n}\n";
    for (before, node) in [(labelled, "#q"), (twice, "#b")] {
        for place in [json!({}), json!({ "at": [152, 152], "size": [8, 8] })] {
            let (mut session, memory) = session();
            memory.put("/p/h.lcf", before);
            // Where the node is in the frame that held it before, in units; and what its new structure lacks to hold it.
            let stands = |session: &mut Session, text: &str, surrounded: bool| {
                let drawing = drawn(session, "h.lcf", text);
                let label = format!("{node}: ");
                let line = text.lines().position(|line| line.trim_start().starts_with(&label)).unwrap() as u32 + 1;
                let found = drawing.placed.iter().find(|placed| placed.line == line).unwrap();
                let holder = drawing.bodies[found.body].owner.filter(|_| surrounded);
                let (ox, oy) = drawing.bodies[holder.map_or(found.body, |holder| drawing.placed[holder].body)].origin;
                let short = holder.map(|holder| labcraft_diagram::short_of(&drawing, holder));
                (((found.x - ox) / 100, (found.y + found.over - oy) / 100), short)
            };
            assert_eq!(stands(&mut session, before, false), ((160, 160), None));
            let mut params = json!({ "file": "h.lcf", "kind": "match", "selector": "?", "nodes": [node] });
            for (key, value) in place.as_object().unwrap() {
                params[key] = value.clone();
            }
            let result = ok(&mut session, "structure.surround", params);
            let after = text(&memory, "/p/h.lcf");
            let (now, short) = stands(&mut session, &after, true);
            assert_eq!(now, (160, 160), "{place}: {after}");
            if place != json!({}) {
                assert_eq!(short, Some((0, 0)), "{after}");
                let size = result["names"]["size"].as_array().unwrap();
                let structure = result["names"]["structure"].clone();
                // What `frame.resize` takes as the least is under what was written.
                let resized = json!({ "file": "h.lcf", "inside": structure, "size": size });
                ok(&mut session, "frame.resize", resized);
            }
        }
    }
}

/// Scenario 5 of acceptance-0.8.0.md through commands alone, its points 3, 5 and 7: an open wire is written, `check` says
/// `LC5025` and the run is refused; the file opened again keeps it; it follows a rename and goes with its node; undo gives
/// back the file byte for byte.
#[test]
fn a_wire_left_open_is_refused_by_a_run_and_undone_byte_for_byte() {
    let (mut session, memory) = session();
    // Not canonical, so that undo shows it gives back the bytes.
    let loose = "labcraft 1\n\nuse core\n\nfn h(x: f64 = 1.0) -> (y: f64) {\n  a =  core.neg(x)\n  y = core.abs( a )\n}\n";
    let canonical = |name: &str, rest: &str| {
        format!("labcraft 1\n\nuse core\n\nfn h(x: f64 = 1.0) -> (y: f64) {{\n    {name} = core.neg(x)\n    y = core.abs({name})\n}}\n{rest}")
    };
    memory.put("/p/h.lcf", loose);
    let left = ok(&mut session, "wire.leave", json!({ "file": "h.lcf", "from": "a", "at": [220, 96], "via": [[110, 56], [110, 96]] }));
    let open = canonical("a", "\nlayout {\n    wire a -> ? via (110, 56) (110, 96) at (220, 96)\n}\n");
    assert_eq!(text(&memory, "/p/h.lcf"), open);
    assert_eq!(left["names"], json!({ "wire": "a -> ?" }));
    let codes = |result: &Value| -> Vec<String> {
        result["diagnostics"].as_array().into_iter().flatten().filter_map(|found| Some(found["code"].as_str()?.to_owned())).collect()
    };
    assert_eq!(codes(&left), ["LC5025"], "{left}");
    let run = ok(&mut session, "run.start", json!({ "function": "h", "trace": "none" }));
    assert_eq!(codes(&run["check"]), ["LC5025"], "{run}");
    assert!(run["outputs"].as_array().is_none_or(Vec::is_empty), "nothing ran: {run}");
    // Opened again, the file still has it.
    let ws: Arc<dyn Workspace> = memory.clone();
    let mut again = Session::new(ws, config(Vec::new()), false).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(codes(&ok(&mut again, "library.check", json!({}))), ["LC5025"]);

    ok(&mut session, "value.rename", json!({ "file": "h.lcf", "value": "a", "name": "b" }));
    assert_eq!(text(&memory, "/p/h.lcf"), canonical("b", "\nlayout {\n    wire b -> ? via (110, 56) (110, 96) at (220, 96)\n}\n"));
    ok(&mut session, "node.delete", json!({ "file": "h.lcf", "nodes": ["b"] }));
    assert!(!text(&memory, "/p/h.lcf").contains("layout"), "{}", text(&memory, "/p/h.lcf"));
    for _ in 0..3 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/h.lcf"), loose);
}

/// Taken up and wired (commands.md 9.11, "What a gesture calls"): one batch, so one step, and no `?` left.
#[test]
fn an_open_wire_is_wired_in_one_step() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    y = core.abs(?)\n}\n\nlayout {\n    wire a -> ? via (110, 56) at (220, 96)\n}\n";
    memory.put("/p/h.lcf", before);
    let commands = json!([
        { "id": "wire.disconnect", "params": { "file": "h.lcf", "wire": "a -> ?", "at": [220, 96] } },
        { "id": "wire.connect", "params": { "file": "h.lcf", "from": "a", "to": "y.x" } },
        { "id": "wire.route", "params": { "file": "h.lcf", "wire": "a -> y.x", "via": [[110, 56]] } },
    ]);
    ok(&mut session, "commands.batch", json!({ "commands": commands }));
    let after = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    y = core.abs(a)\n}\n\nlayout {\n    wire a -> y via (110, 56)\n}\n";
    assert_eq!(text(&memory, "/p/h.lcf"), after);
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// `node.resize` through the session (commands.md 9.11): a constant placed automatically is fixed where it is drawn.
#[test]
fn a_constant_is_enlarged_where_it_stands() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse array\n\nfn h() -> (n: i32) {\n  names =  [\"a\", \"b\"]\n  n = array.len(names)\n}\n";
    memory.put("/p/h.lcf", before);
    let result = ok(&mut session, "node.resize", json!({ "file": "h.lcf", "node": "names", "size": [96, 48] }));
    assert_eq!(result["names"]["node"], "names");
    let sized = text(&memory, "/p/h.lcf");
    let entry = sized.lines().find(|line| line.contains("node names at (")).unwrap_or_else(|| panic!("{sized}")).to_owned();
    assert!(entry.ends_with(") size (96, 48)"), "{entry}");
    assert_eq!(result["summary"]["errors"], 0, "{result}");
    ok(&mut session, "node.resize", json!({ "file": "h.lcf", "node": "names", "size": null }));
    assert_eq!(text(&memory, "/p/h.lcf"), sized.replace(" size (96, 48)", ""));
    let missing = refused(&mut session, &Author::User, "node.resize", json!({ "file": "h.lcf", "node": "names" }));
    assert_eq!(missing.code, "params.missing");
    ok(&mut session, "history.undo", json!({}));
    ok(&mut session, "history.undo", json!({}));
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// Which constant has a size (spec 11): `node.resize` takes the ones that `check` takes, and refuses the ones whose `size` is
/// `LC5004`. The answers are those of the spec: a text, or an array whose elements are constants or names of constants (5.1).
#[test]
fn node_resize_and_check_agree_on_what_has_a_size() {
    let cases = [
        ("\"a\"", true),
        ("[\"a\", \"b\"]", true),
        ("[[1.0, 2.0], [3.0, 4.0]]", true),
        ("[one, 2.0]", true),
        ("[two, 2.0]", true),
        ("2.0", false),
        ("true", false),
        ("[v, 2.0]", false),
        ("[one, w]", false),
    ];
    for (value, has) in cases {
        let program = |size: &str| {
            format!(
                "labcraft 1\n\nuse core\n\nfn h(v: f64) -> (y: f64) {{\n    k = {value}\n    one = 1.0\n    two = one\n    w = core.neg(v)\n    y = core.abs(w)\n}}\n\nlayout {{\n    node k at (24, 40){size}\n}}\n"
            )
        };
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", program(" size (96, 48)"));
        let checked = ok(&mut session, "library.check", json!({}));
        assert_eq!(checked["summary"]["errors"], 0, "{value}: {checked}");
        let refused_size = checked["diagnostics"].as_array().into_iter().flatten().any(|found| found["code"] == "LC5004");
        assert_eq!(!refused_size, has, "check, {value}: {checked}");
        let (mut session, memory) = self::session();
        memory.put("/p/h.lcf", program(""));
        let params = json!({ "file": "h.lcf", "node": "k", "size": [96, 48] });
        if has {
            ok(&mut session, "node.resize", params);
            assert!(text(&memory, "/p/h.lcf").contains("node k at (24, 40) size (96, 48)"), "{value}");
        } else {
            assert_eq!(refused(&mut session, &Author::User, "node.resize", params).code, "params.invalid", "{value}");
        }
    }
}

/// A structure copied with an open wire at its head: each copy keeps its own (commands.md 9.11), so each has a frame.
#[test]
fn a_loop_copied_takes_its_open_wires_with_it() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(v: [f64]) -> (y: [f64]) {\n    y = for e in v {\n        a = core.abs(e)\n        collect a\n    }\n}\n\nlayout {\n    wire e -> ? via (40, 40) at (90, 90)\n}\n";
    memory.put("/p/h.lcf", before);
    let copied = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["y"] }));
    let pasted = ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": copied["text"], "at": [0, 300] }));
    let after = text(&memory, "/p/h.lcf");
    for expected in
        ["for e in v {", "for e2 in ", "core.abs(e2)", "    wire e -> ? via (40, 40) at (90, 90)\n", "    wire e2 -> ? via (40, 40) at (90, 90)\n"]
    {
        assert_eq!(after.matches(expected).count(), 1, "{expected}: {after}");
    }
    assert!(pasted["renamed"].as_array().unwrap().iter().any(|renamed| renamed["from"] == "e" && renamed["to"] == "e2"), "{pasted}");
    // A loop that binds the name of an open wire of the function gives it up too, with no open wire of its own.
    let single = "labcraft 1\n\nuse core\n\nfn h(v: [f64], x: f64) -> (y: f64) {\n    e = core.neg(x)\n    y = core.abs(e)\n}\n\nlayout {\n    wire e -> ? at (90, 90)\n}\n";
    memory.put("/p/h.lcf", single);
    let plain = copied["text"].as_str().unwrap().replace("    wire e -> ? via (40, 40) at (90, 90)\n", "");
    ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": plain, "at": [0, 300] }));
    let after = text(&memory, "/p/h.lcf");
    assert!(after.contains("for e2 in ") && after.contains("    wire e -> ? at (90, 90)\n"), "{after}");
}

/// What `check` says of the file `file`, each code with its message.
fn found_in(session: &mut Session, file: &str) -> Vec<String> {
    let report = ok(session, "library.check", json!({}));
    let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == file);
    found.map(|found| format!("{}: {}", found["code"].as_str().unwrap_or_default(), found["message"])).collect()
}

/// What `check` says of `program`, a function `h`, then the text that `fragment.copy` of `nodes` gives, and the file once that text is
/// pasted into the same function at (40, 400).
fn copied_and_pasted(program: &str, nodes: &[&str]) -> (Vec<String>, String, String) {
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", program);
    let before = found_in(&mut session, "h.lcf");
    let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": nodes }));
    let copied = result["text"].as_str().unwrap_or_default().to_owned();
    ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": copied, "at": [40, 400] }));
    (before, copied, text(&memory, "/p/h.lcf"))
}

/// A notifier and a loop that waits on it. The places are fixed, so that a copy holds none that the drawing chose.
const WAITS_ON_A_NOTIFIER: &str = "labcraft 1

use notifier

fn h(x: f64) -> (y: f64) {
    q = notifier.new(x)
    m = loop carry n = 0.0 {
        e = events {
            q(v) => yield v
        }
        next n = e
        until true
    }
    y = m
}

layout {
    node e at (16, 24)
    node m at (200, 80)
    node q at (40, 80)
}
";

/// Commands.md 6.7: "A name already taken in the function […] gets a suffix (N-14), and its readers in the fragment follow". The arm of an
/// `events` reads the notifier that it waits on by its name (spec 5.2, 6.5), so the loop pasted waits on `q2`, pasted with it. The input `x`
/// is not in the copy: the last positional argument, left out (9.1). The carry `n` and the `v` of the arm hide what has their names (R-3).
#[test]
fn a_pasted_events_waits_on_the_notifier_that_is_pasted_with_it() {
    let (before, copied, pasted) = copied_and_pasted(WAITS_ON_A_NOTIFIER, &["q", "m"]);
    assert_eq!(before, Vec::<String>::new());
    let fragment = "labcraft 1

use notifier

fn clipboard() -> () {
    q = notifier.new()
    m = loop carry n = 0.0 {
        e = events {
            q(v) => yield v
        }
        next n = e
        until true
    }
}

layout {
    node e at (16, 24)
    node m at (160, 0)
    node q at (0, 0)
}
";
    assert_eq!(copied, fragment);
    let after = "labcraft 1

use notifier

fn h(x: f64) -> (y: f64) {
    q = notifier.new(x)
    m = loop carry n = 0.0 {
        e = events {
            q(v) => yield v
        }
        next n = e
        until true
    }
    q2 = notifier.new()
    m2 = loop carry n = 0.0 {
        e2 = events {
            q2(v) => yield v
        }
        next n = e2
        until true
    }
    y = m
}

layout {
    node e at (16, 24)
    node e2 at (16, 24)
    node m at (200, 80)
    node m2 at (200, 400)
    node q at (40, 80)
    node q2 at (40, 400)
}
";
    assert_eq!(pasted, after);
}

/// The notifier is not in the copy: the arm keeps its name (commands.md 6.7, 9.1), and waits on the one of the function.
#[test]
fn a_pasted_events_waits_on_the_notifier_that_is_not_in_the_copy() {
    let (before, copied, pasted) = copied_and_pasted(WAITS_ON_A_NOTIFIER, &["m"]);
    assert_eq!(before, Vec::<String>::new());
    let fragment = "labcraft 1

fn clipboard() -> () {
    m = loop carry n = 0.0 {
        e = events {
            q(v) => yield v
        }
        next n = e
        until true
    }
}

layout {
    node e at (16, 24)
    node m at (0, 0)
}
";
    assert_eq!(copied, fragment);
    let after = "labcraft 1

use notifier

fn h(x: f64) -> (y: f64) {
    q = notifier.new(x)
    m = loop carry n = 0.0 {
        e = events {
            q(v) => yield v
        }
        next n = e
        until true
    }
    m2 = loop carry n = 0.0 {
        e2 = events {
            q(v) => yield v
        }
        next n = e2
        until true
    }
    y = m
}

layout {
    node e at (16, 24)
    node e2 at (16, 24)
    node m at (200, 80)
    node m2 at (40, 400)
    node q at (40, 80)
}
";
    assert_eq!(pasted, after);
}

/// Spec R-3: the carry `q` hides the notifier in the loop, so the arm waits on the carry, which keeps its name. Its initial value is read
/// outside the loop (spec 6.2), and follows.
#[test]
fn a_pasted_events_waits_on_the_carry_that_hides_the_notifier() {
    let waits = |m: &str, q: &str, e: &str| {
        format!(
            "    {m}, _ = loop carry n = 0.0, carry q = {q} {{\n        {e} = events {{\n            q(v) => yield v\n        }}\n        next n = {e}\n        \
             next q = q\n        until true\n    }}\n"
        )
    };
    let head = "labcraft 1\n\nuse notifier\n\nfn h(x: f64) -> (y: f64) {\n    q = notifier.new(x)\n";
    let first = waits("m", "q", "e");
    let program = format!("{head}{first}    y = m\n}}\n\nlayout {{\n    node e at (16, 24)\n    node m at (200, 80)\n    node q at (40, 80)\n}}\n");
    let (before, _, pasted) = copied_and_pasted(&program, &["q", "m"]);
    assert_eq!(before, Vec::<String>::new());
    let after = format!(
        "{head}{first}    q2 = notifier.new()\n{}    y = m\n}}\n\nlayout {{\n    node e at (16, 24)\n    node e2 at (16, 24)\n    \
         node m at (200, 80)\n    node m2 at (200, 400)\n    node q at (40, 80)\n    node q2 at (40, 400)\n}}\n",
        waits("m2", "q2", "e2")
    );
    assert_eq!(pasted, after);
}

/// Spec 6.5 and R-23: the source of an arm is an element of the panel, whatever value has its name, else the value that the body of its `events`
/// sees (R-3). The arm of a pasted `events` follows the name of that value (commands.md 6.7), and keeps that of an element, or of a value that is
/// not pasted. The text says which it is: a paste takes no `panel` section, and an element of the function that takes the text is none of the text.
#[test]
fn each_source_of_a_pasted_events_waits_on_what_it_names_in_the_text() {
    let two = "    p = notifier.new(initial: true)\n    q = notifier.new(initial: false)\n";
    let element = "\npanel {\n    control q: switch\n}\n";
    let made = |name: &str| format!("    {name} = notifier.new(initial: false)\n");
    let waits = |first: &str, sources: &[&str]| {
        let arms: String = sources.iter().map(|source| format!("            {source}(v) => yield v\n")).collect();
        format!("    #w: _ = loop {{\n{first}        stop = events {{\n{arms}        }}\n        until stop\n    }}\n")
    };
    let hides = |name: &str| waits(&format!("        {name} = notifier.new(initial: true)\n"), &[name]);
    let deep = |source: &str| {
        format!(
            "    #w: _ = loop {{\n        #inner: _ = loop {{\n            stop = events {{\n                {source}(v) => yield v\n            }}\n            \
             until stop\n        }}\n        until true\n    }}\n"
        )
    };
    let carries = |name: &str| {
        let head = format!("    w = loop carry {name} = ? {{\n");
        waits("", &[name, "q2"])
            .replace("    #w: _ = loop {\n", &head)
            .replace("        until", &format!("        next {name} = {name}\n        until"))
    };
    let q = made("q");
    let mut wrong = Vec::new();
    // The lines and the panel of the function that takes the text, then the signature, the lines and the panel of the text, and the lines pasted.
    for (case, (lines, panel), (signature, copied, of_the_text), pasted) in [
        (
            "an arm on the notifier pasted beside an arm on another",
            (two, ""),
            ("() -> ()", format!("{q}{}", waits("", &["p", "q"])), ""),
            format!("{}{}", made("q2"), waits("", &["p", "q2"])),
        ),
        ("two bodies deep", (two, ""), ("() -> ()", format!("{q}{}", deep("q")), ""), format!("{}{}", made("q2"), deep("q2"))),
        // One name of the text takes one new name, in each body that binds it.
        (
            "a line of the loop that hides the notifier",
            (two, ""),
            ("() -> ()", format!("{q}{}", hides("q")), ""),
            format!("{}{}", made("q2"), hides("q2")),
        ),
        // `q2` is taken in the text, so `q` takes `q3`, and no arm takes a new name twice.
        (
            "a notifier of the text that has the first suffix",
            (two, ""),
            ("() -> ()", format!("{q}    q2 = notifier.new(initial: true)\n{}", waits("", &["q", "q2"])), ""),
            format!("    q2 = notifier.new(initial: true)\n{}{}", made("q3"), waits("", &["q3", "q2"])),
        ),
        // The text has no line `q2`: that arm keeps its name, and no value pasted takes the name.
        (
            "an arm on a notifier that has the first suffix, and is not in the text",
            (two, ""),
            ("() -> ()", format!("{q}{}", waits("", &["q", "q2"])), ""),
            format!("{}{}", made("q3"), waits("", &["q3", "q2"])),
        ),
        ("the same, beside a carry that gives up its name to an element", ("", element), ("() -> ()", carries("q"), ""), carries("q3")),
        (
            "an element of the function that takes the text",
            ("", element),
            ("() -> ()", format!("{q}{}", waits("", &["q"])), ""),
            format!("{}{}", made("q2"), waits("", &["q2"])),
        ),
        // Controls: these arms keep their names.
        (
            "an element of the panel of the text",
            ("", element),
            ("() -> ()", format!("{q}{}", waits("", &["q"])), element),
            format!("{}{}", made("q2"), waits("", &["q"])),
        ),
        // A reader of the name of an input and an output reads the input (R-2), and no input is pasted.
        (
            "an input of the text that has the name of its output",
            (two, ""),
            ("(q: notifier<bool>) -> (q: notifier<bool>)", format!("{q}{}", waits("", &["q"])), ""),
            format!("{}{}", made("q2"), waits("", &["q"])),
        ),
    ] {
        let (mut session, memory) = session();
        let program = |pasted: &str| format!("labcraft 1\n\nuse notifier\n\nfn h(x: f64) -> (y: f64) {{\n{lines}{pasted}    y = x\n}}\n{panel}");
        memory.put("/p/h.lcf", program(""));
        let fragment = format!("labcraft 1\n\nuse notifier\n\nfn g{signature} {{\n{copied}}}\n{of_the_text}");
        let result = session.execute("fragment.paste", &json!({ "file": "h.lcf", "text": fragment, "at": [40, 400] }));
        let after = text(&memory, "/p/h.lcf");
        if after != program(&pasted) {
            wrong.push(format!("=== {case}: refused {:?}\n{after}", result.err()));
        }
    }
    assert!(wrong.is_empty(), "{} of 9 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// Spec R-2: an arm that waits on `q`, an input and an output of the function, waits on the input, and nothing reads the line that gives the output.
/// The text of a copy has no input (commands.md 6.7), so that line takes a suffix there, with its place and its routes. The route of the input
/// stays behind. Pasted into the function, the arm waits on the input; in another one, its name waits for a notifier (9.1).
#[test]
fn a_copy_keeps_an_arm_on_the_input_apart_from_the_line_of_the_output_of_its_name() {
    let (mut session, memory) = session();
    let event = |e: &str| format!("    {e} = events {{\n        q(v) => yield v\n    }}\n");
    let layout = |entries: &str| format!("\nlayout {{\n{entries}}}\n");
    let function = |lines: &str, entries: &str| {
        let head = "labcraft 1\n\nuse core\nuse notifier\n\nfn h(c: bool, q: notifier<bool>) -> (q: notifier<bool>, y: bool) {\n";
        format!("{head}{lines}    y = e\n}}\n{}", layout(entries))
    };
    let program = function(
        &format!("{}    k = core.not(c)\n    q = notifier.new(k)\n", event("e")),
        "    node e at (320, 80)\n    node k at (40, 80)\n    node q at (200, 80)\n    wire k -> q via (160, 96)\n    wire q -> e via (240, 160)\n",
    );
    // The arm reads the input, so its line comes before that of `q` (spec 5.2).
    memory.put("/p/h.lcf", program.as_str());
    assert_eq!((is_canonical(&program), found_in(&mut session, "h.lcf")), (true, Vec::new()));
    let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["e", "k", "q"] }));
    let copied = result["text"].as_str().unwrap_or_default().to_owned();
    let lines = format!("{}    k = core.not()\n    q2 = notifier.new(k)\n", event("e"));
    let entries = layout("    node e at (280, 0)\n    node k at (0, 0)\n    node q2 at (160, 0)\n    wire k -> q2 via (120, 16)\n");
    ok(&mut session, "fragment.paste", json!({ "file": "h.lcf", "text": copied, "at": [40, 400] }));
    ok(&mut session, "fragment.paste", json!({ "file": "f.lcf", "text": copied, "at": [0, 0] }));
    let twice = function(
        &format!("{}{}    k = core.not(c)\n    k2 = core.not()\n    q = notifier.new(k)\n    q2 = notifier.new(k2)\n", event("e"), event("e2")),
        "    node e at (320, 80)\n    node e2 at (320, 400)\n    node k at (40, 80)\n    node k2 at (40, 400)\n    node q at (200, 80)\n    \
         node q2 at (200, 400)\n    wire k -> q via (160, 96)\n    wire k2 -> q2 via (160, 416)\n    wire q -> e via (240, 160)\n",
    );
    let uses = "labcraft 1\n\nuse core\nuse notifier\n\n";
    let found = [copied, text(&memory, "/p/h.lcf"), text(&memory, "/p/f.lcf")];
    let expected = [
        format!("{uses}fn clipboard() -> () {{\n{lines}}}\n{entries}"),
        twice,
        format!("{uses}fn f(x: f64) -> (y: f64) {{\n{lines}    y = x\n}}\n{entries}"),
    ];
    assert!(found == expected, "{}", found.join("\n"));
}

/// As [`a_copy_keeps_an_arm_on_the_input_apart_from_the_line_of_the_output_of_its_name`], by the lines of the text alone: a line takes a suffix only
/// when an arm would wait on it in place of the input, and one that the text does not read.
#[test]
fn a_copy_renames_only_the_line_that_an_arm_would_wait_on() {
    let on = |sources: &[&str]| {
        let arms: String = sources.iter().map(|source| format!("        {source}(v) => yield v\n")).collect();
        format!("    e = events {{\n{arms}    }}\n")
    };
    let made = |name: &str| format!("    {name} = notifier.new(initial: false)\n");
    let own = "    #w: _ = loop {\n        q = notifier.new(initial: true)\n        stop = events {\n            q(v) => yield v\n        }\n        until stop\n    }\n";
    let mut wrong = Vec::new();
    for (case, lines, nodes, copied) in [
        ("an arm on `q2` beside it", format!("{}{}", on(&["q", "q2"]), made("q")), &["e", "q"][..], format!("{}{}", on(&["q", "q2"]), made("q3"))),
        // Controls: the text has the names of the function.
        ("the line stays behind", format!("{}{}", on(&["q"]), made("q")), &["e"], on(&["q"])),
        // Two lines have the name `q`: `@6` is the first line of the function.
        ("the arm reads a line of its loop", format!("{}{own}", made("q")), &["@6", "#w"], format!("{}{own}", made("q"))),
        ("a loop of the copy binds the name too", format!("{}{}{own}", on(&["q"]), made("q")), &["e", "#w"], format!("{}{own}", on(&["q"]))),
    ] {
        let (mut session, memory) = session();
        let head = "fn h(q: notifier<bool>, q2: notifier<bool>) -> (q: notifier<bool>)";
        let program = format!("labcraft 1\n\nuse notifier\n\n{head} {{\n{lines}}}\n");
        memory.put("/p/h.lcf", program.as_str());
        let (canonical, before) = (is_canonical(&program), found_in(&mut session, "h.lcf"));
        let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": nodes }));
        let found = result["text"].as_str().unwrap_or_default();
        if !canonical || !before.is_empty() || !found.contains(&format!("fn clipboard() -> () {{\n{copied}}}\n")) {
            wrong.push(format!("=== {case}: canonical {canonical}, before {before:?}\n{found}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 4 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// A structure `m` for each end that a wire reaches from inside (spec 11), and that end as an entry names it. The end reads the value of `a`
/// by the name `read`: `a`, or `b`, which the line `b = a` gives to its wire.
fn ends_from_inside(read: &str) -> [(&'static str, String, &'static str); 5] {
    let each = |line: &str| format!("    m = for item in [1.0, 2.0] {{\n        a = core.abs(item)\n        b = a\n        {line}\n    }}\n");
    [
        (
            "yield",
            format!(
                "    m = match c {{\n        true => {{\n            a = core.abs(1.0)\n            b = a\n            yield {read}\n        }}\n        \
                 false => yield 0.0\n    }}\n"
            ),
            "m",
        ),
        (
            "next",
            format!(
                "    m = loop carry s = 0.0 {{\n        a = core.add(s, 1.0)\n        b = a\n        next s = {read}\n        until true\n    }}\n"
            ),
            "m.s",
        ),
        ("collect", each(&format!("collect {read}")), "m"),
        ("last", each(&format!("last {read}")), "m"),
        (
            "until",
            format!("    m = loop carry s = 0.0 {{\n        a = core.lt(s, 1.0)\n        b = a\n        next s = s\n        until {read}\n    }}\n"),
            "m",
        ),
    ]
}

/// The `layout` of a structure of [`ends_from_inside`] at `m`: the node `a` and the route of its wire to the end `end`, both in the frame of
/// the structure.
fn routed_from_inside(m: &str, end: &str) -> String {
    format!("\nlayout {{\n    node a at (16, 24)\n    node m at {m}\n    wire a -> {end} via (120, 48)\n}}\n")
}

/// Spec 11: "the points after `via` are waypoints of the route, in the frame of the wire", and "a structure that moves moves what it holds, and
/// its entries do not change". The line `b = a` gives the wire of `a` a second name, so `wire a -> m` names the wire inside `m`, by whichever of its
/// two names the end reads it. A copy counts `m` from its corner, (56, 40), and leaves the points as they are. The selector `c` comes from
/// outside: a hole (commands.md 9.1).
#[test]
fn a_copy_keeps_the_route_to_an_end_that_reads_a_second_name() {
    let mut wrong = Vec::new();
    for read in ["a", "b"] {
        for (end, lines, to) in ends_from_inside(read) {
            let (mut session, memory) = session();
            memory.put("/p/h.lcf", format!("labcraft 1\n\nuse core\n\nfn h(c: bool) -> () {{\n{lines}}}\n{}", routed_from_inside("(56, 40)", to)));
            let before = found_in(&mut session, "h.lcf");
            let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["m"] }));
            let copied = result["text"].as_str().unwrap_or_default();
            let lines = lines.replace("match c", "match ?");
            let expected = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{lines}}}\n{}", routed_from_inside("(0, 0)", to));
            if !before.is_empty() || copied != expected {
                wrong.push(format!("=== `{end} {read}`: before {before:?}\n{copied}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 10 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// As [`a_copy_keeps_the_route_to_an_end_that_reads_a_second_name`], for the paste of a right copy: `m` goes to (400, 200), and the points of the
/// wire inside it stay.
#[test]
fn a_paste_keeps_the_route_to_an_end_that_reads_a_second_name() {
    let mut wrong = Vec::new();
    for read in ["a", "b"] {
        for (end, lines, to) in ends_from_inside(read) {
            let (mut session, memory) = session();
            let before = found_in(&mut session, "f.lcf");
            let lines = lines.replace("match c", "match ?");
            let fragment = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{lines}}}\n{}", routed_from_inside("(0, 0)", to));
            ok(&mut session, "fragment.paste", json!({ "file": "f.lcf", "text": fragment, "at": [400, 200] }));
            let pasted = text(&memory, "/p/f.lcf");
            let layout = routed_from_inside("(400, 200)", to);
            let expected = format!("labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {{\n{lines}    y = x\n}}\n{layout}");
            if !before.is_empty() || pasted != expected {
                wrong.push(format!("=== `{end} {read}`: before {before:?}\n{pasted}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 10 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// Whether `program` is as `fmt` writes it (spec 5.2), so that its lines are those that a command names by `@N`.
fn is_canonical(program: &str) -> bool {
    let formatted = labcraft_format::format(program.as_bytes(), &mut labcraft_types::Interner::default(), &Limits::default());
    formatted.text.as_deref() == Some(program)
}

/// Spec 11: `wire a -> m` names, of several wires of `a` to the structure `m`, the one that reaches an input without a name, from outside the
/// selector, from inside a `yield` or a `collect`. A copy and a paste move the points of a wire in the frame of `m`, as `m` itself, and leave
/// those of a wire inside `m`. An `a` of the frame and an `a` inside `m` are two values, whatever names they share (R-3).
#[test]
fn a_copy_and_a_paste_move_the_points_of_the_wires_beside_a_structure_alone() {
    let mut wrong = Vec::new();
    // Each entry with its point, and whether that point is in the frame of `m`. The corner of the nodes is (56, 40).
    for (case, nodes, lines, entries) in [
        (
            "the value of the frame that `m` collects by its second name",
            &["a", "b", "m"][..],
            "    a = core.abs(1.0)\n    b = a\n    m = for item in [1.0, 2.0] {\n        collect b\n    }\n",
            &[
                ("node a at", (56, 40), true),
                ("node m at", (200, 88), true),
                ("wire a -> m via", (120, 48), false),
                ("wire a -> m.a via", (120, 64), true),
            ][..],
        ),
        (
            "a node of the frame that has the name of the value inside",
            &["#k", "m"],
            "    #k: a = core.abs(1.0)\n    m = for item in [1.0, 2.0] {\n        a = core.abs(item)\n        b = a\n        collect b\n    }\n",
            &[("node #k at", (56, 40), true), ("node a at", (16, 24), false), ("node m at", (200, 88), true), ("wire a -> m via", (120, 48), false)],
        ),
        // Controls: the selector, which the second row must not take for a wire inside.
        (
            "the selector by its second name",
            &["a", "b", "m"],
            "    a = core.lt(1.0, 2.0)\n    b = a\n    m = match b {\n        true => yield 1.0\n        false => yield 0.0\n    }\n",
            &[("node a at", (56, 40), true), ("node m at", (200, 88), true), ("wire a -> m via", (120, 48), true)],
        ),
        (
            "the selector, of the name of a value inside that goes to no end",
            &["#k", "m"],
            "    #k: a = core.lt(1.0, 2.0)\n    m = match a {\n        true => {\n            a = core.abs(1.0)\n            d = core.neg(a)\n            \
             yield d\n        }\n        false => yield 0.0\n    }\n",
            &[
                ("node #k at", (56, 40), true),
                ("node a at", (16, 24), false),
                ("node d at", (160, 24), false),
                ("node m at", (200, 88), true),
                ("wire a -> m via", (120, 48), true),
            ],
        ),
    ] {
        let program = |head: &str, last: &str, (dx, dy): (i64, i64)| {
            let line = |(entry, (x, y), moves): &(&str, (i64, i64), bool)| {
                let (x, y) = if *moves { (x + dx, y + dy) } else { (*x, *y) };
                format!("    {entry} ({x}, {y})\n")
            };
            let entries: String = entries.iter().map(line).collect();
            format!("labcraft 1\n\nuse core\n\nfn {head} {{\n{lines}{last}}}\n\nlayout {{\n{entries}}}\n")
        };
        let (mut session, memory) = session();
        let before = program("h() -> ()", "", (0, 0));
        memory.put("/p/h.lcf", before.as_str());
        let found = found_in(&mut session, "h.lcf");
        let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": nodes }));
        let (copied, clipboard) = (result["text"].as_str().unwrap_or_default(), program("clipboard() -> ()", "", (-56, -40)));
        ok(&mut session, "fragment.paste", json!({ "file": "f.lcf", "text": clipboard, "at": [400, 200] }));
        let pasted = text(&memory, "/p/f.lcf");
        let canonical = is_canonical(&before);
        if !canonical || !found.is_empty() || copied != clipboard || pasted != program("f(x: f64) -> (y: f64)", "    y = x\n", (344, 160)) {
            wrong.push(format!("=== {case}: canonical {canonical}, before {found:?}\n{copied}\n{pasted}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 4 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// The name of an output that a line gives reads the input once an input bears it (R-2): an open wire from that line would
/// change its start, so the name is taken.
#[test]
fn an_input_does_not_take_the_open_wire_of_an_output() {
    let (mut session, memory) = session();
    let program = |layout: &str| format!("labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {{\n    y = core.abs(x)\n}}\n{layout}");
    let add = json!({ "file": "h.lcf", "terminal": "input y", "type": "f64" });
    memory.put("/p/h.lcf", program("\nlayout {\n    wire y -> ? at (300, 90)\n}\n"));
    assert_eq!(refused(&mut session, &Author::User, "signature.add", add.clone()).code, "name.taken");
    memory.put("/p/h.lcf", program(""));
    ok(&mut session, "signature.add", add);
}

/// The error that leaves is already `err`: in the new function that name reads the input (R-2), so the node keeps its open
/// wire under a name of its own.
#[test]
fn a_function_made_of_nodes_keeps_the_open_wire_of_err() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse time\n\nfn h(d: duration) -> (err: error) {\n    e1 = time.wait(d)\n    err = time.wait(d, err: e1)\n}\n\nlayout {\n    node e1 at (100, 40)\n    node err at (300, 40)\n    wire err -> ? at (500, 190)\n}\n";
    memory.put("/p/h.lcf", before);
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["err"], "name": "mid" }));
    let made = text(&memory, "/p/mid.lcf");
    for expected in
        ["(d: duration, err: error = none) -> (err: error)", "    err2 = time.wait(d, err: err)\n", "    err = err2\n", "    wire err2 -> ? at ("]
    {
        assert!(made.contains(expected), "{expected}: {made}");
    }
    assert!(!text(&memory, "/p/h.lcf").contains("-> ?"), "{}", text(&memory, "/p/h.lcf"));
}

/// Spec 11: `x = y` "gives the wire of `y` a second name", so `wire q -> z` is the wire of `rec`, which the loop names `q`, to the output `z`.
/// The constant `q` of an arm is another value (R-3), which does not go to `z`. Made a function, it takes the entries "of the nodes and of the
/// wires between them", and the routes that cross the edge of the selection (commands.md 9.8): that wire is none of these, and its entry stays.
#[test]
fn the_route_to_an_output_stays_when_a_constant_that_has_the_name_of_its_start_is_extracted() {
    let mut wrong = Vec::new();
    for (case, inputs, constant, entry) in [
        ("the name of the constant", "c: bool, rec: f64", "q", "q -> z"),
        ("that of an input too, which the arm hides", "c: bool, q: f64, rec: f64", "q", "q -> z"),
        // Controls: a constant of another name, and an entry by the first name of the wire.
        ("another name than the constant", "c: bool, rec: f64", "k", "q -> z"),
        ("the first name of the wire", "c: bool, rec: f64", "q", "rec -> z"),
    ] {
        let (mut session, memory) = session();
        memory.put(
            "/p/h.lcf",
            format!(
                "labcraft 1\n\nuse core\n\nfn h({inputs}) -> (y: f64, z: f64) {{\n    l = loop carry s = 0.0 {{\n        q = rec\n        \
                 next s = core.add(q, s)\n        until true\n    }}\n    y = match c {{\n        true => {{\n            {constant} = 1.5\n            \
                 yield {constant}\n        }}\n        false => yield l\n    }}\n    z = rec\n}}\n\nlayout {{\n    wire {entry} via (304, 416)\n}}\n"
            ),
        );
        let before = found_in(&mut session, "h.lcf");
        // The line of the constant.
        ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["@13"], "name": "made" }));
        let after = [found_in(&mut session, "h.lcf"), found_in(&mut session, "made.lcf")].concat();
        let (caller, made) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"));
        let wires: Vec<&str> = caller.lines().chain(made.lines()).filter(|line| line.starts_with("    wire ")).collect();
        let extracted = caller.contains(&format!("{constant} = made()\n")) && made.contains(&format!("    {constant} = 1.5\n"));
        let stays = wires == [format!("    wire {entry} via (304, 416)")] && caller.contains(wires[0]);
        if !before.is_empty() || !after.is_empty() || !extracted || !stays {
            wrong.push(format!("=== {case}: before {before:?}, after {after:?}\n{caller}\n{made}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 4 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// Commands.md 9.8: a wire that crosses the edge of the nodes extracted loses its route. `w = m` gives the wire to the output `y` a second name, and
/// `wire w -> y` names it. Once the line `y = m` is in the new function, nothing gives that name to the wire of the output, so the entry goes,
/// whether or not a node of an arm is named `y` too.
#[test]
fn a_route_by_a_second_name_goes_with_the_line_that_gives_the_output() {
    let mut wrong = Vec::new();
    for (case, node) in [("a node `y` in an arm", "y"), ("no such node", "a")] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", beside_a_second_name_of_an_output(node));
        let before = found_in(&mut session, "h.lcf");
        ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["@16"], "name": "made" }));
        let (caller, made) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"));
        if !before.is_empty() || caller.contains("    wire ") || made.contains("    wire ") {
            wrong.push(format!("=== {case}: before {before:?}, after {:?}\n{caller}\n{made}", found_in(&mut session, "h.lcf")));
        }
    }
    assert!(wrong.is_empty(), "{} of 2 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// A function whose line 16, `y = m`, gives the output `y`, to which `wire w -> y` goes by the second name that `w = m` gives. An arm holds
/// a node named `node`.
fn beside_a_second_name_of_an_output(node: &str) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn h(c: bool, x: f64) -> (q: f64, y: f64, z: f64) {{\n    m = core.abs(x)\n    w = m\n    q = core.neg(w)\n    \
         z = match c {{\n        true => {{\n            {node} = core.neg(1.0)\n            yield {node}\n        }}\n        false => yield 0.0\n    }}\n    \
         y = m\n}}\n\nlayout {{\n    wire w -> y via (304, 416)\n}}\n"
    )
}

/// The last line of `program` that is `line`, but for its indentation, as a command names the node there.
fn at_line(program: &str, line: &str) -> String {
    let at = program.lines().enumerate().filter(|(_, text)| text.trim() == line).last().map_or(0, |(at, _)| at + 1);
    format!("@{at}")
}

/// Spec 11 and commands.md 9.8: an entry that ends at the output `z` names the wire that `z` takes, by any name that a line of any body gives
/// that wire. Of a line made a function, only the wires that reach the line, or start at it, lose their route. So the entry stays when a value that
/// stays still gives its name to that wire, and goes when none does. A value of the same name on another wire says nothing (R-3).
#[test]
fn the_route_to_an_output_stays_while_a_value_that_stays_names_its_wire() {
    let (given, inside) = ("(c: bool, rec: f64, x: f64) -> (y: f64, z: f64)", "(c: bool, x: f64) -> (y: f64, z: f64)");
    let a_loop =
        |lines: &str, adds: &str| format!("    l = loop carry s = 0.0 {{\n{lines}        next s = core.add({adds}, s)\n        until true\n    }}\n");
    let an_arm = |name: &str, lines: &str, gives: &str, other: &str| {
        format!("    {name} = match c {{\n        true => {{\n{lines}            yield {gives}\n        }}\n        false => yield {other}\n    }}\n")
    };
    let names = a_loop("        q = rec\n", "q");
    let constant = an_arm("y", "            q = 1.5\n", "q", "l");
    let of_the_name = an_arm("o", "            z = core.neg(1.0)\n", "z", "0.0");
    let in_two_arms = "    o = match c {\n        true => {\n            z = core.neg(1.0)\n            yield z\n        }\n        false => {\n            \
                       z = core.abs(1.0)\n            yield z\n        }\n    }\n";
    let twice = "    m = core.abs(x)\n    w = m\n    y = core.neg(w)\n    z = m\n";
    let mut wrong = Vec::new();
    // What the function holds, the line made a function, the entry, and whether the entry stays.
    for (case, signature, lines, line, entry, stays) in [
        // The loop gives the wire of `rec` the name `q`, and the line made a function gives that name to another value.
        (
            "a loop gives `rec`",
            inside,
            format!("    rec = loop carry s = x {{\n        next s = core.abs(s)\n        until true\n    }}\n{names}{constant}    z = rec\n"),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a node gives `rec`, a `for` names it, and a node reads the constant",
            inside,
            format!(
                "    rec = core.abs(x)\n    l = for i in [1.0, 2.0] {{\n        q = rec\n        d = core.add(i, q)\n        last d\n    }}\n{}    z = rec\n",
                an_arm("y", "            q = 1.5\n            d = core.neg(q)\n", "d", "l")
            ),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "an arm names `rec`, and the constant is in a `for`",
            given,
            format!(
                "{}    y = for i in [1.0, 2.0] {{\n        q = 1.5\n        d = core.add(i, q)\n        last d\n    }}\n    z = rec\n",
                an_arm("l", "            q = rec\n", "q", "0.0")
            ),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "the constant is in the loop that names `rec`",
            given,
            "    l = loop carry s = 0.0 {\n        q = rec\n        d = match c {\n            true => {\n                q = 1.5\n                yield q\n            }\n            \
             false => yield q\n        }\n        next s = core.add(d, s)\n        until true\n    }\n    y = core.neg(l)\n    z = rec\n"
                .to_owned(),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "the constant is in the body of the function",
            given,
            format!("{names}    q = 1.5\n    y = core.add(l, q)\n    z = rec\n"),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a node of the body of the function has the name too",
            given,
            format!("{names}    q = core.neg(x)\n{constant}    z = rec\n"),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a node `z` in the arm of the constant",
            given,
            format!("{names}{}    z = rec\n", an_arm("y", "            q = 1.5\n            z = core.neg(1.0)\n", "q", "l")),
            "q = 1.5",
            "q -> z",
            true,
        ),
        ("a node `z` in another arm", given, format!("{names}{of_the_name}{constant}    z = rec\n"), "q = 1.5", "q -> z", true),
        (
            "a node `z` in the loop and one in another arm",
            given,
            format!("{}{of_the_name}{constant}    z = rec\n", a_loop("        q = rec\n        z = core.neg(1.0)\n", "q")),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "the second output of a node gives `z`",
            "(c: bool, xs: [f64]) -> (y: f64, z: error)",
            format!(
                "    v, z = array.get(xs, 0)\n    l = loop carry s = 0.0 {{\n        q = z\n        next s = core.add(s, v)\n        until true\n    }}\n{constant}"
            ),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "an array gives `z`",
            "(c: bool, rec: f64, x: f64) -> (y: f64, z: [f64])",
            format!("{names}{constant}    z = [rec, 1.0]\n"),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a line of an arm gives the name to another wire",
            given,
            format!("    q = rec\n{}    z = rec\n", an_arm("y", "            q = x\n", "q", "0.0")),
            "q = x",
            "q -> z",
            true,
        ),
        (
            "a line of an arm gives the name to the same wire",
            given,
            format!("{names}{}    z = rec\n", an_arm("y", "            q = rec\n", "q", "l")),
            "q = rec",
            "q -> z",
            true,
        ),
        // The name is one of the wire that starts at the call now.
        (
            "a second name of the output that a node gives",
            inside,
            "    z = core.abs(x)\n    w = z\n    y = core.neg(w)\n".to_owned(),
            "z = core.abs(x)",
            "w -> z",
            true,
        ),
        // The line that gives `z` is made a function, and `w` stays on the wire of `m`.
        (
            "two nodes `z`, and the line of the output",
            inside,
            format!("    m = core.abs(x)\n{in_two_arms}    w = m\n    y = core.neg(w)\n    z = m\n"),
            "z = m",
            "w -> z",
            false,
        ),
        (
            "a node `z`, and a name that a loop alone gives",
            inside,
            format!("    m = core.abs(x)\n{}{of_the_name}    y = core.neg(l)\n    z = m\n", a_loop("        w = m\n", "w")),
            "z = m",
            "w -> z",
            false,
        ),
        // `w` stays on the wire that starts at the call now, and `z` on that of `m`.
        (
            "the line between the name and the value",
            inside,
            "    m = core.abs(x)\n    k = m\n    w = k\n    y = core.neg(w)\n    z = m\n".to_owned(),
            "k = m",
            "w -> z",
            false,
        ),
        (
            "an array gives `z`, by the place of the value",
            "(c: bool, rec: f64, x: f64) -> (y: f64, z: [f64])",
            format!("{names}{constant}    z = [rec, 1.0]\n"),
            "q = 1.5",
            "q -> z.0",
            true,
        ),
        // Controls.
        (
            "the array that gives `z`, by the place of the value",
            "(c: bool, rec: f64, x: f64) -> (y: f64, z: [f64])",
            format!("{names}{constant}    z = [rec, 1.0]\n"),
            "z = [rec, 1.0]",
            "q -> z.0",
            false,
        ),
        // The name that the body of the function reads goes first.
        (
            "the line of the body that gives the name, which a loop gives too",
            inside,
            format!("    m = core.abs(x)\n{}    w = m\n    y = core.neg(w)\n    z = m\n", a_loop("        w = m\n", "w")),
            "w = m",
            "w -> z",
            false,
        ),
        // The entry ends at the node, which reads the value by the name.
        (
            "a node `z` that reads the value by the name, and the line of the output",
            inside,
            format!("    m = core.abs(x)\n    w = m\n{}    y = core.neg(w)\n    z = m\n", of_the_name.replace("1.0", "w")),
            "z = m",
            "w -> z",
            true,
        ),
        (
            "one of two nodes `z` reads the value by the name, and the line of the output",
            inside,
            format!("    m = core.abs(x)\n    w = m\n{}    y = core.neg(w)\n    z = m\n", in_two_arms.replace("core.neg(1.0)", "core.neg(w)")),
            "z = m",
            "w -> z",
            true,
        ),
        (
            "the body of the function gives the name to the wire too",
            given,
            format!("{names}    q = rec\n{constant}    z = rec\n"),
            "q = 1.5",
            "q -> z",
            true,
        ),
        ("the line of the output reads the name", given, format!("{names}    q = rec\n{constant}    z = q\n"), "q = 1.5", "q -> z", true),
        (
            "another name of the wire",
            given,
            format!("{}{constant}    z = rec\n", a_loop("        q = rec\n        w = q\n", "w")),
            "q = 1.5",
            "w -> z",
            true,
        ),
        (
            "a node `z` beside the name",
            given,
            format!("{}{constant}    z = rec\n", a_loop("        q = rec\n        z = core.neg(1.0)\n", "q")),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a node `z` that reads the value by the name",
            given,
            format!("{}{constant}    z = rec\n", a_loop("        q = rec\n        z = core.neg(q)\n", "q")),
            "q = 1.5",
            "q -> z",
            true,
        ),
        (
            "a second name of the output that a node gives, beside a node of its name",
            inside,
            format!("{of_the_name}    z = core.abs(x)\n    w = z\n    y = core.neg(w)\n"),
            "z = core.abs(x)",
            "w -> z",
            true,
        ),
        (
            "a second name of the output that a line gives",
            inside,
            format!("    m = core.abs(x)\n{of_the_name}    z = m\n    w = z\n    y = core.neg(w)\n"),
            "z = m",
            "w -> z",
            true,
        ),
        ("the node that gives the value", inside, twice.to_owned(), "m = core.abs(x)", "w -> z", true),
        ("the line that gives the name", inside, twice.to_owned(), "w = m", "w -> z", false),
        (
            "the only line that gives the name, in an arm",
            given,
            format!("{}    z = rec\n", an_arm("y", "            q = rec\n", "q", "0.0")),
            "q = rec",
            "q -> z",
            false,
        ),
    ] {
        let uses = if lines.contains("array.") { "use array\nuse core" } else { "use core" };
        let route = format!("    wire {entry} via (304, 416)");
        let program = format!("labcraft 1\n\n{uses}\n\nfn h{signature} {{\n{lines}}}\n\nlayout {{\n{route}\n}}\n");
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", program.as_str());
        let before = found_in(&mut session, "h.lcf");
        let result = session.execute("function.extract", &json!({ "file": "h.lcf", "nodes": [at_line(&program, line)], "name": "made" }));
        let refused = result.err();
        let after = [found_in(&mut session, "h.lcf"), found_in(&mut session, "made.lcf")].concat();
        let (caller, made) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"));
        let routes: Vec<&str> = caller.lines().filter(|line| line.starts_with("    wire ")).collect();
        let expected = if stays { vec![route.as_str()] } else { Vec::new() };
        let canonical = is_canonical(&program);
        if refused.is_some() || !canonical || !before.is_empty() || !after.is_empty() || routes != expected || made.contains("    wire ") {
            wrong.push(format!(
                "=== {case}: refused {refused:?}, canonical {canonical}, before {before:?}, after {after:?}, expected {expected:?}\n{caller}\n{made}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of 32 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// Commands.md 9.6: the route of a wire inside a structure stays as it is written, whether the structure is beside the nodes surrounded or among
/// them, and the node `a` surrounded is not the `a` of the arm of `m` (R-3). Among the nodes, a route goes "when its entry names the wire by another
/// name than the one that is read", as `wire a -> m` where the arm yields `b`.
#[test]
fn a_structure_leaves_the_route_inside_another_that_holds_a_value_of_the_name_of_its_node() {
    let route = "a -> m via (120, 48)";
    let mut wrong = Vec::new();
    for (read, nodes, kept) in [
        ("b", &["d"][..], &[route][..]),
        ("b", &["d", "m"], &[]),
        // Controls: the arm yields the value by the name of the entry.
        ("a", &["d"], &[route]),
        ("a", &["d", "m"], &[route]),
    ] {
        let program = format!(
            "labcraft 1\n\nuse core\n\nfn f(c: bool, x: f64) -> (y: f64) {{\n    a = core.abs(x)\n    d = core.neg(a)\n    m = match c {{\n        true => {{\n            \
             a = core.abs(1.0)\n            b = a\n            yield {read}\n        }}\n        false => yield 0.0\n    }}\n    y = x\n}}\n"
        );
        let nodes: Vec<String> = std::iter::once(at_line(&program, "a = core.abs(x)")).chain(nodes.iter().map(|node| (*node).to_owned())).collect();
        let params = json!({ "file": "f.lcf", "nodes": nodes, "kind": "for", "over": "0..3" });
        let found = routes_after(&program, &[route], "structure.surround", params);
        let canonical = is_canonical(&program);
        if !canonical || found != (Vec::new(), wire_lines(kept), Vec::new()) {
            wrong.push(format!("=== `yield {read}`, {nodes:?}: canonical {canonical}, {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 4 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// Commands.md 9.6: "the route of a wire that now crosses the edge of the frame goes". The line `y = m` in a new `match`, the output `y` takes the
/// wire of that `match`, and `w` names that of `m`: `wire w -> y` names no wire, whether or not a node of an arm is named `y` too.
/// Where `w` still names a wire that goes to a `y`, the entry stays.
#[test]
fn a_route_by_a_second_name_goes_when_the_line_that_gives_the_output_is_surrounded() {
    let beside_a_node = beside_a_second_name_of_an_output("y");
    // The arm reads `w`, so the entry names the wire into its node `y` once the output takes another wire.
    let read_by_the_node = beside_a_node.replace("y = core.neg(1.0)", "y = core.neg(w)");
    // `w` is a second name of the output.
    let of_the_output =
        beside_a_node.replace("    w = m\n    q = core.neg(w)\n", "").replace("    y = m\n", "    y = m\n    w = y\n    q = core.neg(w)\n");
    // The structure gives the output under the name `y`, which reads the input (R-2), no value of the line surrounded.
    let by_its_name = beside_a_node.replace("wire w -> y", "wire y -> y").replace("x: f64) ->", "x: f64, y: f64) ->");
    let mut wrong = Vec::new();
    for (case, program, stays) in [
        ("the name of the output, which an input has too", by_its_name, true),
        ("a node `y` in an arm", beside_a_node, false),
        ("no such node", beside_a_second_name_of_an_output("a"), false),
        ("a node `y` that reads the value by the name", read_by_the_node, true),
        ("a second name of the output", of_the_output, true),
    ] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", program.as_str());
        let (canonical, before) = (is_canonical(&program), found_in(&mut session, "h.lcf"));
        let nodes = [at_line(&program, "y = m")];
        ok(&mut session, "structure.surround", json!({ "file": "h.lcf", "nodes": nodes, "kind": "match", "selector": "c" }));
        let after = text(&memory, "/p/h.lcf");
        let route = program.lines().find(|line| line.starts_with("    wire ")).unwrap_or_default();
        if !canonical || !before.is_empty() || after.lines().any(|line| line == route) != stays {
            wrong.push(format!("=== {case}: canonical {canonical}, before {before:?}\n{after}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 5 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// A constant that stays outside enters the new function by a wire, so the array that names it has no size there (spec 11).
#[test]
fn a_function_made_of_nodes_drops_the_size_of_an_array_that_a_wire_reaches() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse array\n\nfn h() -> (n: i32) {\n    one: f64 = 1.0\n    k = [one, 2.0]\n    n = array.len(k)\n}\n\nlayout {\n    node k at (100, 40) size (96, 48)\n}\n".replace("one: f64 = 1.0", "one = 1.0");
    memory.put("/p/h.lcf", before);
    let sized = ok(&mut session, "library.check", json!({}));
    assert_eq!(sized["summary"]["errors"], 0, "{sized}");
    ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": ["k", "n"], "name": "mid" }));
    let made = text(&memory, "/p/mid.lcf");
    assert!(made.contains("[one, 2.0]") && made.contains("node k at (") && !made.contains("size"), "{made}");
}

/// A name that is both an input and an output reads the input (spec R-2), so a copy of the node that reads `v` and of the line that binds
/// the output `v` reads a value from outside: that input "is left out, or gets a hole", and the route of its wire stays behind (commands.md
/// 6.7, 9.1). The text of a copy has no input, so a `v` left there would read the line.
#[test]
fn a_copy_takes_out_the_input_that_has_the_name_of_an_output_copied_too() {
    let mut wrong = Vec::new();
    for (reads, taken_out) in [("core.neg(v)", "core.neg()"), ("core.mul(v, 2.0)", "core.mul(?, 2.0)")] {
        let lines = |a: &str| format!("    a = {a}\n    b = core.abs(1.0)\n    v = core.add(b, 1)\n}}\n");
        let (mut session, memory) = session();
        let layout = "\nlayout {\n    wire v -> a via (8, 8)\n}\n";
        memory.put("/p/h.lcf", format!("labcraft 1\n\nuse core\n\nfn h(v: f64) -> (v: f64) {{\n{}{layout}", lines(reads)));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{reads}: {report}");
        let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["a", "b", "v"] }));
        let copied = result["text"].as_str().unwrap_or_default();
        let expected = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{}", lines(taken_out));
        if !copied.starts_with(&expected) || copied.contains("    wire ") {
            wrong.push(format!("=== {reads}\n{copied}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The inputs of a new function are "in the order of the text where the nodes first read" them (commands.md 9.8): what a `yield` gives after
/// the lines of its arm, and the lines of a structure before those after it. Each row gives the inputs in the order in which its lines, read
/// from the top and from the left, name them first.
#[test]
fn the_inputs_of_a_function_made_of_nodes_are_in_the_order_of_the_text() {
    let yielded = "    y, z = match ok {\n        true => {\n            a = core.abs(x)\n            yield (a, k)\n        }\n        false => yield (0.0, 0.0)\n    }\n";
    let after = "    y = match ok {\n        true => {\n            a = core.abs(x)\n            yield a\n        }\n        false => yield 0.0\n    }\n    z = core.neg(k)\n";
    let in_an_arm = "    y, z = match ok {\n        true => {\n            a = match ok {\n                true => {\n                    b = core.abs(x)\n                    yield b\n                }\n                false => yield w\n            }\n            c = core.add(a, k)\n            yield (a, c)\n        }\n        false => yield (0.0, 0.0)\n    }\n";
    let by_an_earlier_yield = "    y, z = match ok {\n        true => {\n            a = core.abs(x)\n            yield (a, w)\n        }\n        false => {\n            b = core.neg(k)\n            yield (b, x)\n        }\n    }\n";
    let waits_first = "    y = core.add(after: k, a: x, b: 1.0)\n    z = core.neg(w)\n";
    let on_a_notifier = "    y, z = events {\n        q(got) => {\n            a = core.add(got, x)\n            yield (a, k)\n        }\n    }\n";
    let on_a_timeout = "    y, z = events {\n        q(got) => yield (got, 0.0)\n        timeout d => {\n            a = core.abs(x)\n            yield (a, k)\n        }\n    }\n";
    let mut wrong = Vec::new();
    for (case, lines, nodes, inputs) in [
        ("read by a `yield`", yielded, &["y"][..], &["ok", "x", "k"][..]),
        ("read after the structure", after, &["y", "z"], &["ok", "x", "k"]),
        ("read after a structure in an arm", in_an_arm, &["y"], &["ok", "x", "w", "k"]),
        ("read first by the `yield` of an earlier arm", by_an_earlier_yield, &["y"], &["ok", "x", "w", "k"]),
        ("read first by an `after:`", waits_first, &["y", "z"], &["k", "x", "w"]),
        ("the notifier of an arm", on_a_notifier, &["y"], &["q", "x", "k"]),
        ("the duration of a `timeout`", on_a_timeout, &["y"], &["q", "d", "x", "k"]),
    ] {
        let (mut session, memory) = session();
        let head = "fn h(d: duration, k: f64, ok: bool, q: notifier<f64>, w: f64, x: f64) -> (y: f64, z: f64) {";
        memory.put("/p/h.lcf", format!("labcraft 1\n\nuse core\n\n{head}\n{lines}}}\n"));
        let report = ok(&mut session, "library.check", json!({}));
        assert_eq!(report["summary"]["errors"], 0, "{case}: {report}");
        ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": nodes, "name": "made" }));
        let (caller, made) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"));
        let type_of = |name: &str| match name {
            "d" => "duration",
            "ok" => "bool",
            "q" => "notifier<f64>",
            _ => "f64",
        };
        let typed: Vec<String> = inputs.iter().map(|name| format!("{name}: {}", type_of(name))).collect();
        let call = format!("    y, z = made({})\n", inputs.join(", "));
        if !caller.contains(&call) || !made.contains(&format!("fn made({}) -> (y: f64, z: f64) {{\n", typed.join(", "))) {
            wrong.push(format!("=== {case}\n{caller}\n{made}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A copy takes out what it reads from outside one value after the other, and leaves out an argument that has none after it (commands.md 9.1).
/// Of `core.add(x, k)`, it takes out `k` first, which the `yield` gives, so both arguments are left out. The order of the inputs of a new
/// function (9.8) says nothing of a copy.
#[test]
fn a_copy_leaves_out_each_argument_that_a_yield_reads_too() {
    let (mut session, memory) = session();
    let lines = |ok: &str, a: &str, k: &str| {
        format!(
            "    y, z = match {ok} {{\n        true => {{\n            a = {a}\n            yield (a, {k})\n        }}\n        false => yield (0.0, 0.0)\n    }}\n"
        )
    };
    let before = lines("ok", "core.add(x, k)", "k");
    memory.put("/p/h.lcf", format!("labcraft 1\n\nuse core\n\nfn h(k: f64, ok: bool, x: f64) -> (y: f64, z: f64) {{\n{before}}}\n"));
    let result = ok(&mut session, "fragment.copy", json!({ "file": "h.lcf", "nodes": ["y"] }));
    let copied = result["text"].as_str().unwrap_or_default();
    let expected = format!("labcraft 1\n\nuse core\n\nfn clipboard() -> () {{\n{}}}\n", lines("?", "core.add()", "?"));
    assert!(copied.starts_with(&expected), "{copied}");
}

/// Spec 5.1 and R-4: a line that gives an output a constant or an array makes no node, it is a terminal. So where a named constant or an
/// array leaves the nodes, it has no `node` entry in the new function ("each node gets an entry", commands.md 9.8), and `check` finds
/// nothing in the two files. The route of a wire that goes to such an array stays, and so does the entry of an array in an arm (R-3).
#[test]
fn a_constant_that_leaves_a_function_made_of_nodes_has_no_entry_there() {
    let number = "    k = 2.0\n    y = core.add(x, k)\n";
    let structure = "    #m: k, n = match ok {\n        true => {\n            k = [x, 2.0]\n            yield (k, 1.0)\n        }\n        false => yield ([1.0], x)\n    }\n";
    let in_an_arm = format!("{structure}    s = array.sum(k)\n    y = core.add(n, s)\n");
    let made_of_the_arm = format!("(ok: bool, x: f64) -> (k: [f64], n: f64) {{\n{structure}}}\n");
    let mut wrong = Vec::new();
    for (case, uses, body, layout, nodes, made, entries) in [
        ("a number", "use core", number, "", json!(["k"]), "() -> (k: f64) {\n    k = 2.0\n}\n", &[][..]),
        ("a number that has an entry", "use core", number, "    node k at (40, 80)\n", json!(["k"]), "() -> (k: f64) {\n    k = 2.0\n}\n", &[]),
        (
            "an array of constants",
            "use array",
            "    k = [1.0, 2.0]\n    y = array.sum(k)\n",
            "",
            json!(["k"]),
            "() -> (k: [f64]) {\n    k = [1.0, 2.0]\n}\n",
            &[],
        ),
        (
            "an array that a wire reaches",
            "use array",
            "    k = [x, 2.0]\n    y = array.sum(k)\n",
            "",
            json!(["k"]),
            "(x: f64) -> (k: [f64]) {\n    k = [x, 2.0]\n}\n",
            &[],
        ),
        (
            "an array beside the node that it reads, whose wire has a route",
            "use array\nuse core",
            "    m = core.abs(x)\n    k = [m, 2.0]\n    y = array.sum(k)\n",
            "    wire m -> k via (120, 96)\n",
            json!(["k", "m"]),
            "(x: f64) -> (k: [f64]) {\n    m = core.abs(x)\n    k = [m, 2.0]\n}\n",
            &["node m", "wire m -> k"],
        ),
        (
            "a number beside a node, which has its entry",
            "use core",
            "    k = 2.0\n    m = core.add(x, k)\n    y = core.mul(m, k)\n",
            "",
            json!(["k", "m"]),
            "(x: f64) -> (k: f64, m: f64) {\n    k = 2.0\n    m = core.add(x, k)\n}\n",
            &["node m"],
        ),
        (
            "an array of an arm, a node there under the name of an output",
            "use array\nuse core",
            in_an_arm.as_str(),
            "    node #m at (40, 80)\n",
            json!(["#m"]),
            made_of_the_arm.as_str(),
            &["node #m", "node k"],
        ),
    ] {
        let (mut session, memory) = session();
        let said = |session: &mut Session, file: &str| -> Vec<String> {
            let report = ok(session, "library.check", json!({}));
            let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == file);
            found.map(|found| format!("{}: {}", found["code"], found["message"])).collect()
        };
        let layout = if layout.is_empty() { String::new() } else { format!("\nlayout {{\n{layout}}}\n") };
        memory.put("/p/h.lcf", format!("labcraft 1\n\n{uses}\n\nfn h(x: f64, ok: bool) -> (y: f64) {{\n{body}}}\n{layout}"));
        let before = said(&mut session, "h.lcf");
        ok(&mut session, "function.extract", json!({ "file": "h.lcf", "nodes": nodes, "name": "made" }));
        let after = [said(&mut session, "h.lcf"), said(&mut session, "made.lcf")];
        let written = text(&memory, "/p/made.lcf");
        let (function, layout) = written.split_once("\nlayout {\n").unwrap_or((&written, ""));
        let entry =
            |line: &str| line.trim_start().split_once(" at (").or_else(|| line.trim_start().split_once(" via (")).map(|(entry, _)| entry.to_owned());
        let found: Vec<String> = layout.lines().filter_map(entry).collect();
        if !before.is_empty() || !after.iter().all(Vec::is_empty) || !function.ends_with(&format!("fn made{made}")) || found != entries {
            wrong.push(format!("{case}: before {before:?}, after {after:?}\n{written}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec 11: `wire e -> e` ends at the output `e`, to which the second output of `array.get` goes, though a node of an arm is named `e` too,
/// or one in each arm: "A name that is both a node and an output designates the one that the value goes to". It is no entry of that node, so a
/// command given the node, or the `match` that holds it, leaves the entry in the file and takes it nowhere else (commands.md 6.7, 9.6, 9.8).
#[test]
fn the_route_to_an_output_stays_when_a_command_takes_a_node_of_its_name() {
    let of_v = "        false => yield v\n";
    let of_its_name = "        false => {\n            e = core.neg(v)\n            yield e\n        }\n";
    let mut wrong = Vec::new();
    for (second_name, route, arm) in
        [("", "e -> e", of_v), ("    w = e\n", "w -> e", of_v), ("", "e -> e", of_its_name), ("    w = e\n", "w -> e", of_its_name)]
    {
        // The line of the node `e` in the first arm.
        let node = if second_name.is_empty() { "@10" } else { "@11" };
        for (id, params) in [
            ("function.extract", json!({ "file": "h.lcf", "nodes": [node], "name": "made" })),
            ("function.extract", json!({ "file": "h.lcf", "nodes": ["y"], "name": "made" })),
            ("fragment.copy", json!({ "file": "h.lcf", "nodes": [node] })),
            ("structure.surround", json!({ "file": "h.lcf", "nodes": [node], "kind": "match", "selector": "c" })),
            ("layout.arrange", json!({ "file": "h.lcf", "nodes": [node] })),
        ] {
            let (mut session, memory) = session();
            let said = |session: &mut Session, file: &str| -> Vec<String> {
                let report = ok(session, "library.check", json!({}));
                let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] == file);
                found.map(|found| format!("{}: {}", found["code"], found["message"])).collect()
            };
            memory.put(
                "/p/h.lcf",
                format!(
                    "labcraft 1\n\nuse array\nuse core\n\nfn h(xs: [f64], c: bool) -> (y: f64, e: error) {{\n    v, e = array.get(xs, 0)\n\
                     {second_name}    y = match c {{\n        true => {{\n            e = core.abs(v)\n            yield e\n        }}\n\
                     {arm}    }}\n}}\n\nlayout {{\n    wire {route} via (304, 416)\n}}\n"
                ),
            );
            let before = said(&mut session, "h.lcf");
            let result = ok(&mut session, id, params.clone());
            let after = [said(&mut session, "h.lcf"), said(&mut session, "made.lcf")];
            let (file, made, copied) = (text(&memory, "/p/h.lcf"), text(&memory, "/p/made.lcf"), result["text"].as_str().unwrap_or_default());
            let wires = |text: &str| -> Vec<String> { text.lines().filter_map(|line| line.strip_prefix("    wire ")).map(str::to_owned).collect() };
            let stays = wires(&file) == [format!("{route} via (304, 416)")] && wires(&made).is_empty() && wires(copied).is_empty();
            if !before.is_empty() || !stays || after.iter().flatten().any(|said| said.contains("LC50")) {
                wrong.push(format!("{id} {params}, `{route}`: before {before:?}, after {after:?}\n{file}\n{made}{copied}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 6.7: `layout.arrange` "arranges the `nodes` and the routes of the wires between them". The node `y` gives the output `y`, which is
/// a terminal and no node (spec 11), so `wire y -> y` is not between two of the nodes and keeps its points; `wire m -> y` is, and goes.
#[test]
fn arranging_a_node_keeps_the_route_to_the_output_that_it_gives() {
    let program = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    m = core.neg(x)\n    y = core.abs(m)\n}\n";
    let to_the_output = "y -> y via (304, 416)";
    let entries = ["m -> y via (120, 40)", to_the_output];
    let found = routes_after(program, &entries, "layout.arrange", json!({ "file": "f.lcf", "nodes": ["m", "y"] }));
    assert_eq!(found, (Vec::new(), wire_lines(&[to_the_output]), Vec::new()));
}

/// Commands.md 9.8: the route to an output goes when the line that gives that output is extracted, and into the new function when its value is
/// made there. When that line stays, so does the route, also by the name `go`, which a reader takes for the input (R-2): `go = v` gives it to
/// the wire of the input `v`. A node of an arm, extracted or not, has the name of an output each time, and never the entry of that output. When
/// the new function gives the error that leaves by a line `err = e`, the route ends at its output `err`.
#[test]
fn the_route_to_an_output_goes_with_the_line_that_gives_it() {
    let second_output = "use array\nuse core\n\nfn h(xs: [f64], c: bool) -> (y: f64, e: error) {\n    v, e = array.get(xs, 0)\n    y = match c {\n        true => {\n            e = core.abs(v)\n            yield e\n        }\n        false => yield v\n    }\n}\n";
    let read_back = second_output.replace("    y = match", "    w = e\n    y = match");
    let of_an_input = "use core\nuse time\n\nfn h(e1: error, c: bool) -> (y: f64, e1: error, e2: error) {\n    e1 = time.wait(1 ms, err: e1)\n    y = match c {\n        true => {\n            e2 = core.abs(1.0)\n            yield e2\n        }\n        false => yield 0.0\n    }\n    e2 = e1\n}\n";
    let of_a_node = "use core\n\nfn h(x: f64, c: bool) -> (y: f64, z: f64) {\n    m = core.abs(x)\n    z = match c {\n        true => {\n            y = core.neg(x)\n            yield y\n        }\n        false => yield 0.0\n    }\n    y = m\n}\n";
    let by_a_second_name = of_a_node.replace("    z = match", "    w = m\n    z = match");
    let of_a_structure = "use time\n\nfn h(e: error) -> (y: f64, e: error) {\n    y, e = handle e {\n        ok => {\n            e = time.wait(1 ms)\n            yield (1.0, e)\n        }\n        _(other) => yield (0.0, other)\n    }\n}\n";
    let of_an_error = "use time\n\nfn h(e0: error, c: bool) -> (y: f64, e: error) {\n    e = time.wait(1 ms, err: e0)\n    w = e\n    y = match c {\n        true => {\n            e = time.wait(2 ms, err: w)\n            s = handle e {\n                ok => yield 1.0\n                _(other) => yield 2.0\n            }\n            yield s\n        }\n        false => yield 0.0\n    }\n}\n";
    let by_an_input_name = "use core\n\nfn h(go: f64, v: f64, c: bool) -> (y: f64, v: f64, go: f64) {\n    y = match c {\n        true => {\n            go = core.abs(1.0)\n            yield go\n        }\n        false => yield 0.0\n    }\n    v = v\n    go = v\n}\n";
    let mut wrong = Vec::new();
    for (case, program, entries, nodes, caller, made) in [
        ("the second output of a node", second_output, &["e -> e"][..], json!(["v"]), &[][..], &["e -> e"][..]),
        ("a line that reads an input", of_an_input, &["e1 -> e2"], json!(["e1", "@15"]), &[], &[]),
        ("a line that reads a node extracted with it", of_a_node, &["m -> y"], json!(["m", "@14"]), &[], &["m -> y"]),
        // The node of the arm goes too, and keeps the route that ends at it.
        ("a second output, with the arm", second_output, &["e -> e", "v -> e"], json!(["v", "y"]), &[], &["e -> e", "v -> e"]),
        ("a line that reads a node, with the arm", of_a_node, &["m -> y", "x -> y"], json!(["m", "z", "@14"]), &[], &["m -> y", "x -> y"]),
        ("the second output of a structure", of_a_structure, &["e -> e"], json!(["y"]), &[], &["err -> err"]),
        ("an error that the nodes read too", of_an_error, &["e -> e", "w -> e.err"], json!(["@6", "w", "y"]), &[], &["e -> err", "w -> e.err"]),
        ("a second name of it, with the arm", by_a_second_name.as_str(), &["w -> y"], json!(["m", "w", "z", "@15"]), &[], &["w -> y"]),
        // `w = e`, which stays, still gives that name to the wire, from the call now.
        ("a second name that stays", read_back.as_str(), &["w -> e"], json!(["v"]), &["w -> e"], &[]),
        ("a line that stays", by_an_input_name, &["go -> v"], json!(["@8"]), &["go -> v"], &[]),
    ] {
        let routed: Vec<String> = entries.iter().map(|entry| format!("{entry} via (304, 416)")).collect();
        let routed: Vec<&str> = routed.iter().map(String::as_str).collect();
        let (left, taken, said) = routes_extracted(program, &routed, &nodes);
        let ends = |wires: &[String]| wires.iter().filter_map(|wire| wire.split(" via ").next()).map(str::to_owned).collect::<Vec<_>>();
        if (ends(&left), ends(&taken), &said) != (owned(caller), owned(made), &Vec::new()) {
            wrong.push((case, left, taken, said));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Spec 11: the line `k = w` beside the node `e` gives the wire to the output `e` the name `k`, so `wire k -> e` names that wire. The `match`
/// that holds the line extracted, nothing in the caller gives it that name, and the entry goes: the other `k`, of another `match` or of the
/// body of the function, is another value.
#[test]
fn the_route_to_an_output_by_a_name_that_goes_does_not_stay() {
    let entry = "k -> e via (304, 416)";
    let of_a_match =
        "    z = match c {\n        true => {\n            k = core.neg(v)\n            yield k\n        }\n        false => yield v\n    }\n";
    for (k, z) in [("", of_a_match), ("    k = core.neg(v)\n", "    z = core.abs(k)\n")] {
        let program = format!(
            "use array\nuse core\n\nfn h(xs: [f64], c: bool) -> (y: f64, e: error, z: f64) {{\n    v, e = array.get(xs, 0)\n{k}    w = e\n    \
             y = match c {{\n        true => {{\n            e = core.abs(v)\n            k = w\n            yield e\n        }}\n        \
             false => yield v\n    }}\n{z}}}\n"
        );
        // A command that changes nothing here says that the file is clean, and keeps the entry.
        let in_f = format!("labcraft 1\n\n{}", program.replace("fn h(", "fn f("));
        let clean = routes_after(&in_f, &[entry], "node.place", json!({ "file": "f.lcf", "node": "v", "at": [40, 80] }));
        assert_eq!(clean, (Vec::new(), wire_lines(&[entry]), Vec::new()), "{z}");
        assert_eq!(routes_extracted(&program, &[entry], &json!(["y"])), (Vec::new(), Vec::new(), Vec::new()), "{z}");
    }
}

/// A function `f` whose loop gives the wire of `rec` the second name `q`. An arm holds the constant `q`, another value (R-3), and
/// the lines `beside`. `first` and `last` are lines before the loop and after the arm. With the program, the constant as a command names it.
fn beside_a_constant_of_a_second_name(first: &str, beside: &str, last: &str) -> (String, String) {
    let program = format!(
        "labcraft 1\n\nuse core\n\nfn f(c: bool, rec: f64) -> (y: f64, z: f64) {{\n{first}    l = loop carry s = 0.0 {{\n        q = rec\n        \
         next s = core.add(q, s)\n        until true\n    }}\n    y = match c {{\n        true => {{\n            q = 1.5\n{beside}            yield q\n        \
         }}\n        false => yield l\n    }}\n{last}}}\n"
    );
    let line = program.lines().position(|line| line == "            q = 1.5").map_or(0, |at| at + 1);
    (program, format!("@{line}"))
}

/// Spec 11 and commands.md 9.8: `wire q -> d` names the wire from `rec` to the node `d`, by the name that the loop gives it. The constant `q` of the
/// arm made a function, neither end of that wire goes, and its entry stays.
#[test]
fn the_route_to_a_node_stays_when_a_constant_that_has_the_name_of_its_start_is_extracted() {
    let (program, constant) = beside_a_constant_of_a_second_name("    d = core.neg(rec)\n", "", "    z = core.abs(d)\n");
    let found = routes_after(&program, &["q -> d"], "function.extract", json!({ "file": "f.lcf", "nodes": [constant], "name": "made" }));
    assert_eq!(found, (Vec::new(), wire_lines(&["q -> d"]), Vec::new()));
}

/// Spec 11 and commands.md 9.6: `wire q -> z` names the wire from `rec` to the output `z`, and `wire q -> d` that to the node `d`. The constant `q`
/// of the arm put in a new `match`, neither end of these wires goes, and their entries stay. `check` then finds the hole of the other arm.
#[test]
fn the_routes_stay_when_a_constant_that_has_the_name_of_their_start_is_surrounded() {
    for (first, last, entry) in [("", "    z = rec\n", "q -> z"), ("    d = core.neg(rec)\n", "    z = core.abs(d)\n", "q -> d")] {
        let (program, constant) = beside_a_constant_of_a_second_name(first, "", last);
        let params = json!({ "file": "f.lcf", "nodes": [constant], "kind": "match", "selector": "c" });
        let (before, wires, _) = routes_after(&program, &[entry], "structure.surround", params);
        assert_eq!((before, wires), (Vec::new(), wire_lines(&[entry])), "{entry}");
    }
}

/// Spec 11: of several wires, "an entry without a terminal designates the one that reaches an input without a name". `wire q -> z` matches the
/// wire from `rec` to the output `z` and that from the constant `q` to the input `x` of the node `z`: it names the first. The constant made a
/// function, the entry stays (commands.md 9.8).
#[test]
fn the_route_to_an_output_stays_beside_a_node_that_reads_another_value_of_the_name() {
    let (program, constant) = beside_a_constant_of_a_second_name("", "            z = core.neg(q)\n", "    z = rec\n");
    let found = routes_after(&program, &["q -> z"], "function.extract", json!({ "file": "f.lcf", "nodes": [constant], "name": "made" }));
    assert_eq!(found, (Vec::new(), wire_lines(&["q -> z"]), Vec::new()));
}

/// Spec 11: an input of a structure bears "the name of the outer value that crosses its edge", and that of an arm the name of its notifier. A value
/// pasted takes a suffix, "and its readers in the fragment follow" (commands.md 6.7): the entry that names such an input follows too, at both ends.
/// `check` finds nothing in the function, in the text copied from it, nor in the function once that text is pasted there.
#[test]
fn a_paste_renames_the_input_that_an_entry_names_by_a_value_pasted() {
    let crossing = "    a = core.abs(1.0)\n    m = for item in [1.0, 2.0] {\n        b = core.mul(a, item)\n        collect b\n    }\n";
    let notifier = "    q = notifier.new(initial: false)\n    #w: _ = loop {\n        e = events {\n            q(v) => yield v\n        }\n        until e\n    }\n";
    let mut wrong = Vec::new();
    for (library, lines, nodes, entry, pasted) in
        [("core", crossing, ["a", "m"], "a -> m.a", "a2 -> m2.a2"), ("notifier", notifier, ["q", "#w"], "q -> e.q", "q2 -> e2.q2")]
    {
        let (mut session, memory) = session();
        let said = |session: &mut Session| -> Vec<String> {
            let report = ok(session, "library.check", json!({}));
            let found = report["diagnostics"].as_array().into_iter().flatten().filter(|found| found["file"] != "g.lcf");
            found.map(|found| format!("{}: {}", found["code"], found["message"])).collect()
        };
        let layout = format!("layout {{\n    wire {entry} via (120, 96)\n}}\n");
        memory.put("/p/f.lcf", format!("labcraft 1\n\nuse {library}\n\nfn f() -> () {{\n{lines}}}\n\n{layout}"));
        let copied = ok(&mut session, "fragment.copy", json!({ "file": "f.lcf", "nodes": nodes }))["text"].clone();
        memory.put("/p/clipboard.lcf", copied.as_str().unwrap_or_default());
        let before = said(&mut session);
        ok(&mut session, "fragment.paste", json!({ "file": "f.lcf", "text": copied, "at": [40, 400] }));
        let (after, found) = (said(&mut session), text(&memory, "/p/f.lcf"));
        let wires: Vec<&str> = found.lines().filter_map(|line| line.strip_prefix("    wire ")?.split(" via ").next()).collect();
        if !before.is_empty() || !after.is_empty() || wires != [entry, pasted] {
            wrong.push(format!("=== {entry}: before {before:?}, after {after:?}\n{found}"));
        }
    }
    assert!(wrong.is_empty(), "{} of 2 rows\n{}", wrong.len(), wrong.join("\n"));
}

/// A node moved into another frame (commands.md 6.7, `node.reframe`): the end and the bends of its open wire go as far as it
/// does, and the size of a constant goes with its position when it is placed automatically.
#[test]
fn a_node_moved_to_another_frame_keeps_its_open_wire_and_its_size() {
    let (mut session, memory) = session();
    let before = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> (y: f64) {\n    a = core.neg(x)\n    k = \"text\"\n    y = match on {\n        true => yield 1.0\n        false => yield 2.0\n    }\n}\n\nlayout {\n    node a at (16, 16)\n    node k at (16, 200) size (96, 48)\n    wire a -> ? via (60, 64) at (100, 64)\n}\n";
    memory.put("/p/h.lcf", before);
    // From (16, 16) to (40, 48): 24 to the right, 32 down.
    ok(&mut session, "node.reframe", json!({ "file": "h.lcf", "nodes": ["a"], "inside": "y", "arm": "true", "at": [40, 48] }));
    let after = text(&memory, "/p/h.lcf");
    for expected in ["    node a at (40, 48)\n", "    wire a -> ? via (84, 96) at (124, 96)\n", "    node k at (16, 200) size (96, 48)\n"] {
        assert!(after.contains(expected), "{expected}: {after}");
    }
    ok(&mut session, "node.reframe", json!({ "file": "h.lcf", "nodes": ["k"], "inside": "y", "arm": "true", "at": [40, 120] }));
    assert!(text(&memory, "/p/h.lcf").contains("    node k at (40, 120) size (96, 48)\n"), "{}", text(&memory, "/p/h.lcf"));
    ok(&mut session, "node.reframe", json!({ "file": "h.lcf", "nodes": ["k"] }));
    assert!(!text(&memory, "/p/h.lcf").contains("node k"), "{}", text(&memory, "/p/h.lcf"));
    for _ in 0..3 {
        ok(&mut session, "history.undo", json!({}));
    }
    assert_eq!(text(&memory, "/p/h.lcf"), before);
}

/// What the canvas says of nodes dragged into another frame is what `node.reframe` does at the drop (notation 2.4). `b` reads `q`, which waits for
/// `y` by an `after:`. In the arm of `y`, `b` would make the `match` read `q`: each would wait for the other, a cycle that an order wire closes
/// as a value does (spec 5.2, 5.3). That order wire stays in the body of the function and crosses no edge.
#[test]
fn a_node_does_not_go_where_an_order_wire_closes_a_cycle() {
    let text = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => yield x\n        false => yield 2.0\n    }\n    q = core.abs(x, after: y)\n    b = core.neg(q)\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", text);
    let drawing = drawn(&mut session, "h.lcf", text);
    let params = json!({ "file": "h.lcf", "nodes": ["b"], "inside": "y", "arm": "true" });
    let error = refused(&mut session, &Author::User, "node.reframe", params);
    assert_eq!(error.code, "wire.cycle", "the command: {}", error.message);
    let node = drawing.placed.iter().position(|placed| placed.name == "b").unwrap();
    let body = drawing.bodies.iter().position(|body| body.arm == "true").unwrap();
    let verdict = labcraft_diagram::reframing(&drawing, &[node], body);
    assert!(matches!(&verdict, labcraft_diagram::Reframing::Refused(refusal) if refusal.code == "wire.cycle"), "the canvas: {verdict:?}");
}

/// The canvas sees an `after:` that waits, inside a structure, for the label of a node beside that structure (R-17), as the commands do: `a` goes
/// into no structure beside `w`, and takes no wire from `w`, which waits for `a`.
#[test]
fn the_canvas_and_the_commands_agree_on_a_wait_for_a_label_of_a_body_around() {
    let text = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> (y: f64, z: f64) {\n    #l: a = core.abs(x)\n    w = for i in 0..3, carry s = 0.0 {\n        next s = core.neg(s, after: #l)\n    }\n    y = match on {\n        true => yield x\n        false => yield 2.0\n    }\n    z = core.neg(w)\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", text);
    let drawing = drawn(&mut session, "h.lcf", text);
    let params = json!({ "file": "h.lcf", "nodes": ["a"], "inside": "y", "arm": "true" });
    let error = refused(&mut session, &Author::User, "node.reframe", params);
    assert_eq!(error.code, "wire.out_of_scope", "the command: {}", error.message);
    let node = drawing.placed.iter().position(|placed| placed.name == "a").unwrap();
    let body = drawing.bodies.iter().position(|body| body.arm == "true").unwrap();
    let verdict = labcraft_diagram::reframing(&drawing, &[node], body);
    assert!(
        matches!(&verdict, labcraft_diagram::Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope" && error.message == refusal.message),
        "the canvas: {verdict:?}"
    );
    let params = json!({ "file": "h.lcf", "from": "w", "to": "a.x", "replace": true });
    let error = refused(&mut session, &Author::User, "wire.connect", params);
    assert_eq!(error.code, "wire.cycle", "the command: {}", error.message);
    let port = |name: &str, input: bool| drawing.ports.iter().position(|port| port.input == input && port.name == name).unwrap();
    let verdict = labcraft_diagram::wiring(&drawing, port("w", false)).swap_remove(port("a.x", true));
    assert!(matches!(&verdict, Some(labcraft_diagram::Verdict::Refused { refusal, .. }) if refusal.code == "wire.cycle"), "the canvas: {verdict:?}");
}

/// What the canvas says of nodes dragged into another frame is what `node.reframe` does at the drop (notation 2.4). A value that a line of a
/// second name takes through the edge of a loop leaves this loop: `k`, which `b` reads, when `b` goes out of the `for`; `a`, which `k = a` reads,
/// when `a` goes into the `for`. The command refuses a move that does not say how (commands.md 6.7, `through`), so the canvas does not take
/// the nodes as if no value left a loop. The value keeps its type, which the node that reads the line takes already.
#[test]
fn a_value_that_leaves_a_loop_by_a_line_is_not_passed_over() {
    let out_of_the_loop = "labcraft 1\n\nuse core\n\nfn h(step: f64) -> (y: f64) {\n    y = for i in 0..3 {\n        k = step\n        b = core.abs(k)\n        last k\n    }\n}\n";
    let into_the_loop = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    k = a\n    y = for i in 0..3 {\n        last x\n    }\n    z = core.neg(k)\n}\n";
    let mut passed_over = Vec::new();
    for (text, moved, into, value) in [(out_of_the_loop, "b", None, "k"), (into_the_loop, "a", Some("y"), "a")] {
        let (mut session, memory) = session();
        memory.put("/p/h.lcf", text);
        let drawing = drawn(&mut session, "h.lcf", text);
        let mut params = json!({ "file": "h.lcf", "nodes": [moved] });
        if let Some(structure) = into {
            params["inside"] = json!(structure);
        }
        let error = refused(&mut session, &Author::User, "node.reframe", params.clone());
        assert_eq!((error.code, error.parameter.as_deref()), ("wire.out_of_scope", Some("through")), "the command: {}\n{text}", error.message);
        let node = |name: &str| drawing.placed.iter().position(|placed| placed.name == name).unwrap();
        let body = into.map_or(0, |structure| drawing.bodies.iter().position(|body| body.owner == Some(node(structure))).unwrap());
        let verdict = labcraft_diagram::reframing(&drawing, &[node(moved)], body);
        let leaves = matches!(&verdict, labcraft_diagram::Reframing::Takes { leaving } if matches!(leaving.as_slice(), [one] if one.value == value));
        params["through"] = json!({ value: "last" });
        ok(&mut session, "node.reframe", params);
        let checked = ok(&mut session, "library.check", json!({}));
        if !leaves || checked["summary"]["errors"] != 0 {
            passed_over.push(format!("{text}`{moved}`: {verdict:?}, then {checked}"));
        }
    }
    assert!(passed_over.is_empty(), "the canvas:\n{}", passed_over.join("\n"));
}

/// What the canvas says of nodes dragged into another frame is what `node.reframe` does at the drop (notation 2.4). The line `k = on` of the arm
/// `false` reads the input `on`. The node `on` of the arm `true` would hide that input from the line (R-3), so neither takes the move.
#[test]
fn a_node_does_not_go_where_it_would_hide_what_a_line_reads() {
    let text = "labcraft 1\n\nuse core\n\nfn h(on: f64, ok: bool) -> (y: f64) {\n    y = match ok {\n        true => {\n            on = core.neg(2.0)\n            yield 1.0\n        }\n        false => {\n            k = on\n            yield k\n        }\n    }\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", text);
    let drawing = drawn(&mut session, "h.lcf", text);
    let params = json!({ "file": "h.lcf", "nodes": ["on"], "inside": "y", "arm": "false" });
    let error = refused(&mut session, &Author::User, "node.reframe", params);
    assert_eq!(error.code, "wire.out_of_scope", "the command: {}", error.message);
    assert!(error.message.contains("would hide `on`"), "the command: {}", error.message);
    let node = drawing.placed.iter().position(|placed| placed.name == "on").unwrap();
    let body = drawing.bodies.iter().position(|body| body.arm == "false").unwrap();
    let verdict = labcraft_diagram::reframing(&drawing, &[node], body);
    assert!(matches!(&verdict, labcraft_diagram::Reframing::Refused(refusal) if refusal.code == "wire.out_of_scope"), "the canvas: {verdict:?}");
}

/// The canvas judges `moved` over the loop `into`, or over the body of the function when `into` is empty, then `node.reframe` moves it with
/// `through`. What comes back: each value that leaves loops, as `a: f64, 1`, with the type that it keeps, which chooses the passages (notation 2.4),
/// and how many loops the value leaves; the text written; how many errors `check` finds.
fn taken_out(program: &str, moved: &str, into: &str, through: Value) -> (Vec<String>, String, Value) {
    let (mut session, memory) = session();
    memory.put("/p/Limits.lct", "labcraft 1\n\ntype Limits = struct { low: f64, err: error }\n");
    memory.put("/p/h.lcf", program);
    let drawing = drawn(&mut session, "h.lcf", program);
    let node = |name: &str| drawing.placed.iter().position(|placed| placed.name == name).unwrap_or_else(|| panic!("no node {name}: {program}"));
    let mut params = json!({ "file": "h.lcf", "nodes": [moved], "through": through });
    let mut body = 0;
    if !into.is_empty() {
        params["inside"] = json!(into);
        body = drawing.bodies.iter().position(|body| body.owner == Some(node(into))).unwrap();
    }
    let verdict = labcraft_diagram::reframing(&drawing, &[node(moved)], body);
    let labcraft_diagram::Reframing::Takes { leaving } = verdict else { panic!("{program}`{moved}`: {verdict:?}") };
    let ty = |port: usize| drawing.ports[port].ty.map(|ty| drawing.types[ty].clone()).unwrap_or_default();
    let leaving = leaving.iter().map(|one| format!("{}: {}, {}", one.value, ty(one.typed), one.exits.len())).collect();
    ok(&mut session, "node.reframe", params);
    let checked = ok(&mut session, "library.check", json!({}));
    (leaving, text(&memory, "/p/h.lcf"), checked["summary"]["errors"].clone())
}

/// Notation 2.4: a value that leaves a loop keeps its type. An array and a range have a type of their own, which says nothing of the value read
/// there, and a `last` keeps that of the value. The reader then reads the value as before, and `check` finds no error.
#[test]
fn a_value_read_in_an_array_or_a_range_leaves_a_loop_by_its_last_value() {
    let into_y = |signature: &str, line: &str, reader: &str| {
        format!("labcraft 1\n\nuse core\n\nfn h{signature} {{\n    {line}\n    y = for i in 0..3 {{\n        last x\n    }}\n{reader}}}\n")
    };
    let array = |values: &str| {
        let reader = format!("    z = match on {{\n        true => yield [{values}]\n        false => yield [x, x]\n    }}\n");
        into_y("(x: f64, on: bool) -> (y: f64, z: [f64])", "a = core.abs(x)", &reader)
    };
    let range = |bounds: &str| {
        let reader = format!("    z = for i in {bounds} {{\n        last x\n    }}\n");
        into_y("(k: i32, x: f64) -> (y: f64, z: f64)", "n = core.abs(k)", &reader)
    };
    let mut wrong = Vec::new();
    for (program, moved, ty, call) in [
        (array("x, a"), "a", "f64", "core.abs(x)"),
        (array("a, x"), "a", "f64", "core.abs(x)"),
        (range("0..n"), "n", "i32", "core.abs(k)"),
        (range("n..9"), "n", "i32", "core.abs(k)"),
        (range("k..n"), "n", "i32", "core.abs(k)"),
    ] {
        let (leaving, after, errors) = taken_out(&program, moved, "y", json!({ moved: "last" }));
        let expected = format!("    y, {moved} = for i in 0..3 {{\n        {moved}2 = {call}\n        last x\n        last {moved}2\n    }}\n");
        if leaving != [format!("{moved}: {ty}, 1")] || !after.contains(&expected) || errors != 0 {
            wrong.push(format!("{program}{leaving:?}, {errors} errors\n{after}"));
        }
    }
    // The node that goes out reads the value second in its array.
    let out = "labcraft 1\n\nuse array\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    y = for i in 0..3 {\n        a = core.abs(x)\n        b = array.sum([x, a])\n        last a\n    }\n}\n";
    let (leaving, after, errors) = taken_out(out, "b", "", json!({ "a": "last" }));
    let expected = "    y, a = for i in 0..3 {\n        a2 = core.abs(x)\n        last a2\n        last a2\n    }\n    b = array.sum([x, a])\n";
    if leaving != ["a: f64, 1"] || !after.contains(expected) || errors != 0 {
        wrong.push(format!("{out}{leaving:?}, {errors} errors\n{after}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Notation 2.4: a value that goes through a line of a second name, which reads the node moved or gives a value to that node, keeps its type, since
/// what reads the line takes that type already, that of the port that gives the value: a `last` for each loop, or a carry for an `error`. A field
/// that leaves the loop has the type of the port that reads the field instead, when that port has one (`core.to_f32(m)`, not `core.abs(m)`). `check`
/// finds no error in what the command then writes.
#[test]
fn a_value_that_goes_through_a_line_leaves_a_loop_with_its_type() {
    let program =
        |signature: &str, lines: &str| format!("labcraft 1\n\nuse array\nuse core\nuse errors\nuse time\n\nfn h{signature} {{\n{lines}}}\n");
    // `b` goes out of the loop `y`, which holds `lines`.
    let out = |given: &str, lines: &str| program(&format!("({given}) -> (y: f64)"), &format!("    y = for i in 0..3 {{\n{lines}    }}\n"));
    // What `before` gives goes into the loop `y`, and `after` reads it.
    let into = |outputs: &str, before: &str, after: &str| {
        program(
            &format!("(x: f64, on: bool, step: Limits) -> (y: f64{outputs})"),
            &format!("{before}    y = for i in 0..3 {{\n        last x\n    }}\n{after}"),
        )
    };
    let (a, s) = ("    a = core.abs(x)\n", "    s = core.select(on, step, step)\n");
    let a_leaves = "    y, a = for i in 0..3 {\n        a2 = core.abs(x)\n        last x\n        last a2\n    }\n";
    let s_leaves = "    y, s = for i in 0..3 {\n        s2 = core.select(on, step, step)\n        last x\n        last s2\n    }\n";
    let narrow = "    a = core.to_f32(x)\n";
    let narrow_leaves = "    y, a = for i in 0..3 {\n        a2 = core.to_f32(x)\n        last x\n        last a2\n    }\n";
    let deep = "    y = for i in 0..3 {\n        w = for j in 0..3 {\n            last x\n        }\n        last w\n    }\n";
    let last = |value: &str| json!({ value: "last" });
    let rows = [
        // A plain line, then a chain of two, whose value the node reads.
        (
            out("step: f64", "        k = step\n        b = core.to_f32(k)\n        last k\n"),
            ("b", ""),
            "k: f64, 1",
            last("k"),
            "    y, k = for i in 0..3 {\n        k2 = step\n        last k2\n        last k2\n    }\n    b = core.to_f32(k)\n",
        ),
        (
            out("step: f64", "        j = step\n        k = j\n        b = core.to_f32(k)\n        last j\n"),
            ("b", ""),
            "k: f64, 1",
            last("k"),
            "    y, k = for i in 0..3 {\n        j = step\n        k2 = j\n        last j\n        last k2\n    }\n    b = core.to_f32(k)\n",
        ),
        // A line that takes a field: the value is a number, and the port that gives it a struct. The input of `b` says the type, or none does.
        (
            out("step: Limits", "        m = step.low\n        b = core.to_f32(m)\n        last m\n"),
            ("b", ""),
            "m: f64, 1",
            last("m"),
            "        m2 = step.low\n        last m2\n        last m2\n    }\n    b = core.to_f32(m)\n",
        ),
        (
            out("step: Limits", "        m = step.low\n        b = core.abs(m)\n        last m\n"),
            ("b", ""),
            "m: Limits, 1",
            last("m"),
            "        m2 = step.low\n        last m2\n        last m2\n    }\n    b = core.abs(m)\n",
        ),
        // The line gives an element of the array that `b` reads.
        (
            out("step: f64, x: f64", "        k = step\n        b = array.sum([x, k])\n        last k\n"),
            ("b", ""),
            "k: f64, 1",
            last("k"),
            "        k2 = step\n        last k2\n        last k2\n    }\n    b = array.sum([x, k])\n",
        ),
        // An `error`, whole, then a field of a struct.
        (
            out("x: f64", "        e = time.wait(1 s)\n        k = e\n        b = errors.merge(k, none)\n        last x\n"),
            ("b", ""),
            "k: error, 1",
            json!({ "k": "carry" }),
            "carry k2_2 = none {\n        e = time.wait(1 s)\n        k2 = e\n        next k2_2 = k2\n        last x\n    }\n    b = errors.merge(k, none)\n",
        ),
        (
            out("x: f64, step: Limits", "        m = step.err\n        b = errors.merge(m, none)\n        last x\n"),
            ("b", ""),
            "m: error, 1",
            json!({ "m": "carry" }),
            "carry m2_2 = none {\n        m2 = step.err\n        next m2_2 = m2\n        last x\n    }\n    b = errors.merge(m, none)\n",
        ),
        // A plain line, then a chain of two, that reads the node.
        (into(", z: f32", &format!("{a}    k = a\n"), "    z = core.to_f32(k)\n"), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
        (into(", z: f32", &format!("{a}    k = a\n    j = k\n"), "    z = core.to_f32(j)\n"), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
        // A line that takes a field, read or that gives an output of the function.
        (into(", z: f32", &format!("{s}    m = s.low\n"), "    z = core.to_f32(m)\n"), ("s", "y"), "s: Limits, 1", last("s"), s_leaves),
        (into(", z: f64", s, "    z = s.low\n"), ("s", "y"), "s: Limits, 1", last("s"), s_leaves),
        // A line that nothing reads, one that a node waits for, and one that an array reads.
        (into("", &format!("{a}    k = a\n"), ""), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
        (into("", &format!("{a}    k = a\n"), "    z = core.abs(x, after: k)\n"), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
        (into(", z: f64", &format!("{a}    k = a\n"), "    z = array.sum([x, k])\n"), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
        // An `f32` that reaches an `f64`: an input behind a line, then an output of the function, behind one line and behind two.
        (into(", z: i32", &format!("{narrow}    k = a\n"), "    z = core.to_i32(k)\n"), ("a", "y"), "a: f32, 1", last("a"), narrow_leaves),
        (into(", n: f64", narrow, "    n = a\n"), ("a", "y"), "a: f32, 1", last("a"), narrow_leaves),
        (into(", n: f64", &format!("{narrow}    k = a\n"), "    n = k\n"), ("a", "y"), "a: f32, 1", last("a"), narrow_leaves),
        // Two loops left at once, by the node that reads the line, then by the line. In the third program, `t` takes `a` out of the inner loop alone.
        (
            program(
                "(step: f64) -> (y: f64)",
                "    y = for i in 0..3 {\n        w = for j in 0..3 {\n            k = step\n            b = core.to_f32(k)\n            last k\n        }\n        last w\n    }\n",
            ),
            ("b", ""),
            "k: f64, 2",
            json!({ "k": ["last", "last"] }),
            "    b = core.to_f32(k)\n",
        ),
        (
            program("(x: f64) -> (y: f64, z: f32)", &format!("{a}    k = a\n{deep}    z = core.to_f32(k)\n")),
            ("a", "w"),
            "a: f64, 2",
            json!({ "a": ["last", "last"] }),
            "    k = a\n",
        ),
        (
            program("(x: f64) -> (y: f64)", &format!("{a}    k = a\n{}", deep.replace("        w =", "        t = core.to_f32(a)\n        w ="))),
            ("a", "w"),
            "a: f64, 2",
            json!({ "a": ["last", "last"] }),
            "    k = a\n",
        ),
        // A reader that takes any number.
        (
            out("step: f64", "        k = step\n        b = core.abs(k)\n        last k\n"),
            ("b", ""),
            "k: f64, 1",
            last("k"),
            "        k2 = step\n        last k2\n        last k2\n    }\n    b = core.abs(k)\n",
        ),
        (into(", z: f64", &format!("{a}    k = a\n"), "    z = core.neg(k)\n"), ("a", "y"), "a: f64, 1", last("a"), a_leaves),
    ];
    let mut wrong = Vec::new();
    for (program, (moved, into), expected, through, written) in rows {
        let (leaving, after, errors) = taken_out(&program, moved, into, through);
        if leaving != [expected] || !after.contains(written) || errors != 0 {
            wrong.push(format!("{program}{leaving:?}, not {expected}; {errors} errors\n{after}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Notation 2.4: a value that leaves a loop keeps its type also where a port reads the value itself: an input that takes any number, whole or by a
/// field, and one that takes an `f32` as an `f64`. `check` finds no error in what the command then writes.
#[test]
fn a_value_that_a_port_reads_leaves_a_loop_with_its_type() {
    let into = |line: &str, reader: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool, step: Limits) -> (y: f64) {{\n    {line}\n    y = for i in 0..3 {{\n        last x\n    }}\n    z = {reader}\n}}\n"
        )
    };
    let out = "labcraft 1\n\nuse core\n\nfn h(x: f64) -> (y: f64) {\n    y = for i in 0..3 {\n        a = core.abs(x)\n        b = core.neg(a)\n        last a\n    }\n}\n";
    let found = [
        (into("a = core.abs(x)", "core.neg(a)"), "a", "y", "a"),
        (into("s = core.select(on, step, step)", "core.abs(s.low)"), "s", "y", "s"),
        (into("a = core.to_f32(x)", "core.to_i32(a)"), "a", "y", "a"),
        (out.to_owned(), "b", "", "a"),
    ]
    .map(|(program, moved, into, value)| {
        let (leaving, _, errors) = taken_out(&program, moved, into, json!({ value: "last" }));
        (leaving.join("; "), errors)
    });
    assert_eq!(found, ["a: f64, 1", "s: Limits, 1", "a: f32, 1", "a: f64, 1"].map(|kept| (kept.to_owned(), json!(0))));
}

/// Commands.md 6.7: a value that leaves its new frame "takes a suffix inside (N-14)", so the node `o` of the arm of `z` hides the outer `o` from `s`
/// in the arm of `y` neither for the canvas nor for the command. The function has another `o`, so the output of `y` keeps the name with its suffixes.
/// The one error is the hole that the other arm yields (9.1).
#[test]
fn a_node_that_leaves_its_new_frame_goes_beside_what_reads_an_outer_value_of_its_name() {
    let program = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> (y: f64, z: f64) {\n    o = core.mul(x, 2.0)\n    y = match on {\n        true => {\n            s = core.add(x, o)\n            yield s\n        }\n        false => yield x\n    }\n    z = match on {\n        true => {\n            o = core.add(x, 1.0)\n            yield o\n        }\n        false => yield x\n    }\n}\n";
    let (leaving, after, errors) = taken_out(program, "@16", "y", json!({}));
    let expected = "labcraft 1\n\nuse core\n\nfn h(x: f64, on: bool) -> (y: f64, z: f64) {\n    o = core.mul(x, 2.0)\n    y, o2_2 = match on {\n        true => {\n            o2 = core.add(x, 1.0)\n            s = core.add(x, o)\n            yield (s, o2)\n        }\n        false => yield (x, ?)\n    }\n    z = match on {\n        true => yield o2_2\n        false => yield x\n    }\n}\n";
    assert!(leaving.is_empty(), "{leaving:?}");
    assert_eq!(after, expected);
    assert_eq!(errors, 1, "{after}");
}

/// The `Step` of `examples/Step.lct`: its fields are worked out by hand from it, in the order of their declaration.
const STEP: &str =
    "labcraft 1\n\ntype Step = struct {\n    name: string,\n    route: string,\n    voltage: f64[V],\n    low: f64[V],\n    high: f64[V],\n}\n";

/// The fields of a value, as the session gives them to `edit` (notation 2.7, "A field of a struct"; commands.md 9.11): by
/// their names, with their types as the file writes them; and a wire of the struct where a field would fit names the three
/// `f64[V]` of `Step`, through `wire.connect` itself.
#[test]
fn the_session_gives_the_fields_of_a_value_and_names_those_that_fit() {
    use labcraft_edit::Judge;
    let (mut session, memory) = session();
    let main = "labcraft 1\n\nuse core\n\nfn h(step: Step, volts: f64[V]) -> (under: bool) {\n    under = core.lt(volts, ?)\n}\n";
    memory.put("/p/Step.lct", STEP);
    memory.put("/p/h.lcf", main);
    let root = session.root.clone();
    session.checked(&root).unwrap();
    let kept = session.kept_root().unwrap();
    let in_memory = std::collections::BTreeMap::new();
    let judge = super::SessionJudge {
        session: &session,
        kept: (&kept.checked).into(),
        memory: &in_memory,
        typed: Default::default(),
        drawn: Default::default(),
        with_use_known: Default::default(),
    };
    let fields = judge.fields_of("h.lcf", main, 0, "step").expect("the type of `step` is known");
    let listed: Vec<(String, &str)> = fields.fields.iter().map(|field| (field.path.join("."), field.ty.as_str())).collect();
    let expected = [("name", "string"), ("route", "string"), ("voltage", "f64[V]"), ("low", "f64[V]"), ("high", "f64[V]")];
    assert_eq!(listed, expected.map(|(path, ty)| (path.to_owned(), ty)));
    assert!(fields.complete);
    assert_eq!(judge.fields_of("h.lcf", main, 0, "volts").map(|found| found.fields.len()), Some(0));
    drop(judge);
    let author = Author::User;
    let error = refused(&mut session, &author, "wire.connect", json!({ "file": "h.lcf", "from": "step", "to": "under.b" }));
    assert_eq!(error.code, "wire.type_mismatch");
    assert!(error.message.contains("`.voltage`, `.low`, `.high`"), "{error:?}");
}

/// A loop whose frame grew to the left of its corner, to hold a node placed there (spec 11, #887), moves from that corner,
/// as its entry gives it, and not from the left edge that is drawn: 16 to the right of where it was, on the grid of 8.
#[test]
fn a_loop_whose_frame_grew_to_the_left_moves_from_its_corner() {
    let given = "labcraft 1\n\nuse core\n\nfn h(n: i64, gain: f64) -> (o: f64) {\n    o = for i in 0..n, carry s = 0.0 {\n        a = core.mul(s, gain)\n        next s = core.add(a, 2)\n    }\n}\n\nlayout {\n    node a at (-72, 80)\n}\n";
    let (mut session, memory) = session();
    memory.put("/p/h.lcf", given);
    let corner = |drawing: &labcraft_diagram::Drawing| {
        let at = drawing.placed.iter().position(|placed| placed.name == "o").unwrap();
        (drawing.in_frame(at).unwrap(), drawing.placed[at].x - drawing.bodies[0].origin.0)
    };
    let (was, edge) = corner(&drawn(&mut session, "h.lcf", given));
    assert!(edge < was.0, "its frame grew to the left: {edge} {was:?}");
    ok(&mut session, "node.move", json!({ "file": "h.lcf", "nodes": ["o"], "by": [16, 0] }));
    let after = text(&memory, "/p/h.lcf");
    let (now, _) = corner(&drawn(&mut session, "h.lcf", &after));
    assert_eq!(now.0, ((was.0 + 1600 + 400).div_euclid(800)) * 800, "{after}");
}
