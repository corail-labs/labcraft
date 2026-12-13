//! `run.panel` (commands.md 9.9; architecture 13.3), scenarios 6 and 7 of `docs/acceptance-0.6.0.md`, headless. The expected
//! values are worked out by hand from those documents and the programs below.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{codes, ok, real_session_with, session};
use crate::{Memory, Session};

/// Sets a `numeric` and a `chart` with no wait, until its `stop` is pressed.
const PUMP: &str = "labcraft 1\n\nuse core\nuse ui\n\n/// Sets the panel with no wait until stop.\nfn pump() -> (n: i32) {\n    n = loop carry i = 0 {\n        m = core.add(i, 1)\n        shown = ui.set(count, m)\n        drawn = ui.set(trend, m, after: shown)\n        halt = ui.get(stop, after: drawn)\n        next i = m\n        until halt\n    }\n}\n\npanel {\n    control stop: button\n    indicator count: numeric\n    indicator trend: chart(history: 100)\n}\n";

/// Sets the same panel 300 times, in deterministic mode.
const COUNT: &str = "labcraft 1\n\nuse ui\n\n/// Sets the panel 300 times.\nfn count300() -> (k: i32) {\n    k = for i in 0..300 {\n        shown = ui.set(count, i)\n        drawn = ui.set(trend, i, after: shown)\n        last i\n    }\n}\n\npanel {\n    indicator count: numeric\n    indicator trend: chart(history: 100)\n}\n";

/// An answer of `run.panel`, after a round trip through its JSON text (scenario 6, point 5).
fn panel(session: &mut Session, since: u64) -> Value {
    let answer = ok(session, "run.panel", json!({ "since": since }));
    let text = serde_json::to_string(&answer).unwrap();
    let back: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(back, answer, "an answer reads back the same");
    answer
}

fn element<'a>(answer: &'a Value, name: &str) -> Option<&'a Value> {
    answer["elements"].as_array().unwrap().iter().find(|element| element["element"] == name)
}

