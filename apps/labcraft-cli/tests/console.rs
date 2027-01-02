//! `console.write_line` through the programs (`libs/console/README.md`, `docs/io.md` section 5): the report of the run, stderr of
//! `labcraft-cli run`, and `labcraft-cli mcp`. Expected values are worked out by hand from those documents and from
//! `docs/commands.md` section 7 (the field `console`) and `docs/cli.md` 6.1; none is the output of the program under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

/// A folder of its own for a test, outside the repository.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-console-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let scratch = Scratch(path.canonicalize().unwrap());
        for (file, text) in PROGRAMS {
            std::fs::write(scratch.0.join(file), text).unwrap();
        }
        let digits = "0123456789".repeat(10);
        let long = format!(
            "labcraft 1

use console

/// Writes a line of 100 digits.
fn long() -> () {{
    #w: console.write_line(\"{digits}\")
}}
"
        );
        std::fs::write(scratch.0.join("long.lcf"), long).unwrap();
        scratch
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const PROGRAMS: [(&str, &str); 8] = [
    // "a" at 0, then "b" once 5 ms of the simulated clock have passed: the order is that of the wires (`after:`).
    (
        "ab.lcf",
        "labcraft 1\n\nuse console\nuse time\n\n/// Writes two lines.\nfn ab() -> (err: error) {\n    #a: console.write_line(\"a\")\n    e1 = time.wait(5 ms, after: #a)\n    #b: console.write_line(\"b\", after: e1)\n    err = e1\n}\n",
    ),
    ("silent.lcf", "labcraft 1\n\nuse core\n\n/// Writes nothing.\nfn silent() -> (y: f64) {\n    y = core.add(1.0, 2.0)\n}\n"),
    (
        "two_lines.lcf",
        "labcraft 1\n\nuse console\n\n/// One text with a line feed.\nfn two_lines() -> () {\n    #w: console.write_line(\"x\\ny\")\n}\n",
    ),
    (
        "failing.lcf",
        "labcraft 1\n\nuse console\nuse net\n\n/// Writes after an error on a wire.\nfn failing() -> (err: error) {\n    c, e1 = net.connect(\"127.0.0.1\", 0)\n    #w: console.write_line(\"after the error\", after: e1)\n    err = e1\n}\n",
    ),
    (
        "many.lcf",
        "labcraft 1\n\nuse console\nuse core\n\n/// Writes 10,001 lines.\nfn many() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        #w: console.write_line(\"x\")\n        done = core.ge(m, 10001.0)\n        next i = m\n        until done\n    }\n}\n",
    ),
    // Ordered by the error wire alone.
    (
        "steps.lcf",
        "labcraft 1\n\nuse console\n\n/// Writes two steps.\nfn steps() -> (err: error) {\n    e1 = console.write_line(\"step 1\")\n    err = console.write_line(\"step 2\", err: e1)\n}\n",
    ),
    (
        "late.lcf",
        "labcraft 1\n\nuse console\nuse errors\n\n/// Writes two steps after an error.\nfn late() -> (err: error) {\n    e1 = errors.make(io.timeout, code: 3, message: \"late\")\n    e2 = console.write_line(\"step 1\", err: e1)\n    err = console.write_line(\"step 2\", err: e2)\n}\n",
    ),
    (
        "talk.lcf",
        "labcraft 1\n\nuse console\nuse time\n\n/// Writes, then waits a minute.\nfn talk() -> (err: error) {\n    #hello: console.write_line(\"hello\")\n    err = time.wait(60 s, after: #hello)\n}\n",
    ),
];

fn cli(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(folder).args(args).output().expect("the program starts")
}

fn report_of(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
}

