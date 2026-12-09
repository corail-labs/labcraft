//! `events` in the scheduler (spec 6.5; `docs/architecture.md` 14.2): which setting is an event, by the kind of its element;
//! the queue of a structure, its order and its bound; a notifier as a source; the `timeout` arm; an element parameter; a
//! deadlock. Every expected value is worked out by hand from the program and the rules it cites; the times are those of the
//! settings and the waits written in it.

use super::*;
use crate::run::WaitFor;

fn set(element: u32, value: Value, at_ms: i64) -> PanelSetting {
    PanelSetting { element: ElementId(element), value, at: at_ms * MS, by: SetBy::Set }
}

fn with_settings(source: &str, panel: Vec<PanelSetting>) -> Ran {
    run_with(source, vec![], Settings { panel, ..Settings::default() }, &Arc::default())
}

/// Collects which arm ran and the value of its event, until a second passes with no event.
const PRESSES: &str = r#"labcraft 1

fn f() -> (which: [i32], values: [bool]) {
    _, which, values = loop carry quiet = false {
        done, k, b = events {
            latched(v) => yield (false, 1, v)
            released(v) => yield (false, 2, v)
            held(v) => yield (false, 3, v)
            power(v) => yield (false, 4, v)
            timeout 1 s => yield (true, 0, false)
        }
        next quiet = done
        collect k
        collect b
        until done
    }
}

panel {
    control latched: button
    control released: button(mode: released)
    control held: button(mode: held)
    control power: switch
}
"#;

