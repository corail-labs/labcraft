//! `labcraft-cli mcp` attached to a window (ide.md 8; architecture 12.8): it finds the file of the window of its
//! project in the folder of `LABCRAFT_ATTACH_DIR`, gives the token, and relays MCP both ways; a file left over from a
//! window that is gone starts it headless; a window that refuses the token stops it. The window here is a stand-in:
//! the channel of `labcraft_cli::attach`, and the MCP server of `mcp` on a session of its own, which counts the calls
//! it runs, so that a call is known to have gone through it.
//!
//! A stand-in window never clones its socket with `try_clone`, and shares it instead: on Windows the clone is
//! inheritable, so a process that another test spawns meanwhile holds the connection after the window closed it, as
//! long as it runs, and resets it as it ends (os error 10054) (#295). Every wait is bounded by [`WAIT`]: a test that
//! hangs, for a cause not known yet, fails and says what it waited for.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use labcraft_cli::attach;
use labcraft_engine::{Author, CommandError, Config, Session, Waiter};
use labcraft_mcp::{Executor, Open, Served};
use serde_json::{Value, json};

/// The longest wait of a test: far above what each wait takes, even on a loaded machine; it only turns a hang into a
/// failure that says what it waited for (#295).
const WAIT: Duration = Duration::from_secs(60);

