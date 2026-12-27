//! A client started elsewhere (ide.md 8; mcp.md 1 and 4; #303): `labcraft-cli mcp` started in a folder that no window
//! shows, while windows show other projects, asks them whether its agent works on their project instead. The windows
//! here are those of the app, each the session of its project on its thread and its channel open; the server is that of
//! `labcraft-cli mcp`, in this process, on a pipe; the user's answers are given by the test, as the window gives them.
//! Every expected text is that of mcp.md 4, or of the note of section 1 that `labcraft-cli mcp` gives already.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
#![expect(clippy::disallowed_methods, reason = "a test of the desktop app, never built for WASM")]

mod common;

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use common::agents::{PROGRAM, Scratch, Window, joined};
use labcraft_cli::elsewhere::{ASKING, Asking, chosen};
use labcraft_engine::consent::ANSWER_WAIT;
use labcraft_ide::agents::{Answer, Asks, Policy};
use serde_json::{Value, json};

const THREAD: &str = "labcraft 1\n\nfn thread() -> () {}\n";

/// Held by each test as long as its folder: the tests of this file run one at a time. In parallel, on Windows, a
/// connection relayed by `labcraft-cli mcp` may be reset as it closes (os error 10054), as in its own tests (#295).
/// Under cargo-nextest, which runs each test in a process of its own, the test-group `clock` of `.config/nextest.toml`
/// does it on Windows.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A folder of its own for a test: two projects, `a` and `b`, the folder `thread` that the client starts the server in,
/// and the folder of the channel; and the turn of the test.
fn scratch(name: &str) -> (Scratch, MutexGuard<'static, ()>) {
    let turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let scratch = Scratch::new("elsewhere", name);
    scratch.add_project("a");
    scratch.add_project("b");
    std::fs::create_dir_all(scratch.0.join("thread")).unwrap();
    std::fs::write(scratch.0.join("thread/thread.lcf"), THREAD).unwrap();
    (scratch, turn)
}

/// What the user answers to a question, as it comes; none: not yet.
type User = fn(&Asks) -> Option<Answer>;

impl Window {
    /// Opens the project `name`, its questions waiting `wait`.
    fn open(scratch: &Scratch, name: &str, wait: Duration, answer: impl Fn(&Asks) -> Option<Answer> + Send + 'static) -> Window {
        let user: common::agents::User = Box::new(move |asks, _| answer(asks));
        Window::open_at(&scratch.channel(), &scratch.folder(name), wait, labcraft_engine::gesture::WAIT, user)
    }

    /// Whether a question of a client started elsewhere waits in this window.
    fn asks_project(&self) -> bool {
        self.agents.questions(true).unwrap_or_default().iter().any(|question| matches!(question.asks, Asks::Project { .. }))
    }
}

/// Answers Work here, then Edits.
fn here(asks: &Asks) -> Option<Answer> {
    match asks {
        Asks::Project { .. } => Some(Answer::Here { keep: false }),
        Asks::Connect => Some(Answer::Policy { policy: Policy::Edits, keep: false }),
        Asks::Command { .. } => Some(Answer::Refuse),
    }
}

fn leave(asks: &Asks) -> Option<Answer> {
    matches!(asks, Asks::Project { .. }).then_some(Answer::Leave)
}

/// Never answers.
fn silent(_: &Asks) -> Option<Answer> {
    None
}

/// The input of the server: what the test sends.
struct Pipe {
    lines: Receiver<Vec<u8>>,
    held: Vec<u8>,
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.held.is_empty() {
            match self.lines.recv() {
                Ok(line) => self.held = line,
                Err(_) => return Ok(0),
            }
        }
        let count = self.held.len().min(buffer.len());
        buffer[..count].copy_from_slice(&self.held[..count]);
        self.held.drain(..count);
        Ok(count)
    }
}

/// The output of the server, which the test reads.
#[derive(Clone, Default)]
struct Out(Arc<(Mutex<Vec<u8>>, Condvar)>);

