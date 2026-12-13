//! Scenario 8 of `docs/acceptance-0.7.0.md`, a run replays (`docs/architecture.md`, 14.5), on `examples/soak_bench/`: the
//! run of scenario 1 with its trace, replayed on the simulated clock by `labcraft-cli run --replay`; and a run in real
//! time, driven by `run.set_element` as the window drives it, replayed by `labcraft-cli run --replay` and by `replay` of
//! `run.start` (`docs/cli.md` 6.4, `docs/commands.md` 9.10). Each replay gives the same outputs, the same arms of each
//! structure, the same commands to the supply and the same file. Expected values are worked out by hand from those
//! documents, `libs/visa/simulation.md` and the program; the values of scenario 1 themselves are in the case
//! `soak-bench-stop-ends-the-three-loops` of the corpus of runs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use labcraft_engine::{Config, Session};
use serde_json::{Value, json};

/// The voltages the operator sets in real time, in order, after the 5 V the run starts with.
const VOLTAGES: [&str; 3] = ["6 V", "7.5 V", "4.25 V"];

/// The `period` of `soak_bench` by default, in milliseconds: on the simulated clock, iteration `k` starts at `k` times it.
const PERIOD_MS: f64 = 200.0;

/// A folder of its own, outside the repository: `soak_bench/` holds a copy of the example.
struct Scratch(PathBuf);

impl Scratch {
    /// The example with `supply.toml`, as `edited` gives it.
    fn new(name: &str, edited: impl Fn(&str) -> String) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-replay-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("soak_bench")).unwrap();
        let scratch = Scratch(path.canonicalize().unwrap());
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/soak_bench");
        std::fs::copy(example.join("soak_bench.lcf"), scratch.project().join("soak_bench.lcf")).unwrap();
        let supply = std::fs::read_to_string(example.join("supply.toml")).unwrap();
        std::fs::write(scratch.project().join("supply.toml"), edited(&supply)).unwrap();
        scratch
    }

    fn project(&self) -> PathBuf {
        self.0.join("soak_bench")
    }

    /// The log the run wrote, taken away for the next run.
    fn take_log(&self) -> String {
        let path = self.project().join("soak_bench.log");
        let log = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        log
    }

    /// The trace of the last run of `soak_bench` in the project.
    fn trace(&self) -> String {
        std::fs::read_to_string(self.project().join(".labcraft/runs/soak_bench.trace.jsonl")).unwrap()
    }

    /// The trace of the last run, kept as `recorded.trace.jsonl` in the project, for the replays.
    fn keep_trace(&self) -> String {
        let trace = self.trace();
        std::fs::write(self.project().join("recorded.trace.jsonl"), &trace).unwrap();
        trace
    }

    /// The report of `labcraft-cli run --replay` of the kept trace, from the folder above the project: its files are named
    /// from there, and are the same.
    fn replayed_by_the_command_line(&self) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
            .current_dir(&self.0)
            .args(["run", "--json", "--sim", "soak_bench/supply.toml", "--replay", "soak_bench/recorded.trace.jsonl", "soak_bench", "soak_bench"])
            .output()
            .unwrap();
        let report: Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)));
        assert_eq!(report["mode"], "deterministic", "{report}");
        report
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

/// How many measures `trend` holds on the panel of the run going: one per iteration of the acquisition, which sets it at
/// the start of its `time.wait`.
fn points(session: &mut Session) -> u64 {
    let panel = ok(session, "run.panel", json!({}));
    let trend = panel["elements"].as_array().unwrap().iter().find(|element| element["element"] == "trend");
    trend.and_then(|trend| trend["kept"].as_u64()).unwrap_or(0)
}

