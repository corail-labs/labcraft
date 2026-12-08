//! Queues and notifiers in the scheduler (spec 8.3, A.5; `docs/architecture.md` 14.2, 14.5): the order of the calls that
//! wait, a timeout against a value at the same time, a close while calls wait, what a `notifier.wait` node remembers, a
//! deadlock. Every expected value is worked out by hand from the program and the rules it cites; the times are those of the
//! waits written in it.

use super::*;
use crate::run::WaitFor;

fn category(ran: &Ran, output: usize) -> String {
    ran.end.outputs[output].as_error().map_or_else(|| "none".to_owned(), |error| error.category.to_string())
}

#[test]
fn a_value_goes_to_the_reader_that_has_waited_the_longest() {
    let source = r#"labcraft 1

use errors
use queue
use time

fn f() -> (a: f64, b: f64, err: error) {
    q, e = queue.new<f64>(capacity: 4)
    w = time.wait(100 ms, err: e)
    a, ea = queue.dequeue(q, err: w)
    b, eb = queue.dequeue(q, err: e)
    w2 = time.wait(200 ms, err: e)
    e1 = queue.enqueue(q, 1.0, err: w2)
    e2 = queue.enqueue(q, 2.0, err: e1)
    ab = errors.merge(ea, eb)
    err = errors.merge(ab, e2)
}
"#;
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // `b` waits from 0, `a` from 100 ms, though `a` comes first in the global order (its name, spec 5.2 and 8): the first
    // value, at 200 ms, goes to `b`, which has waited the longest, the second to `a` (spec 8.3, the rule of the locks of 8.1).
    assert_eq!(ran.outputs(), ["2.0", "1.0", "none"]);
    assert_eq!(ran.end.clock, 200 * MS);
    assert_eq!(ran.end.held, 0, "what the queue held is given back");
}

#[test]
fn among_readers_that_started_at_one_time_the_global_order_decides() {
    let source = r#"labcraft 1

use errors
use queue
use time

fn f() -> (a: f64, b: f64, err: error) {
    q, e = queue.new<f64>(capacity: 4)
    b, eb = queue.dequeue(q, err: e)
    a, ea = queue.dequeue(q, err: e)
    w = time.wait(200 ms, err: e)
    e1 = queue.enqueue(q, 1.0, err: w)
    e2 = queue.enqueue(q, 2.0, err: e1)
    ab = errors.merge(ea, eb)
    err = errors.merge(ab, e2)
}
"#;
    // Both wait from 0: `a`, first in the global order (its name, spec 5.2 and 8), takes the first value.
    assert_eq!(ran(source, vec![]).outputs(), ["1.0", "2.0", "none"]);
}