impl Write for Out {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.0.0.lock().unwrap().extend_from_slice(buffer);
        self.0.1.notify_all();
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `labcraft-cli mcp` started in `thread`, as an MCP client starts it, in this process.
struct Mcp {
    send: Option<Sender<Vec<u8>>>,
    out: Out,
    /// The messages read so far.
    read: usize,
    /// What came that the test did not wait for.
    strays: Vec<Value>,
    thread: Option<std::thread::JoinHandle<ExitCode>>,
}

impl Mcp {
    fn start(scratch: &Scratch, windows: &[&Window], projects: Value, wait: Duration) -> Mcp {
        Mcp::start_on(scratch, windows.iter().map(|window| window.entry()).collect(), projects, wait)
    }

    /// As [`Mcp::start`], on the files of windows as given, a file left over by a window that did not close included.
    fn start_on(scratch: &Scratch, entries: Vec<labcraft_cli::attach::Entry>, projects: Value, wait: Duration) -> Mcp {
        let folder = scratch.folder("thread");
        let config = labcraft_engine::Config {
            root: folder.clone(),
            lib_paths: Vec::new(),
            limits: labcraft_types::Limits::default(),
            shipped: labcraft_cli::shipped(),
            natives: Vec::new(),
            clock: Arc::new(labcraft_cli::clock::Real::new()),
            process: std::process::id(),
        };
        let session: labcraft_cli::elsewhere::MakeSession =
            Box::new(move || labcraft_engine::Session::new(Arc::new(labcraft_cli::disk::Disk), config, false));
        let asking = Asking {
            folder,
            windows: entries,
            projects,
            wait,
            session,
            rights: false,
            version: "elsewhere".to_owned(),
            max_nesting: labcraft_types::Limits::default().max_nesting() + labcraft_mcp::NESTING_OF_THE_ENVELOPE,
        };
        let (send, lines) = std::sync::mpsc::channel();
        let out = Out::default();
        let written = out.clone();
        let thread = std::thread::Builder::new()
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn(move || labcraft_cli::elsewhere::serve(asking, Box::new(Pipe { lines, held: Vec::new() }), Box::new(written)))
            .unwrap();
        Mcp { send: Some(send), out, read: 0, strays: Vec::new(), thread: Some(thread) }
    }

    fn line(&self, message: &Value) {
        self.send.as_ref().unwrap().send(format!("{message}\n").into_bytes()).unwrap();
    }

    fn initialize(&mut self, client: &str) -> Value {
        self.line(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": client, "version": "1" } } }));
        let answer = self.answer(1);
        self.line(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        answer
    }

    fn call(&self, id: i64, tool: &str, arguments: Value) {
        self.line(&json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }));
    }

    /// The messages written so far, from the first.
    fn messages(&self) -> Vec<Value> {
        let bytes = self.out.0.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// The answer to the request `id`, once it comes.
    fn answer(&mut self, id: i64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let messages = self.messages();
            while let Some(message) = messages.get(self.read) {
                self.read += 1;
                if message["id"] == id {
                    return message.clone();
                }
                self.strays.push(message.clone());
            }
            assert!(Instant::now() < deadline, "no answer to {id}: {messages:?}");
            let held = self.out.0.0.lock().unwrap();
            drop(self.out.0.1.wait_timeout(held, Duration::from_millis(50)).unwrap());
        }
    }