/// Waits until the acquisition has shown `count` measures, then returns at once: the next setting comes in the middle of
/// its `time.wait`, far from the read of the next iteration, so that the replay gives it to the same iteration.
fn wait_for_points(session: &mut Session, count: u64) {
    #[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
    let started = Instant::now();
    while points(session) < count {
        assert!(started.elapsed() < Duration::from_secs(30), "the acquisition never showed {count} measures");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The arms each structure took, in order, by its node and its loops (commands.md 8, `arm`): what the structure did,
/// whatever the order of the events of two loops in the file.
fn arms(trace: &str) -> BTreeMap<String, Vec<String>> {
    let mut arms: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for event in trace.lines().skip(1).map(|line| serde_json::from_str::<Value>(line).unwrap()) {
        if event["event"] == "arm" {
            let key = format!("{}@{}", event["node"], event["loops"]);
            arms.entry(key).or_default().push(event["arm"].as_str().unwrap().to_owned());
        }
    }
    arms
}

/// The commands the supply received, without their times, which differ between the real clock and the simulated one.
fn commands(report: &Value) -> Vec<(Value, Value)> {
    let commands = report["instruments"][0]["commands"].as_array().unwrap();
    commands.iter().map(|command| (command["sent"].clone(), command["answer"].clone())).collect()
}

/// The outputs of a report that ended `ok`.
fn outputs(report: &Value) -> Value {
    assert_eq!(report["status"], "ok", "{report}");
    report["outputs"].clone()
}

/// Whether each setting of a run in real time comes in the iteration of the acquisition that it would come in on the
/// simulated clock, where iteration `k` reads its set point and measures at `k` periods: on the real clock, the iteration
/// is the last whose `MEAS:CURR?` came before the setting.
fn aligned(report: &Value) -> bool {
    let measures: Vec<f64> = report["instruments"][0]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|command| command["sent"] == "MEAS:CURR?")
        .filter_map(|command| command["t_ms"].as_f64())
        .collect();
    report["panel"].as_array().unwrap().iter().filter_map(|entry| entry["at_ms"].as_f64()).all(|at| {
        let real = measures.iter().filter(|measured| **measured <= at).count();
        let simulated = (at / PERIOD_MS).floor() + 1.0;
        real as f64 == simulated
    })
}

/// The value of the output `name` of a report.
fn output(report: &Value, name: &str) -> Value {
    let found = report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == name);
    found.unwrap_or_else(|| panic!("no output {name}: {report}"))["value"].clone()
}

/// What a run of `soak_bench` must hold whatever its settings: one line of the log per measure, each the answer of the
/// supply to its `MEAS:CURR?`, as many as `count` and `logged`; the output switched off last; no queue left open.
fn holds_each_measure(report: &Value, log: &str) {
    let answers: Vec<Value> = commands(report).into_iter().filter(|(sent, _)| sent == "MEAS:CURR?").map(|(_, answer)| answer).collect();
    assert_eq!(log.lines().map(Value::from).collect::<Vec<_>>(), answers);
    assert_eq!(output(report, "count"), json!(answers.len()), "{report}");
    assert_eq!(output(report, "logged"), json!(answers.len()), "{report}");
    assert_eq!(commands(report).last().map(|(sent, _)| sent.clone()), Some(json!("OUTP OFF")), "{report}");
    assert_eq!(report["queues"], json!({ "made": 1, "open": [] }), "{report}");
}

