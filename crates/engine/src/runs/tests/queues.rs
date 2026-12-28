//! `run.queues` (commands.md 6.4; architecture 14.2), headless. The expected values are worked out by hand from the programs below and
//! spec 8.3.

use serde_json::json;

use super::{ok, real_session_with, session};
use crate::Memory;

/// Puts two values in a queue of eight, then waits.
const FILL: &str = "labcraft 1\n\nuse queue\nuse time\n\n/// Fills a queue a little, and waits.\nfn fill() -> (err: error) {\n    readings, e0 = queue.new<f64>(capacity: 8)\n    e1 = queue.enqueue(readings, 1.0, err: e0)\n    e2 = queue.enqueue(readings, 2.0, err: e1)\n    waited = time.wait(60 s, err: e2)\n    err = queue.close(readings, err: waited)\n}\n";

/// `late` waits for room in the full `q` until `x` takes its first value, at 100 ms; `r` is closed.
const FLOW: &str = "labcraft 1\n\nuse queue\nuse time\n\n/// Two queues, one closed.\nfn flow() -> (x: f64, late: error, err: error) {\n    q, e = queue.new<f64>(capacity: 2)\n    r, er = queue.new<f64>(capacity: 4, err: e)\n    e1 = queue.enqueue(q, 1.0, err: er)\n    e2 = queue.enqueue(q, 2.0, err: e1)\n    w = time.wait(100 ms, err: e2)\n    late = queue.enqueue(q, 3.0, err: e2)\n    x, e3 = queue.dequeue(q, err: w)\n    err = queue.close(r, err: e3)\n}\n";

/// Makes 1,003 queues and closes none.
const MANY: &str = "labcraft 1\n\nuse queue\n\n/// Makes a queue at each iteration.\nfn many() -> (err: error) {\n    err = for i in 0..1003 {\n        q, e = queue.new<f64>(capacity: 1)\n        last e\n    }\n}\n";

#[test]
fn the_queues_of_a_run_are_read_while_it_goes() {
    let mut session = real_session_with(&[("fill.lcf", FILL.to_owned())]);
    let running = ok(&mut session, "run.start", json!({ "function": "fill", "mode": "real_time", "wait": "0 s", "trace": "none" }));
    assert_eq!(running["status"], "running", "{running}");
    // Two values of eight, once the run is at its wait: it holds them until the wait ends.
    let held = json!({ "run": "r1", "ended": false, "made": 1, "open": [{ "function": "fill", "node": "readings", "items": 2, "capacity": 8 }] });
    let mut read = ok(&mut session, "run.queues", json!({}));
    for _ in 0..1000 {
        if read == held {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        read = ok(&mut session, "run.queues", json!({}));
    }
    assert_eq!(read, held);
    let aborted = ok(&mut session, "run.abort", json!({}));
    assert_eq!((&aborted["status"], &aborted["queues"]["open"][0]["items"]), (&json!("aborted"), &json!(2)), "{aborted}");
    // Kept after the end, as the report has it: the abort closed nothing.
    let ended = ok(&mut session, "run.queues", json!({ "run": "r1" }));
    assert_eq!((&ended["ended"], &ended["open"]), (&json!(true), &held["open"]), "{ended}");
}

#[test]
fn a_closed_queue_is_not_listed_and_the_value_of_a_call_that_waited_counts_once_it_is_in() {
    let memory = Memory::new();
    memory.put("/p/flow.lcf", FLOW);
    memory.put("/p/many.lcf", MANY);
    let mut session = session(&std::sync::Arc::new(memory));
    assert_eq!(session.execute("run.queues", &json!({})).unwrap_err().code, "run.unknown", "no run yet");
    let report = ok(&mut session, "run.start", json!({ "function": "flow", "trace": "none" }));
    assert_eq!((&report["status"], &report["outputs"][0]["value"]), (&json!("ok"), &json!(1.0)), "{report}");
    // `q` gave 1.0 and took 3.0 in its place: 2.0 and 3.0.
    assert_eq!(
        ok(&mut session, "run.queues", json!({})),
        json!({ "run": "r1", "ended": true, "made": 2, "open": [{ "function": "flow", "node": "q", "items": 2, "capacity": 2 }] })
    );
    // The first thousand, and how many others.
    let report = ok(&mut session, "run.start", json!({ "function": "many", "trace": "none" }));
    assert_eq!(report["status"], "ok", "{report}");
    let many = ok(&mut session, "run.queues", json!({}));
    assert_eq!((&many["made"], many["open"].as_array().map(Vec::len), &many["open_more"]), (&json!(1003), Some(1000), &json!(3)));
    let gone = session.execute("run.queues", &json!({ "run": "r1" })).unwrap_err();
    assert_eq!(gone.code, "run.unknown", "a session keeps those of its last run");
}
