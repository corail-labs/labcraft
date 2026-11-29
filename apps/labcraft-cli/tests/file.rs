//! `file` through the programs (`libs/file/README.md`, `docs/io.md` sections 4 and 5): a run of the human with
//! `labcraft-cli run`, and a run of an agent on a headless `labcraft-cli mcp`, with and without `--allow-path`. Expected values
//! are worked out by hand from those documents, from the issue's "How to check" and from `docs/commands.md` section 7 (the
//! report) and `docs/cli.md` 6.2 (`--max-memory`); none is the output of the program under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

/// A folder of its own for a test, outside the repository: `project/` holds the programs, `outside/` is beside it.
struct Scratch(PathBuf);

const PUT: &str = "labcraft 1\n\nuse file\n\n/// Writes `text` to `path`.\nfn put(path: string, text: string) -> (err: error) {\n    err = file.write_text(path, text)\n}\n";
const GET: &str =
    "labcraft 1\n\nuse file\n\n/// Reads `path`.\nfn get(path: string) -> (text: string, err: error) {\n    text, err = file.read_text(path)\n}\n";

/// Two loops that the program does not order, each appending the line it is given, 40 times.
const TWO: &str = "labcraft 1\n\nuse core\nuse file\n\n/// Two loops that append 40 lines each to `log.txt`.\nfn two(a: string, b: string) -> (n: f64, m: f64) {\n    n = loop carry i = 0.0 {\n        #ea: file.append_text(\"log.txt\", a)\n        k = core.add(i, 1.0)\n        done = core.ge(k, 40.0)\n        next i = k\n        until done\n    }\n    m = loop carry j = 0.0 {\n        #eb: file.append_text(\"log.txt\", b)\n        l = core.add(j, 1.0)\n        stop = core.ge(l, 40.0)\n        next j = l\n        until stop\n    }\n}\n";

/// Two loops that write the file whole, each with the text it is given, and one that reads it and appends what it read to
/// `seen.txt`, 30 times each, none ordered with another.
const SWAP: &str = "labcraft 1\n\nuse core\nuse file\n\n/// Writes `data.txt` from two loops and reads it from a third.\nfn swap(a: string, b: string) -> (n: f64, m: f64, r: f64) {\n    n = loop carry i = 0.0 {\n        #wa: file.write_text(\"data.txt\", a)\n        k = core.add(i, 1.0)\n        done = core.ge(k, 30.0)\n        next i = k\n        until done\n    }\n    m = loop carry j = 0.0 {\n        #wb: file.write_text(\"data.txt\", b)\n        l = core.add(j, 1.0)\n        stop = core.ge(l, 30.0)\n        next j = l\n        until stop\n    }\n    r = loop carry h = 0.0 {\n        t, e = file.read_text(\"data.txt\")\n        #s: file.append_text(\"seen.txt\", t, err: e)\n        g = core.add(h, 1.0)\n        over = core.ge(g, 30.0)\n        next h = g\n        until over\n    }\n}\n";

/// A line of `size` bytes of one letter, its `\n` included: beyond 64 KiB, more than any system writes at once with
/// `O_APPEND`, so that only the keys of the run keep two of them apart.
fn line(letter: char, size: usize) -> String {
    let mut line = letter.to_string().repeat(size - 1);
    line.push('\n');
    line
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-file-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("project/.git/hooks")).unwrap();
        std::fs::create_dir_all(path.join("project/out")).unwrap();
        std::fs::create_dir_all(path.join("outside")).unwrap();
        let scratch = Scratch(path.canonicalize().unwrap());
        for (file, text) in [("put.lcf", PUT), ("get.lcf", GET), ("two.lcf", TWO), ("swap.lcf", SWAP)] {
            std::fs::write(scratch.project().join(file), text).unwrap();
        }
        std::fs::write(scratch.0.join("outside/x.txt"), "outside").unwrap();
        scratch
    }

    fn project(&self) -> PathBuf {
        self.0.join("project")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(folder).args(args).output().expect("the program starts")
}

fn report_of(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
}

/// The value of the output `name` of a report.
fn output(report: &Value, name: &str) -> Value {
    report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == name).map(|output| output["value"].clone()).unwrap()
}

/// The category of the error on `err`, `None` when there is none.
fn category(report: &Value) -> Option<String> {
    output(report, "err")["category"].as_str().map(str::to_owned)
}