#[test]
fn a_value_put_at_the_time_of_a_timeout_goes_to_the_reader() {
    let source = r#"labcraft 1

use queue
use time

fn f() -> (x: f64, err: error) {
    q, e = queue.new<f64>(capacity: 1)
    x, err = queue.dequeue(q, timeout: 100 ms, err: e)
    w = time.wait(100 ms, err: e)
    e1 = queue.enqueue(q, 5.0, err: w)
}
"#;
    let ran = ran(source, vec![]);
    // Spec 8.3: a value put at a time is there for a `queue.dequeue` at that time, and one that waited takes it then; the
    // timeout of 100 ms comes after the nodes ready at 100 ms.
    assert_eq!(ran.outputs(), ["5.0", "none"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn a_full_queue_and_an_empty_one_time_out() {
    let source = r#"labcraft 1

use queue

fn f() -> (put: error, got: f64, empty: error) {
    q, e = queue.new<f64>(capacity: 1)
    e1 = queue.enqueue(q, 1.0, err: e)
    put = queue.enqueue(q, 2.0, timeout: 300 ms, err: e1)
    r, er = queue.new<f64>(capacity: 1)
    got, empty = queue.dequeue(r, timeout: 0 s, err: er)
}
"#;
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // The second value finds the queue full until its timeout, at 300 ms; a timeout of 0 does not wait, and the value of
    // a failed `queue.dequeue` is the default of `f64` (spec 8.3, 7.2).
    assert_eq!((category(&ran, 0), ran.value(1), category(&ran, 2)), ("queue.timeout".to_owned(), "0.0".to_owned(), "queue.timeout".to_owned()));
    assert_eq!(ran.end.clock, 300 * MS);
}

#[test]
fn a_close_ends_the_waits_and_the_values_left_are_still_taken() {
    let source = r#"labcraft 1

use queue
use time

fn f() -> (waited: error, first: f64, e3: error, second: f64, after_close: error, late: error, closed: error) {
    q, e = queue.new<f64>(capacity: 1)
    e1 = queue.enqueue(q, 1.0, err: e)
    waited = queue.enqueue(q, 2.0, err: e1)
    w = time.wait(100 ms, err: e1)
    closed = queue.close(q, err: w)
    first, e3 = queue.dequeue(q, err: closed)
    second, after_close = queue.dequeue(q, err: e3)
    late = queue.enqueue(q, 3.0, err: closed)
}
"#;
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // The second value waits for room; the close at 100 ms ends that wait with `queue.closed`; the value already in the
    // queue is still taken, then `queue.dequeue` fails with `queue.closed`, and `queue.enqueue` too, at once (spec 8.3).
    assert_eq!(category(&ran, 0), "queue.closed");
    assert_eq!((ran.value(1), category(&ran, 2)), ("1.0".to_owned(), "none".to_owned()));
    assert_eq!((ran.value(3), category(&ran, 4)), ("0.0".to_owned(), "queue.closed".to_owned()));
    assert_eq!((category(&ran, 5), category(&ran, 6)), ("queue.closed".to_owned(), "none".to_owned()));
    assert_eq!(ran.end.clock, 100 * MS);
    assert!(ran.end.open_queues.is_empty());
    assert_eq!(ran.end.queues_made, 1);
}

#[test]
fn a_close_runs_after_an_error_and_passes_it_on() {
    let source = r#"labcraft 1

use errors
use queue

fn f() -> (err: error, read: error) {
    q, e = queue.new<f64>(capacity: 1)
    failed = errors.raise_if(true, category: io.timeout, err: e)
    err = queue.close(q, err: failed)
    x, read = queue.dequeue(q, timeout: 0 s)
}
"#;
    let ran = ran(source, vec![]);
    // `queue.close` behaves as `always`: it closes the queue and passes on the error it received (spec A.5, 7.2).
    assert_eq!((category(&ran, 0), category(&ran, 1)), ("io.timeout".to_owned(), "queue.closed".to_owned()));
}

#[test]
fn an_invalid_queue_or_capacity_fails() {
    let source = r#"labcraft 1

use queue

fn f(given: queue<f64>) -> (capacity: error, read: error, closed: error) {
    q, capacity = queue.new<f64>(capacity: 0)
    x, read = queue.dequeue(given)
    closed = queue.close(q)
}
"#;
    let ran = ran(source, vec![Value::Channel(crate::value::Channel::INVALID)]);
    // A capacity below 1 gives an invalid handle (spec 8.3); each function fails on one with `core.invalid_queue` (A.5).
    assert_eq!(category(&ran, 0), "queue.invalid_capacity");
    assert_eq!((category(&ran, 1), category(&ran, 2)), ("core.invalid_queue".to_owned(), "core.invalid_queue".to_owned()));
    assert_eq!(ran.end.queues_made, 0);
}

#[test]
fn each_notifier_wait_node_receives_a_value_once() {
    let source = r#"labcraft 1

use notifier
use time

fn f() -> (seen: [f64], errs: [error], latest: f64, err: error) {
    n = notifier.new(initial: 0.0)
    sent = for v in [1.0, 2.0], carry e = none {
        w = time.wait(100 ms, err: e)
        s = notifier.send(n, v, err: w)
        next e = s
    }
    seen, errs = for k in 0..3 {
        x, e1 = notifier.wait(n, timeout: 150 ms)
        collect x
        collect e1
    }
    latest = notifier.latest(n, after: seen)
    err = sent
}
"#;
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // The node has seen `initial:` and no send: it waits, and takes 1.0 at 100 ms, then 2.0 at 200 ms; the third time
    // nothing comes before its timeout, 150 ms later, at 350 ms: `notifier.timeout`, with the value it holds (spec 8.3).
    assert_eq!(ran.value(0), "[1.0, 2.0, 2.0]");
    let errs = match &ran.end.outputs[1] {
        Value::Array(items) => {
            items.items().iter().map(|item| item.as_error().map_or("none".to_owned(), |error| error.category.to_string())).collect()
        }
        _ => Vec::new(),
    };
    assert_eq!(errs, ["none", "none", "notifier.timeout"]);
    assert_eq!(ran.value(2), "2.0");
    assert_eq!(ran.end.clock, 350 * MS);
}

#[test]
fn a_new_wait_node_gives_at_once_what_was_sent_before() {
    let source = r#"labcraft 1

use notifier

fn f() -> (x: f64, err: error) {
    n = notifier.new(initial: 0.0)
    s = notifier.send(n, 4.0)
    x, err = notifier.wait(n, timeout: 0 s, err: s)
}
"#;
    // At its first run a node has seen no send: the send before it is new to it (spec 8.3).
    assert_eq!(ran(source, vec![]).outputs(), ["4.0", "none"]);
}

#[test]
fn a_deadlock_is_a_fault_that_names_each_wait() {
    let source = r#"labcraft 1

use errors
use notifier
use queue

fn f() -> (x: f64, y: f64, err: error) {
    q, e = queue.new<f64>(capacity: 1)
    n = notifier.new(initial: 1.0)
    x, ex = queue.dequeue(q, err: e)
    y, ey = notifier.wait(n, after: x)
    z, ez = notifier.wait(n)
    err = errors.merge(ex, ey, ez)
}
"#;
    let ran = ran(source, vec![]);
    // Nothing fills `q` and nothing sends to `n`: in deterministic mode, `LC8010` at the first wait in the global order, `x`
    // (spec 8.3); `waits` names `x` and `z`, `y` never started.
    assert_eq!(ran.fault(), FaultCode::Deadlock);
    let fault = ran.end.fault.as_ref().unwrap();
    assert_eq!(fault.node.map(|node| ran.names.resolve(node).to_owned()).as_deref(), Some("x"));
    let waits: Vec<(String, bool)> = ran
        .end
        .waits
        .iter()
        .map(|wait| {
            (wait.node.map(|node| ran.names.resolve(node).to_owned()).unwrap_or_default(), matches!(wait.what, WaitFor::Queue { full: false, .. }))
        })
        .collect();
    assert_eq!(waits, [("x".to_owned(), true), ("z".to_owned(), false)]);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn a_setting_still_to_come_is_no_deadlock_yet() {
    let source = r#"labcraft 1

use queue

fn f() -> (x: f64, err: error) {
    q, e = queue.new<f64>(capacity: 1)
    x, err = queue.dequeue(q, err: e)
}

panel {
    control stop_switch: switch
}
"#;
    let settings = Settings {
        panel: vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 500 * MS, by: SetBy::Set }],
        ..Settings::default()
    };
    let ran = run_with(source, vec![], settings, &Arc::default());
    // Spec 8.3: no deadlock while a setting is to come; once it applied, at 500 ms, nothing can wake `x`.
    assert_eq!(ran.fault(), FaultCode::Deadlock);
    assert_eq!(ran.end.clock, 500 * MS);
}

#[test]
fn an_abort_ends_the_waits_and_names_them() {
    let source = r#"labcraft 1

use queue

fn f() -> (x: f64, err: error) {
    q, e = queue.new<f64>(capacity: 1)
    x, err = queue.dequeue(q, timeout: 10 s, err: e)
}
"#;
    let settings = Settings { timeout: Some(1000 * MS), ..Settings::default() };
    let ran = run_with(source, vec![], settings, &Arc::default());
    // The run is aborted at 1 s; the wait ends at once and the report names it (spec 8.2, 8.3).
    assert_eq!(ran.end.status, Status::Aborted);
    assert_eq!(ran.end.clock, 1000 * MS);
    assert_eq!(ran.end.waits.len(), 1);
    assert_eq!(ran.end.open_queues.len(), 1);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn two_queues_compare_by_what_they_designate() {
    let source = r#"labcraft 1

use core
use queue

fn f() -> (same: bool, other: bool, err: error) {
    q, e1 = queue.new<f64>(capacity: 1)
    r, err = queue.new<f64>(capacity: 1, err: e1)
    same = core.eq(q, q)
    other = core.eq(q, r)
}
"#;
    // Spec 8.3: as two values of an opaque type, by what they designate.
    assert_eq!(ran(source, vec![]).outputs(), ["true", "false", "none"]);
}

#[test]
fn a_writer_that_waits_counts_its_value_and_gives_it_back() {
    let source = r#"labcraft 1

use queue

fn f() -> (put: error, closed: error) {
    q, e = queue.new<[f64]>(capacity: 1)
    e1 = queue.enqueue(q, [1.0, 2.0], err: e)
    put = queue.enqueue(q, [3.0, 4.0], timeout: 100 ms, err: e1)
    closed = queue.close(q, err: put)
}
"#;
    let ran = ran(source, vec![]);
    // The second value waits for room until its timeout (spec 8.3); what it held is given back, and so is what the queue
    // holds when the run ends.
    assert_eq!(category(&ran, 0), "queue.timeout");
    assert_eq!(ran.end.held, 0);
}