    /// Closes the input: its exit.
    fn end(mut self) -> ExitCode {
        self.send = None;
        joined(self.thread.take().unwrap(), "the server, its input closed,")
    }
}

/// The text that a result of a tool starts with, and its object.
fn told(answer: &Value) -> (String, Value) {
    let result = &answer["result"];
    let content = result["content"].as_array().unwrap();
    let first = if content.len() == 2 { content[0]["text"].as_str().unwrap().to_owned() } else { String::new() };
    (first, result["structuredContent"].clone())
}

/// What the agent is told when it stays headless on `thread` (mcp.md 1): the note of `labcraft-cli mcp`.
fn headless_note(scratch: &Scratch) -> String {
    format!("This server works on `{}`, which no window of LabCraft shows", labcraft_cli::setup::plain(&scratch.folder("thread")))
}

/// How it checks (#303): `initialize`, `tools/list` and `ping` answered at once by the server itself, the instructions
/// ending with the text of mcp.md 4; the first call held until the user answers Work here; then the window asks for the
/// policy, and the call runs on its project, its result starting with the text of mcp.md 4. The `initialize` of the
/// client reached the window (its calls are signed with the name of the client), whose answer the client never sees.
#[test]
fn work_here_attaches_the_agent_to_the_window_and_tells_it_its_project() {
    let (scratch, _turn) = scratch("here");
    let go = Arc::new(AtomicBool::new(false));
    let going = go.clone();
    let window = Window::open(&scratch, "a", ANSWER_WAIT, move |asks| if going.load(Ordering::SeqCst) { here(asks) } else { None });
    let mut mcp = Mcp::start(&scratch, &[&window], json!({}), ANSWER_WAIT);
    let init = mcp.initialize("Codex");
    assert_eq!(init["result"]["serverInfo"]["version"], "elsewhere", "answered by the server itself: {init}");
    assert!(init["result"]["instructions"].as_str().unwrap().ends_with(ASKING), "{init}");
    // The tools of a server attached to a window, `view_*` among them (decision of the owner on #303).
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let tools = mcp.answer(2)["result"]["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"view_get_state") && names.contains(&"file_read"), "{names:?}");
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }));
    assert_eq!(mcp.answer(3)["result"], json!({}));
    // Any other method is answered at once, as a session answers it.
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 6, "method": "resources/list" }));
    assert_eq!(mcp.answer(6)["error"]["code"], -32601);
    mcp.call(4, "file_read", json!({ "path": "check_voltage.lcf" }));
    // The window asks; the call waits.
    let deadline = Instant::now() + Duration::from_secs(30);
    while !window.asks_project() {
        assert!(Instant::now() < deadline, "the window asks");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(mcp.messages().iter().all(|message| message["id"] != 4), "held");
    go.store(true, Ordering::SeqCst);
    let first = mcp.answer(4);
    let (text, object) = told(&first);
    assert_eq!(text, chosen(&scratch.folder("a"), &scratch.folder("thread")), "{first}");
    assert_eq!(object["text"], PROGRAM, "the file of the project of the window: {first}");
    // The tools listed before the answer are those of the window, once attached.
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/list" }));
    let attached = mcp.answer(8)["result"]["tools"].clone();
    let named = |tools: &Value| -> Vec<String> { tools.as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect() };
    assert_eq!(named(&tools), named(&attached));
    // The calls after it carry nothing more.
    mcp.call(5, "node_add", json!({ "file": "check_voltage.lcf", "call": "core.not" }));
    let (text, _) = told(&mcp.answer(5));
    assert_eq!(text, "");
    // A line too long after the answer gets the error a session gives it.
    let mut long = vec![b'x'; labcraft_mcp::MAX_REQUEST + 1];
    long.push(b'\n');
    mcp.send.as_ref().unwrap().send(long).unwrap();
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 7, "method": "ping" }));
    mcp.answer(7);
    let too_long = labcraft_mcp::too_long(labcraft_mcp::MAX_REQUEST);
    assert!(mcp.strays.iter().any(|message| message["error"]["message"] == too_long.as_str()), "{:?}", mcp.strays);
    let listed = window.user("history.list", json!({}));
    assert_eq!(listed["steps"][0]["author"], "Codex", "signed with the name of the initialize replayed: {listed}");
    assert!(mcp.strays.iter().all(|message| message["id"] != 1), "one answer to initialize: {:?}", mcp.strays);
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    let asked = window.close();
    assert!(matches!(&asked[0], Asks::Project { folder } if Path::new(folder) == scratch.folder("thread")), "{asked:?}");
    assert_eq!(asked[1], Asks::Connect, "the policy is asked next: {asked:?}");
}

/// Two windows (#303): the first Work here takes the agent; the other window's question goes, as `mcp` closes its
/// connection. The user of `b` answers once the user of `a` has seen the question: `mcp` takes it back at that answer.
#[test]
fn of_two_windows_the_first_work_here_takes_the_agent_and_the_other_question_goes() {
    let (scratch, _turn) = scratch("two");
    let seen = Arc::new(AtomicBool::new(false));
    let (seeing, saw) = (seen.clone(), seen.clone());
    let window_a = Window::open(&scratch, "a", ANSWER_WAIT, move |asks| {
        seeing.fetch_or(matches!(asks, Asks::Project { .. }), Ordering::SeqCst);
        None
    });
    let window_b = Window::open(&scratch, "b", ANSWER_WAIT, move |asks| if saw.load(Ordering::SeqCst) { here(asks) } else { None });
    let mut mcp = Mcp::start(&scratch, &[&window_a, &window_b], json!({}), ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    let deadline = Instant::now() + Duration::from_secs(30);
    while !seen.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the window of `a` was never asked");
        std::thread::sleep(Duration::from_millis(10));
    }
    let (text, _) = told(&mcp.answer(2));
    assert_eq!(text, chosen(&scratch.folder("b"), &scratch.folder("thread")));
    until_unasked(&window_a, "the other window");
    assert!(window_a.agents.connected_list().is_empty());
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(matches!(window_a.close().as_slice(), [Asks::Project { .. }]), "asked, never answered");
    window_b.close();
}