/// "How to check": two branches appending lines, in real time, where the two loops run together; no line is cut or mixed
/// (io.md 5: each call is atomic on its file within a run). Lines of 96 KiB are more than the system writes at once, so the
/// keys of the calls are what keeps them whole.
#[test]
fn two_branches_appending_long_lines_cut_or_mix_none() {
    let scratch = Scratch::new("branches");
    let (a, b) = (line('a', 96 * 1024), line('b', 96 * 1024));
    std::fs::write(scratch.project().join("args.json"), json!({ "a": a, "b": b }).to_string()).unwrap();
    let report = report_of(&cli(&scratch.project(), &["run", "--json", "--no-trace", "--real-time", "--args", "args.json", ".", "two"]));
    assert_eq!(report["status"], "ok", "{report}");
    let log = std::fs::read_to_string(scratch.project().join("log.txt")).unwrap();
    let lines: Vec<&str> = log.split_inclusive('\n').collect();
    assert_eq!(lines.len(), 80);
    assert!(lines.iter().all(|line| *line == a || *line == b), "a line cut or mixed");
    assert_eq!(lines.iter().filter(|line| **line == a).count(), 40);
}

/// io.md 5, in real time: a write replaces the file at once, so that a reader never sees half of it. Two loops write the
/// file whole, one with 96 KiB of `o`, the other with 96 KiB of `n`, while a third reads it 30 times: each read is one of
/// the two, whole.
#[test]
fn a_read_in_real_time_sees_the_old_file_or_the_new_one_whole() {
    let scratch = Scratch::new("swap");
    let (a, b) = (line('o', 96 * 1024), line('n', 96 * 1024));
    std::fs::write(scratch.project().join("data.txt"), &a).unwrap();
    std::fs::write(scratch.project().join("args.json"), json!({ "a": a, "b": b }).to_string()).unwrap();
    let report = report_of(&cli(&scratch.project(), &["run", "--json", "--no-trace", "--real-time", "--args", "args.json", ".", "swap"]));
    assert_eq!(report["status"], "ok", "{report}");
    let seen = std::fs::read_to_string(scratch.project().join("seen.txt")).unwrap();
    let reads: Vec<&str> = seen.split_inclusive('\n').collect();
    assert_eq!(reads.len(), 30);
    assert!(reads.iter().all(|read| *read == a || *read == b), "a read saw half a file");
}

/// "How to check", a run of the human: everything works, outside the project and under a hidden name (io.md 4: every file).
#[test]
fn a_run_of_the_human_reaches_every_file() {
    let scratch = Scratch::new("human");
    let run = |args: &[&str]| report_of(&cli(&scratch.project(), &[&["run", "--json", "--no-trace"][..], args].concat()));
    let report = run(&["--arg", "path=../outside/x.txt", ".", "get"]);
    assert_eq!((category(&report), output(&report, "text")), (None, json!("outside")), "{report}");
    let report = run(&["--arg", "path=.git/hooks/pre-commit", "--arg", "text=hook", ".", "put"]);
    assert_eq!(category(&report), None, "{report}");
    assert_eq!(std::fs::read_to_string(scratch.project().join(".git/hooks/pre-commit")).unwrap(), "hook");
    // In both modes, and under a simulation file, files are real (io.md 5).
    std::fs::write(scratch.project().join("bench.toml"), "").unwrap();
    for extra in [&["--real-time"][..], &["--sim", "bench.toml"]] {
        let args: Vec<&str> = extra.iter().copied().chain(["--arg", "path=out/r.csv", "--arg", "text=1", ".", "put"]).collect();
        let report = run(&args);
        assert_eq!(category(&report), None, "{extra:?}: {report}");
    }
    assert_eq!(std::fs::read_to_string(scratch.project().join("out/r.csv")).unwrap(), "1");
}

