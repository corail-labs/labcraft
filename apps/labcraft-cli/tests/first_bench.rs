//! `examples/first_bench.lcf`, the program of the bench of 0.5.0, on its simulation file `examples/first_bench.toml`:
//! points 1 and 3 of scenario 2 of `docs/acceptance-0.5.0.md`. The run copies `examples/` into a folder of its own, since
//! `file` writes real files under `--sim` too (io.md 5). Expected values are worked out by hand: `registers` from the reply
//! `00e6 0019` of the file (230 and 25), `identity` from its `idn`, `measured` from `VOLT 5` with no noise
//! (`libs/visa/simulation.md`), and the line from spec 5.4 (an array in brackets, `.4` gives four decimals) and the `\n`
//! that the program appends; none is the output of the program under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// A copy of `examples/` outside the repository, removed after the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-first-bench-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        copy(&examples, &path);
        Scratch(path)
    }

    fn run(&self, args: &[&str]) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&self.0).args(args).output().expect("the program starts");
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
    }

    /// Rewrites the simulation file of the copy.
    fn edit_sim(&self, change: impl FnOnce(String) -> String) {
        let path = self.0.join("first_bench.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, change(text)).unwrap();
    }

    /// The text of `results.txt`, `None` when the run did not write it.
    fn results(&self) -> Option<String> {
        std::fs::read_to_string(self.0.join("results.txt")).ok()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn output(report: &Value, name: &str) -> Value {
    report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == name).unwrap_or_else(|| panic!("{name}: {report}"))["value"].clone()
}

/// The report without `clock.real_ms`, the one field that two runs need not share (commands.md 7).
fn without_real_time(mut report: Value) -> Value {
    report["clock"].as_object_mut().unwrap().remove("real_ms");
    report
}

const SIM: [&str; 11] =
    ["run", "--json", "--no-trace", "--sim", "first_bench.toml", "--arg", "host=10.0.0.7", "--arg", "supply=ASRL3::INSTR", ".", "first_bench"];

/// Point 1: on the simulator, in the default deterministic mode, the values of the file, `err` none, one line appended to
/// `path`; a second run gives the same report and a second line.
#[test]
fn on_the_simulator_the_bench_gives_the_values_of_the_file() {
    let scratch = Scratch::new("sim");
    let report = scratch.run(&SIM);
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(output(&report, "registers"), json!([230, 25]), "{report}");
    assert_eq!(output(&report, "identity"), json!("SIM,PSU,0,1.0"), "{report}");
    assert_eq!(output(&report, "measured"), json!(5.0), "{report}");
    assert_eq!(output(&report, "err")["category"], Value::Null, "{report}");
    assert_eq!(scratch.results().as_deref(), Some("[230, 25] 5.0000\n"));
    let again = scratch.run(&SIM);
    assert_eq!(without_real_time(again), without_real_time(report));
    assert_eq!(scratch.results().as_deref(), Some("[230, 25] 5.0000\n[230, 25] 5.0000\n"));
}

/// What the supply of the simulation file received, in order; empty when it was never opened.
fn sent(report: &Value) -> Vec<Value> {
    let instruments = report["instruments"].as_array().unwrap();
    let supply = instruments.iter().filter(|instrument| instrument["resource"].as_str().unwrap().starts_with("ASRL"));
    supply.flat_map(|instrument| instrument["commands"].as_array().unwrap()).map(|command| command["sent"].clone()).collect()
}

/// A measurement that times out (`io.timeout`, spec 7) still switches the output off, and the error of the run stays
/// that of the measurement; no line is appended, since `file.append_text` takes the merged error.
#[test]
fn a_measurement_that_fails_still_switches_the_output_off() {
    let scratch = Scratch::new("timeout");
    scratch.edit_sim(|text| text + "\n[visa.instrument.faults]\ntimeout = [\"MEAS:VOLT?\"]\n");
    let report = scratch.run(&SIM);
    assert_eq!(sent(&report), ["SYST:REM", "*IDN?", "VOLT 5", "OUTP ON", "MEAS:VOLT?", "OUTP OFF"], "{report}");
    assert_eq!(output(&report, "err")["category"], json!("io.timeout"), "{report}");
    assert_eq!(scratch.results(), None);
}

/// A supply that does not open: nothing is sent to it, and the run ends with the error of the open, not with that of a
/// command on the session it did not give.
#[test]
fn a_supply_that_does_not_open_gives_the_error_of_the_open() {
    let scratch = Scratch::new("absent");
    scratch.edit_sim(|text| text.replace("ASRL3::INSTR", "ASRL4::INSTR"));
    let report = scratch.run(&SIM);
    assert_eq!(sent(&report), Vec::<Value>::new(), "{report}");
    assert_eq!(output(&report, "err")["category"], json!("visa.resource_not_found"), "{report}");
    assert_eq!(scratch.results(), None);
}

/// Point 3: without `--sim`, in deterministic mode, the first open of a real endpoint gives `io.needs_real_time`, code 0;
/// nothing reaches the server, and no line is appended.
#[test]
fn without_sim_a_real_endpoint_needs_real_time_and_nothing_is_sent() {
    let scratch = Scratch::new("real");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = format!("port={}", listener.local_addr().unwrap().port());
    let args = ["run", "--json", "--no-trace", "--arg", "host=127.0.0.1", "--arg", &port, "--arg", "supply=ASRL3::INSTR", ".", "first_bench"];
    let report = scratch.run(&args);
    let err = output(&report, "err");
    assert_eq!((err["category"].as_str(), err["code"].as_i64()), (Some("io.needs_real_time"), Some(0)), "{report}");
    assert!(err["message"].as_str().unwrap().contains("--real-time"), "{report}");
    assert!(matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock), "the server saw no connection");
    assert_eq!(scratch.results(), None);
}
