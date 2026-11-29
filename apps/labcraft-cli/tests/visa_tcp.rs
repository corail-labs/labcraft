//! `visa`, written in LabCraft over `net` (libs/visa/README.md), on a real TCP connection: a server on `127.0.0.1` that
//! the test starts, a name `TCPIP0::127.0.0.1::PORT::SOCKET`, and `labcraft-cli run --real-time` without `--sim`, which
//! reaches the hardware with every right (io.md 3 and 4). The expected values are those of issue #373, "How to check",
//! worked out from the README of `visa` ("Text, bytes and termination", "Errors and their codes") and of `net`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

const TIMEOUT: Duration = Duration::from_millis(300);

/// The functions the tests run, in one project `p`; each opens the name it is given.
const PROGRAMS: [(&str, &str); 12] = [
    (
        "one_block.lcf",
        "labcraft 1\n\nuse scpi\nuse visa\n\n/// Reads one block.\nfn one_block(resource: string, err: error = none) -> (err: error) {\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    s2, _, e2 = scpi.query_block(s, \"DATA?\", err: e1)\n    e3 = visa.close(s2, err: e2)\n    err = e3\n}\n",
    ),
    (
        "block.lcf",
        "labcraft 1\n\nuse scpi\nuse visa\n\n/// Reads a block, then an answer that is no block, then `*IDN?`.\nfn block(resource: string, err: error = none) -> (data: bytes, bad_err: error, idn: string, err: error) {\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    s2, data, e2 = scpi.query_block(s, \"DATA?\", err: e1)\n    s3, _, bad_err = scpi.query_block(s2, \"BAD?\", err: e2)\n    idn, s4, e3 = visa.query(s3, \"*IDN?\", err: e2)\n    e4 = visa.close(s4, err: e3)\n    err = e4\n}\n",
    ),
    (
        "idn.lcf",
        "labcraft 1\n\nuse visa\n\n/// Asks `*IDN?` twice, the second time with its own `\\n`.\nfn idn(resource: string, err: error = none) -> (first: string, second: string, err: error) {\n    s, e1 = visa.open(resource, err: err)\n    first, s2, e2 = visa.query(s, \"*IDN?\", err: e1)\n    second, s3, e3 = visa.query(s2, \"*IDN?\\n\", err: e2)\n    e4 = visa.close(s3, err: e3)\n    err = e4\n}\n",
    ),
    (
        "silent.lcf",
        "labcraft 1\n\nuse visa\n\n/// Asks a query that is never answered.\nfn silent(resource: string, err: error = none) -> (text: string, err: error) {\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    text, s2, e2 = visa.query(s, \"MEAS?\", err: e1)\n    e3 = visa.close(s2, err: e2)\n    err = e3\n}\n",
    ),
    (
        "refused.lcf",
        "labcraft 1\n\nuse visa\n\n/// Opens a name where nothing listens, then writes on the session it gave.\nfn refused(resource: string, err: error = none) -> (open_err: error, write_err: error, err: error) {\n    s, e1 = visa.open(resource, timeout: 10 s, err: err)\n    s2, e2 = visa.write(s, \"*RST\")\n    e3 = visa.close(s2)\n    open_err = e1\n    write_err = e2\n    err = e3\n}\n",
    ),
    (
        "not_text.lcf",
        "labcraft 1\n\nuse visa\n\n/// Reads an answer that is not UTF-8, then one more byte.\nfn not_text(resource: string, err: error = none) -> (text: string, after: error, err: error) {\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    text, s2, e2 = visa.read(s, err: e1)\n    more, s3, e3 = visa.read_bytes(s2, 1)\n    e4 = visa.close(s3, err: e2)\n    after = e3\n    err = e4\n}\n",
    ),
    (
        "raw.lcf",
        "labcraft 1\n\nuse bytes\nuse visa\n\n/// Writes `#15` as bytes, then reads 2 bytes, 3 bytes of the 2 left, then 2.\nfn raw(resource: string, err: error = none) -> (a: bytes, too_many: error, c: bytes, err: error) {\n    data = bytes.from_string(\"#15\")\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    s2, e2 = visa.write_bytes(s, data, err: e1)\n    a, s3, e3 = visa.read_bytes(s2, 2, err: e2)\n    b, s4, e4 = visa.read_bytes(s3, 3)\n    c, s5, e5 = visa.read_bytes(s4, 2, err: e3)\n    e6 = visa.close(s5, err: e5)\n    too_many = e4\n    err = e6\n}\n",
    ),
    (
        "after_close.lcf",
        "labcraft 1\n\nuse visa\n\n/// Writes on a session after its close, then closes it again.\nfn after_close(resource: string, err: error = none) -> (write_err: error, second_close: error, err: error) {\n    s, e1 = visa.open(resource, err: err)\n    e2 = visa.close(s, err: e1)\n    s2, e3 = visa.write(s, \"*RST\", err: e2)\n    e4 = visa.close(s2)\n    write_err = e3\n    second_close = e4\n    err = e2\n}\n",
    ),
    (
        "hung_up.lcf",
        "labcraft 1\n\nuse visa\n\n/// Reads an answer from a server that has closed the connection.\nfn hung_up(resource: string, err: error = none) -> (text: string, err: error) {\n    s, e1 = visa.open(resource, timeout: 300 ms, err: err)\n    text, s2, e2 = visa.read(s, err: e1)\n    e3 = visa.close(s2, err: e2)\n    err = e3\n}\n",
    ),
    (
        "not_serial.lcf",
        "labcraft 1\n\nuse visa\n\n/// Sets serial settings on a TCP session.\nfn not_serial(resource: string, err: error = none) -> (err: error) {\n    s, e1 = visa.open(resource, err: err)\n    s2, e2 = visa.set_serial(s, baud: 115200, err: e1)\n    e3 = visa.close(s2, err: e2)\n    err = e3\n}\n",
    ),
    (
        "made.lcf",
        "labcraft 1\n\nuse net\nuse visa\n\n/// Makes a session of a connection of `net`, then asks `*IDN?` through `visa`.\nfn made(port: u16, err: error = none) -> (idn: string, err: error) {\n    c, e1 = net.connect(\"127.0.0.1\", port, err: err)\n    s = visa.Session.Tcp(c)\n    idn, s2, e2 = visa.query(s, \"*IDN?\", err: e1)\n    e3 = visa.close(s2, err: e2)\n    err = e3\n}\n",
    ),
    (
        "left.lcf",
        "labcraft 1\n\nuse visa\n\n/// Opens a session and gives it without closing it.\nfn left(resource: string, err: error = none) -> (session: visa.Session, err: error) {\n    s, e1 = visa.open(resource, err: err)\n    session = s\n    err = e1\n}\n",
    ),
];

