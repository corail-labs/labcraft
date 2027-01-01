//! Runs through the session, on projects in memory: what `run.start` refuses and with which code (cli.md 6.6), a run as a
//! task that `run.wait`, `run.status` and `run.abort` follow, the reports kept, the trace under `.labcraft/runs/` and
//! `run.trace`. The expected values are worked out by hand from `docs/commands.md`, `docs/cli.md` and the programs below.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::path::PathBuf;
use std::sync::Arc;

use labcraft_runtime::native::FileEndpoint;
use labcraft_types::Limits;
use serde_json::{Value, json};

use crate::{Config, Memory, Session, Shipped, Still, Workspace};

const DOUBLE: &str = "labcraft 1\n\nuse core\n\n/// Doubles a number.\nfn double(x: f64) -> (y: f64) {\n    y = core.mul(x, 2)\n}\n";

/// Counts until it is aborted: `0.0 >= m` never holds once `m` is 1.
const FOREVER: &str = "labcraft 1\n\nuse core\n\n/// Counts for ever.\nfn forever() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        done = core.ge(0.0, m)\n        next i = m\n        until done\n    }\n}\n";

/// Counts to 100, 100 iterations of 3 nodes.
const SPIN: &str = "labcraft 1\n\nuse core\n\n/// Counts to 100.\nfn spin() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        done = core.ge(m, 100.0)\n        next i = m\n        until done\n    }\n}\n";

const TAKES: &str = "labcraft 1\n\nuse core\n\n/// One input of each kind.\nfn takes(v: f64[mV], n: u8, d: duration, k: Verdict, xs: [f64], s: Step, label: string = \"a\") -> (y: f64[mV], m: u8) {\n    y = core.add(v, 0 mV)\n    m = core.add(n, 1)\n}\n";
const VERDICT: &str = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
const STEP: &str = "labcraft 1\n\ntype Step = struct { name: string, voltage: f64[V] }\n";

const WATCH: &str = "labcraft 1\n\nuse ui\n\n/// Reads a switch.\nfn watch() -> (on: bool) {\n    on = ui.get(stop_switch)\n}\n\npanel {\n    control stop_switch: switch\n}\n";

fn project() -> Arc<Memory> {
    let memory = Memory::new();
    for (name, text) in [
        ("double.lcf", DOUBLE),
        ("forever.lcf", FOREVER),
        ("spin.lcf", SPIN),
        ("takes.lcf", TAKES),
        ("Verdict.lct", VERDICT),
        ("Step.lct", STEP),
        ("watch.lcf", WATCH),
    ] {
        memory.put(format!("/p/{name}"), text);
    }
    Arc::new(memory)
}

fn session(memory: &Arc<Memory>) -> Session {
    session_with(memory, Shipped::default(), Vec::new())
}

/// A session on `/p` with the shipped libraries and the `--lib-path` folders given.
fn session_with(memory: &Arc<Memory>, shipped: Shipped, lib_paths: Vec<PathBuf>) -> Session {
    let config =
        Config { root: PathBuf::from("/p"), lib_paths, limits: Limits::default(), shipped, natives: Vec::new(), clock: Arc::new(Still), process: 7 };
    Session::new(Arc::clone(memory) as Arc<dyn Workspace>, config, false).unwrap()
}

fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {}", error.to_json()))
}

/// The codes of the diagnostics of a refused run, in order.
fn codes(report: &Value) -> Vec<String> {
    assert_eq!(report["status"], "refused", "{report}");
    report["check"]["diagnostics"].as_array().unwrap().iter().map(|diagnostic| diagnostic["code"].as_str().unwrap().to_owned()).collect()
}

fn takes(args: Value) -> Value {
    let memory = project();
    let mut session = session(&memory);
    ok(&mut session, "run.start", json!({ "function": "takes", "args": args, "trace": "none" }))
}

fn good_args() -> Value {
    json!({ "v": "0.22 V", "n": 7, "d": "100ms", "k": "Verdict.Fail", "xs": [1, 2.5], "s": { "name": "a", "voltage": "230 V" } })
}

#[test]
fn a_run_gives_its_report_and_its_trace_in_the_folder_of_runs() {
    let memory = project();
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1.5 } }));
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!((report["run"].as_str(), report["function"].as_str()), (Some("r1"), Some("double")));
    // By hand: 1.5 × 2.
    assert_eq!(report["outputs"], json!([{ "name": "y", "type": "f64", "value": 3.0 }]));
    assert_eq!(report["trace"]["file"], ".labcraft/runs/double.trace.jsonl");
    let trace = String::from_utf8(memory.get("/p/.labcraft/runs/double.trace.jsonl").unwrap()).unwrap();
    assert!(trace.starts_with("{\"schema\":\"labcraft-trace/1\",\"run\":\"r1\",\"function\":\"double\""), "{trace}");
    assert!(trace.contains("\"file\":\"double.lcf\""), "the first line names the file the run read: {trace}");
    assert_eq!(trace.lines().count() as u64, report["trace"]["events"].as_u64().unwrap() + 1);
    assert_eq!(memory.get("/p/.labcraft/.gitignore").as_deref(), Some(crate::runs::LABCRAFT_GITIGNORE), "made with `.labcraft`");
    let mut names = Vec::new();
    memory.read_dir(std::path::Path::new("/p/.labcraft/runs"), &mut |entry| names.push(entry.unwrap().name)).unwrap();
    names.sort();
    assert_eq!(names, [".7.lock", "double.trace.jsonl"], "no `.partial` left once the trace is renamed; the lock of the process");
    let lock = std::path::Path::new("/p/.labcraft/runs/.7.lock");
    assert!(memory.try_lock(lock).unwrap().is_none(), "held while the process runs");
    // The report is kept: `run.wait` and `run.status` give it again.
    assert_eq!(ok(&mut session, "run.wait", json!({})), report);
    assert_eq!(ok(&mut session, "run.status", json!({ "run": "r1" })), report);
}

#[test]
fn a_partial_trace_is_removed_when_this_session_or_a_process_that_no_longer_runs_left_it() {
    let memory = project();
    let mut session = session(&memory);
    let mine = session.runs().tag(7).session;
    let partial = |process: u32, session: u64| format!("/p/.labcraft/runs/double.trace.jsonl.{process}-{session}-r9.partial");
    for (process, number) in [(7, mine), (7, mine + 1000), (8, 1), (9, 1), (10, 1)] {
        memory.put(partial(process, number), "{}\n");
    }
    // 9 runs: it holds its lock. 10 ended: its lock file is there, and free. 8 left no lock file.
    let running = memory.try_lock(std::path::Path::new("/p/.labcraft/runs/.9.lock")).unwrap();
    memory.put("/p/.labcraft/runs/.10.lock", "");
    // 11 ended too, with a `.partial` of another function, which stays until that function runs: so does its lock.
    memory.put("/p/.labcraft/runs/other.trace.jsonl.11-1-r1.partial", "{}\n");
    memory.put("/p/.labcraft/runs/.11.lock", "");
    ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1 } }));
    assert!(memory.get(partial(7, mine)).is_none(), "left by this session");
    assert!(memory.get(partial(7, mine + 1000)).is_some(), "another session of the process, which may be running");
    assert!(memory.get(partial(8, 1)).is_none(), "a process without a lock no longer runs");
    assert!(memory.get(partial(9, 1)).is_some(), "a process that holds its lock runs");
    assert!(memory.get(partial(10, 1)).is_none() && memory.get("/p/.labcraft/runs/.10.lock").is_none(), "a free lock: gone, with it");
    assert!(memory.get("/p/.labcraft/runs/.11.lock").is_some(), "kept while a `.partial` of 11 is left");
    assert!(memory.get("/p/.labcraft/runs/.9.lock").is_some());
    drop(running);
    assert!(memory.get("/p/.labcraft/.gitignore").is_none(), "`.labcraft` was there: nothing is added to it");
}

#[test]
fn arguments_convert_as_literals_of_the_language() {
    let report = takes(good_args());
    assert_eq!(report["status"], "ok", "{report}");
    // By hand: 0.22 V is 220 mV; 7 + 1.
    assert_eq!(report["outputs"][0]["value"], "220.0 mV");
    assert_eq!(report["outputs"][1]["value"], 8);
}

#[test]
fn each_argument_that_does_not_convert_has_its_code() {
    let with = |key: &str, value: Value| {
        let mut args = good_args();
        args[key] = value;
        codes(&takes(args))
    };
    assert_eq!(with("n", json!(10.0)), ["LC8104"], "an integer written with a fraction");
    assert_eq!(with("n", json!("x")), ["LC8104"]);
    assert_eq!(with("k", json!("Maybe")), ["LC8104"], "no such variant");
    assert_eq!(with("v", json!(220)), ["LC8105"], "no unit for a type with one");
    assert_eq!(with("v", json!("2 A")), ["LC8105"], "another dimension");
    assert_eq!(with("d", json!("100")), ["LC8105"], "a duration without a unit");
    assert_eq!(with("d", json!(100)), ["LC8105"], "a JSON number has no unit");
    // A JSON value that is neither a number nor a string does not read, for a duration as for a number with a unit
    // (decision of the owner, 2026-11-13).
    for value in [json!(true), json!(null), json!([]), json!({})] {
        assert_eq!(with("v", value.clone()), ["LC8104"], "{value} for an f64[V]");
        assert_eq!(with("d", value.clone()), ["LC8104"], "{value} for a duration");
    }
    assert_eq!(with("n", json!(300)), ["LC8106"], "beyond a u8");
    assert_eq!(with("v", json!("1e999 mV")), ["LC8106"], "beyond an f64");
    assert_eq!(with("n", json!("1000000000000000000000000000000000000000000")), ["LC8104"], "a u8 is a JSON number");
    assert_eq!(with("n", json!(1e42)), ["LC8104"], "a fraction, as JSON writes it");
    assert_eq!(with("xs", json!(["10"])), ["LC8104"], "a number without a unit is a JSON number (decision of the owner, 2026-11-10)");
    assert_eq!(with("xs", json!(["-nan"])), ["LC8104"], "no number of the language");
    let mut args = good_args();
    args["v"] = json!("1000000000000000000000000000000000000000000 mV");
    assert_eq!(takes(args)["outputs"][0]["value"], "1e42 mV", "digits past 128 bits are still a real");
    assert_eq!(with("s", json!({ "name": "a" })), ["LC8104"], "a field missing");
    let mut args = good_args();
    args["nope"] = json!(1);
    assert_eq!(codes(&takes(args)), ["LC8102"]);
    let mut args = good_args();
    args.as_object_mut().unwrap().remove("n");
    assert_eq!(codes(&takes(args)), ["LC8103"]);
    // Every problem is found, in one report.
    let mut args = good_args();
    args["n"] = json!(300);
    args["v"] = json!(1);
    assert_eq!(codes(&takes(args)), ["LC8105", "LC8106"]);
}

#[test]
fn an_unknown_function_and_an_unknown_element_are_diagnostics_not_command_errors() {
    let memory = project();
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "doubel" }));
    assert_eq!(codes(&report), ["LC8101"]);
    assert_eq!(report["check"]["diagnostics"][0]["fixes"][0]["title"], "did you mean `double`?");
    assert_eq!(report["check"]["diagnostics"][0]["file"], ".", "at the folder, with no position");
    let report = ok(&mut session, "run.start", json!({ "function": "watch", "set": [{ "element": "stop", "value": true, "at": "0 s" }] }));
    assert_eq!(codes(&report), ["LC8108"]);
    let report = ok(&mut session, "run.start", json!({ "function": "watch", "set": [{ "element": "stop_switch", "value": true, "at": "0 s" }] }));
    assert_eq!(report["outputs"][0]["value"], true, "set before the first node: {report}");
    assert_eq!(report["panel"][0]["by"], "set");
}