/// Leave it in every window, or no answer in the wait of the server or of the window (#303): the server stays headless
/// on its folder, and the result of the held call starts with the note of mcp.md 1.
#[test]
fn leave_it_everywhere_or_no_answer_leaves_the_agent_headless_with_the_note() {
    let (scratch, _turn) = scratch("leave");
    let note = headless_note(&scratch);
    for (case, wait_of_the_window, wait_of_the_server, answer) in [
        ("leave", ANSWER_WAIT, ANSWER_WAIT, leave as User),
        ("the server's wait", ANSWER_WAIT, Duration::from_millis(300), silent),
        ("the window's wait", Duration::from_millis(300), ANSWER_WAIT, silent),
    ] {
        let window_a = Window::open(&scratch, "a", wait_of_the_window, answer);
        let window_b = Window::open(&scratch, "b", wait_of_the_window, answer);
        let mut mcp = Mcp::start(&scratch, &[&window_a, &window_b], json!({}), wait_of_the_server);
        mcp.initialize("Codex");
        mcp.line(&json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list" }));
        let listed = mcp.answer(5)["result"].clone();
        mcp.call(2, "file_read", json!({ "path": "thread.lcf" }));
        let first = mcp.answer(2);
        let (text, object) = told(&first);
        assert!(text.starts_with(&note), "{case}: {first}");
        assert!(text.contains(&format!("`{}`", labcraft_cli::setup::plain(&scratch.folder("a")))), "{case}: names the projects shown: {text}");
        assert_eq!(object["text"], THREAD, "{case}: its own folder");
        mcp.call(3, "file_read", json!({ "path": "thread.lcf" }));
        assert_eq!(told(&mcp.answer(3)).0, "", "{case}");
        // The same tools for the life of the server, a session of its own serving it now (decision of the owner).
        mcp.line(&json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/list" }));
        assert_eq!(mcp.answer(6)["result"], listed, "{case}");
        // A tool of the window, listed while the windows were asked, says that the server stayed on its folder.
        mcp.call(4, "view_get_state", json!({}));
        let refused = mcp.answer(4)["result"].clone();
        assert_eq!(refused["isError"], true, "{case}: {refused}");
        assert_eq!(refused["structuredContent"]["error"]["code"], "command.not_enabled", "{case}: {refused}");
        let message = refused["structuredContent"]["error"]["message"].as_str().unwrap().to_owned();
        assert!(message.contains("stayed headless"), "{message}");
        // The message is bounded (`labcraft_types::MAX_TEXT`, cut at a character and ending with `…`), so with a long
        // temporary folder the path it names is cut too: what it keeps is a start of the path, and the test checks that
        // part, not the whole path (issue 481).
        let folder = labcraft_cli::setup::plain(&scratch.folder("thread"));
        let named = message.split("stayed headless on `").nth(1).and_then(|rest| rest.split('`').next()).unwrap_or_default();
        match named.strip_suffix('…') {
            // The message was cut (`MAX_TEXT`): what it kept is a start of the folder.
            Some(kept) => assert!(!kept.is_empty() && folder.starts_with(kept), "the message names `{named}`, not a start of `{folder}`: {message}"),
            // Nothing was cut, so the message has to name the whole folder: a short one (`/tmp`) is named whole.
            None => assert_eq!(named, folder, "{message}"),
        }
        assert_eq!(mcp.end(), ExitCode::SUCCESS);
        for window in [window_a, window_b] {
            until_unasked(&window, case);
            assert!(matches!(window.close().as_slice(), [Asks::Project { .. }]), "{case}");
        }
    }
}

/// A file left over by a window that did not close (no process takes its port) is not named to the agent: only the
/// projects that a window shows are (found in the owner's trial, 2026-11-29).
#[test]
fn a_window_left_over_is_not_named_to_the_agent() {
    let (scratch, _turn) = scratch("gone");
    let window = Window::open(&scratch, "a", ANSWER_WAIT, leave as User);
    let gone = scratch.folder("a").with_file_name("gone");
    // A port that the system gave and that nothing takes any more.
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|listener| listener.local_addr()).unwrap().port();
    let left_over = labcraft_cli::attach::Entry { port, token: "0".repeat(64), pid: 0, project: gone.to_string_lossy().into_owned() };
    let mut mcp = Mcp::start_on(&scratch, vec![window.entry(), left_over], json!({}), ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "thread.lcf" }));
    let (text, object) = told(&mcp.answer(2));
    assert!(text.contains(&format!("`{}`", labcraft_cli::setup::plain(&scratch.folder("a")))), "names the project shown: {text}");
    assert!(!text.contains(&labcraft_cli::setup::plain(&gone)), "names no window left over: {text}");
    assert_eq!(object["notice"], text, "the same text for a client that reads the structured content alone");
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    until_unasked(&window, "gone");
    window.close();
}