/// A folder of its own for a test, with the project `p`.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-visa-tcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("p")).unwrap();
        for (file, text) in PROGRAMS {
            fs::write(path.join("p").join(file), text).unwrap();
        }
        Scratch(path.canonicalize().unwrap())
    }

    fn run(&self, args: &[&str]) -> Value {
        let output: Output = Command::new(env!("CARGO_BIN_EXE_labcraft-cli")).current_dir(&self.0).args(args).output().expect("the program starts");
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&output.stdout)))
    }

    /// A run in real time, without `--sim`, of `function` on the resource of `port`.
    fn real(&self, function: &str, port: u16) -> Value {
        let resource = format!("resource={}", name(port));
        self.run(&["run", "--json", "--no-trace", "--real-time", "--arg", &resource, "p", function])
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn name(port: u16) -> String {
    format!("TCPIP0::127.0.0.1::{port}::SOCKET")
}

/// A server that accepts one connection, sends `first`, answers each line it receives (up to its `\n`) from `answers`, or
/// closes at once when `close`; it gives every byte it received once the connection ends.
struct Server {
    port: u16,
    received: mpsc::Receiver<Vec<u8>>,
}

fn server(first: &'static [u8], answers: &[(&'static str, &'static [u8])], close: bool) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answers: HashMap<&'static str, &'static [u8]> = answers.iter().copied().collect();
    let (got, received) = mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        let _ = stream.write_all(first);
        if close {
            let _ = got.send(Vec::new());
            return;
        }
        let mut all = Vec::new();
        let mut buffer = [0_u8; 1024];
        let mut start = 0;
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buffer[..n]);
            while let Some(end) = all[start..].iter().position(|byte| *byte == b'\n') {
                let line = String::from_utf8_lossy(&all[start..start + end]).into_owned();
                if let Some(answer) = answers.get(line.as_str()) {
                    let _ = stream.write_all(answer);
                }
                start += end + 1;
            }
        }
        let _ = got.send(all);
    });
    Server { port, received }
}