/// The `(t_ms, text)` of each line of the field `console`.
fn lines(report: &Value) -> Vec<(f64, String)> {
    report["console"]["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("{report}"))
        .iter()
        .map(|line| (line["t_ms"].as_f64().unwrap(), line["text"].as_str().unwrap().to_owned()))
        .collect()
}

/// Issue 236, first check. By hand: `a` is written when the program starts, at 0 ms of the clock of the run; `b` after a wait
/// of 5 ms on the simulated clock, so at 5 ms.
#[test]
fn the_report_keeps_the_lines_in_order_with_their_times_and_a_program_that_writes_none_has_no_field() {
    let scratch = Scratch::new("report");
    let report = report_of(&cli(&scratch.0, &["run", "--json", "--no-trace", ".", "ab"]));
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(lines(&report), [(0.0, "a".to_owned()), (5.0, "b".to_owned())]);
    assert_eq!(report["console"]["truncated"], false);
    assert!(report["console"].get("more").is_none(), "nothing counted: {report}");
    let silent = report_of(&cli(&scratch.0, &["run", "--json", "--no-trace", ".", "silent"]));
    assert_eq!(silent["status"], "ok", "{silent}");
    assert!(silent.get("console").is_none(), "absent when the run wrote none: {silent}");
}

/// Issue 1513: two calls joined by the error wire give their lines in the order of the wire, in both modes; with an error on it
/// both lines are still written (`always`, spec 7.2), and the error that comes out is the one that went in.
#[test]
fn the_error_wire_orders_the_lines_and_goes_through_them() {
    let scratch = Scratch::new("steps");
    for mode in [&[][..], &["--real-time"][..]] {
        let run = |function: &str| report_of(&cli(&scratch.0, &[&["run", "--json", "--no-trace"], mode, &[".", function]].concat()));
        let texts = |report: &Value| lines(report).into_iter().map(|(_, text)| text).collect::<Vec<_>>();
        let steps = run("steps");
        assert_eq!(steps["status"], "ok", "{mode:?}: {steps}");
        assert_eq!(texts(&steps), ["step 1", "step 2"], "{mode:?}");
        let late = run("late");
        assert_eq!(late["status"], "error", "{mode:?}: {late}");
        assert_eq!(texts(&late), ["step 1", "step 2"], "{mode:?}");
        let err = &late["outputs"][0]["value"];
        assert_eq!((&err["category"], &err["code"], &err["message"]), (&"io.timeout".into(), &3.into(), &"late".into()), "{mode:?}: {late}");
    }
}

/// Spec 7.5, on the library shipped: the calls of `PROGRAMS` that stand alone are given no `err`, so none warns (`LC4101`).
#[test]
fn a_call_alone_of_the_shipped_library_gives_no_warning() {
    let scratch = Scratch::new("alone");
    let output = cli(&scratch.0, &["check", "--deny-warnings", "."]);
    assert_eq!(output.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

/// cli.md 6.1: the lines go to stderr as they come, stdout carries only the report, with `--json` too.
#[test]
fn run_writes_the_lines_to_stderr_and_only_the_report_to_stdout() {
    let scratch = Scratch::new("stderr");
    for json in [true, false] {
        let args: Vec<&str> = ["run", "--no-trace"].into_iter().chain(json.then_some("--json")).chain([".", "ab"]).collect();
        let output = cli(&scratch.0, &args);
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "a\nb\n", "{args:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        if json {
            // The whole of stdout is one report: no line of the program is in it, outside its field `console`.
            assert_eq!(report_of(&output)["status"], "ok");
        } else {
            assert!(stdout.starts_with("ab: ok") || stdout.contains("ok"), "{stdout}");
        }
    }
    // A program that writes nothing leaves stderr empty.
    let silent = cli(&scratch.0, &["run", "--json", "--no-trace", ".", "silent"]);
    assert_eq!(String::from_utf8_lossy(&silent.stderr), "");
}

/// io.md 5: a line comes as the run goes, not when it ends. The program writes `hello`, then waits a minute in real time: its
/// line is on stderr while the process still runs.
#[test]
fn a_line_is_on_stderr_while_the_run_goes_on() {
    let scratch = Scratch::new("as-they-come");
    let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .current_dir(&scratch.0)
        .args(["run", "--json", "--no-trace", "--real-time", ".", "talk"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, line) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = BufReader::new(stderr).read_line(&mut text);
        let _ = send.send(text);
    });
    let first = line.recv_timeout(Duration::from_secs(30));
    let running = child.try_wait().unwrap().is_none();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(first.as_deref(), Ok("hello\n"));
    assert!(running, "the run was still going when the line came");
}

/// io.md 5, "a host that cannot take a line drops it": a stderr that nobody reads never holds the run back. The program writes
/// lines of 100 digits without end, in real time; its `--timeout` of one second still stops it (`aborted` by `timeout`, cli.md
/// 6.1), well within the 30 s the test waits, while stderr stays open and unread.
#[test]
fn a_stderr_nobody_reads_does_not_hold_the_run_back() {
    let scratch = Scratch::new("unread");
    let digits = "0123456789".repeat(10);
    let endless = format!(
        "labcraft 1\n\nuse console\nuse core\n\n/// Writes without end.\nfn endless() -> (n: f64) {{\n    n = loop carry i = 0.0 {{\n        m = core.add(i, 1.0)\n        #w: console.write_line(\"{digits}\")\n        done = core.lt(m, 0.0)\n        next i = m\n        until done\n    }}\n}}\n"
    );
    std::fs::write(scratch.0.join("endless.lcf"), endless).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .current_dir(&scratch.0)
        .args(["run", "--json", "--no-trace", "--real-time", "--timeout", "1 s", ".", "endless"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Held open, never read.
    let _stderr = child.stderr.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (send, report) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut text);
        let _ = send.send(text);
    });
    let report = report.recv_timeout(Duration::from_secs(30));
    let _ = child.kill();
    let _ = child.wait();
    assert!(report.is_ok(), "the run did not end within 30 s");
    let report: Value = serde_json::from_slice(&report.unwrap()).unwrap();
    assert_eq!((&report["status"], &report["abort"]["by"]), (&json!("aborted"), &json!("timeout")), "{report}");
}