/// The run of scenario 1, recorded on the simulated clock, replays by the command line and by `run.start` to the same
/// outputs, file, arms and commands; its one setting, `stop` at 12.1 s, becomes a setting of the replay at the same time.
#[test]
fn the_run_of_scenario_1_replays() {
    let scratch = Scratch::new("scenario-1", str::to_owned);
    let ran = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .current_dir(&scratch.0)
        .args(["run", "--json", "--sim", "soak_bench/supply.toml", "--set", "stop=true@12.1s", "soak_bench", "soak_bench"])
        .output()
        .unwrap();
    let recorded: Value = serde_json::from_slice(&ran.stdout).unwrap();
    let log = scratch.take_log();
    holds_each_measure(&recorded, &log);
    let recorded_arms = arms(&scratch.keep_trace());
    // By hand: the HMI took `stop` alone; the log every measure, then the close.
    assert_eq!(recorded_arms[r#""halt"@["eh"]"#], ["stop"]);
    let logged = recorded_arms[r#""done"@["logged"]"#].clone();
    assert_eq!(logged.last().map(String::as_str), Some("queue.closed"));
    assert_eq!(json!(logged.len() - 1), output(&recorded, "logged"));

    let replayed = scratch.replayed_by_the_command_line();
    assert_eq!(outputs(&replayed), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
    assert_eq!(commands(&replayed), commands(&recorded));
    assert_eq!(replayed["panel"], json!([{ "element": "stop", "value": true, "at_ms": 12100.0, "by": "set", "applied": true }]));

    // Replayed by `run.start`, from the trace in the project: the same again.
    let mut session = session(&scratch.project());
    let again =
        ok(&mut session, "run.start", json!({ "function": "soak_bench", "sim": "supply.toml", "replay": "recorded.trace.jsonl", "wait": "30 s" }));
    assert_eq!(outputs(&again), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
    assert_eq!(commands(&again), commands(&recorded));
    assert_eq!(again["panel"], replayed["panel"]);
}

/// A run in real time: the operator sets three voltages, each once the acquisition has measured twice since the one
/// before, then presses Stop. Its supply is that of the example without its warm-up, whose current would depend on when
/// it is read, which the real clock moves by a few milliseconds from the simulated one; its noise depends only on how
/// many times it is read (simulation.md 3), so each replay reads the same values.
#[test]
fn a_run_in_real_time_replays_on_the_simulated_clock() {
    let scratch = Scratch::new("real-time", |supply| {
        let flat = supply.replace("initial = 0.40\n", "").replace("settle_ms = 60000\n", "");
        assert!(!flat.contains("settle_ms"), "the warm-up of supply.toml is gone: {flat}");
        flat
    });
    let mut session = session(&scratch.project());

    // A machine slower than the period could put a setting in another iteration on the real clock than on the simulated
    // one, which the replay would then follow: such a run is recorded again, three times at most, as the corpus gives a
    // run in real time three tries for what depends on the speed of the machine.
    let mut tries = 0;
    let recorded = loop {
        tries += 1;
        let running = ok(
            &mut session,
            "run.start",
            json!({ "function": "soak_bench", "sim": "supply.toml", "mode": "real_time", "wait": "0 s", "trace": "file" }),
        );
        assert_eq!(running["status"], "running", "{running}");
        let mut shown = 2;
        for voltage in VOLTAGES {
            wait_for_points(&mut session, shown);
            let entry = ok(&mut session, "run.set_element", json!({ "element": "voltage", "value": voltage }));
            assert_eq!(entry["applied"], true, "{entry}");
            shown += 2;
        }
        wait_for_points(&mut session, shown);
        ok(&mut session, "run.set_element", json!({ "element": "stop", "value": true }));
        let recorded = ok(&mut session, "run.wait", json!({ "wait": "30 s" }));
        if aligned(&recorded) || tries == 3 {
            break recorded;
        }
        scratch.take_log();
    };
    assert!(aligned(&recorded), "each setting in the same iteration on both clocks, in {tries} tries: {recorded}");
    let log = scratch.take_log();
    holds_each_measure(&recorded, &log);
    let recorded_arms = arms(&scratch.keep_trace());
    // By hand: the HMI took the three voltages, then `stop`; the acquisition wrote each set point from the next iteration
    // on, so the voltages the supply received, each once in a row, are the first and the three set, in order.
    assert_eq!(recorded_arms[r#""halt"@["eh"]"#], ["voltage(v)", "voltage(v)", "voltage(v)", "stop"]);
    let mut written: Vec<Value> =
        commands(&recorded).into_iter().map(|(sent, _)| sent).filter(|sent| sent.as_str().is_some_and(|sent| sent.starts_with("VOLT"))).collect();
    written.dedup();
    assert_eq!(written, ["VOLT 5.000", "VOLT 6.000", "VOLT 7.500", "VOLT 4.250"]);

    // Replayed by the command line: the same outputs, file, arms and commands; each setting of the operator at its time
    // on the clock of the run that recorded it, rounded to the nanosecond, as a setting of `set`.
    let replayed = scratch.replayed_by_the_command_line();
    assert_eq!(outputs(&replayed), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
    assert_eq!(commands(&replayed), commands(&recorded));
    let at_ms = |report: &Value| -> Vec<(Value, Value, f64)> {
        report["panel"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| (entry["element"].clone(), entry["value"].clone(), entry["at_ms"].as_f64().unwrap()))
            .collect()
    };
    let recorded_panel = at_ms(&recorded);
    assert_eq!(recorded_panel.len(), VOLTAGES.len() + 1);
    let replayed_panel = at_ms(&replayed);
    assert_eq!(replayed_panel.len(), recorded_panel.len(), "{replayed}");
    for ((element, value, at), (was_element, was_value, was_at)) in replayed_panel.iter().zip(&recorded_panel) {
        assert_eq!((element, value), (was_element, was_value));
        assert!((at - was_at).abs() < 1e-6, "{at} ms against {was_at} ms");
    }
    assert!(replayed["panel"].as_array().unwrap().iter().all(|entry| entry["by"] == "set" && entry["applied"] == true), "{replayed}");

    // Replayed by `run.start`, from the trace in the project: the same again.
    let again =
        ok(&mut session, "run.start", json!({ "function": "soak_bench", "sim": "supply.toml", "replay": "recorded.trace.jsonl", "wait": "30 s" }));
    assert_eq!(outputs(&again), outputs(&recorded));
    assert_eq!(scratch.take_log(), log);
    assert_eq!(arms(&scratch.trace()), recorded_arms);
    assert_eq!(commands(&again), commands(&recorded));
}