impl Server {
    /// Every byte it received, once the run has closed the connection.
    fn received(&self) -> Vec<u8> {
        self.received.recv_timeout(Duration::from_secs(10)).unwrap()
    }
}

fn output(report: &Value, name: &str) -> Value {
    report["outputs"].as_array().unwrap().iter().find(|output| output["name"] == name).unwrap_or_else(|| panic!("{name}: {report}"))["value"].clone()
}

/// The category and the code of an error output.
fn failure(report: &Value, name: &str) -> (String, i64) {
    let error = output(report, name);
    (error["category"].as_str().unwrap_or_else(|| panic!("{name}: {report}")).to_owned(), error["code"].as_i64().unwrap())
}

const IDN: [(&str, &[u8]); 1] = [("*IDN?", b"ACME,1\r\n")];

#[test]
fn a_query_reads_its_answer_and_sends_one_terminator() {
    let scratch = Scratch::new("idn");
    let server = server(b"", &IDN, false);
    let report = scratch.real("idn", server.port);
    assert_eq!(report["status"], "ok", "{report}");
    // README, "Text, bytes and termination": the `\r\n` goes; a command that ends with `\n` gets no second one.
    assert_eq!((output(&report, "first"), output(&report, "second")), ("ACME,1".into(), "ACME,1".into()), "{report}");
    assert_eq!(server.received(), b"*IDN?\n*IDN?\n");
}

#[test]
#[expect(clippy::disallowed_methods, reason = "a test of real time, natively")]
fn a_query_that_is_never_answered_ends_with_the_timeout_of_the_session() {
    let scratch = Scratch::new("silent");
    let server = server(b"", &[], false);
    let started = Instant::now();
    let report = scratch.real("silent", server.port);
    assert!(started.elapsed() >= TIMEOUT, "it waits for the timeout of the session");
    assert_eq!(failure(&report, "err"), ("io.timeout".to_owned(), -1_073_807_339), "{report}");
    assert_eq!(server.received(), b"MEAS?\n");
}

#[test]
fn nothing_listening_is_not_found_and_gives_a_closed_session() {
    let scratch = Scratch::new("refused");
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // Windows tries a refused connection again for about 2 s before it says so: a timeout of 10 s outlasts that.
    let report = scratch.real("refused", port);
    assert_eq!(failure(&report, "open_err"), ("visa.resource_not_found".to_owned(), -1_073_807_343), "{report}");
    let open = output(&report, "open_err");
    assert!(open["message"].as_str().unwrap().contains(&name(port)), "the message names the resource: {report}");
    let others: Vec<&str> = open["others"].as_array().unwrap().iter().map(|other| other["category"].as_str().unwrap()).collect();
    assert_eq!(others, ["net.connection_refused"], "{report}");
    // The session is `Closed`: a write on it is `visa.invalid_session`, and its close gives no error.
    assert_eq!(failure(&report, "write_err"), ("visa.invalid_session".to_owned(), -1_073_807_346), "{report}");
    assert_eq!(output(&report, "err"), Value::Null, "{report}");
}