/// What `thread` gave, or its panic again, once it ended within [`WAIT`]; else `give_up` runs, and the test fails
/// naming `what` it waited for.
#[expect(clippy::disallowed_methods, reason = "the command line is never built for WASM; its tests run natively")]
fn joined<T>(thread: JoinHandle<T>, what: impl Fn() -> String, give_up: impl FnOnce()) -> T {
    let deadline = Instant::now() + WAIT;
    while !thread.is_finished() {
        if Instant::now() >= deadline {
            give_up();
            panic!("waited more than {} s for {}", WAIT.as_secs(), what());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    match thread.join() {
        Ok(value) => value,
        // A thread that failed gives up too, so that no child it talked to is left running.
        Err(panic) => {
            give_up();
            std::panic::resume_unwind(panic)
        }
    }
}

/// How `child` ended, within [`WAIT`]; else it is killed, and the test fails naming `what` it waited for.
#[expect(clippy::disallowed_methods, reason = "the command line is never built for WASM; its tests run natively")]
fn ended(child: &mut Child, what: &str) -> ExitStatus {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("waited more than {} s for {what}", WAIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A folder of its own for a test, empty, outside the repository.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("labcraft-attach-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("project")).unwrap();
        std::fs::create_dir_all(path.join("channel")).unwrap();
        Scratch(path.canonicalize().unwrap())
    }

    fn project(&self) -> PathBuf {
        self.0.join("project").canonicalize().unwrap()
    }

    fn channel(&self) -> PathBuf {
        self.0.join("channel")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The session of the stand-in window, which counts the calls it runs.
struct Counted {
    session: Session,
    calls: Arc<AtomicUsize>,
}

impl Executor for Counted {
    fn execute(&mut self, author: &Author, id: &str, params: &Value, waiter: &dyn Waiter) -> Result<Value, CommandError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Executor::execute(&mut self.session, author, id, params, waiter)
    }

    fn closed(&mut self, served: &Served) {
        self.session.closed(served);
    }
}

fn session(root: &Path) -> Session {
    let config = Config {
        root: root.to_path_buf(),
        lib_paths: Vec::new(),
        limits: labcraft_types::Limits::default(),
        shipped: labcraft_cli::shipped(),
        natives: Vec::new(),
        clock: Arc::new(labcraft_cli::clock::Real::new()),
        process: std::process::id(),
    };
    Session::new(Arc::new(labcraft_cli::disk::Disk), config, false).unwrap()
}

/// A stand-in window of the project at `root`, its file in `channel`: serves one connection, and counts its calls.
fn window(channel: &Path, root: &Path) -> (attach::Published, Arc<AtomicUsize>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(channel, root, listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let root = root.to_path_buf();
    let thread = std::thread::Builder::new()
        .stack_size(labcraft_format::STACK_SIZE)
        .spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            if attach::greet(&mut stream, &token, |_| Ok(())).is_err() {
                return;
            }
            let session = session(&root);
            let served = Served::of(&session, true);
            let mut executor = Counted { session, calls: counted };
            let options = labcraft_mcp::Options {
                viewer: true,
                version: "window".to_owned(),
                max_request: labcraft_mcp::MAX_REQUEST,
                note: None,
                first_result: None,
                window_tools: None,
            };
            labcraft_mcp::serve_with(&mut executor, &served, &Open, &mut BufReader::new(&stream), Box::new(&stream), &options);
        })
        .unwrap();
    (published, calls, thread)
}

/// `labcraft-cli mcp` in `project`, its channel in `channel`, given `lines` on stdin: its exit code, what it wrote on
/// stdout, as messages, and on stderr.
fn mcp(project: &Path, channel: &Path, lines: &[Value]) -> (Option<i32>, Vec<Value>, String) {
    mcp_with(project, channel, &[], lines)
}

/// As [`mcp`], with the options `args`.
fn mcp_with(project: &Path, channel: &Path, args: &[&str], lines: &[Value]) -> (Option<i32>, Vec<Value>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .env(attach::FOLDER_VARIABLE, channel)
        .current_dir(project)
        .arg("mcp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    // What the exchange waits for, should it wait too long.
    let waiting = Arc::new(Mutex::new(String::new()));
    let lines = lines.to_vec();
    let exchange = {
        let waiting = waiting.clone();
        let wait_for = move |what: String| *waiting.lock().unwrap_or_else(PoisonError::into_inner) = what;
        std::thread::spawn(move || {
            let mut messages = Vec::new();
            // Each answer before the next request: the server drops what waits when stdin closes.
            for (at, line) in lines.iter().enumerate() {
                // A server that stopped reads nothing.
                if writeln!(stdin, "{line}").and_then(|()| stdin.flush()).is_err() {
                    break;
                }
                wait_for(format!("the answer to line {} on stdout: {line}", at + 1));
                let mut answer = String::new();
                if stdout.read_line(&mut answer).unwrap() == 0 {
                    break;
                }
                messages.push(serde_json::from_str::<Value>(&answer).unwrap());
            }
            drop(stdin);
            wait_for("the end of stdout, once stdin closed".to_owned());
            let mut rest = String::new();
            stdout.read_to_string(&mut rest).unwrap();
            assert!(rest.is_empty(), "nothing after the last answer: {rest}");
            messages
        })
    };
    let what = || format!("`labcraft-cli mcp`: {}", waiting.lock().unwrap_or_else(PoisonError::into_inner));
    let messages = joined(exchange, what, || {
        let _ = child.kill();
    });
    let status = ended(&mut child, "`labcraft-cli mcp` to end, once stdout closed");
    let errors = joined(errors, || "the end of the stderr of `labcraft-cli mcp`".to_owned(), || ());
    (status.code(), messages, errors)
}

fn initialize() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } })
}

fn call(id: i64, tool: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": arguments } })
}

#[test]
fn mcp_attaches_to_the_window_of_its_project_and_relays_both_ways() {
    let scratch = Scratch::new("relay");
    let (published, calls, window) = window(&scratch.channel(), &scratch.project());
    let lines = [
        initialize(),
        call(2, "file_write", json!({ "path": "f.lcf", "text": "labcraft 1\n\nfn f() -> () {}\n" })),
        call(3, "file_read", json!({ "path": "f.lcf" })),
    ];
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &lines);
    assert_eq!(code, Some(0), "{stderr}");
    joined(window, || "the window to end".to_owned(), || ());
    // The server that answered is the window's: its version, and the calls it ran.
    assert_eq!(messages[0]["result"]["serverInfo"]["version"], "window", "{messages:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(messages[2]["result"]["structuredContent"]["text"], "labcraft 1\n\nfn f() -> () {}\n", "{messages:?}");
    drop(published);
}