/// libs/file: a file read whole that is larger than what the run may hold is the fault `LC8005` (spec 8.2), at the node that
/// reads it: 2 MiB, under the smallest `--max-memory`, 1 MiB (cli.md 6.2).
#[test]
fn a_file_larger_than_the_run_may_hold_is_the_fault_lc8005() {
    let scratch = Scratch::new("memory");
    std::fs::write(scratch.project().join("big.txt"), vec![b'x'; 2 << 20]).unwrap();
    let output = cli(&scratch.project(), &["run", "--json", "--no-trace", "--max-memory", "1048576", "--arg", "path=big.txt", ".", "get"]);
    let report = report_of(&output);
    assert_eq!((report["status"].as_str(), report["fault"]["code"].as_str()), (Some("fault"), Some("LC8005")), "{report}");
    // At the node that reads it, named after its first output, `text` (commands.md 6.7, `node.add`: N-14).
    assert_eq!((report["fault"]["function"].as_str(), report["fault"]["node"].as_str()), (Some("get"), Some("text")), "{report}");
    assert_eq!(output.status.code(), Some(4), "a fault (cli.md 6.1)");
}

/// A client of a headless server: its stdout is read line by line on a thread, each line a message of the protocol.
struct Client {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
    next: i64,
}

impl Client {
    fn start(folder: &Path, allow: &[&Path]) -> Client {
        let mut args: Vec<String> = ["mcp", "--project", "."].map(str::to_owned).to_vec();
        for folder in allow {
            args.extend(["--allow-path".to_owned(), folder.display().to_string()]);
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
            .env("LABCRAFT_ATTACH_DIR", "")
            .current_dir(folder)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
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

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let id = self.next;
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
        stdin.flush().unwrap();
        loop {
            let line = self.lines.recv_timeout(Duration::from_secs(60)).expect("an answer within a minute");
            let message: Value = serde_json::from_str(&line).unwrap();
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    /// The report of a run of `function` with `args`.
    fn run(&mut self, function: &str, args: Value) -> Value {
        let answer = self.request("tools/call", json!({ "name": "run_start", "arguments": { "function": function, "args": args } }));
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn end(mut self) {
        self.stdin = None;
        let status = self.child.wait().unwrap();
        assert!(status.success(), "{status:?}");
    }
}

/// "How to check", an agent on `labcraft-cli mcp` with no right: `read_text("../x")` and
/// `write_text(".git/hooks/pre-commit", …)` fail `io.not_allowed`, code 0, and nothing is written; `write_text("out/r.csv",
/// …)` works. With `--allow-path` of the folder outside, a file there is reached (io.md 4); with `--allow-path` of the parent
/// of the project, `.git` below it is still not (io.md 5, decision of the owner, 2026-11-29).
#[test]
fn an_agent_on_a_headless_server_reaches_the_project_and_what_allow_path_names() {
    let scratch = Scratch::new("mcp");
    let mut agent = Client::start(&scratch.project(), &[]);
    let report = agent.run("get", json!({ "path": "../outside/x.txt" }));
    assert_eq!((category(&report).as_deref(), output(&report, "err")["code"].as_i64()), (Some("io.not_allowed"), Some(0)), "{report}");
    let message = output(&report, "err")["message"].as_str().unwrap().to_owned();
    assert!(message.contains("--allow-path"), "the message says how it is allowed: {message}");
    let report = agent.run("put", json!({ "path": ".git/hooks/pre-commit", "text": "hook" }));
    assert_eq!(category(&report).as_deref(), Some("io.not_allowed"), "{report}");
    assert!(!scratch.project().join(".git/hooks/pre-commit").exists());
    let report = agent.run("put", json!({ "path": "out/r.csv", "text": "1,2\n" }));
    assert_eq!(category(&report), None, "{report}");
    assert_eq!(std::fs::read_to_string(scratch.project().join("out/r.csv")).unwrap(), "1,2\n");
    agent.end();

    let outside = scratch.0.join("outside");
    let mut allowed = Client::start(&scratch.project(), &[&outside]);
    let report = allowed.run("get", json!({ "path": "../outside/x.txt" }));
    assert_eq!((category(&report), output(&report, "text")), (None, json!("outside")), "{report}");
    allowed.end();

    let mut parent = Client::start(&scratch.project(), &[&scratch.0]);
    let report = parent.run("put", json!({ "path": "../outside/y.txt", "text": "y" }));
    assert_eq!(category(&report), None, "{report}");
    let report = parent.run("put", json!({ "path": ".git/hooks/pre-commit", "text": "hook" }));
    assert_eq!(category(&report).as_deref(), Some("io.not_allowed"), "{report}");
    assert!(!scratch.project().join(".git/hooks/pre-commit").exists());
    parent.end();
}