#[test]
fn an_answer_that_is_not_text_is_invalid_text_and_its_bytes_are_taken() {
    let scratch = Scratch::new("not-text");
    let server = server(b"\xff\n", &[], false);
    let report = scratch.real("not_text", server.port);
    assert_eq!(failure(&report, "err"), ("io.invalid_text".to_owned(), 0), "{report}");
    // Taken: nothing is left for a read of one byte, which waits for the timeout.
    assert_eq!(failure(&report, "after"), ("io.timeout".to_owned(), -1_073_807_339), "{report}");
    drop(server);
}

#[test]
fn bytes_are_written_and_read_by_count_and_a_timeout_takes_nothing() {
    let scratch = Scratch::new("raw");
    let server = server(b"ABAB", &[], false);
    let report = scratch.real("raw", server.port);
    assert_eq!(report["status"], "ok", "{report}");
    // `AB` in base64 is `QUI=` (commands.md 5: bytes as `{"base64": …}`).
    assert_eq!(output(&report, "a")["base64"], "QUI=", "{report}");
    assert_eq!(failure(&report, "too_many"), ("io.timeout".to_owned(), -1_073_807_339), "{report}");
    assert_eq!(output(&report, "c")["base64"], "QUI=", "the timeout took nothing: {report}");
    assert_eq!(server.received(), b"#15");
}

/// Spec A.3, `scpi.query_block` (issue #238): a block followed by `\r\n` is read as one followed by `\n`, a `\n` inside
/// its bytes is data; an answer that is no block is `scpi.unexpected_response`, and what is left of it, up to its `\n`, is
/// read, so that `*IDN?` reads its own answer. `he\nlo` in base64 is `aGUKbG8=` (worked out with Python's `base64`).
#[test]
fn a_block_ends_with_crlf_and_an_answer_that_is_no_block_is_read_to_its_end() {
    let scratch = Scratch::new("block");
    let server = server(b"", &[("DATA?", b"#15he\nlo\r\n"), ("BAD?", b"#15hello\rX\n"), ("*IDN?", b"ACME,1\r\n")], false);
    let report = scratch.real("block", server.port);
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(output(&report, "data")["base64"], "aGUKbG8=", "{report}");
    assert_eq!(failure(&report, "bad_err"), ("scpi.unexpected_response".to_owned(), 0), "{report}");
    assert_eq!(output(&report, "idn"), "ACME,1", "{report}");
    assert_eq!(server.received(), b"DATA?\nBAD?\n*IDN?\n");
}

/// Spec A.3: a length above 16 MiB is `io.too_long` and nothing of the block is read; a length of exactly 16 MiB is read,
/// and with no bytes behind it ends with the `io.timeout` of `visa.read_bytes`; so does a `\r` with nothing after it.
#[test]
fn a_block_above_16_mib_is_too_long_and_a_lone_cr_waits_for_the_timeout() {
    for (name, answer, category, code) in [
        ("above", &b"#9016777217\n"[..], "io.too_long", 0),
        ("at", &b"#9016777216\n"[..], "io.timeout", -1_073_807_339),
        ("cr", &b"#15hello\r"[..], "io.timeout", -1_073_807_339),
    ] {
        let scratch = Scratch::new(&format!("block-{name}"));
        let server = server(b"", &[("DATA?", answer)], false);
        let report = scratch.real("one_block", server.port);
        assert_eq!(failure(&report, "err"), (category.to_owned(), code), "{name}: {report}");
        drop(server);
    }
}

#[test]
fn a_closed_session_is_closed_and_closes_again() {
    let scratch = Scratch::new("closed");
    let server = server(b"", &[], false);
    let report = scratch.real("after_close", server.port);
    assert_eq!(failure(&report, "write_err"), ("io.closed".to_owned(), -1_073_807_194), "{report}");
    assert_eq!((output(&report, "second_close"), output(&report, "err")), (Value::Null, Value::Null), "{report}");
    assert_eq!(server.received(), b"", "nothing was written");
}

#[test]
fn a_read_after_the_server_closed_is_closed() {
    let scratch = Scratch::new("hung-up");
    let server = server(b"", &[], true);
    let report = scratch.real("hung_up", server.port);
    assert_eq!(failure(&report, "err"), ("io.closed".to_owned(), -1_073_807_194), "{report}");
    drop(server);
}

