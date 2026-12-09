//! Scenario 8 of `docs/acceptance-0.7.0.md`, a run replays (`docs/architecture.md`, 14.5): a run in real time of three
//! loops, driven by `run.set_element` as the window drives it, then its trace replayed on the simulated clock by
//! `labcraft-cli run --replay` and by `replay` of `run.start` (`docs/cli.md` 6.4, `docs/commands.md` 9.10). Each replay
//! gives the same outputs, the same arms of each structure and the same file. Expected values are worked out by hand from
//! those documents and the program below; until `examples/soak_bench/` exists (step 6 of 0.7.0), this program stands in
//! for it (decision of the owner, 2026-12-09).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use labcraft_engine::{Config, Session};
use serde_json::{Value, json};

/// The HMI passes each `level` set on the panel to the acquisition by a notifier, and a press of `stop` tells it to quit;
/// the acquisition queues each level it is given, doubled, and counts them on `taken`; the log appends each value to
/// `log.txt` until the queue is closed.
const BENCH3: &str = r#"labcraft 1

use core
use errors
use file
use notifier
use queue
use string
use ui

/// Three loops: an HMI, an acquisition and a log.
fn bench3() -> (count: i32, logged: i32, err: error) {
    measures, e0 = queue.new<f64>(capacity: 16)
    setpoint = notifier.new(initial: 0.0)
    quit = notifier.new(initial: false)
    pressed, eh = loop carry k = 0, carry e = none {
        halt, e1 = events {
            level(x) => {
                sent = notifier.send(setpoint, x, err: e)
                yield (false, sent)
            }
            stop => {
                told = notifier.send(quit, true, err: e)
                yield (true, told)
            }
        }
        next k = core.add(k, 1)
        next e = e1
        until halt
    }
    count, e3 = loop carry n = 0, carry e = e0 {
        done, m, e2 = events {
            setpoint(x) => {
                d = core.mul(x, 2.0)
                e1 = queue.enqueue(measures, d, err: e)
                k = core.add(n, 1)
                shown = ui.set(taken, k, after: e1)
                yield (false, k, e1)
            }
            quit(q) => yield (q, n, e)
        }
        next n = m
        next e = e2
        until done
    }
    closed = queue.close(measures, err: e3)
    logged, e9 = loop carry got = 0, carry e = none {
        v, e10 = queue.dequeue(measures)
        done, kept, e11 = handle e10 {
            ok => {
                line = string.format("{v}\n", v: v)
                e12 = file.append_text("log.txt", line)
                more = core.add(got, 1)
                yield (false, more, e12)
            }
            queue.closed => yield (true, got, none)
            _(x) => yield (true, got, x)
        }
        next e = e11
        next got = kept
        until done
    }
    err = errors.merge(eh, closed, e9)
}

panel {
    control level: numeric(default: 0.0)
    control stop: button
    indicator taken: numeric(default: 0)
}
"#;

/// The levels the operator sets, in order.
const LEVELS: [f64; 4] = [1.5, 2.0, -4.0, 0.25];