/// Attached, the window asks for real hardware (io.md 4): the rights given on the command line are not used, and the
/// server says so on stderr (decision of the owner, 2026-11-24).
#[test]
fn rights_given_to_a_server_that_attaches_are_not_used_and_it_says_so() {
    let scratch = Scratch::new("rights");
    let (published, _, window) = window(&scratch.channel(), &scratch.project());
    let (code, messages, stderr) = mcp_with(&scratch.project(), &scratch.channel(), &["--allow-hardware", "tcp:10.0.0.5:502"], &[initialize()]);
    assert_eq!(code, Some(0), "{stderr}");
    joined(window, || "the window to end".to_owned(), || ());
    assert_eq!(messages[0]["result"]["serverInfo"]["version"], "window", "{messages:?}");
    assert!(stderr.contains("--allow-hardware and --allow-path are not used"), "{stderr}");
    drop(published);
}

#[test]
fn a_file_left_over_from_a_window_gone_starts_the_server_headless() {
    let scratch = Scratch::new("left-over");
    // A port where nothing listens any more.
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let published = attach::publish(&scratch.channel(), &scratch.project(), port).unwrap();
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &[initialize()]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(messages[0]["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"), "{messages:?}");
    drop(published);
}

#[test]
fn the_window_of_another_project_is_not_attached_to() {
    let scratch = Scratch::new("other");
    let other = scratch.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let (published, calls, _window) = window(&scratch.channel(), &other.canonicalize().unwrap());
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &[initialize()]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(messages[0]["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    drop(published);
}

/// `--project` names the project (mcp.md 1): a server given it asks no window, though windows show other projects, and
/// stays headless with the note of the projects they show.
#[test]
fn a_server_given_its_project_asks_no_window() {
    let scratch = Scratch::new("given");
    let other = scratch.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(scratch.project().join("f.lcf"), "labcraft 1\n\nfn f() -> () {}\n").unwrap();
    // A window that never takes a connection: one made would wait in its backlog.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.channel(), &other.canonicalize().unwrap(), listener.local_addr().unwrap().port()).unwrap();
    let project = scratch.project().to_string_lossy().into_owned();
    let lines = [initialize(), call(2, "file_read", json!({ "path": "f.lcf" }))];
    let (code, messages, stderr) = mcp_with(&scratch.project(), &scratch.channel(), &["--project", &project], &lines);
    assert_eq!(code, Some(0), "{stderr}");
    let instructions = messages[0]["result"]["instructions"].as_str().unwrap();
    assert!(instructions.contains("which no window of LabCraft shows") && !instructions.contains("asks the user"), "{instructions}");
    assert_eq!(messages[1]["result"]["content"].as_array().map(Vec::len), Some(1), "no text of its own: {messages:?}");
    listener.set_nonblocking(true).unwrap();
    assert_eq!(listener.accept().map(|_| ()).unwrap_err().kind(), std::io::ErrorKind::WouldBlock, "no window was asked");
    drop(published);
}

/// A window older than the question of a client started elsewhere (mcp.md 1) takes the hello as that of an agent: it
/// does not say `asked`, and `mcp` closes it before any MCP; the server stays headless, the result of the held call
/// starting with the note of mcp.md 1, and says why on stderr.
#[test]
fn a_window_older_than_the_question_is_closed_before_any_mcp() {
    let scratch = Scratch::new("older");
    let other = scratch.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(scratch.project().join("f.lcf"), "labcraft 1\n\nfn f() -> () {}\n").unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.channel(), &other.canonicalize().unwrap(), listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    // The window of version 1 before the question: its proofs, then `ok` alone, and MCP.
    let older = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut writer = &stream;
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let hello: Value = serde_json::from_str(&line).unwrap();
        let nonce = "2".repeat(64);
        let proof = attach::proof("window", hello["nonce"].as_str().unwrap(), &token);
        writeln!(writer, "{}", json!({ "ok": true, "proof": proof, "nonce": nonce })).unwrap();
        line.clear();
        reader.read_line(&mut line).unwrap();
        writeln!(writer, "{}", json!({ "ok": true })).unwrap();
        let mut heard = String::new();
        let _ = reader.read_to_string(&mut heard);
        (hello, heard)
    });
    let lines = [initialize(), call(2, "file_read", json!({ "path": "f.lcf" }))];
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &lines);
    let (hello, heard) = joined(older, || "the older window to end".to_owned(), || ());
    assert_eq!(code, Some(0), "{stderr}");
    // The hello names the client and the folder it started in.
    assert_eq!(hello["elsewhere"]["client"], "tester", "{hello}");
    assert_eq!(hello["elsewhere"]["folder"], scratch.project().to_string_lossy().as_ref(), "{hello}");
    assert!(heard.is_empty(), "closed before any MCP: {heard}");
    assert!(stderr.contains("older than the question of a client started elsewhere"), "{stderr}");
    let instructions = messages[0]["result"]["instructions"].as_str().unwrap();
    assert!(instructions.ends_with(labcraft_cli::elsewhere::ASKING), "{instructions}");
    let first = messages[1]["result"]["content"][0]["text"].as_str().unwrap();
    let shown = labcraft_cli::setup::plain(&scratch.project());
    assert!(first.starts_with(&format!("This server works on `{shown}`, which no window of LabCraft shows")), "{first}");
    assert_eq!(messages[1]["result"]["structuredContent"]["text"], "labcraft 1\n\nfn f() -> () {}\n");
    drop(published);
}