/// `ai.projects` with Work here kept for `Codex` started in `thread`, on the project `name`.
fn kept(scratch: &Scratch, name: &str) -> Value {
    labcraft_engine::settings::keep_project(
        &Value::Null,
        "Codex",
        &scratch.folder("thread").to_string_lossy(),
        &scratch.folder(name).to_string_lossy(),
    )
}

/// Waits until the window asks nothing of a client started elsewhere.
fn until_unasked(window: &Window, case: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while window.asks_project() {
        assert!(Instant::now() < deadline, "{case}: the question goes");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A Work here kept for that client and that folder (`ai.projects`, commands.md 9.7), naming a project a window shows,
/// attaches to it without asking any window; the policy is still asked, and the agent told its project.
#[test]
fn a_work_here_kept_attaches_without_asking() {
    let (scratch, _turn) = scratch("kept");
    let projects = kept(&scratch, "b");
    let window_a = Window::open(&scratch, "a", ANSWER_WAIT, here);
    let window_b = Window::open(&scratch, "b", ANSWER_WAIT, here);
    window_b.agents.keep_projects(projects.clone());
    let mut mcp = Mcp::start(&scratch, &[&window_a, &window_b], projects, ANSWER_WAIT);
    let init = mcp.initialize("Codex");
    assert!(init["result"]["instructions"].as_str().unwrap().ends_with(ASKING), "a window may ask: {init}");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    let (text, object) = told(&mcp.answer(2));
    assert_eq!(text, chosen(&scratch.folder("b"), &scratch.folder("thread")));
    assert_eq!(object["text"], PROGRAM);
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(window_a.close().is_empty(), "the other window was not asked");
    assert_eq!(window_b.close(), [Asks::Connect], "only the policy is asked");
}

/// A kept Work here that the window does not keep (its `ai.projects` says otherwise) is asked, not taken on the word of
/// the server.
#[test]
fn a_work_here_kept_that_the_window_does_not_keep_is_asked() {
    let (scratch, _turn) = scratch("kept-not");
    let projects = kept(&scratch, "a");
    let window = Window::open(&scratch, "a", ANSWER_WAIT, here);
    let mut mcp = Mcp::start(&scratch, &[&window], projects, ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    assert_eq!(told(&mcp.answer(2)).0, chosen(&scratch.folder("a"), &scratch.folder("thread")));
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(matches!(window.close().as_slice(), [Asks::Project { .. }, Asks::Connect]));
}

/// A window whose switch of AI is off asks nothing (ide.md 8): the server stays headless.
#[test]
fn a_window_with_ai_off_asks_nothing() {
    let (scratch, _turn) = scratch("ai-off");
    let window = Window::open(&scratch, "a", ANSWER_WAIT, here);
    window.agents.set_enabled(false);
    let mut mcp = Mcp::start(&scratch, &[&window], json!({}), ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "thread.lcf" }));
    assert!(told(&mcp.answer(2)).0.starts_with(&headless_note(&scratch)));
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(window.close().is_empty());
}

/// A cancellation of the held call drops it, and the question stays (mcp.md 1): the cancelled call gets no answer, and
/// the next call, once the user answered, is the first result, with the text of mcp.md 4.
#[test]
fn a_cancelled_held_call_is_dropped_and_the_question_stays() {
    let (scratch, _turn) = scratch("cancel");
    let go = Arc::new(AtomicBool::new(false));
    let going = go.clone();
    let window = Window::open(&scratch, "a", ANSWER_WAIT, move |asks| if going.load(Ordering::SeqCst) { here(asks) } else { None });
    let mut mcp = Mcp::start(&scratch, &[&window], json!({}), ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    mcp.line(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } }));
    let deadline = Instant::now() + Duration::from_secs(30);
    while !window.asks_project() {
        assert!(Instant::now() < deadline, "the window asks");
        std::thread::sleep(Duration::from_millis(10));
    }
    // A ping is answered meanwhile, after the cancellation: the cancellation was read, and the question stays.
    mcp.line(&json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }));
    mcp.answer(3);
    assert!(window.asks_project(), "the question stays");
    go.store(true, Ordering::SeqCst);
    mcp.call(4, "file_read", json!({ "path": "check_voltage.lcf" }));
    let (text, _) = told(&mcp.answer(4));
    assert_eq!(text, chosen(&scratch.folder("a"), &scratch.folder("thread")));
    assert!(mcp.strays.iter().chain(mcp.messages().iter()).all(|message| message["id"] != 2), "the cancelled call got no answer");
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    window.close();
}