/// A folder of its own, outside the repository: `project/` holds the program.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-replay-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("project")).unwrap();
        let scratch = Scratch(path.canonicalize().unwrap());
        std::fs::write(scratch.project().join("bench3.lcf"), BENCH3).unwrap();
        scratch
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }

    /// The log the run wrote, taken away for the next run.
    fn take_log(&self) -> String {
        let path = self.project().join("log.txt");
        let log = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        log
    }

    /// The trace of the last run of `bench3` in the project.
    fn trace(&self) -> String {
        std::fs::read_to_string(self.project().join(".labcraft/runs/bench3.trace.jsonl")).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A session on the project, on the real clock, with the libraries a run of the command line has.
fn session(root: &Path) -> Session {
    let config = Config {
        root: root.to_path_buf(),
        lib_paths: Vec::new(),
        limits: labcraft_types::Limits::default(),
        shipped: labcraft_cli::shipped(),
        natives: labcraft_cli::natives(),
        clock: Arc::new(labcraft_cli::clock::Real::new()),
        process: std::process::id(),
    };
    Session::new(Arc::new(labcraft_cli::disk::Disk), config, false).unwrap()
}

fn ok(session: &mut Session, id: &str, params: Value) -> Value {
    session.execute(id, &params).unwrap_or_else(|error| panic!("{id}: {}", error.to_json()))
}

/// The value of `taken` on the panel of the run going.
fn taken(session: &mut Session) -> Value {
    let panel = ok(session, "run.panel", json!({}));
    panel["elements"].as_array().unwrap().iter().find(|element| element["element"] == "taken").map_or(Value::Null, |element| element["value"].clone())
}

/// The arms each structure took, in order, by its node and its loops (commands.md 8, `arm`): what the structure did,
/// whatever the order of the events of two loops in the file.
fn arms(trace: &str) -> BTreeMap<String, Vec<(Value, Value, Value)>> {
    let mut arms: BTreeMap<String, Vec<(Value, Value, Value)>> = BTreeMap::new();
    for event in trace.lines().skip(1).map(|line| serde_json::from_str::<Value>(line).unwrap()) {
        if event["event"] == "arm" {
            let key = format!("{}@{}", event["node"], event["loops"]);
            arms.entry(key).or_default().push((event["iter"].clone(), event["arm"].clone(), event["value"].clone()));
        }
    }
    arms
}

/// The outputs of a report, by name, with their values.
fn outputs(report: &Value) -> Value {
    assert_eq!(report["status"], "ok", "{report}");
    report["outputs"].clone()
}

#[test]
fn a_run_in_real_time_replays_on_the_simulated_clock() {
    let scratch = Scratch::new("bench3");
    let mut session = session(&scratch.project());

    // The run of the operator, in real time: each level once the acquisition took the one before, then `stop`.
    let running = ok(&mut session, "run.start", json!({ "function": "bench3", "mode": "real_time", "wait": "0 s", "trace": "file" }));
    assert_eq!(running["status"], "running", "{running}");
    for (index, level) in LEVELS.iter().enumerate() {
        let entry = ok(&mut session, "run.set_element", json!({ "element": "level", "value": level }));
        assert_eq!(entry["applied"], true, "{entry}");
        #[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
        let started = Instant::now();
        while taken(&mut session) != json!(index + 1) {
            assert!(started.elapsed() < Duration::from_secs(30), "the acquisition never took {level}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
    let recorded = ok(&mut session, "run.wait", json!({ "wait": "30 s" }));
    // By hand: four levels taken, four values logged, each doubled, in order.
    assert_eq!(
        outputs(&recorded),
        json!([
            { "name": "count", "type": "i32", "value": 4 },
            { "name": "logged", "type": "i32", "value": 4 },
            { "name": "err", "type": "error", "value": null },
        ])
    );
    let log = scratch.take_log();
    assert_eq!(log, "3.0\n4.0\n-8.0\n0.5\n");
    let trace = scratch.trace();
    let kept = scratch.0.join("recorded.trace.jsonl");
    std::fs::write(&kept, &trace).unwrap();
    let recorded_arms = arms(&trace);
    // By hand: the HMI took four levels then `stop`; the acquisition four set points then `quit`; the log four values then
    // the close.
    let taken_arms = |key: &str| recorded_arms[key].iter().map(|(_, arm, _)| arm.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(taken_arms(r#""halt"@["pressed"]"#), ["level(x)", "level(x)", "level(x)", "level(x)", "stop"]);
    assert_eq!(taken_arms(r#""done"@["count"]"#), ["setpoint(x)", "setpoint(x)", "setpoint(x)", "setpoint(x)", "quit(q)"]);
    assert_eq!(taken_arms(r#""done"@["logged"]"#), ["ok", "ok", "ok", "ok", "queue.closed"]);

    // Replayed by the command line, from the folder above the project: its files are named from there, and are the same.
    let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .current_dir(&scratch.0)
        .args(["run", "--json", "--replay", "recorded.trace.jsonl", "project", "bench3"])
        .output()
        .unwrap();
    let replayed: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)));
    assert_eq!(replayed["mode"], "deterministic", "{replayed}");
    assert_eq!(outputs(&replayed), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
    // Each setting of the operator, at its time on the clock of the run that recorded it, rounded to the nanosecond, as a
    // setting of `set`; the ones of the program (`ui.set` of `taken`, the press that a read took) are not settings.
    let at_ms = |report: &Value| -> Vec<(Value, Value, f64)> {
        report["panel"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| (entry["element"].clone(), entry["value"].clone(), entry["at_ms"].as_f64().unwrap()))
            .collect()
    };
    let recorded_panel = at_ms(&recorded);
    assert_eq!(recorded_panel.len(), LEVELS.len() + 1);
    let replayed_panel = at_ms(&replayed);
    assert_eq!(replayed_panel.len(), recorded_panel.len(), "{replayed}");
    for ((element, value, at), (was_element, was_value, was_at)) in replayed_panel.iter().zip(&recorded_panel) {
        assert_eq!((element, value), (was_element, was_value));
        assert!((at - was_at).abs() < 1e-6, "{at} ms against {was_at} ms");
    }
    assert!(replayed["panel"].as_array().unwrap().iter().all(|entry| entry["by"] == "set" && entry["applied"] == true), "{replayed}");

    // Replayed by `run.start`, from the trace in the project: the same again.
    std::fs::copy(&kept, scratch.project().join("recorded.trace.jsonl")).unwrap();
    let again = ok(&mut session, "run.start", json!({ "function": "bench3", "replay": "recorded.trace.jsonl", "wait": "30 s" }));
    assert_eq!(outputs(&again), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
}