/// Issue 236, third check, and io.md 5: a `\n` in a text starts another line where it is shown (stderr), and the report keeps
/// the text as given, one entry.
#[test]
fn a_line_feed_in_a_text_is_two_lines_on_stderr_and_one_entry_in_the_report() {
    let scratch = Scratch::new("lf");
    let output = cli(&scratch.0, &["run", "--json", "--no-trace", ".", "two_lines"]);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "x\ny\n");
    assert_eq!(lines(&report_of(&output)), [(0.0, "x\ny".to_owned())]);
}

/// Issue 236, fourth check: it works in both modes, under a simulation file, and after an error on a wire. The error is that of
/// a port 0 (`io.invalid_argument`, io.md 9); the line after it is still written. The program of the human is in both modes; no
/// consent is asked, `--allow-hardware` is no option of `run`.
#[test]
fn it_works_in_both_modes_under_a_simulation_file_and_after_an_error() {
    let scratch = Scratch::new("modes");
    let sim = "<labcraft>/visa/sim/dmm-230V.toml";
    let runs: [&[&str]; 4] = [&[], &["--real-time"], &["--sim", sim], &["--sim", sim, "--real-time"]];
    for extra in runs {
        let args: Vec<&str> = ["run", "--json", "--no-trace"].into_iter().chain(extra.iter().copied()).chain([".", "failing"]).collect();
        let output = cli(&scratch.0, &args);
        let report = report_of(&output);
        assert_eq!(report["status"], "error", "{args:?}: {report}");
        assert_eq!(report["error"]["category"], "io.invalid_argument", "{args:?}");
        assert_eq!(lines(&report).into_iter().map(|(_, text)| text).collect::<Vec<_>>(), ["after the error"], "{args:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "after the error\n", "{args:?}");
    }
}

/// Issue 236, fifth check, commands.md 7. By hand: 10,001 lines were written, so 10,000 are kept, the one past them counted in
/// `more`, and `truncated` is true.
#[test]
fn a_run_that_writes_10001_lines_keeps_10000_and_counts_one() {
    let scratch = Scratch::new("bound");
    let output = cli(&scratch.0, &["run", "--json", "--no-trace", "--max-iterations", "none", ".", "many"]);
    let report = report_of(&output);
    assert_eq!(report["status"], "ok", "{}", &report.to_string()[..300.min(report.to_string().len())]);
    assert_eq!(report["console"]["lines"].as_array().unwrap().len(), 10_000);
    assert_eq!((report["console"]["truncated"].clone(), report["console"]["more"].clone()), (json!(true), json!(1)));
    // Every line was shown on stderr, whatever the report keeps: 10,001 lines of `x`.
    assert_eq!(output.stderr.len(), 10_001 * 2);
    assert_eq!(report["truncated"], true, "the report says it left something out");
}

/// commands.md 5: a text is cut as a string is, to its first 1,000 code points with its whole length (`$len`, `$head`). By
/// hand: the text of `long.lcf` is 100 digits, which no cut touches.
#[test]
fn a_text_within_the_bound_of_a_string_is_kept_whole() {
    let scratch = Scratch::new("long");
    let report = report_of(&cli(&scratch.0, &["run", "--json", "--no-trace", ".", "long"]));
    let text = lines(&report)[0].1.clone();
    assert_eq!(text.chars().count(), 100);
    assert_eq!(text, "0123456789".repeat(10));
}

/// A client of the server: its stdout is read line by line on a thread, each line a message of the protocol.
struct Client {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
    next: i64,
}

impl Client {
    fn start(folder: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
            .env("LABCRAFT_ATTACH_DIR", "")
            .current_dir(folder)
            .args(["mcp", "--project", "."])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { return };
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        let mut client = Client { child, stdin, lines, next: 0 };
        client.request("initialize", json!({ "protocolVersion": "2025-11-25" }));
        client
    }

    /// Sends a request and gives its answer; every line of stdout is a message of the protocol, and none is a line of the program.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        stdin.flush().unwrap();
        loop {
            let line = self.lines.recv_timeout(Duration::from_secs(60)).expect("an answer within a minute");
            let message: Value = serde_json::from_str(&line).unwrap_or_else(|error| panic!("{error}: stdout holds only MCP messages: {line}"));
            assert_eq!(message["jsonrpc"], "2.0", "{line}");
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let answer = self.request("tools/call", json!({ "name": tool, "arguments": arguments }));
        assert_eq!(answer["result"]["isError"], false, "{tool}: {answer}");
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn end(mut self) -> (std::process::ExitStatus, Vec<u8>) {
        self.stdin = None;
        let status = self.child.wait().unwrap();
        let mut stderr = Vec::new();
        if let Some(mut pipe) = self.child.stderr.take() {
            let _ = std::io::Read::read_to_end(&mut pipe, &mut stderr);
        }
        (status, stderr)
    }
}

/// Issue 236, second check: `labcraft-cli mcp` writes nothing of the program on stdout outside the protocol messages (the
/// client fails on any line that is no message), and nothing on stderr; the report keeps the lines, and `run_status` of a run
/// going lists those written so far. The program writes `hello`, then waits a minute in real time.
#[test]
fn mcp_gives_the_lines_in_the_report_and_in_run_status_and_nothing_else() {
    let scratch = Scratch::new("mcp");
    let mut client = Client::start(&scratch.0);
    let done = client.call("run_start", json!({ "function": "ab" }));
    assert_eq!(lines(&done), [(0.0, "a".to_owned()), (5.0, "b".to_owned())]);

    let going = client.call("run_start", json!({ "function": "talk", "mode": "real_time", "wait": "0 s" }));
    assert_eq!(going["status"], "running", "{going}");
    // The line is written as the run starts: asked until it shows, within a minute.
    let mut status = Value::Null;
    for _ in 0..600 {
        status = client.call("run_status", json!({ "run": going["run"] }));
        if status.get("console").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(status["status"], "running", "{status}");
    let kept = lines(&status);
    assert_eq!(kept.len(), 1, "{status}");
    assert_eq!(kept[0].1, "hello");
    assert_eq!(status["console"]["truncated"], false);
    let (ended, stderr) = client.end();
    assert!(ended.success(), "{ended:?}");
    assert_eq!(String::from_utf8_lossy(&stderr), "", "the lines are in the report, not on stderr");
}

/// Issue 236, fourth check, for the agent: with no consent given (a run of an agent reaches nothing real), in both modes, a line is
/// written.
#[test]
fn a_run_of_an_agent_writes_without_consent_in_both_modes() {
    let scratch = Scratch::new("agent");
    let mut client = Client::start(&scratch.0);
    for mode in ["deterministic", "real_time"] {
        let report = client.call("run_start", json!({ "function": "two_lines", "mode": mode }));
        assert_eq!(report["status"], "ok", "{mode}: {report}");
        let texts: Vec<String> = lines(&report).into_iter().map(|(_, text)| text).collect();
        assert_eq!(texts, ["x\ny"], "{mode}");
    }
    assert!(client.end().0.success());
}