#[test]
fn set_serial_on_a_tcp_session_is_unsupported() {
    let scratch = Scratch::new("not-serial");
    let server = server(b"", &[], false);
    let report = scratch.real("not_serial", server.port);
    assert_eq!(failure(&report, "err"), ("io.unsupported".to_owned(), 0), "{report}");
    drop(server);
}

#[test]
fn a_session_made_of_a_connection_of_net_is_one_of_visa() {
    let scratch = Scratch::new("made");
    let server = server(b"", &IDN, false);
    let port = format!("port={}", server.port);
    let report = scratch.run(&["run", "--json", "--no-trace", "--real-time", "--arg", &port, "p", "made"]);
    assert_eq!((report["status"].as_str(), output(&report, "idn")), (Some("ok"), "ACME,1".into()), "{report}");
    // The report counts the resource of the transport (architecture 10.6).
    assert_eq!(report["resources"]["opened"], 1, "{report}");
    assert_eq!(server.received(), b"*IDN?\n");
}

/// Issue #373 and commands.md 7: a TCP session left open is the `net.connection` its transport opened, at the node
/// `connection` of `<labcraft>/visa/open.lcf` (`grep -n`: line 36), called by the node `s` of the program.
#[test]
fn a_tcp_session_left_open_is_a_connection_of_net() {
    let scratch = Scratch::new("left");
    let server = server(b"", &[], false);
    let report = scratch.real("left", server.port);
    assert_eq!(report["status"], "ok", "{report}");
    let open = &report["resources"]["open"][0];
    let place = (open["type"].as_str(), open["node"].as_str(), open["file"].as_str());
    assert_eq!(place, (Some("net.connection"), Some("connection"), Some("<labcraft>/visa/open.lcf")), "{report}");
    assert_eq!(open["span"]["start"]["line"], 36, "{report}");
    assert_eq!(open["callers"][0]["node"], "s", "{report}");
    drop(server);
}

#[test]
fn a_real_name_needs_real_time_and_under_sim_is_not_found() {
    let scratch = Scratch::new("modes");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let resource = format!("resource={}", name(port));
    // Deterministic, without `--sim`: `io.needs_real_time`, code 0, at once (io.md 3).
    let report = scratch.run(&["run", "--json", "--no-trace", "--arg", &resource, "p", "idn"]);
    assert_eq!(failure(&report, "err"), ("io.needs_real_time".to_owned(), 0), "{report}");
    assert_eq!(report["clock"]["simulated_ms"], 0.0, "{report}");
    // With `--sim`, the file is the whole bench: not found after the timeout of the open, 2 s (io.md 3).
    let sim = ["--sim", "<labcraft>/visa/sim/no-instrument.toml"];
    let report = scratch.run(&[&["run", "--json", "--no-trace", "--arg", &resource][..], &sim, &["p", "idn"]].concat());
    assert_eq!(failure(&report, "err"), ("visa.resource_not_found".to_owned(), -1_073_807_343), "{report}");
    assert_eq!(report["clock"]["simulated_ms"], 2000.0, "{report}");
    assert!(matches!(listener.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock), "the server saw no connection");
}

/// On a system with no `COM` port, `ASRL3::INSTR` is `COM3`, which `serial` does not find (README, "Where a name goes").
#[cfg(not(windows))]
#[test]
fn a_com_port_is_not_found_where_there_is_none() {
    let scratch = Scratch::new("asrl");
    let report = scratch.run(&["run", "--json", "--no-trace", "--real-time", "--arg", "resource=ASRL3::INSTR", "p", "refused"]);
    assert_eq!(failure(&report, "open_err"), ("visa.resource_not_found".to_owned(), -1_073_807_343), "{report}");
    let open_err = output(&report, "open_err");
    let others: Vec<&str> = open_err["others"].as_array().unwrap().iter().map(|other| other["category"].as_str().unwrap()).collect();
    assert_eq!(others, ["serial.port_not_found"], "{report}");
}