/// Review of #303: a Work here to keep is kept only when `mcp` took the agent in this window, which it shows by sending
/// the `initialize` of its client at once; one that `mcp` closed after the answer (another window took it first, or its
/// wait ended) is not kept. `mcp` is played here by the channel of `labcraft_cli::attach`, as it speaks.
#[test]
fn a_work_here_is_kept_only_when_the_agent_was_taken() {
    let (scratch, _turn) = scratch("kept-taken");
    let window = Window::open(&scratch, "a", ANSWER_WAIT, |asks| matches!(asks, Asks::Project { .. }).then_some(Answer::Here { keep: true }));
    let folder = scratch.folder("thread").to_string_lossy().into_owned();
    let offered = labcraft_cli::attach::Elsewhere { client: "Codex".to_owned(), folder: folder.clone(), kept: false };
    // Closed after the answer: not taken.
    let mut stream = labcraft_cli::attach::offer(&window.entry(), &offered).unwrap();
    assert_eq!(labcraft_cli::attach::answer_of(&mut stream, Instant::now() + Duration::from_secs(30)), Ok(true));
    drop(stream);
    std::thread::sleep(labcraft_cli::attach::CONNECT_WAIT + Duration::from_millis(500));
    assert!(window.agents.take_kept_offers().is_empty(), "not taken: not kept");
    // Taken: the `initialize` of the client comes at once.
    let mut stream = labcraft_cli::attach::offer(&window.entry(), &offered).unwrap();
    assert_eq!(labcraft_cli::attach::answer_of(&mut stream, Instant::now() + Duration::from_secs(30)), Ok(true));
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "Codex", "version": "1" } } });
    writeln!(stream, "{init}").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let kept = loop {
        let kept = window.agents.take_kept_offers();
        if !kept.is_empty() || Instant::now() > deadline {
            break kept;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(kept, [("Codex".to_owned(), folder)]);
    assert_eq!(window.agents.project(), scratch.folder("a").to_string_lossy());
    drop(stream);
    window.close();
}

/// One wait of 60 s (decision of the owner on #303): the window of the project kept, whose user leaves it, is asked
/// first; then the other window, which takes the agent, within the same wait.
#[test]
fn the_kept_window_left_it_and_the_other_takes_the_agent() {
    let (scratch, _turn) = scratch("kept-left");
    let window_a = Window::open(&scratch, "a", ANSWER_WAIT, leave);
    let window_b = Window::open(&scratch, "b", ANSWER_WAIT, here);
    // Kept for `a` in the settings of `mcp`, not in those of the window: it asks, and its user leaves it.
    let mut mcp = Mcp::start(&scratch, &[&window_a, &window_b], kept(&scratch, "a"), ANSWER_WAIT);
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    assert_eq!(told(&mcp.answer(2)).0, chosen(&scratch.folder("b"), &scratch.folder("thread")));
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(matches!(window_a.close().as_slice(), [Asks::Project { .. }]));
    assert!(matches!(window_b.close().as_slice(), [Asks::Project { .. }, Asks::Connect]));
}

/// The wait does not start again when the other windows are asked after the window of the project kept: with a wait of
/// 1.5 s, the kept one leaving it after 1 s and the other never answering, the server stays headless at 1.5 s, not 2.5 s.
#[test]
fn the_wait_does_not_start_again_for_the_other_windows() {
    let (scratch, _turn) = scratch("one-wait");
    let opened = Instant::now();
    let window_a = Window::open(&scratch, "a", ANSWER_WAIT, move |asks| {
        (matches!(asks, Asks::Project { .. }) && opened.elapsed() >= Duration::from_secs(1)).then_some(Answer::Leave)
    });
    let window_b = Window::open(&scratch, "b", ANSWER_WAIT, silent);
    let mut mcp = Mcp::start(&scratch, &[&window_a, &window_b], kept(&scratch, "a"), Duration::from_millis(1500));
    let asked = Instant::now();
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "thread.lcf" }));
    let (text, _) = told(&mcp.answer(2));
    let took = asked.elapsed();
    assert!(text.starts_with(&headless_note(&scratch)), "{text}");
    assert!(took >= Duration::from_millis(1400) && took < Duration::from_millis(2300), "{took:?}");
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    until_unasked(&window_b, "the other window");
    window_a.close();
    assert!(matches!(window_b.close().as_slice(), [Asks::Project { .. }]), "the other window was asked");
}