/// Issue #187: a run at an `extern` function is refused with `LC8113` before anything runs, not a fault of the runtime
/// (`LC8004`). By hand from cli.md 6.6: in the file of the function, at its declaration, which starts at `extern` on line 4
/// (spec 14, `extern_decl`). Its signature reads, so its arguments are judged against it (cli.md 6.1, step 2): an unknown
/// one adds `LC8102` at the first input (`timeout` at 5:10), and an input that holds an opaque type `LC8107` at that
/// input (`session` at 5:9). Order follows the places (cli.md 4.2): `LC8113` on line 4 before the argument problems on
/// line 5 (issue #453).
#[test]
fn a_run_at_an_extern_function_is_refused() {
    let memory = project();
    memory.put(
        "/p/write.lcf",
        "labcraft 1\n\n/// Sends a command.\nextern rust(crate: \"labcraft-visa\", function: \"write\")\nfn write(timeout: duration = 2 s, err: error = none) -> (err: error)\n",
    );
    memory.put(
        "/p/send.lcf",
        "labcraft 1\n\n/// Sends a command on a session.\nextern rust(crate: \"labcraft-visa\", function: \"send\")\nfn send(session: Session, err: error = none) -> (session: Session, err: error)\n",
    );
    memory.put("/p/Session.lct", "labcraft 1\n\n/// A handle.\ntype Session = opaque\n");
    let mut session = session(&memory);
    for (function, args, expected) in [
        ("write", json!({}), vec!["LC8113"]),
        ("write", json!({ "nope": 1 }), vec!["LC8113", "LC8102"]),
        ("send", json!({}), vec!["LC8113", "LC8107"]),
    ] {
        let report = ok(&mut session, "run.start", json!({ "function": function, "args": args, "trace": "none" }));
        assert_eq!(codes(&report), expected, "{report}");
        let diagnostics = report["check"]["diagnostics"].as_array().unwrap();
        let refusal = diagnostics.iter().find(|diagnostic| diagnostic["code"] == "LC8113").unwrap();
        assert_eq!((&refusal["file"], &refusal["span"]["start"]["line"]), (&json!(format!("{function}.lcf")), &json!(4)), "{report}");
        assert_eq!(report["outputs"], json!([]));
    }
    // An unknown argument is at the first input, not at the `extern` declaration that `LC8113` keeps (issue #453).
    let report = ok(&mut session, "run.start", json!({ "function": "write", "args": { "nope": 1 }, "trace": "none" }));
    let unknown = &report["check"]["diagnostics"][1];
    assert_eq!(unknown["code"], "LC8102");
    assert_eq!((&unknown["file"], &unknown["span"]["start"]), (&json!("write.lcf"), &json!({ "line": 5, "column": 10 })), "{report}");
    let report = ok(&mut session, "run.start", json!({ "function": "send", "args": { "session": 1 }, "trace": "none" }));
    assert_eq!(codes(&report), ["LC8113", "LC8107"]);
    let opaque = &report["check"]["diagnostics"][1];
    assert_eq!((&opaque["file"], &opaque["span"]["start"]), (&json!("send.lcf"), &json!({ "line": 5, "column": 9 })), "{report}");
    // The nearest names of an unknown function are those a run can start at: `write`, one letter away, is not offered.
    let report = ok(&mut session, "run.start", json!({ "function": "writ", "trace": "none" }));
    assert_eq!(codes(&report), ["LC8101"]);
    assert!(!report["check"]["diagnostics"][0].to_string().contains("`write`"), "{report}");
}

/// Issue #453: when `check` refuses the run, the arguments are still judged against the signature, each at its name
/// (cli.md 6.1). By hand from the file `fn f(x: f64, y: f64) -> (z: f64) {` on line 3: `x` at 3:6, `y` at 3:14, `z` at
/// 3:26 (`LC4002`). With `{"x": "abc", "nope": 1}`, `LC8102` and `LC8104` share 3:6 (same place, by code) and `LC8103`
/// is at 3:14. `CheckPart::of_report` lists the diagnostics of `check` before those of the run, so `LC4002` comes first
/// even though 4.2 would put 3:6 before 3:26 if the two lists were sorted together.
#[test]
fn a_refused_run_still_locates_its_argument_problems() {
    let memory = project();
    memory.put("/p/f.lcf", "labcraft 1\n\nfn f(x: f64, y: f64) -> (z: f64) {\n}\n");
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "f", "args": { "x": "abc", "nope": 1 }, "trace": "none" }));
    assert_eq!(codes(&report), ["LC4002", "LC8102", "LC8104", "LC8103"], "{report}");
    let diagnostics = report["check"]["diagnostics"].as_array().unwrap();
    let at = |index: usize| (&diagnostics[index]["file"], &diagnostics[index]["span"]["start"]);
    assert_eq!(at(0), (&json!("f.lcf"), &json!({ "line": 3, "column": 26 })), "LC4002 at `z`: {report}");
    assert_eq!(at(1), (&json!("f.lcf"), &json!({ "line": 3, "column": 6 })), "LC8102 at the first input: {report}");
    assert_eq!(at(2), (&json!("f.lcf"), &json!({ "line": 3, "column": 6 })), "LC8104 at `x`: {report}");
    assert_eq!(at(3), (&json!("f.lcf"), &json!({ "line": 3, "column": 14 })), "LC8103 at `y`: {report}");
    // A value that does not read for its type alone, still at the name of the input.
    let report = ok(&mut session, "run.start", json!({ "function": "f", "args": { "x": "abc", "y": 1.0 }, "trace": "none" }));
    assert_eq!(codes(&report), ["LC4002", "LC8104"], "{report}");
    assert_eq!(
        (&report["check"]["diagnostics"][1]["file"], &report["check"]["diagnostics"][1]["span"]["start"]),
        (&json!("f.lcf"), &json!({ "line": 3, "column": 6 })),
        "{report}"
    );
}

#[test]
fn what_the_command_line_calls_wrong_usage_is_a_command_error() {
    let memory = project();
    let mut session = session(&memory);
    let code = |session: &mut Session, params: Value| session.execute("run.start", &params).unwrap_err().code;
    assert_eq!(code(&mut session, json!({ "function": "a..b" })), "params.invalid");
    assert_eq!(code(&mut session, json!({ "function": "double", "set": [{ "element": "e", "value": 1, "at": "-1 s" }] })), "params.invalid");
    assert_eq!(code(&mut session, json!({ "function": "double", "args": { "next": 1 } })), "params.invalid", "a reserved word is no name");
    assert_eq!(code(&mut session, json!({ "function": "double", "timeout": "30" })), "params.invalid", "seconds are not assumed");
    assert_eq!(code(&mut session, json!({ "function": "double", "wait": "301 s" })), "params.invalid");
    assert_eq!(code(&mut session, json!({ "function": "double", "folder": "../x" })), "path.outside_project");
    assert_eq!(code(&mut session, json!({ "function": "double", "mode": "real_time", "schedule_seed": 1 })), "params.invalid");
    assert_eq!(code(&mut session, json!({ "function": "double", "mode": "real_time", "max_real_time": "1 s" })), "params.invalid");
}

#[test]
fn a_long_run_is_followed_and_aborted_while_the_session_answers() {
    let memory = project();
    let mut session = session(&memory);
    let limits = json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "0 s", "trace": "none" });
    let running = ok(&mut session, "run.start", limits.clone());
    assert_eq!(running["status"], "running", "{running}");
    assert_eq!(running["run"], "r1");
    let busy = session.execute("run.start", &limits).unwrap_err();
    assert_eq!((busy.code, busy.run.as_deref()), ("run.busy", Some("r1")));
    assert_eq!(busy.to_json()["error"]["run"], "r1");
    // The session goes on answering while the run goes.
    assert_eq!(ok(&mut session, "library.check", json!({}))["schema"], "labcraft-check/1");
    // The run may not be in its loop yet when it is first asked (`"loops": []`): asked again, a bounded number of times.
    let mut status = ok(&mut session, "run.status", json!({}));
    for _ in 0..200 {
        if status["loops"].as_array().is_some_and(|loops| !loops.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        status = ok(&mut session, "run.status", json!({}));
    }
    assert_eq!(status["status"], "running");
    assert_eq!(status["loops"][0]["function"], "forever", "{status}");
    assert_eq!(status["loops"][0]["node"], "n");
    // Reached without the session, as an MCP server would.
    let runs = session.runs();
    let waited = runs.execute(session.workspace(), session.root(), "run.wait", &json!({ "wait": "10 ms" })).unwrap();
    assert_eq!(waited["status"], "running");
    let aborted = ok(&mut session, "run.abort", json!({ "run": "r1" }));
    assert_eq!(aborted["status"], "aborted", "{aborted}");
    assert_eq!(aborted["abort"]["by"], "request");
    assert_eq!(aborted["abort"]["loops"][0]["node"], "n");
    assert_eq!(ok(&mut session, "run.wait", json!({})), aborted, "an ended run is left as it is");
    assert_eq!(ok(&mut session, "run.abort", json!({})), aborted);
}

#[test]
fn the_last_16_reports_are_kept() {
    let memory = project();
    let mut session = session(&memory);
    assert_eq!(session.execute("run.status", &json!({})).unwrap_err().code, "run.unknown", "no run yet");
    for _ in 0..17 {
        ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1 }, "trace": "none" }));
    }
    assert_eq!(session.execute("run.wait", &json!({ "run": "r1" })).unwrap_err().code, "run.unknown");
    assert_eq!(ok(&mut session, "run.wait", json!({ "run": "r2" }))["run"], "r2");
    assert_eq!(ok(&mut session, "run.status", json!({}))["run"], "r17");
}

#[test]
fn run_trace_reads_a_trace_in_pages_with_its_calls() {
    let memory = project();
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "spin" }));
    assert_eq!(report["status"], "ok");
    // By hand: `m` runs once in each of the 100 iterations.
    let page = ok(&mut session, "run.trace", json!({ "node": "m", "limit": 10 }));
    assert_eq!(page["header"]["function"], "spin");
    let events = page["events"].as_array().unwrap();
    assert_eq!(events.len(), 10);
    assert!(events.iter().all(|event| event["node"] == "m" && event["event"] == "ran"));
    assert_eq!(events[3]["iter"], json!([3]));
    assert_eq!(page["calls"][0]["event"], "call", "the call of frame 0, so that the values decode");
    assert_eq!(page["calls"][0]["frame"], 0);
    let next = page["next"].as_u64().unwrap();
    let second = ok(&mut session, "run.trace", json!({ "node": "m", "limit": 10, "from": next }));
    assert_eq!(second["events"][0]["iter"], json!([10]));
    let all = ok(&mut session, "run.trace", json!({ "function": "spin", "node": "m", "limit": 2000 }));
    assert_eq!(all["events"].as_array().unwrap().len(), 100);
    assert_eq!(all["next"], Value::Null);
    let ends = ok(&mut session, "run.trace", json!({ "event": "end" }));
    assert_eq!(ends["events"][0]["status"], "ok");
    // A run without a trace file.
    ok(&mut session, "run.start", json!({ "function": "spin", "trace": "none" }));
    assert_eq!(session.execute("run.trace", &json!({})).unwrap_err().code, "run.unknown");
    assert_eq!(ok(&mut session, "run.trace", json!({ "run": "r1", "event": "end" }))["events"][0]["status"], "ok", "still the last of `spin`");
    ok(&mut session, "run.start", json!({ "function": "spin" }));
    let replaced = session.execute("run.trace", &json!({ "run": "r1" })).unwrap_err();
    assert_eq!(replaced.code, "run.unknown", "a later run replaced it");
}

#[test]
fn an_inline_trace_is_in_the_report() {
    let memory = project();
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 2 }, "trace": "inline" }));
    assert_eq!(report["trace"]["header"]["schema"], "labcraft-trace/1");
    let events = report["trace"]["events"].as_array().unwrap();
    assert_eq!(events.first().unwrap()["event"], "call");
    assert_eq!(events.last().unwrap()["event"], "end");
    assert!(memory.get("/p/.labcraft/runs/double.trace.jsonl").is_none(), "nothing written");
}