#[test]
fn a_window_that_refuses_the_token_stops_the_server() {
    let scratch = Scratch::new("token");
    let (published, calls, window) = window(&scratch.channel(), &scratch.project());
    // The file says another token than the window's.
    let path = published.path().to_path_buf();
    let mut entry = attach::read_entry(&path).unwrap();
    entry.token = "0".repeat(64);
    std::fs::write(&path, serde_json::to_string(&entry).unwrap()).unwrap();
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &[initialize()]);
    joined(window, || "the window to end".to_owned(), || ());
    assert_eq!(code, Some(2), "{stderr}");
    assert!(messages.is_empty());
    assert!(stderr.contains("does not hold the token of the window"), "{stderr}");
    assert!(stderr.contains("remove `"), "says which file to remove: {stderr}");
    assert_eq!(stderr.lines().count(), 1, "the reason alone, not the usage: {stderr}");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

/// What takes the connection and answers as a window, without the token: the server stops, and the token never goes
/// on the connection.
#[test]
fn a_process_that_does_not_hold_the_token_gets_nothing() {
    let scratch = Scratch::new("impostor");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.channel(), &scratch.project(), listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    let impostor = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut writer = &stream;
        writeln!(writer, "{}", json!({ "ok": true, "proof": "0".repeat(64), "nonce": "1".repeat(64) })).unwrap();
        let mut heard = String::new();
        let _ = (&stream).read_to_string(&mut heard);
        heard
    });
    let (code, messages, stderr) = mcp(&scratch.project(), &scratch.channel(), &[initialize()]);
    let heard = joined(impostor, || "the impostor to end".to_owned(), || ());
    assert_eq!(code, Some(2), "{stderr}");
    assert!(messages.is_empty());
    assert!(stderr.contains("does not hold the token of the window"), "{stderr}");
    assert!(!heard.contains(&token), "the token never goes on the connection: {heard}");
    drop(published);
}

/// The window closes while the agent is attached: `mcp` ends at once, exit 1, without waiting for stdin.
#[test]
fn mcp_ends_when_the_window_closes() {
    let scratch = Scratch::new("closed");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let published = attach::publish(&scratch.channel(), &scratch.project(), listener.local_addr().unwrap().port()).unwrap();
    let token = published.token().to_owned();
    let window = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        attach::greet(&mut stream, &token, |_| Ok(())).unwrap();
        stream.shutdown(std::net::Shutdown::Both).unwrap();
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_labcraft-cli"))
        .env(attach::FOLDER_VARIABLE, scratch.channel())
        .current_dir(scratch.project())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    joined(window, || "the window to end".to_owned(), || ());
    // Stdin stays open: the process ends by itself.
    let _stdin = child.stdin.take();
    let mut ended = None;
    // Up to 30 s: the bound only tells an end from a wait for stdin, which never comes; a loaded machine can take
    // seconds to end a process (#420).
    for _ in 0..1200 {
        if let Some(status) = child.try_wait().unwrap() {
            ended = Some(status);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let status = ended.unwrap_or_else(|| {
        let _ = child.kill();
        panic!("mcp still runs after the window closed")
    });
    assert_eq!(status.code(), Some(1));
    drop(published);
}