/// The test above tells 1.5 s from 2.5 s on the clock: it runs last and alone (`.config/nextest.toml`).
#[test]
fn the_runner_runs_the_measured_wait_last_and_alone() {
    common::in_the_clock_group(Some((
        stringify!(the_wait_does_not_start_again_for_the_other_windows),
        the_wait_does_not_start_again_for_the_other_windows,
    )));
}

/// On Windows the test-group `clock` of `.config/nextest.toml` names this whole binary: renamed or moved, its tests would
/// run beside the others without a word from nextest (`ONE_AT_A_TIME`).
#[test]
fn the_runner_runs_the_tests_of_this_file_last_and_alone_on_windows() {
    let config = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml")).unwrap();
    let filter = format!("filter = 'package({}) & binary({})'", env!("CARGO_PKG_NAME"), env!("CARGO_CRATE_NAME"));
    let block = config.split("[[profile.default.overrides]]").find(|block| block.contains(&filter));
    assert!(
        block.is_some_and(|block| block.contains("platform = 'cfg(windows)'") && block.contains("test-group = 'clock'")),
        "the group `clock` of `.config/nextest.toml` has no `{filter}` for Windows"
    );
}

/// A call of a tool before `initialize` is refused at once (decision of the owner on #303), and no window is asked for
/// it; the `initialize` after it starts the question as usual.
#[test]
fn a_call_before_initialize_is_refused_and_asks_no_window() {
    let (scratch, _turn) = scratch("before-initialize");
    let window = Window::open(&scratch, "a", ANSWER_WAIT, here);
    let mut mcp = Mcp::start(&scratch, &[&window], json!({}), ANSWER_WAIT);
    mcp.call(9, "file_read", json!({ "path": "check_voltage.lcf" }));
    let refused = mcp.answer(9);
    assert_eq!(refused["error"]["code"], -32600, "{refused}");
    assert_eq!(refused["error"]["message"], "send `initialize` first", "{refused}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(window.agents.questions(true).unwrap_or_default().is_empty(), "no window is asked");
    mcp.initialize("Codex");
    mcp.call(2, "file_read", json!({ "path": "check_voltage.lcf" }));
    assert_eq!(told(&mcp.answer(2)).0, chosen(&scratch.folder("a"), &scratch.folder("thread")));
    assert_eq!(mcp.end(), ExitCode::SUCCESS);
    assert!(matches!(window.close().as_slice(), [Asks::Project { .. }, Asks::Connect]));
}