/// Every code a run gives for its arguments, settings and simulation file is a row of cli.md 6.6, an error (decision of the
/// owner, 2026-11-10: the table there is the reference of these families, which stay out of the enumeration `Code`).
#[test]
fn the_codes_of_a_run_are_those_of_cli_md_6_6() {
    let cli = include_str!("../../../../docs/cli.md");
    let table: Vec<&str> = cli
        .split("### 6.6 Codes of `run`")
        .nth(1)
        .unwrap()
        .split("\n### ")
        .next()
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("| `LC8"))
        .collect();
    let source = concat!(include_str!("prepare.rs"), include_str!("convert.rs"));
    let mut emitted: Vec<&str> = source.match_indices("\"LC8").filter_map(|(at, _)| source.get(at + 1..at + 7)).collect();
    emitted.sort_unstable();
    emitted.dedup();
    assert!(emitted.len() >= 9, "{emitted:?}");
    for code in emitted {
        assert!(table.iter().any(|row| row.starts_with(&format!("| `{code}` | error |"))), "{code} is not an error of cli.md 6.6");
    }
}

#[test]
fn a_huge_integer_is_out_of_range_and_wide_integers_are_strings_of_digits() {
    let memory = project();
    memory.put("/p/wide.lcf", "labcraft 1\n\nuse core\n\n/// An i64.\nfn wide(n: i64) -> (m: i64) {\n    m = core.add(n, 1)\n}\n");
    let mut session = session(&memory);
    let run = |session: &mut Session, n: Value| ok(session, "run.start", json!({ "function": "wide", "args": { "n": n }, "trace": "none" }));
    // By hand: 2^53 + 1 = 9007199254740993, given as digits since JSON numbers stop being exact past 2^53 - 1.
    assert_eq!(run(&mut session, json!("9007199254740993"))["outputs"][0]["value"], "9007199254740994");
    assert_eq!(codes(&run(&mut session, json!("1000000000000000000000000000000000000000000"))), ["LC8106"]);
    assert_eq!(codes(&run(&mut session, json!(9_007_199_254_740_993_u64))), ["LC8106"], "a JSON number past 2^53 - 1 is not exact");
}

#[test]
fn a_bad_argument_and_a_bad_setting_are_both_said() {
    let memory = project();
    memory.put("/p/both.lcf", "labcraft 1\n\nuse ui\n\n/// Reads a switch.\nfn both(x: f64) -> (on: bool) {\n    on = ui.get(stop_switch)\n}\n\npanel {\n    control stop_switch: switch\n}\n");
    let mut session = session(&memory);
    let report = ok(
        &mut session,
        "run.start",
        json!({ "function": "both", "args": { "x": "a" }, "set": [{ "element": "stop", "value": true, "at": "0 s" }] }),
    );
    // Sorted as cli.md 4.2 sorts them: the unknown element has no position, so it comes first in `both.lcf`.
    assert_eq!(codes(&report), ["LC8108", "LC8104"]);
    // By hand: `x` is on line 6 of `both.lcf`.
    assert_eq!(report["check"]["diagnostics"][1]["span"]["start"]["line"], 6, "at the name of the input: {report}");
}

#[test]
fn a_limit_given_as_null_is_removed() {
    let memory = project();
    let mut session = session(&memory);
    // `forever` would reach 10,000 iterations in a moment; without a limit it is still running.
    let running =
        ok(&mut session, "run.start", json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "200 ms", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    assert_eq!(ok(&mut session, "run.abort", json!({}))["status"], "aborted");
}

#[test]
fn a_page_of_a_trace_takes_an_event_larger_than_a_page() {
    let memory = project();
    let big = "x".repeat(4 << 20);
    let trace = format!(
        "{{\"schema\":\"labcraft-trace/1\",\"run\":\"r1\",\"function\":\"big\",\"mode\":\"deterministic\",\"files\":[]}}\n\
         {{\"seq\":1,\"t_ms\":0.0,\"event\":\"call\",\"frame\":0,\"function\":\"big\",\"in\":[{{\"name\":\"s\",\"type\":\"string\",\"value\":\"{big}\"}}]}}\n\
         {{\"seq\":2,\"t_ms\":0.0,\"event\":\"end\",\"status\":\"ok\"}}\n"
    );
    memory.put("/p/.labcraft/runs/big.trace.jsonl", trace);
    let mut session = session(&memory);
    let first = ok(&mut session, "run.trace", json!({ "function": "big", "limit": 1 }));
    assert_eq!(first["events"].as_array().map(Vec::len), Some(1), "the event of 4 MiB, its value cut by the bound");
    assert_eq!(first["next"], 2, "paging goes on");
    let second = ok(&mut session, "run.trace", json!({ "function": "big", "from": 2 }));
    assert_eq!(second["events"][0]["event"], "end");
}

#[test]
fn a_trace_is_never_written_or_read_through_a_link_out_of_the_project() {
    let memory = project();
    memory.put_folder("/outside");
    memory.put("/outside/double.trace.jsonl", "{\"schema\":\"labcraft-trace/1\"}\n");
    memory.put_link("/p/.labcraft/runs", "/outside");
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1 } }));
    assert_eq!(report["status"], "ok");
    assert_eq!(report["trace"]["error"]["code"], "file.unwritable", "{report}");
    let mut names = Vec::new();
    memory.read_dir(std::path::Path::new("/outside"), &mut |entry| names.push(entry.unwrap().name)).unwrap();
    assert_eq!(names, ["double.trace.jsonl"], "nothing written there");
    assert_eq!(session.execute("run.trace", &json!({ "function": "double" })).unwrap_err().code, "path.outside_project");
    // A folder of its own under the link is not made there either.
    memory.put("/p/a/double.lcf", DOUBLE);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "folder": "a", "args": { "x": 1 } }));
    assert_eq!(report["trace"]["error"]["code"], "file.unwritable");
    assert!(memory.metadata(std::path::Path::new("/outside/a")).is_err(), "no folder made out of the project");
    assert_eq!(session.execute("run.trace", &json!({ "function": "double", "folder": ".labcraft" })).unwrap_err().code, "path.outside_project");
}

#[test]
fn a_run_of_a_folder_has_its_trace_in_a_folder_of_its_own() {
    let memory = project();
    memory.put("/p/sub/double.lcf", DOUBLE);
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "folder": "sub", "args": { "x": 1 } }));
    assert_eq!(report["trace"]["file"], ".labcraft/runs/sub/double.trace.jsonl");
    ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1 } }));
    assert_eq!(ok(&mut session, "run.trace", json!({ "run": "r1", "event": "end" }))["events"][0]["status"], "ok", "not replaced by `./double`");
    let read = ok(&mut session, "run.trace", json!({ "function": "double", "folder": "sub", "event": "end" }));
    assert_eq!(read["file"], ".labcraft/runs/sub/double.trace.jsonl");
}

#[test]
fn two_sessions_of_one_process_never_share_a_partial_and_a_run_ends_with_its_session() {
    let memory = project();
    let long = json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "0 s" });
    let mut first = session(&memory);
    let mut second = session(&memory);
    assert_eq!(ok(&mut first, "run.start", long.clone())["status"], "running");
    assert_eq!(ok(&mut second, "run.start", long)["status"], "running");
    // Each run makes its `.partial` on its own thread, as it starts.
    let mut partials = Vec::new();
    for _ in 0..200 {
        partials.clear();
        memory
            .read_dir(std::path::Path::new("/p/.labcraft/runs"), &mut |entry| {
                let name = entry.unwrap().name;
                if name.to_string_lossy().ends_with(".partial") {
                    partials.push(name);
                }
            })
            .unwrap();
        if partials.len() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(partials.len(), 2, "one each: {partials:?}");
    let runs = second.runs();
    let (ws, root) = (Arc::clone(&memory), PathBuf::from("/p"));
    drop(second);
    let ended = runs.execute(&*ws, &root, "run.wait", &json!({ "wait": "30 s" })).unwrap();
    assert_eq!((ended["status"].as_str(), ended["abort"]["by"].as_str()), (Some("aborted"), Some("interrupt")), "{ended}");
    assert!(ended["trace"].get("error").is_none(), "{ended}");
    assert_eq!(ok(&mut first, "run.abort", json!({}))["trace"].get("error"), None);
}

// The command line (cli.md 6; decisions of the owner, 2026-11-11) -----------------------------------------------------

fn texts(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}

fn outside(path: &str, shown: &str) -> Option<crate::runs::Outside> {
    Some(crate::runs::Outside { path: PathBuf::from(path), shown: shown.to_owned() })
}

fn from_line(memory: &Arc<Memory>, params: Value, line: crate::runs::CommandLine) -> Value {
    let mut session = session(memory);
    session.start_run(&params, line).unwrap_or_else(|error| panic!("{}", error.to_json()))
}