#[test]
fn a_button_gives_one_event_per_press_by_its_mode() {
    let (yes, no) = (Value::Bool(true), Value::Bool(false));
    let panel = vec![
        set(0, yes.clone(), 100),
        set(1, yes.clone(), 200),
        set(1, no.clone(), 300),
        set(2, yes.clone(), 400),
        set(2, no.clone(), 500),
        set(3, yes, 600),
        set(3, no, 700),
    ];
    let ran = with_settings(PRESSES, panel);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5: `latched`, one event at its press; `released`, one at its release, `true`; `held`, its press and its release;
    // a `switch`, one per value set. Then the `timeout` arm, a second after the last, at 1.7 s.
    assert_eq!(ran.outputs(), ["[1, 2, 3, 3, 4, 4, 0]", "[true, true, true, false, true, false, false]"]);
    assert_eq!(ran.end.clock, 1700 * MS);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn a_ui_set_of_the_program_is_no_event() {
    let source = r#"labcraft 1

use ui

fn f() -> (got: i32) {
    u = ui.set(go, true)
    got = events {
        go => yield 1
        timeout 100 ms => yield 0
    }
}

panel {
    control go: button(mode: held)
}
"#;
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5: a `ui.set` is never an event, so the `timeout` arm runs at 100 ms.
    assert_eq!(ran.outputs(), ["0"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn a_setting_of_run_set_element_is_an_event() {
    let source = "labcraft 1\n\nfn f() -> (got: f64) {\n    got = events {\n        level(x) => yield x\n        timeout 1 s => yield -1.0\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n}\n";
    let by_command = PanelSetting { element: ElementId(0), value: Value::F64(4.5), at: 200 * MS, by: SetBy::RunSetElement };
    let ran = with_settings(source, vec![by_command]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5: a command that sets the element (`run.set_element`, cli.md 6.4) is an event, as a gesture is: taken at 200 ms.
    assert_eq!(ran.outputs(), ["4.5"]);
    assert_eq!(ran.end.clock, 200 * MS);
}

#[test]
fn an_event_at_the_end_of_the_timeout_is_taken() {
    let setting = "labcraft 1\n\nfn f() -> (got: f64) {\n    got = events {\n        level(x) => yield x\n        timeout 100 ms => yield -1.0\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n}\n";
    let ran = with_settings(setting, vec![set(0, Value::F64(3.0), 100)]);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5: the `timeout` arm runs when the structure has waited 100 ms and no event came; the setting at 100 ms came.
    assert_eq!(ran.outputs(), ["3.0"]);
    assert_eq!(ran.end.clock, 100 * MS);
    // A send by a task that wakes at the same time as the timeout, before the structure resumes: it came too.
    let sent = r#"labcraft 1

use notifier
use time

fn f() -> (got: i32) {
    n = notifier.new(initial: 0)
    w = time.wait(100 ms)
    s = notifier.send(n, 7, err: w)
    got = events {
        n(x) => yield x
        timeout 100 ms => yield -1
    }
}
"#;
    let ran = run_with(sent, vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.outputs(), ["7"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn an_events_on_an_element_parameter_hears_the_element_of_its_caller() {
    let top = r#"labcraft 1

fn f() -> (v: f64) {
    v = waits(level)
}

panel {
    control level: numeric(default: 0.0)
}
"#;
    let waits = "labcraft 1\n\nfn waits(level: element f64) -> (v: f64) {\n    v = events {\n        level(x) => yield x\n    }\n}\n";
    let settings = Settings { panel: vec![set(0, Value::F64(2.5), 100)], ..Settings::default() };
    let ran = run_files(&[("f.lcf", top), ("waits.lcf", waits)], vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5 and 10.1: the parameter is the element of the caller, set at 100 ms.
    assert_eq!(ran.outputs(), ["2.5"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn one_send_wakes_one_arm_whatever_the_names_of_its_notifier() {
    // `m` is `n` under another name: its one send at 10 ms is one value that this structure has not seen (spec 6.5), taken
    // by the first arm that reads it; the next iteration sees nothing new, and its `timeout` runs at 10 + 100 ms.
    let source = r#"labcraft 1

use notifier
use time

fn f() -> (which: [i32]) {
    n = notifier.new(initial: 0)
    m = n
    w = time.wait(10 ms)
    s = notifier.send(n, 5, err: w)
    _, which = loop carry quiet = false {
        done, k = events {
            n(x) => yield (false, 1)
            m(y) => yield (false, 2)
            timeout 100 ms => yield (true, 0)
        }
        next quiet = done
        collect k
        until done
    }
}
"#;
    let ran = run_with(source, vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.outputs(), ["[1, 0]"]);
    assert_eq!(ran.end.clock, 110 * MS);
}

#[test]
fn a_notifier_sent_before_the_call_is_no_event() {
    let source = r#"labcraft 1

use core
use notifier
use time

fn f() -> (before: i32, after: i32) {
    n = notifier.new(initial: 0)
    s = notifier.send(n, 1)
    before = later(n, after: s)
    m = notifier.new(initial: 0)
    w1 = time.wait(50 ms)
    s2 = notifier.send(m, 7, err: w1)
    w2 = time.wait(100 ms)
    d = core.add(10 ms, 0 ms, after: w2)
    after = events {
        m(x) => yield x
        timeout d => yield -1
    }
}
"#;
    let later = "labcraft 1

fn later(n: notifier<i32>) -> (v: i32) {
    v = events {
        n(x) => yield x
        timeout 200 ms => yield -1
    }
}
";
    let ran = run_files(&[("f.lcf", source), ("later.lcf", later)], vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5, events kept from the start of the call: the send of `n` came before `later` was called, so its `timeout` arm
    // runs at 200 ms; that of `m`, at 50 ms, came after the start of the call of `f`, so the `events` that starts at 100 ms,
    // when its duration is ready, takes it.
    assert_eq!(ran.outputs(), ["-1", "7"]);
    assert_eq!(ran.end.clock, 200 * MS);
}

#[test]
fn a_timeout_of_zero_takes_what_waits_or_runs_at_once() {
    let source = r#"labcraft 1

use time

fn f() -> (first: i32, second: i32) {
    first = events {
        level(l) => yield l
        timeout 0 s => yield -1
    }
    w = time.wait(100 ms)
    second = take(level, w)
}

panel {
    control level: numeric(default: 0)
}
"#;
    let take = "labcraft 1

fn take(level: element i32, w: error) -> (v: i32) {
    v = events {
        level(l) => yield l
        timeout 0 s => yield -1
    }
}
";
    let settings = Settings { panel: vec![set(0, Value::I32(5), 50), set(0, Value::I32(6), 150)], ..Settings::default() };
    let ran = run_files(&[("f.lcf", source), ("take.lcf", take)], vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5: a `D` of 0 waits nothing. `first` runs at 0 ms, with no event: -1. The call of `take` starts at 100 ms, after
    // the setting of 50 ms, which its queue never kept: -1 at once too, and the run ends at 100 ms, before the second setting.
    assert_eq!(ran.outputs(), ["-1", "-1"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn the_queue_of_an_events_keeps_64_and_drops_the_oldest() {
    let source = r#"labcraft 1

fn f() -> (first: i32) {
    first = events {
        level(l) => yield l
    }
}

panel {
    control level: numeric(default: 0)
}
"#;
    let panel: Vec<PanelSetting> = (1..=70).map(|value| set(0, Value::I32(value), 10)).collect();
    let ran = with_settings(source, panel);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // Spec 6.5 and cli.md 6.4: the 70 settings of 10 ms all apply before the nodes of that time, so the queue keeps 64 and
    // drops the 6 oldest, 1 to 6; the structure then takes the oldest left, 7.
    assert_eq!(ran.outputs(), ["7"]);
    assert_eq!(ran.end.events.len(), 1);
    let dropped: Vec<(&str, u64)> = ran.end.events[0].dropped.iter().map(|(name, count)| (ran.names.resolve(*name), *count)).collect();
    assert_eq!(dropped, [("level", 6)]);
    assert_eq!(ran.names.resolve(ran.end.events[0].node), "first");
    // What the queue kept counted in the memory of the run, and is given back.
    assert_eq!(ran.end.held, 0);
}

#[test]
fn an_events_that_nothing_can_wake_is_a_deadlock() {
    let source = r#"labcraft 1

use notifier

fn f() -> (got: i32) {
    n = notifier.new(initial: 0)
    got = events {
        go => yield 1
        n(x) => yield x
    }
}

panel {
    control go: button
}
"#;
    let ran = ran(source, vec![]);
    // Spec 8.3, architecture 14.2: no task ready, no sleeper, no setting to come, and a wait on an `events`: `LC8010`, whose
    // `waits` names its sources.
    assert_eq!(ran.fault(), FaultCode::Deadlock);
    assert_eq!(ran.end.waits.len(), 1);
    let WaitFor::Events { sources } = &ran.end.waits[0].what else { panic!("{:?}", ran.end.waits) };
    assert_eq!(sources.iter().map(|name| ran.names.resolve(*name)).collect::<Vec<_>>(), ["go", "n"]);
    assert_eq!(ran.end.held, 0);
}