#[test]
fn the_panel_is_read_while_the_run_goes_and_keeps_its_last_values() {
    let mut session = real_session_with(&[("pump.lcf", PUMP.to_owned())]);
    let running = ok(&mut session, "run.start", json!({ "function": "pump", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    // The first read once the call has started gives every element; the button was never set, and shows its default with no
    // time. Before the call starts, there is none.
    let mut first = panel(&mut session, 0);
    for _ in 0..200 {
        if first["elements"].as_array().is_some_and(|elements| elements.len() == 3) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
        first = panel(&mut session, 0);
    }
    assert_eq!(first["run"], "r1");
    let stop = element(&first, "stop").unwrap();
    assert_eq!((&stop["value"], &stop["at_ms"], &stop["by"]), (&json!(false), &Value::Null, &Value::Null), "{first}");
    let mut since = first["seq"].as_u64().unwrap();
    let mut last_count = 0;
    let mut reads = 0;
    while reads < 15 {
        std::thread::sleep(std::time::Duration::from_millis(16));
        let answer = panel(&mut session, since);
        reads += 1;
        // Scenario 6, point 2: each element at most once a read, with the last value set, and at most `history:` points.
        let names: Vec<&str> = answer["elements"].as_array().unwrap().iter().map(|element| element["element"].as_str().unwrap()).collect();
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len(), "{names:?}");
        assert_eq!(answer["more"], false);
        if let Some(count) = element(&answer, "count") {
            // Point 5: named by its path, with the frame of its call and the time of the clock of the run.
            assert_eq!((&count["frame"], &count["by"]), (&json!(0), &json!("program")), "{count}");
            assert!(count["at_ms"].as_f64().is_some(), "{count}");
            let value = count["value"].as_i64().unwrap();
            assert!(value >= last_count, "the values of a run only go up here: {value} after {last_count}");
            last_count = value;
        }
        if let Some(trend) = element(&answer, "trend") {
            assert!(trend["points"].as_array().unwrap().len() <= 100, "{trend}");
            assert!(trend.get("value").is_none(), "a chart gives its points in place of a value");
        }
        let seq = answer["seq"].as_u64().unwrap();
        assert!(seq >= since);
        since = seq;
    }
    assert!(last_count > 0, "the run set the panel while it was read");
    // Scenario 7, points 1 and 2: an agent presses `stop` as the operator would, and the run takes it.
    let pressed = ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
    assert_eq!(pressed["applied"], true, "{pressed}");
    let report = ok(&mut session, "run.wait", json!({ "wait": "10 s" }));
    assert_eq!(report["status"], "ok", "{report}");
    // Scenario 6, point 3: once the run ends, each element shows the last value set.
    let ended = panel(&mut session, since);
    assert_eq!(ended["ended"], true, "{ended}");
    // From 0, which gives every element, not only what changed since the last read of the loop (that read can
    // already have seen the final value, leaving nothing new for the read that follows the end).
    let end = panel(&mut session, 0);
    let count = element(&end, "count").unwrap();
    assert_eq!(count["value"], report["outputs"][0]["value"], "the last `m` set is the count the loop gives");
    let trend = element(&end, "trend").unwrap();
    assert_eq!(trend["points"].as_array().unwrap().last(), Some(&count["value"]));
    // The press, taken by the read that ended the loop: what a read sees, set by the program (decision of the owner, 2026-12-04).
    let stop = element(&end, "stop").unwrap();
    assert_eq!((&stop["value"], &stop["by"]), (&json!(false), &json!("program")), "{end}");
    // Kept after the end, and nothing changed since.
    let again = panel(&mut session, end["seq"].as_u64().unwrap());
    assert_eq!((&again["elements"], &again["ended"]), (&json!([]), &json!(true)));
    assert_eq!(panel(&mut session, 0)["elements"].as_array().map(Vec::len), Some(3), "from 0, every element again");
}

#[test]
fn with_record_values_the_trace_keeps_every_set() {
    let memory = Memory::new();
    memory.put("/p/count300.lcf", COUNT);
    let memory = std::sync::Arc::new(memory);
    let mut session = session(&memory);
    let report = ok(&mut session, "run.start", json!({ "function": "count300", "trace": "file" }));
    assert_eq!(report["status"], "ok", "{report}");
    let trace = String::from_utf8(memory.get("/p/.labcraft/runs/count300.trace.jsonl").unwrap()).unwrap();
    let sets = trace
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event.as_object().is_some_and(|fields| fields.values().any(|value| value == "set")))
        .count();
    // By hand: 300 iterations of two sets.
    assert_eq!(sets, 600);
    let answer = panel(&mut session, 0);
    assert_eq!(element(&answer, "count").unwrap()["value"], 299);
    let points = element(&answer, "trend").unwrap()["points"].as_array().unwrap().clone();
    // Its last 100 values, 200 to 299, its whole history.
    assert_eq!(points.first(), Some(&json!(200)));
    assert_eq!(points.len(), 100);
    assert_eq!(element(&answer, "trend").unwrap()["from_start"], true);
}

#[test]
fn the_panel_of_a_run_is_kept_until_the_next_run() {
    let memory = Memory::new();
    memory.put("/p/count300.lcf", COUNT);
    let memory = std::sync::Arc::new(memory);
    let mut session = session(&memory);
    let unknown = session.execute("run.panel", &json!({})).unwrap_err();
    assert_eq!(unknown.code, "run.unknown", "no run yet");
    ok(&mut session, "run.start", json!({ "function": "count300", "trace": "none" }));
    assert_eq!(ok(&mut session, "run.panel", json!({ "run": "r1" }))["run"], "r1");
    ok(&mut session, "run.start", json!({ "function": "count300", "trace": "none" }));
    let gone = session.execute("run.panel", &json!({ "run": "r1" })).unwrap_err();
    assert_eq!(gone.code, "run.unknown");
    assert_eq!(ok(&mut session, "run.panel", json!({}))["run"], "r2");
}

/// A `numeric` with a `format:` comes with its text as `string.format` writes it (commands.md 9.9, spec 5.4): `.2` writes
/// 1.234 with two decimals, `1.23`; a format that cannot write the value (a unit for a number without one, `LC5021`) gives
/// no text, and the element shows its value as if it were not written. Worked out by hand from spec 5.4.
#[test]
fn a_numeric_with_a_format_comes_with_its_text() {
    let program = "labcraft 1\n\nuse ui\n\n/// Shows two numbers.\nfn show() -> (y: f64) {\n    a = ui.set(volts, 1.234)\n    y = ui.set(other, 1.234, after: a)\n}\n\n\
                   panel {\n    indicator volts: numeric(format: \".2\")\n    indicator other: numeric(format: \".2 mV\")\n}\n";
    let memory = Memory::new();
    memory.put("/p/show.lcf", program);
    let mut session = session(&std::sync::Arc::new(memory));
    let ran = ok(&mut session, "run.start", json!({ "function": "show", "trace": "none" }));
    assert_eq!(ran["status"], "ok", "{ran}");
    let answer = panel(&mut session, 0);
    let volts = element(&answer, "volts").unwrap();
    assert_eq!((&volts["value"], &volts["text"]), (&json!(1.234), &json!("1.23")), "{answer}");
    let other = element(&answer, "other").unwrap();
    assert_eq!((&other["value"], other.get("text")), (&json!(1.234), None), "{answer}");
}

/// Cli.md 6.4 (decision of the owner, 2026-12-07, #612): an `indicator` is written by the function, so `set` of `run.start`
/// refuses it with `LC8108`, as it refuses an input or an output; a `control` is set.
#[test]
fn a_set_of_an_indicator_is_refused_and_one_of_a_control_is_not() {
    let memory = Memory::new();
    memory.put("/p/pump.lcf", PUMP);
    let mut session = session(&std::sync::Arc::new(memory));
    let refused =
        ok(&mut session, "run.start", json!({ "function": "pump", "set": [{ "element": "count", "value": 5, "at": "0 s" }], "trace": "none" }));
    assert_eq!(codes(&refused), ["LC8108"], "{refused}");
    let message = refused["check"]["diagnostics"][0]["message"].as_str().unwrap_or_default();
    assert!(message.contains("`count`") && message.contains("indicator"), "{message}");
    let set =
        ok(&mut session, "run.start", json!({ "function": "pump", "set": [{ "element": "stop", "value": true, "at": "0 s" }], "trace": "none" }));
    assert_eq!(set["status"], "ok", "{set}");
    assert_eq!(set["panel"][0]["applied"], true, "{set}");
}

/// The same judgement by `run.set_element` (commands.md 6.4): `params.invalid` on `element`, and the run goes on.
#[test]
fn run_set_element_refuses_an_indicator_and_the_run_goes_on() {
    let mut session = real_session_with(&[("pump.lcf", PUMP.to_owned())]);
    let running = ok(&mut session, "run.start", json!({ "function": "pump", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    let refused = session.execute("run.set_element", &json!({ "element": "count", "value": 5 })).unwrap_err();
    assert_eq!((refused.code, refused.parameter.as_deref()), ("params.invalid", Some("element")));
    assert!(refused.message.starts_with("LC8108: ") && refused.message.contains("indicator"), "{}", refused.message);
    assert_eq!(ok(&mut session, "run.status", json!({}))["status"], "running");
    let entry = ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
    assert_eq!(entry["applied"], true, "{entry}");
    assert_eq!(ok(&mut session, "run.wait", json!({ "wait": "10 s" }))["status"], "ok");
}

/// An unknown name is not completed to an indicator, which a setting refuses anyway (cli.md 6.4).
#[test]
fn the_hint_of_an_unknown_element_names_no_indicator() {
    let memory = Memory::new();
    memory.put("/p/pump.lcf", PUMP);
    let mut session = session(&std::sync::Arc::new(memory));
    let report =
        ok(&mut session, "run.start", json!({ "function": "pump", "set": [{ "element": "counts", "value": 5, "at": "0 s" }], "trace": "none" }));
    assert_eq!(codes(&report), ["LC8108"], "{report}");
    let message = report["check"]["diagnostics"][0]["message"].as_str().unwrap_or_default();
    assert!(!message.contains("`count`"), "{message}");
}

/// Spec 10.1: run directly, the element parameter of a function is an element of its own, and `set` sets it.
#[test]
fn the_element_parameter_of_a_function_run_directly_is_settable() {
    let program = "labcraft 1

use core
use time
use ui

/// Counts the reads until the element is read true.
fn wait_for(stop: element bool) -> (reads: i32) {
    reads = loop carry n = 0 {
        m = core.add(n, 1)
        waited = time.wait(100 ms)
        pressed = ui.get(stop, after: waited)
        next n = m
        until pressed
    }
}
";
    let memory = Memory::new();
    memory.put("/p/wait_for.lcf", program);
    let mut session = session(&std::sync::Arc::new(memory));
    let report = ok(
        &mut session,
        "run.start",
        json!({ "function": "wait_for", "set": [{ "element": "stop", "value": true, "at": "250 ms" }], "trace": "none" }),
    );
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["panel"][0]["applied"], true, "{report}");
}

/// Commands.md 6.4 (decision of the owner, 2026-12-07, #612): `panel` of `run.start` refuses an indicator that is not at its
/// starting value with `LC8108`, and leaves it out, as before, when it is.
#[test]
fn a_panel_with_an_indicator_is_refused_unless_it_is_at_its_starting_value() {
    let memory = Memory::new();
    memory.put("/p/pump.lcf", PUMP);
    let mut session = session(&std::sync::Arc::new(memory));
    let refused = ok(&mut session, "run.start", json!({ "function": "pump", "panel": { "count": 5 }, "trace": "none" }));
    assert_eq!(codes(&refused), ["LC8108"], "{refused}");
    let at_rest = ok(&mut session, "run.start", json!({ "function": "pump", "panel": { "count": 0, "stop": true }, "trace": "none" }));
    assert_eq!(at_rest["status"], "ok", "{at_rest}");
    let named: Vec<&Value> = at_rest["panel"].as_array().unwrap().iter().map(|entry| &entry["element"]).collect();
    assert_eq!(named, [&json!("stop")], "{at_rest}");
}