/// The inputs of `takes` but `n`, as the command line writes them.
const GOOD_TEXTS: [(&str, &str); 5] =
    [("v", "0.22V"), ("d", "100ms"), ("k", "Fail"), ("xs", "[1, 2.5]"), ("s", r#"{"name": "a", "voltage": "230 V"}"#)];

#[test]
fn the_command_line_gives_values_as_text_with_the_freedoms_of_cli_6_3() {
    let memory = project();
    let mut args = texts(&GOOD_TEXTS);
    // A string is its text as it is, even one that JSON would read as a number.
    args.extend(texts(&[("n", "7"), ("label", "10")]));
    let line = crate::runs::CommandLine { args, ..Default::default() };
    let report = from_line(&memory, json!({ "function": "takes", "trace": "none" }), line);
    assert_eq!(report["status"], "ok", "{report}");
    // By hand: 0.22 V, the unit written without its space, is 220 mV; 7 + 1.
    assert_eq!(report["outputs"][0]["value"], "220.0 mV");
    assert_eq!(report["outputs"][1]["value"], 8);
}

#[test]
fn a_text_that_does_not_convert_has_the_code_of_its_problem() {
    for (name, text, code) in [
        ("n", "seven", "LC8104"),
        ("n", "300", "LC8106"),
        ("n", "7.0", "LC8104"),
        ("v", "220", "LC8105"),
        ("s", "{bad", "LC8104"),
        ("xs", "[1e999]", "LC8106"),
    ] {
        let memory = project();
        let mut args: Vec<(String, String)> = texts(&GOOD_TEXTS).into_iter().filter(|(given, _)| given != name).collect();
        if name != "n" {
            args.push(("n".to_owned(), "7".to_owned()));
        }
        args.push((name.to_owned(), text.to_owned()));
        let line = crate::runs::CommandLine { args, ..Default::default() };
        let report = from_line(&memory, json!({ "function": "takes", "trace": "none" }), line);
        assert_eq!(codes(&report), [code], "{name}={text}: {report}");
        assert_eq!(report["check"]["diagnostics"][0]["file"], "takes.lcf", "at the name of the input");
    }
}

#[test]
fn the_file_of_args_has_its_problems_at_its_keys_and_an_arg_replaces_its_value() {
    let memory = project();
    memory.put("/w/args.json", "{\n  \"v\": \"1 V\",\n  \"n\": 300,\n  \"zz\": 1\n}\n");
    let rest = || texts(&GOOD_TEXTS).into_iter().filter(|(name, _)| name != "v").collect::<Vec<_>>();
    let line = crate::runs::CommandLine { args: rest(), args_file: outside("/w/args.json", "w/args.json"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "takes", "trace": "none" }), line);
    let diagnostics = report["check"]["diagnostics"].as_array().unwrap();
    let found: Vec<(&str, &str, u64, u64)> = diagnostics
        .iter()
        .map(|d| {
            let start = &d["span"]["start"];
            (d["code"].as_str().unwrap(), d["file"].as_str().unwrap(), start["line"].as_u64().unwrap(), start["column"].as_u64().unwrap())
        })
        .collect();
    // By hand: `"n"` is on line 3 and `"zz"` on line 4, both at column 3, after two spaces; in the order of their places.
    assert_eq!(found, [("LC8106", "w/args.json", 3, 3), ("LC8102", "w/args.json", 4, 3)], "{report}");
    // `--arg n=7` replaces the 300 of the file; `zz` still names no input.
    let mut args = rest();
    args.push(("n".to_owned(), "7".to_owned()));
    let line = crate::runs::CommandLine { args, args_file: outside("/w/args.json", "w/args.json"), ..Default::default() };
    assert_eq!(codes(&from_line(&memory, json!({ "function": "takes", "trace": "none" }), line)), ["LC8102"]);
}

#[test]
fn a_file_of_args_that_is_not_an_object_of_inputs_is_refused_in_the_file() {
    for (text, code, line_at) in [("{\"n\": 1, \"n\": 2}", "LC8104", Some(1)), ("[1]", "LC8104", None), ("{\"n\": ", "LC8104", Some(1))] {
        let memory = project();
        memory.put("/w/args.json", text);
        let line = crate::runs::CommandLine { args_file: outside("/w/args.json", "args.json"), ..Default::default() };
        let report = from_line(&memory, json!({ "function": "double", "trace": "none" }), line);
        let first = &report["check"]["diagnostics"][0];
        assert_eq!((first["code"].as_str(), first["file"].as_str()), (Some(code), Some("args.json")), "{text}: {report}");
        assert_eq!(first["span"]["start"]["line"].as_u64(), line_at, "{text}");
    }
    let memory = project();
    let line =
        crate::runs::CommandLine { args_file: outside("/w/none.json", "none.json"), sim: outside("/w/none.toml", "none.toml"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double", "trace": "none" }), line);
    let files: Vec<(&str, &str)> =
        report["check"]["diagnostics"].as_array().unwrap().iter().map(|d| (d["code"].as_str().unwrap(), d["file"].as_str().unwrap())).collect();
    // A path is data: files that do not exist give `LC0001`, each at itself, in the order of their names; `x` is not said
    // to have no argument, since the file of `--args` that did not read may have given it.
    assert_eq!(files, [("LC0001", "none.json"), ("LC0001", "none.toml")], "{report}");
}

#[test]
fn paths_are_shown_from_the_current_folder_of_the_command_line() {
    let memory = project();
    let current = || Some(PathBuf::from("/"));
    let line = crate::runs::CommandLine { current: current(), args: texts(&[("x", "1.5")]), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double" }), line);
    assert_eq!(report["trace"]["file"], "p/.labcraft/runs/double.trace.jsonl", "{report}");
    assert!(memory.get("/p/.labcraft/runs/double.trace.jsonl").is_some(), "under the root, as ever");
    let line = crate::runs::CommandLine { current: current(), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "doubel", "trace": "none" }), line);
    assert_eq!(report["check"]["diagnostics"][0]["file"], "p", "{report}");
    let line = crate::runs::CommandLine { current: current(), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double", "trace": "none" }), line);
    assert_eq!(report["check"]["diagnostics"][0]["file"], "p/double.lcf", "{report}");
}

#[test]
fn a_trace_to_a_file_goes_there_and_the_folder_of_runs_is_left_alone() {
    let memory = project();
    memory.put_folder("/out");
    memory.put("/out/t.jsonl.3-1-r1.partial", "{}\n");
    let line = crate::runs::CommandLine { args: texts(&[("x", "2")]), trace: outside("/out/t.jsonl", "out/t.jsonl"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double" }), line);
    assert_eq!(report["trace"]["file"], "out/t.jsonl", "{report}");
    let trace = String::from_utf8(memory.get("/out/t.jsonl").unwrap()).unwrap();
    assert!(trace.starts_with("{\"schema\":\"labcraft-trace/1\""), "{trace}");
    assert!(memory.get("/p/.labcraft").is_none() && memory.link_metadata(std::path::Path::new("/p/.labcraft")).is_err(), "nothing under the root");
    let mut names = Vec::new();
    memory.read_dir(std::path::Path::new("/out"), &mut |entry| names.push(entry.unwrap().name.to_string_lossy().into_owned())).unwrap();
    names.sort();
    // The `.partial` of process 3, which holds no lock, is gone; this process holds its lock beside the file.
    assert_eq!(names, [".7.lock", "t.jsonl"]);
    // A folder that does not exist: the run goes on, and the report says why there is no trace.
    let line = crate::runs::CommandLine { args: texts(&[("x", "2")]), trace: outside("/nowhere/t.jsonl", "nowhere/t.jsonl"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double" }), line);
    assert_eq!((report["status"].as_str(), report["trace"]["error"]["code"].as_str()), (Some("ok"), Some("file.unwritable")), "{report}");
}

#[test]
fn a_setting_of_the_command_line_converts_as_an_argument_does() {
    let memory = project();
    let set = vec![("stop_switch".to_owned(), "true".to_owned(), "0s".to_owned())];
    let line = crate::runs::CommandLine { set, ..Default::default() };
    let report = from_line(&memory, json!({ "function": "watch", "trace": "none" }), line);
    // By hand: set at 0 s, before the first node, so the read sees it.
    assert_eq!(report["outputs"][0]["value"], true, "{report}");
    assert_eq!(report["panel"][0]["by"], "set", "{report}");
    let set = vec![("stop_switch".to_owned(), "maybe".to_owned(), "0s".to_owned())];
    let line = crate::runs::CommandLine { set, ..Default::default() };
    assert_eq!(codes(&from_line(&memory, json!({ "function": "watch", "trace": "none" }), line)), ["LC8104"]);
}

#[test]
fn a_warning_in_a_file_of_the_folder_reached_through_a_lib_path_copy_refuses_under_deny_warnings() {
    // `x` is found through `--lib-path /p/vendor`, so the run reaches `vendor/x/f.lcf` as a dependency; it is a file of
    // the folder all the same (architecture 10.1, cli.md 6.1), and its warning (`LC2020`, `core` imported twice) counts.
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", "labcraft 1\n\nuse x\n\n/// Calls x.\nfn main() -> (y: f64) {\n    y = x.f()\n}\n");
    memory.put("/p/vendor/x/f.lcf", "labcraft 1\n\nuse core\nuse core\n\n/// One.\nfn f() -> (y: f64) {\n    y = core.add(1.0, 0.0)\n}\n");
    let run = |deny: bool| {
        let config = Config {
            root: PathBuf::from("/p"),
            lib_paths: vec![PathBuf::from("/p/vendor")],
            limits: Limits::default(),
            shipped: Shipped::default(),
            natives: Vec::new(),
            clock: Arc::new(Still),
            process: 7,
        };
        let mut session = Session::new(Arc::clone(&memory) as Arc<dyn Workspace>, config, false).unwrap();
        ok(&mut session, "run.start", json!({ "function": "main", "deny_warnings": deny, "trace": "none" }))
    };
    let plain = run(false);
    assert_eq!(plain["status"], "ok", "{plain}");
    let denied = run(true);
    assert_eq!(denied["status"], "refused", "{denied}");
    let codes: Vec<&str> = denied["check"]["diagnostics"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
    assert!(codes.contains(&"LC2020"), "{denied}");
}

#[test]
fn a_number_that_no_f64_holds_is_out_of_range_in_text_and_in_the_file_of_args() {
    let memory = project();
    // cli.md 6.6 names `1e999` under `LC8106`.
    let line = crate::runs::CommandLine { args: texts(&[("x", "1e999")]), ..Default::default() };
    assert_eq!(codes(&from_line(&memory, json!({ "function": "double", "trace": "none" }), line)), ["LC8106"]);
    memory.put("/w/args.json", "{\"x\": 1e999}");
    let line = crate::runs::CommandLine { args_file: outside("/w/args.json", "args.json"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double", "trace": "none" }), line);
    assert_eq!(codes(&report), ["LC8106"], "no `LC8103` after it: {report}");
    // By hand: `1e999` starts at byte 6, column 7.
    assert_eq!(report["check"]["diagnostics"][0]["span"]["start"]["column"], 7, "{report}");
}

#[test]
fn a_lock_with_no_partial_left_of_a_process_that_no_longer_runs_goes() {
    let memory = project();
    memory.put("/p/.labcraft/runs/.40.lock", "");
    let running = memory.try_lock(std::path::Path::new("/p/.labcraft/runs/.41.lock")).unwrap();
    let mut session = session(&memory);
    ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1 } }));
    assert!(memory.get("/p/.labcraft/runs/.40.lock").is_none(), "free, with no `.partial`: an ended process left it");
    assert!(memory.get("/p/.labcraft/runs/.41.lock").is_some(), "held");
    drop(running);
}

#[test]
fn a_file_of_args_of_many_unknown_keys_lists_the_first_and_counts_them_all() {
    let memory = project();
    let keys: Vec<String> = (0..1500).map(|index| format!("\"k{index}\": 1")).collect();
    memory.put("/w/args.json", format!("{{{}, \"x\": 2}}", keys.join(", ")));
    let line = crate::runs::CommandLine { args_file: outside("/w/args.json", "args.json"), ..Default::default() };
    let report = from_line(&memory, json!({ "function": "double", "trace": "none" }), line);
    // By hand: 1,500 keys name no input; `--max-report` is 1,000 by default, so 1,000 are said and 500 counted.
    assert_eq!(report["check"]["diagnostics"].as_array().unwrap().len(), 1000, "{}", report["check"]["summary"]);
    assert_eq!(report["check"]["summary"]["errors"], 1500);
    assert_eq!(report["check"]["summary"]["truncated"], true);
}

#[test]
fn a_large_json_number_reads_and_one_that_no_integer_type_holds_is_out_of_range() {
    let memory = project();
    // `serde_json` writes 1e20 back as `1e+20`; by hand, 1e20 × 2.
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "double", "args": { "x": 1e20 }, "trace": "none" }));
    assert_eq!(report["outputs"][0]["value"], 2e20, "{report}");
    let mut args: Vec<(String, String)> = texts(&GOOD_TEXTS);
    args.push(("n".to_owned(), "99999999999999999999".to_owned()));
    let line = crate::runs::CommandLine { args, ..Default::default() };
    assert_eq!(codes(&from_line(&memory, json!({ "function": "takes", "trace": "none" }), line)), ["LC8106"]);
}

// Real time ----------------------------------------------------------------------------------------------------------------

/// Counts 10 ms waits until the switch is on.
const POLL: &str = "labcraft 1\n\nuse core\nuse time\nuse ui\n\n/// Counts until the switch is on.\nfn poll() -> (n: f64, err: error) {\n    n, err = loop carry n = 0.0, carry e = none {\n        e1 = time.wait(10 ms, err: e)\n        stop = ui.get(stop_switch, after: e1)\n        next n = core.add(n, 1.0)\n        next e = e1\n        until stop\n    }\n}\n\npanel {\n    control stop_switch: switch\n    control note: text_box\n}\n";

/// Waits 10 s.
const SLEEP: &str = "labcraft 1\n\nuse time\n\n/// Waits 10 s.\nfn sleep() -> (err: error) {\n    err = time.wait(10 s)\n}\n";

/// Waits 10 ms, then fails.
const FAILS: &str = "labcraft 1\n\nuse errors\nuse time\n\n/// Waits, then fails.\nfn fails() -> (err: error) {\n    e1 = time.wait(10 ms)\n    e2 = errors.make(code: 7, message: \"no\", category: io.timeout)\n    err = errors.merge(e1, e2)\n}\n";

/// The real clock, for runs in real time.
struct Real(std::time::Instant);

impl crate::Clock for Real {
    fn real_ns(&self) -> u64 {
        u64::try_from(self.0.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
    /// From 1970: no test here asserts the time of day.
    fn utc_ns(&self) -> i64 {
        0
    }
}

fn real_session() -> Session {
    real_session_with(&[])
}

/// A session in real time, with these files besides `poll` and `sleep`.
#[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
fn real_session_with(files: &[(&str, String)]) -> Session {
    session_on(Arc::new(Real(std::time::Instant::now())), files)
}

/// As [`real_session_with`], on this clock.
fn session_on(clock: Arc<dyn crate::Clock>, files: &[(&str, String)]) -> Session {
    let memory = Memory::new();
    memory.put("/p/poll.lcf", POLL);
    memory.put("/p/sleep.lcf", SLEEP);
    for (name, text) in files {
        memory.put(format!("/p/{name}"), text.as_str());
    }
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock,
        process: 7,
    };
    Session::new(Arc::new(memory) as Arc<dyn Workspace>, config, false).unwrap()
}

/// What a run asked of the system, in the order it came.
#[derive(Debug, PartialEq, Eq)]
enum Power {
    Held,
    Released,
    Refused,
}

/// A request not to sleep, which says when it ends.
struct Request(std::sync::mpsc::Sender<Power>);

impl Drop for Request {
    fn drop(&mut self) {
        let _ = self.0.send(Power::Released);
    }
}

/// The real clock, of a system that says what is asked of it; with `answer`, one that says nothing until told, then refuses.
struct Powered {
    clock: Real,
    said: std::sync::mpsc::Sender<Power>,
    answer: Option<std::sync::Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl crate::Clock for Powered {
    fn real_ns(&self) -> u64 {
        self.clock.real_ns()
    }
    fn utc_ns(&self) -> i64 {
        self.clock.utc_ns()
    }
    fn stay_awake(&self) -> Option<Box<dyn std::any::Any>> {
        if let Some(answer) = &self.answer {
            let _ = answer.lock().unwrap().recv();
            let _ = self.said.send(Power::Refused);
            return None;
        }
        let _ = self.said.send(Power::Held);
        Some(Box::new(Request(self.said.clone())))
    }
}

/// A session on a system that says on the channel what is asked of it.
#[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
fn powered_session(answer: Option<std::sync::mpsc::Receiver<()>>) -> (Session, std::sync::mpsc::Receiver<Power>) {
    let (said, heard) = std::sync::mpsc::channel();
    let clock = Powered { clock: Real(std::time::Instant::now()), said, answer: answer.map(std::sync::Mutex::new) };
    (session_on(Arc::new(clock), &[("fails.lcf", FAILS.to_owned())]), heard)
}

/// All that was asked, once the session is gone and every request with it: a request that nobody releases is no end.
fn all_asked(session: Session, heard: &std::sync::mpsc::Receiver<Power>) -> Vec<Power> {
    use std::sync::mpsc::RecvTimeoutError;
    drop(session);
    let mut asked = Vec::new();
    loop {
        match heard.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(power) => asked.push(power),
            Err(RecvTimeoutError::Disconnected) => return asked,
            Err(RecvTimeoutError::Timeout) => panic!("a request is still held after {asked:?}"),
        }
    }
}

#[test]
fn a_run_in_real_time_keeps_the_system_awake_until_it_ends_however_it_ends() {
    let patience = std::time::Duration::from_secs(10);
    for (function, limits, status) in
        [("poll", json!({}), "ok"), ("fails", json!({}), "error"), ("sleep", json!({}), "aborted"), ("poll", json!({ "max_iterations": 3 }), "fault")]
    {
        let (mut session, heard) = powered_session(None);
        let mut params = json!({ "function": function, "mode": "real_time", "wait": "0 s", "trace": "none" });
        params.as_object_mut().unwrap().extend(limits.as_object().unwrap().clone());
        ok(&mut session, "run.start", params);
        assert_eq!(heard.recv_timeout(patience), Ok(Power::Held), "{status}");
        match status {
            // These two go on until they are told: the request is held meanwhile.
            "ok" => {
                assert!(heard.try_recv().is_err(), "released while the run goes");
                ok(&mut session, "run.set_element", json!({ "element": "stop_switch", "value": true }));
            }
            "aborted" => {
                assert!(heard.try_recv().is_err(), "released while the run goes");
                ok(&mut session, "run.abort", json!({}));
            }
            _ => {}
        }
        let report = ok(&mut session, "run.wait", json!({ "wait": "10 s" }));
        assert_eq!(report["status"], status, "{report}");
        // The session is still there: the request ends with the run.
        assert_eq!(heard.recv_timeout(patience), Ok(Power::Released), "{status}");
        assert_eq!(all_asked(session, &heard), [], "{status}");
    }
}

#[test]
fn a_run_in_deterministic_mode_asks_nothing_of_the_system() {
    let (mut session, heard) = powered_session(None);
    assert_eq!(ok(&mut session, "run.start", json!({ "function": "sleep", "trace": "none" }))["status"], "ok");
    assert_eq!(all_asked(session, &heard), []);
}

#[test]
fn a_system_that_answers_late_and_refuses_to_stay_awake_changes_nothing_for_the_run() {
    let (answer, told) = std::sync::mpsc::channel();
    let (mut session, heard) = powered_session(Some(told));
    let start = json!({ "function": "fails", "mode": "real_time", "wait": "10 s", "trace": "none" });
    // The report is there while the system has not answered.
    let mut report = ok(&mut session, "run.start", start.clone());
    answer.send(()).unwrap();
    assert_eq!(all_asked(session, &heard), [Power::Refused]);
    let mut without = ok(&mut real_session_with(&[("fails.lcf", FAILS.to_owned())]), "run.start", start);
    for report in [&mut report, &mut without] {
        assert_eq!(report["status"], "error", "{report}");
        report["clock"]["real_ms"] = json!(0);
    }
    assert_eq!(report, without);
}

#[test]
fn run_set_element_sets_an_element_of_a_run_in_real_time() {
    let mut session = real_session();
    let running = ok(&mut session, "run.start", json!({ "function": "poll", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    // commands.md 7: `mode` says it, and `clock` has no simulated time.
    assert_eq!((running["status"].as_str(), running["mode"].as_str()), (Some("running"), Some("real_time")), "{running}");
    assert!(running["clock"].get("simulated_ms").is_none(), "{running}");
    // A setting that `--set` would refuse is `params.invalid`, whose message gives the code (commands.md 6.4), and the run goes on.
    let unknown = session.execute("run.set_element", &json!({ "element": "stop", "value": true })).unwrap_err();
    assert_eq!((unknown.code, unknown.parameter.as_deref()), ("params.invalid", Some("element")));
    assert!(unknown.message.starts_with("LC8108: "), "{}", unknown.message);
    let wrong = session.execute("run.set_element", &json!({ "element": "stop_switch", "value": 1 })).unwrap_err();
    assert_eq!((wrong.code, wrong.parameter.as_deref()), ("params.invalid", Some("value")));
    assert!(wrong.message.starts_with("LC8104: "), "{}", wrong.message);
    // Its entry of `panel`, once the run took it.
    let entry = ok(&mut session, "run.set_element", json!({ "element": "stop_switch", "value": true }));
    assert_eq!(
        (entry["run"].as_str(), entry["element"].as_str(), &entry["value"], entry["by"].as_str(), &entry["applied"]),
        (Some("r1"), Some("stop_switch"), &json!(true), Some("run.set_element"), &json!(true)),
        "{entry}"
    );
    assert!(entry["at_ms"].as_f64().is_some_and(|at| at >= 0.0), "{entry}");
    let report = ok(&mut session, "run.wait", json!({ "wait": "10 s" }));
    assert_eq!((report["status"].as_str(), report["mode"].as_str()), (Some("ok"), Some("real_time")), "{report}");
    assert!(report["outputs"][0]["value"].as_f64().is_some_and(|n| n >= 1.0), "the loop reads the switch after a wait: {report}");
    let mut in_panel = entry.clone();
    in_panel.as_object_mut().unwrap().remove("run");
    assert_eq!(report["panel"], json!([in_panel]));
    // With no run going: `run.unknown`.
    let ended = session.execute("run.set_element", &json!({ "element": "stop_switch", "value": true })).unwrap_err();
    assert_eq!(ended.code, "run.unknown");
}

#[test]
fn run_set_element_is_not_enabled_on_a_deterministic_run() {
    let memory = project();
    let mut session = session(&memory);
    let limits = json!({ "function": "forever", "max_iterations": null, "max_nodes": null, "wait": "0 s", "trace": "none" });
    assert_eq!(ok(&mut session, "run.start", limits)["status"], "running");
    // commands.md 6.4: the time a call arrives would date the change; a deterministic run takes it in `set`.
    let error = session.execute("run.set_element", &json!({ "element": "stop_switch", "value": true })).unwrap_err();
    assert_eq!(error.code, "command.not_enabled");
    assert!(error.message.contains("`set`"), "{}", error.message);
    assert_eq!(ok(&mut session, "run.abort", json!({}))["status"], "aborted");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
fn an_abort_wakes_a_run_that_waits_in_real_time() {
    let mut session = real_session();
    let running = ok(&mut session, "run.start", json!({ "function": "sleep", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running");
    let asked = std::time::Instant::now();
    let aborted = ok(&mut session, "run.abort", json!({}));
    // The run waits 10 s; the abort wakes it, and waits end at once (spec 8.2). Bounded, not timed: far below 10 s.
    assert!(asked.elapsed() < std::time::Duration::from_secs(5), "{:?}", asked.elapsed());
    assert_eq!((aborted["status"].as_str(), aborted["abort"]["by"].as_str()), (Some("aborted"), Some("request")), "{aborted}");
    assert!(aborted["abort"]["at_ms"].as_f64().is_some_and(|at| at < 5000.0), "{aborted}");
}

#[test]
fn what_only_deterministic_mode_has_is_refused_in_real_time_and_a_run_to_its_end_has_no_real_time() {
    let mut session = real_session();
    // Real time has no limit of iterations or nodes by default (cli.md 6.2): the run goes on, bounded by its timeout.
    let report = ok(&mut session, "run.start", json!({ "function": "poll", "mode": "real_time", "timeout": "50 ms", "trace": "none" }));
    assert_eq!((report["status"].as_str(), report["abort"]["by"].as_str()), (Some("aborted"), Some("timeout")), "{report}");
    assert!(report["clock"]["real_ms"].as_u64().is_some_and(|real| real >= 50), "a timeout of real time: {report}");
    let error = crate::run_to_end(&session, &json!({ "function": "poll", "mode": "real_time" })).unwrap_err();
    assert_eq!(error.code, "command.not_enabled");
}

#[test]
fn a_setting_that_does_not_fit_in_the_memory_of_the_run_is_refused_and_the_run_goes_on() {
    let mut session = real_session();
    let params = json!({ "function": "poll", "mode": "real_time", "max_memory": 1_048_576, "wait": "0 s", "trace": "none" });
    assert_eq!(ok(&mut session, "run.start", params)["status"], "running");
    // Decision of the owner, 2026-11-11: a text of 2 MiB, past the 1 MiB of the run, is `params.invalid` with `LC8005`.
    let big = session.execute("run.set_element", &json!({ "element": "note", "value": "x".repeat(2 << 20) })).unwrap_err();
    assert_eq!((big.code, big.parameter.as_deref()), ("params.invalid", Some("value")));
    assert!(big.message.starts_with("LC8005: "), "{}", big.message);
    // The run goes on, and takes the next setting.
    let entry = ok(&mut session, "run.set_element", json!({ "element": "stop_switch", "value": true }));
    assert_eq!(entry["applied"], json!(true), "{entry}");
    let report = ok(&mut session, "run.wait", json!({ "wait": "10 s" }));
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["panel"].as_array().map(Vec::len), Some(1), "{report}");
}

#[test]
fn a_run_in_real_time_on_a_clock_that_never_moves_is_not_enabled() {
    let memory = project();
    let mut session = session(&memory);
    // `Still` never moves, so such a run would never end, its timeout included (decision of the owner, 2026-11-11).
    let error = session.execute("run.start", &json!({ "function": "forever", "mode": "real_time", "timeout": "50 ms" })).unwrap_err();
    assert_eq!((error.code, error.parameter.as_deref()), ("command.not_enabled", Some("mode")));
}

/// The memory, slow to name the paths under `/slow`: a network share, where judging a run takes time. It says on its
/// channel when it begins to name one.
struct Slow(Memory, std::sync::mpsc::Sender<()>);

impl crate::Workspace for Slow {
    fn canonicalize(&self, path: &std::path::Path) -> std::io::Result<PathBuf> {
        if path.starts_with("/slow") {
            let _ = self.1.send(());
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        self.0.canonicalize(path)
    }
    fn absolute(&self, path: &std::path::Path) -> std::io::Result<PathBuf> {
        self.0.absolute(path)
    }
    fn current(&self) -> Option<PathBuf> {
        self.0.current()
    }
    fn metadata(&self, path: &std::path::Path) -> std::io::Result<crate::workspace::Metadata> {
        self.0.metadata(path)
    }
    fn link_metadata(&self, path: &std::path::Path) -> std::io::Result<crate::workspace::Metadata> {
        self.0.link_metadata(path)
    }
    fn read_dir(&self, path: &std::path::Path, each: &mut dyn FnMut(std::io::Result<crate::workspace::Entry>)) -> std::io::Result<()> {
        self.0.read_dir(path, each)
    }
    fn read(&self, path: &std::path::Path, max: u64) -> std::io::Result<crate::workspace::Read> {
        self.0.read(path, max)
    }
    fn write(&self, path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.write(path, bytes)
    }
    fn create_folders(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.0.create_folders(path)
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.0.rename(from, to)
    }
    fn remove_file(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.0.remove_file(path)
    }
}

#[test]
fn an_abort_of_a_run_refused_as_it_is_judged_ends() {
    let memory = Memory::new();
    memory.put("/p/double.lcf", DOUBLE);
    let (naming, named) = std::sync::mpsc::channel();
    let ws: Arc<dyn Workspace> = Arc::new(Slow(memory, naming));
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: Limits::default(),
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 7,
    };
    let mut session = Session::new(Arc::clone(&ws), config, false).unwrap();
    let runs = session.runs();
    let (done, answered) = std::sync::mpsc::channel();
    let aborting = {
        let ws = Arc::clone(&ws);
        std::thread::spawn(move || {
            // While `run.start` judges its `folder`, the run is going, and this abort finds it. It waits for `Slow` to begin
            // to name the folder, not for a time: on a loaded machine `run.start` can begin later than any fixed wait.
            let _ = named.recv_timeout(std::time::Duration::from_secs(10));
            let _ = done.send(runs.execute(&*ws, std::path::Path::new("/p"), "run.abort", &json!({})));
        })
    };
    let refused = session.execute("run.start", &json!({ "function": "double", "folder": "/slow/elsewhere", "args": { "x": 1 } })).unwrap_err();
    assert!(refused.code.starts_with("path."), "{refused:?}");
    // Before the fix, the abort waited for ever on a run that had gone without a report.
    let abort = answered.recv_timeout(std::time::Duration::from_secs(10)).expect("the abort ends");
    let abort = abort.unwrap_err();
    // Not "has run nothing yet": the abort found the run, so this checks the fix even on a slow machine.
    assert_eq!(abort.code, "run.unknown");
    assert!(abort.message.contains("refused before it ran"), "the abort came before the run existed: {}", abort.message);
    aborting.join().unwrap();
}

#[test]
fn args_and_set_hold_at_most_the_bytes_of_a_file_of_args() {
    let memory = project();
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: {
            let mut limits = Limits::default();
            limits.max_file_size = 1024;
            limits
        },
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 7,
    };
    let mut session = Session::new(Arc::clone(&memory) as Arc<dyn Workspace>, config, false).unwrap();
    // `{"x":[0,…,0]}` of n elements: `{"x":[` 6 bytes, n digits, n - 1 commas, `]}` 2, so 2n + 7 bytes. With a bound of
    // 1,024: 508 elements (1,023 bytes) pass to the run, which refuses an array for `x`; 509 (1,025 bytes) do not.
    let args = |count: usize| json!({ "function": "double", "args": { "x": vec![0; count] }, "trace": "none" });
    assert_eq!(serde_json::to_string(&args(508)["args"]).unwrap().len(), 1023);
    let refused = session.execute("run.start", &args(509)).unwrap_err();
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("args")), "{}", refused.message);
    assert!(refused.message.contains("more than 1024 bytes"), "{}", refused.message);
    let passed = ok(&mut session, "run.start", args(508));
    assert_eq!(passed["status"], "refused", "judged against the input, not refused for its size: {passed}");
    let set = json!({ "function": "double", "args": { "x": 1 }, "set": [{ "element": "e", "value": "v".repeat(1100), "at": "0 s" }] });
    let refused = session.execute("run.start", &set).unwrap_err();
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("set")), "{}", refused.message);
}

/// commands.md 5: the fields of a struct in their declared order, and a report in the order of section 7, through
/// `engine` as through the runtime (decision of the owner, 2026-11-11): `zed` before `alpha`, which a sorted map would turn.
#[test]
fn a_report_keeps_the_order_of_its_keys_and_of_the_fields_of_a_struct() {
    let memory = project();
    memory.put("/p/Pair.lct", "labcraft 1\n\ntype Pair = struct {\n    zed: f64,\n    alpha: f64,\n}\n");
    memory.put("/p/pair.lcf", "labcraft 1\n\n/// A pair.\nfn pair() -> (p: Pair) {\n    p = Pair { zed: 1.0, alpha: 2.0 }\n}\n");
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "pair", "trace": "none" }));
    let text = serde_json::to_string(&report).unwrap();
    assert!(text.contains(r#""value":{"zed":1.0,"alpha":2.0}"#), "{text}");
    assert!(text.starts_with(r#"{"schema":"labcraft-run/1","status":"ok","run":"#), "{text}");
}

/// What `run.start` tells the libraries of a run (io.md 7): the project, whether a simulation file was given, who started it.
fn context_of(session: &Session, author: &crate::Author, params: Value) -> labcraft_runtime::io::Context {
    match ready_of(session, author, params) {
        super::prepare::Ready::Run(prepared) => prepared.context,
        super::prepare::Ready::Refused(report) => panic!("{report}"),
    }
}

fn ready_of(session: &Session, author: &crate::Author, params: Value) -> super::prepare::Ready {
    let command = crate::registry::command("run.start").unwrap();
    let params = crate::params::judge(command, &params).unwrap();
    let mut given = super::prepare::given(&params, 64, 1 << 20).unwrap();
    given.by = super::started_by(session, author, "r1");
    super::prepare::prepare(session, &given, "r1").unwrap()
}

#[test]
fn a_run_tells_its_libraries_the_project_the_simulation_file_and_who_started_it() {
    use labcraft_runtime::io::{Allowed, Judged, Reach, StartedBy};
    let memory = project();
    memory.put("/p/bench.toml", "");
    let mut session = session(&memory);
    let tcp = Reach::Endpoint { endpoint: "tcp:10.0.0.5:502".to_owned(), given: "tcp:10.0.0.5:502".to_owned() };
    // The window and the command line are the human (io.md 4), with no file unless `sim` names one.
    let context = context_of(&session, &crate::Author::User, json!({ "function": "double", "args": { "x": 1 } }));
    assert!(matches!(context.started_by, StartedBy::Human));
    assert_eq!(context.project, Some(PathBuf::from("/p")));
    assert!(!context.simulation_file);
    let context = context_of(&session, &crate::Author::User, json!({ "function": "double", "args": { "x": 1 }, "sim": "bench.toml" }));
    assert!(context.simulation_file);
    // An MCP client is an agent, by its name: nothing is allowed until the app says what (`--allow-hardware`, #232).
    let agent = crate::Author::Agent("client".to_owned());
    let context = context_of(&session, &agent, json!({ "function": "double", "args": { "x": 1 } }));
    let StartedBy::Agent { client, .. } = &context.started_by else { panic!("{:?}", context.started_by) };
    assert_eq!(client, "client");
    assert!(matches!(context.judge(&tcp), Judged::NotAllowed(_)));
    session.allow_agents(Allowed { endpoints: ["tcp:10.0.0.5:502".to_owned()].into(), ..Allowed::default() });
    let context = context_of(&session, &agent, json!({ "function": "double", "args": { "x": 1 } }));
    assert!(matches!(context.judge(&tcp), Judged::Allowed));
}

/// Two libraries that simulate, each with a section whose keys are the endpoints it describes.
struct Endpoints(&'static str);

impl labcraft_runtime::native::NativeLibrary for Endpoints {
    fn name(&self) -> &str {
        self.0
    }

    fn codes(&self) -> &'static [labcraft_runtime::native::LibraryCode] {
        &[]
    }

    fn simulates(&self) -> bool {
        true
    }

    fn simulate(
        &self,
        section: &labcraft_runtime::native::Section<'_>,
    ) -> Result<labcraft_runtime::native::Simulation, Vec<labcraft_runtime::native::LibraryDiagnostic>> {
        let toml::de::DeValue::Table(table) = section.value.get_ref() else { return Err(Vec::new()) };
        let keys: Vec<FileEndpoint> =
            table.iter().map(|(key, _)| FileEndpoint { endpoint: key.get_ref().to_string(), at: section.places.span(key.span()) }).collect();
        Ok(Box::new(keys))
    }

    fn endpoints(&self, simulation: &labcraft_runtime::native::Simulation) -> Vec<FileEndpoint> {
        simulation.downcast_ref::<Vec<FileEndpoint>>().cloned().unwrap_or_default()
    }

    fn start_run(&self, _: labcraft_runtime::native::Start<'_>) -> Box<dyn labcraft_runtime::native::LibraryRun> {
        panic!("no run in this test")
    }
}

/// Decision of the owner (2026-11-20): every library of a run is given the endpoints of the whole simulation file, the union
/// of those its libraries describe, sorted in code point order, each once (`Context::endpoints`, for `serial.list` and for
/// `net` and `serial` before an endpoint of `visa`, io.md 6). By hand: `b` gives `serial:COM3` and `tcp:h:1`, `a` gives
/// `udp:h:1` and `serial:/dev/ttyUSB0`; without a file, none.
#[test]
fn a_run_gives_its_libraries_the_endpoints_of_the_whole_file() {
    let memory = project();
    memory.put("/p/bench.toml", "[b]\n\"serial:COM3\" = 1\n\"tcp:h:1\" = 1\n[a]\n\"udp:h:1\" = 1\n\"serial:/dev/ttyUSB0\" = 1\n");
    let mut session = session(&memory);
    session.config.natives = vec![Arc::new(Endpoints("a")), Arc::new(Endpoints("b"))];
    let context = context_of(&session, &crate::Author::User, json!({ "function": "double", "args": { "x": 1 }, "sim": "bench.toml" }));
    assert_eq!(*context.endpoints, ["serial:/dev/ttyUSB0".to_owned(), "serial:COM3".to_owned(), "tcp:h:1".to_owned(), "udp:h:1".to_owned()]);
    let context = context_of(&session, &crate::Author::User, json!({ "function": "double", "args": { "x": 1 } }));
    assert!(context.endpoints.is_empty());
}

/// An endpoint that two libraries describe refuses the run, with `LC8112` at the second in the order of the file (cli.md
/// 6.6, io.md 6), whichever library comes first in the list of the run. By hand: `serial:COM3` is at line 2 under `[b]`
/// and at line 5 under `[a]`; `tcp:h:1` once only.
#[test]
fn an_endpoint_two_libraries_describe_refuses_the_run_at_the_second() {
    let memory = project();
    memory.put("/p/bench.toml", "[b]\n\"serial:COM3\" = 1\n\"tcp:h:1\" = 1\n[a]\n\"serial:COM3\" = 1\n");
    let mut session = session(&memory);
    for names in [["a", "b"], ["b", "a"]] {
        session.config.natives =
            names.into_iter().map(|name| Arc::new(Endpoints(name)) as Arc<dyn labcraft_runtime::native::NativeLibrary>).collect();
        let super::prepare::Ready::Refused(report) =
            ready_of(&session, &crate::Author::User, json!({ "function": "double", "args": { "x": 1 }, "sim": "bench.toml" }))
        else {
            panic!("the run was not refused")
        };
        let report = serde_json::to_value(&report).unwrap();
        let diagnostics = report["check"]["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{report}");
        assert_eq!(diagnostics[0]["code"], "LC8112");
        assert_eq!(diagnostics[0]["span"]["start"]["line"], 5, "{report}");
    }
}

/// The `files` of the first line of the trace of `main`, as `(file, sha256)`.
fn traced_files(memory: &Memory) -> Vec<(String, String)> {
    let trace = String::from_utf8(memory.get("/p/.labcraft/runs/main.trace.jsonl").unwrap()).unwrap();
    let first: Value = serde_json::from_str(trace.lines().next().unwrap()).unwrap();
    first["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["file"].as_str().unwrap().to_owned(), entry["sha256"].as_str().unwrap().to_owned()))
        .collect()
}

fn run_main(memory: &Arc<Memory>, shipped: Shipped) {
    run_main_with(memory, shipped, Vec::new());
}

/// Runs `main` of `/p`, with the shipped libraries and the `--lib-path` folders given.
fn run_main_with(memory: &Arc<Memory>, shipped: Shipped, lib_paths: Vec<PathBuf>) {
    let mut session = session_with(memory, shipped, lib_paths);
    let report = ok(&mut session, "run.start", json!({ "function": "main" }));
    assert_eq!(report["status"], "ok", "{report}");
}

const CALLS_LIB: &str = "labcraft 1\n\nuse lib\n\n/// Calls lib.\nfn main() -> (y: f64) {\n    y = lib.f()\n}\n";
const LIB_F: &str = "labcraft 1\n\nuse core\n\n/// One.\nfn f() -> (y: f64) {\n    y = core.add(1.0, 0.0)\n}\n";
const LIB_MANIFEST: &str = "name = \"lib\"\nversion = \"0.1.0\"\n";

#[test]
fn the_first_line_of_a_trace_lists_the_manifests_of_the_libraries_the_run_reaches_after_its_files() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", CALLS_LIB);
    memory.put("/p/lib/f.lcf", LIB_F);
    // The texts below are exactly these bytes; the expected hashes come from `printf '<text>' | sha256sum`, not from the program.
    memory.put("/p/labcraft.toml", "# The manifest of the project.\n");
    memory.put("/p/lib/labcraft.toml", LIB_MANIFEST);
    run_main(&memory, Shipped::default());
    let files = traced_files(&memory);
    let names: Vec<&str> = files.iter().map(|(file, _)| file.as_str()).collect();
    // The program files in the order of the reach, then each manifest in the order its library was first reached.
    assert_eq!(names, ["main.lcf", "lib/f.lcf", "labcraft.toml", "lib/labcraft.toml"], "{files:?}");
    assert_eq!(files[2].1, "255c6f263843a8a5af0387ed7df22f111412c60fe82ad1ff37b701ea25755bb0");
    assert_eq!(files[3].1, "02833595532258503cb7522b57d28604aea00fc087122fc6a3e0c2538955af9e");
}

#[test]
fn a_library_without_a_manifest_lists_none() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", CALLS_LIB);
    memory.put("/p/lib/f.lcf", LIB_F);
    run_main(&memory, Shipped::default());
    let names: Vec<String> = traced_files(&memory).into_iter().map(|(file, _)| file).collect();
    assert_eq!(names, ["main.lcf", "lib/f.lcf"]);
}

#[test]
fn the_manifest_of_a_shipped_library_is_listed_from_its_built_in_text() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", "labcraft 1\n\nuse tool\n\n/// Calls tool.\nfn main() -> (y: f64) {\n    y = tool.f()\n}\n");
    let shipped = Shipped::new(vec![crate::ShippedLibrary {
        name: "tool",
        manifest: "name = \"tool\"\nversion = \"0.1.0\"\n",
        files: vec![crate::ShippedFile { name: "f.lcf", bytes: LIB_F.as_bytes() }],
        simulations: Vec::new(),
    }]);
    run_main(&memory, shipped);
    let files = traced_files(&memory);
    let names: Vec<&str> = files.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(names, ["main.lcf", "<labcraft>/tool/f.lcf", "<labcraft>/tool/labcraft.toml"], "{files:?}");
    // From `printf 'name = "tool"\nversion = "0.1.0"\n' | sha256sum`.
    assert_eq!(files[2].1, "08a6d98e70f68651c125a4d599083ae5c152ec6563a59cc9bfd8c9d915299070");
}

#[test]
fn the_first_line_of_a_trace_lists_the_files_and_the_manifest_of_a_library_found_through_a_lib_path() {
    let run = |manifest: &str| {
        let memory = Arc::new(Memory::new());
        memory.put("/p/main.lcf", CALLS_LIB);
        memory.put("/vendor/lib/f.lcf", LIB_F);
        memory.put("/vendor/lib/labcraft.toml", manifest);
        run_main_with(&memory, Shipped::default(), vec![PathBuf::from("/vendor")]);
        traced_files(&memory)
    };
    // Each expected hash comes from `printf '<exact text>' | sha256sum`, not from the program.
    let first = run(LIB_MANIFEST);
    let names: Vec<&str> = first.iter().map(|(file, _)| file.as_str()).collect();
    // Named as `check` names a file outside the folder; this session has no current folder, so as the lib path is written.
    assert_eq!(names, ["main.lcf", "/vendor/lib/f.lcf", "/vendor/lib/labcraft.toml"], "{first:?}");
    // The text of `LIB_F`.
    assert_eq!(first[1].1, "f240a8155ada8f8cbced99ec67dda4bb5883614935bee9c15226ed03074ec9b1");
    assert_eq!(first[2].1, "02833595532258503cb7522b57d28604aea00fc087122fc6a3e0c2538955af9e");
    // A manifest with another text: its hash changes, the program file's does not.
    let second = run("name = \"lib\"\nversion = \"0.2.0\"\n");
    assert_eq!(second[1], first[1]);
    assert_eq!(second[2].1, "80a284507dbb35eff419dfb6f2a2b5b5a777ed3b04cb9ff218de82fb3c68ed15");
}

/// Issue #466: an unknown argument of a function with no input is placed at the declaration, as an empty span at its
/// start (cli.md 6.1), in the lowered and in the refused path. By hand from `fn f() -> (z: f64) {` on line 3: `fn` is at
/// 3:1, so the span is 3:1 to 3:1 and does not run to the closing `}`.
#[test]
fn an_unknown_argument_of_a_function_with_no_input_is_at_its_declaration() {
    for (body, expected) in [("    z = 1.0\n", vec!["LC8102"]), ("", vec!["LC4002", "LC8102"])] {
        let memory = project();
        memory.put("/p/f.lcf", format!("labcraft 1\n\nfn f() -> (z: f64) {{\n{body}}}\n"));
        let mut session = session(&memory);
        let report = ok(&mut session, "run.start", json!({ "function": "f", "args": { "nope": 1 }, "trace": "none" }));
        assert_eq!(codes(&report), expected, "{report}");
        let unknown = report["check"]["diagnostics"].as_array().unwrap().iter().find(|diagnostic| diagnostic["code"] == "LC8102").unwrap();
        assert_eq!(unknown["file"], "f.lcf", "{report}");
        assert_eq!(unknown["span"], json!({ "start": { "line": 3, "column": 1 }, "end": { "line": 3, "column": 1 } }), "{report}");
    }
}

/// A function that reads one button, written with this `mode:` (the whole argument, or nothing).
fn button_function(name: &str, mode: &str) -> String {
    format!(
        "labcraft 1\n\nuse ui\n\n/// Reads a button.\nfn {name}() -> (on: bool) {{\n    on = ui.get(go)\n}}\n\npanel {{\n    control go: button{mode}\n}}\n"
    )
}

/// Spec 10 and cli.md 6.4: a `--set` of `false` has nothing to release on a `latched` button, and is a release on a `held` or a
/// `released` one.
#[test]
fn a_false_set_on_a_button_is_refused_for_a_latched_one_only() {
    let memory = project();
    for (name, mode) in [
        ("press_held", "(mode: held)"),
        ("press_released", "(mode: released)"),
        ("press_latched", "(mode: latched)"),
        ("press_default", ""),
        ("press_label", "(label: \"Go\")"),
    ] {
        memory.put(format!("/p/{name}.lcf"), button_function(name, mode));
    }
    let mut session = session(&memory);
    let set = |session: &mut Session, name: &str, value: Value| {
        ok(session, "run.start", json!({ "function": name, "set": [{ "element": "go", "value": value, "at": "0 s" }], "trace": "none" }))
    };
    for name in ["press_held", "press_released"] {
        let report = set(&mut session, name, json!(false));
        assert_eq!(report["status"], "ok", "{name}: {report}");
        assert_eq!(report["outputs"][0]["value"], false, "{name}: nothing was pressed");
        assert_eq!(report["panel"][0]["applied"], true, "{name}");
    }
    for name in ["press_latched", "press_default", "press_label"] {
        let report = set(&mut session, name, json!(false));
        assert_eq!(codes(&report), ["LC8108"], "{name}");
        let message = report["check"]["diagnostics"][0]["message"].as_str().unwrap();
        assert!(message.contains("`go`") && message.contains("latched"), "{name}: {message}");
    }
    // A JSON text is no `bool` (only `--set` gives text, cli.md 6.4): it is `LC8104`, not a press or a release.
    assert_eq!(codes(&set(&mut session, "press_latched", json!("false"))), ["LC8104"]);
    // A press is taken by every mode: a `held` button read at once sees it, the others are pressed too.
    assert_eq!(set(&mut session, "press_held", json!(true))["outputs"][0]["value"], true);
    assert_eq!(set(&mut session, "press_latched", json!(true))["outputs"][0]["value"], true);
    assert_eq!(set(&mut session, "press_default", json!(true))["outputs"][0]["value"], true);
    assert_eq!(set(&mut session, "press_released", json!(true))["outputs"][0]["value"], false, "a `released` button counts when it is released");
}

/// Polls a button until it is read true, so that the run lasts while a test sets it.
fn button_poll(name: &str, mode: &str) -> String {
    format!(
        "labcraft 1

use core
use time
use ui

/// Counts until the button is read true.
fn {name}() -> (n: f64, err: error) {{
    n, err = loop carry n = 0.0, carry e = none {{
        e1 = time.wait(10 ms, err: e)
        go = ui.get(stop, after: e1)
        next n = core.add(n, 1.0)
        next e = e1
        until go
    }}
}}

panel {{
    control stop: button{mode}
}}
"
    )
}

/// The same judgement as `--set`, said as `params.invalid` by `run.set_element` (commands.md 6.4), and the run goes on.
#[test]
fn run_set_element_of_false_follows_the_mode_of_the_button() {
    let files = [("hold.lcf", button_poll("hold", "(mode: held)")), ("latch.lcf", button_poll("latch", ""))];
    let mut session = real_session_with(&files);
    let running = ok(&mut session, "run.start", json!({ "function": "latch", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    let refused = session.execute("run.set_element", &json!({ "element": "stop", "value": false })).unwrap_err();
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("element")));
    assert!(refused.message.starts_with("LC8108: ") && refused.message.contains("latched"), "{}", refused.message);
    ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
    assert_eq!(ok(&mut session, "run.wait", json!({ "wait": "10 s" }))["status"], "ok");

    let running = ok(&mut session, "run.start", json!({ "function": "hold", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    let entry = ok(&mut session, "run.set_element", json!({ "element": "stop", "value": false }));
    assert_eq!(entry["applied"], true, "a release of a held button: {entry}");
    ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
    assert_eq!(ok(&mut session, "run.wait", json!({ "wait": "10 s" }))["status"], "ok");
}

/// Unknown elements in `set`, `--set` and `panel` are said in full up to `--max-report`, then counted (`LC8108`), matching
/// unknown arguments (`LC8102`).
#[test]
fn unknown_panel_settings_are_said_up_to_max_report_then_counted() {
    let memory = project();
    let mut limits = Limits::default();
    limits.max_report = 3;
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits,
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 7,
    };
    let mut session = Session::new(Arc::clone(&memory) as Arc<dyn Workspace>, config, false).unwrap();

    let set_entries: Vec<Value> = (0..10).map(|i| json!({ "element": format!("missing_{i}"), "value": true, "at": "0 s" })).collect();
    let set_report = ok(&mut session, "run.start", json!({ "function": "watch", "set": set_entries, "trace": "none" }));
    assert_eq!(codes(&set_report), ["LC8108", "LC8108", "LC8108"], "{set_report}");
    assert_eq!(set_report["check"]["summary"]["errors"], 10, "{set_report}");
    assert_eq!(set_report["check"]["summary"]["truncated"], true, "{set_report}");

    let mut panel_map = serde_json::Map::new();
    for i in 0..10 {
        panel_map.insert(format!("missing_{i}"), json!(true));
    }
    let panel_report = ok(&mut session, "run.start", json!({ "function": "watch", "panel": panel_map, "trace": "none" }));
    assert_eq!(codes(&panel_report), ["LC8108", "LC8108", "LC8108"], "{panel_report}");
    assert_eq!(panel_report["check"]["summary"]["errors"], 10, "{panel_report}");
    assert_eq!(panel_report["check"]["summary"]["truncated"], true, "{panel_report}");

    let cli_set: Vec<(String, String, String)> = (0..10).map(|i| (format!("missing_{i}"), "true".to_owned(), "0 s".to_owned())).collect();
    let line = crate::runs::CommandLine { set: cli_set, ..Default::default() };
    let cli_report =
        session.start_run(&json!({ "function": "watch", "trace": "none" }), line).unwrap_or_else(|error| panic!("run.start: {}", error.to_json()));
    assert_eq!(codes(&cli_report), ["LC8108", "LC8108", "LC8108"], "{cli_report}");
    assert_eq!(cli_report["check"]["summary"]["errors"], 10, "{cli_report}");
    assert_eq!(cli_report["check"]["summary"]["truncated"], true, "{cli_report}");
}

/// `replay` of `run.start` (commands.md 9.10): a path of the project, which a path outside it is not; a trace that does
/// not exist is a problem of the run at the trace (`LC0001`), as a simulation file is; one of the program's settings
/// alone (`ui.set`) gives the run no setting; and `--replay` takes a file of the command line, anywhere.
#[test]
fn replay_takes_a_trace_of_the_project_or_of_the_command_line() {
    let memory = project();
    let mut session = session(&memory);
    let error = session.execute("run.start", &json!({ "function": "watch", "replay": "../t.jsonl" })).unwrap_err();
    assert_eq!((error.code, error.parameter.as_deref()), ("path.outside_project", Some("replay")));
    let missing = ok(&mut session, "run.start", json!({ "function": "watch", "replay": "none.jsonl", "trace": "none" }));
    assert_eq!(codes(&missing), ["LC0001"]);
    assert_eq!(missing["check"]["diagnostics"][0]["file"], "none.jsonl", "{missing}");
    // By hand: the first line names `watch.lcf` with the SHA-256 of its text; the program set the switch, nobody else did.
    let sha = labcraft_trace::sha256_hex(WATCH.as_bytes());
    let trace = format!(
        "{{\"schema\":\"labcraft-trace/1\",\"run\":\"r1\",\"function\":\"watch\",\"mode\":\"deterministic\",\"files\":[{{\"file\":\"watch.lcf\",\"sha256\":\"{sha}\"}}]}}
         {{\"seq\":1,\"t_ms\":0.0,\"event\":\"call\",\"frame\":0,\"function\":\"watch\",\"in\":[],\"types\":{{}}}}
         {{\"seq\":2,\"t_ms\":0.0,\"event\":\"set\",\"frame\":0,\"element\":\"stop_switch\",\"value\":true,\"by\":\"ui.set\"}}
         {{\"seq\":3,\"t_ms\":0.0,\"event\":\"end\",\"status\":\"ok\"}}
"
    );
    memory.put("/p/watch.trace.jsonl", trace.as_str());
    let report = ok(&mut session, "run.start", json!({ "function": "watch", "replay": "watch.trace.jsonl", "trace": "none" }));
    assert_eq!((&report["status"], &report["outputs"][0]["value"]), (&json!("ok"), &json!(false)), "{report}");
    assert!(report.get("panel").is_none(), "{report}");
    memory.put("/elsewhere/w.jsonl", trace.replace("\"ui.set\"", "\"set\"").as_str());
    let line = crate::runs::CommandLine { replay: outside("/elsewhere/w.jsonl", "../elsewhere/w.jsonl"), ..Default::default() };
    let replayed = session.start_run(&json!({ "function": "watch", "trace": "none" }), line).unwrap_or_else(|error| panic!("{}", error.to_json()));
    assert_eq!((&replayed["status"], &replayed["outputs"][0]["value"]), (&json!("ok"), &json!(true)), "{replayed}");
    assert_eq!(replayed["panel"][0]["by"], "set", "{replayed}");
    // A setting of the trace that the program refuses is said at the trace, which holds it.
    memory.put("/p/unknown.trace.jsonl", trace.replace("\"stop_switch\"", "\"nothing\"").replace("\"ui.set\"", "\"set\"").as_str());
    let unknown = ok(&mut session, "run.start", json!({ "function": "watch", "replay": "unknown.trace.jsonl", "trace": "none" }));
    assert_eq!(codes(&unknown), ["LC8108"], "{unknown}");
    assert_eq!(unknown["check"]["diagnostics"][0]["file"], "unknown.trace.jsonl", "{unknown}");
}

/// The values a trace sets are held before the run starts: together they are bounded by `--max-file-size` (`LC8114`).
#[test]
fn the_values_a_trace_sets_are_bounded_by_the_size_of_a_file() {
    let memory = project();
    let bound = 4096;
    let config = Config {
        root: PathBuf::from("/p"),
        lib_paths: Vec::new(),
        limits: {
            let mut limits = Limits::default();
            limits.max_file_size = u64::try_from(bound).unwrap();
            limits
        },
        shipped: Shipped::default(),
        natives: Vec::new(),
        clock: Arc::new(Still),
        process: 7,
    };
    let mut session = Session::new(Arc::clone(&memory) as Arc<dyn Workspace>, config, false).unwrap();
    let sha = labcraft_trace::sha256_hex(WATCH.as_bytes());
    // A string of n letters is n + 2 bytes: `bound - 2` letters fill the bound, one more passes it.
    let trace = |letters: usize| {
        let value = format!("\"{}\"", "a".repeat(letters));
        format!(
            "{{\"schema\":\"labcraft-trace/1\",\"run\":\"r1\",\"function\":\"watch\",\"mode\":\"deterministic\",\"files\":[{{\"file\":\"watch.lcf\",\"sha256\":\"{sha}\"}}]}}
             {{\"seq\":1,\"t_ms\":0.0,\"event\":\"call\",\"frame\":0,\"function\":\"watch\",\"in\":[],\"types\":{{}}}}
             {{\"seq\":2,\"t_ms\":0.0,\"event\":\"set\",\"frame\":0,\"element\":\"stop_switch\",\"value\":{value},\"by\":\"set\"}}
             {{\"seq\":3,\"t_ms\":0.0,\"event\":\"end\",\"status\":\"ok\"}}
"
        )
    };
    memory.put("/p/past.trace.jsonl", trace(bound - 1).as_str());
    let past = ok(&mut session, "run.start", json!({ "function": "watch", "replay": "past.trace.jsonl", "trace": "none" }));
    assert_eq!(codes(&past), ["LC8114"], "{past}");
    // Within the bound, the value goes on to the element, a switch, which refuses a string.
    memory.put("/p/within.trace.jsonl", trace(bound - 2).as_str());
    let within = ok(&mut session, "run.start", json!({ "function": "watch", "replay": "within.trace.jsonl", "trace": "none" }));
    let within = codes(&within);
    assert!(!within.is_empty() && !within.iter().any(|code| code == "LC8114"), "{within:?}");
}

mod from_panel;
mod panel;
mod queues;

/// The files of a library of `dependencies` are named by the name of its entry, whatever the computer (`docs/cli.md`, 3).
#[test]
fn a_trace_names_the_files_of_a_library_of_dependencies_by_its_name() {
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", CALLS_LIB);
    memory.put("/p/labcraft.toml", "[dependencies]\nlib = { path = \"../elsewhere/lib-main\" }\n");
    memory.put("/elsewhere/lib-main/f.lcf", LIB_F);
    memory.put("/elsewhere/lib-main/labcraft.toml", LIB_MANIFEST);
    run_main(&memory, Shipped::default());
    let files = traced_files(&memory);
    let names: Vec<&str> = files.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(names, ["main.lcf", "<linked>/lib/f.lcf", "labcraft.toml", "<linked>/lib/labcraft.toml"], "{files:?}");
    // Of `LIB_MANIFEST`, as above.
    assert_eq!(files[3].1, "02833595532258503cb7522b57d28604aea00fc087122fc6a3e0c2538955af9e");
}

/// The first line names the libraries of `dependencies` that the run read, by the path of the manifest (commands.md 8): `dsp`,
/// which `meas` brings, and `meas` for its sub-library `raw`; not `unused`, and no `version` where the manifest gives none.
#[test]
fn a_trace_names_the_libraries_of_dependencies_that_the_run_read() {
    let calls = |name: &str, library: &str, callee: &str| {
        format!("labcraft 1\n\nuse {library}\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = {library}.{callee}(x)\n}}\n")
    };
    let leaf = |name: &str| format!("labcraft 1\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = x\n}}\n");
    let memory = Arc::new(Memory::new());
    memory.put("/p/main.lcf", calls("main", "meas.raw", "twice"));
    memory.put("/p/alone.lcf", leaf("alone"));
    memory.put("/p/labcraft.toml", "[dependencies]\nunused = { path = \"../unused\" }\nmeas = { path = \"../bench_a/meas\" }\n");
    memory.put("/unused/f.lcf", leaf("f"));
    memory.put("/bench_a/meas/labcraft.toml", "name = \"meas\"\nversion = \"1.2.0\"\n\n[dependencies]\ndsp = { path = \"../../dsp\" }\n");
    memory.put("/bench_a/meas/raw/twice.lcf", calls("twice", "dsp", "fir"));
    memory.put("/dsp/fir.lcf", leaf("fir"));
    let mut session = session(&memory);
    let mut first_line = |function: &str| {
        let report = ok(&mut session, "run.start", json!({ "function": function, "args": { "x": 1.0 }, "trace": "inline" }));
        report["trace"]["header"].clone()
    };
    let expected = json!([{ "name": "meas", "version": "1.2.0", "path": "../bench_a/meas" }, { "name": "dsp", "path": "../../dsp" }]);
    assert_eq!(first_line("main")["libraries"], expected);
    assert_eq!(first_line("alone").get("libraries"), None, "a run that reads none does not say so");
}
