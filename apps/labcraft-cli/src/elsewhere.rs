//! `labcraft-cli mcp` started elsewhere (mcp.md 1; ide.md 8): with no `--project`, in a folder that no window shows while
//! windows show other projects, the server asks those windows whether the agent works on their project instead.
//!
//! **Before the answer.** The server reads the client as its session would (`labcraft_mcp::read_line` and
//! `labcraft_mcp::message_of`: the same bounds, the same answers to what is wrong) and answers at once what needs no
//! project: `initialize`, whose instructions say that a window may ask, `ping`, `tools/list`, with the tools of a server
//! attached to a window, and every other method as its session would (`method not found`). It keeps the `initialize` of
//! the client and its `notifications/initialized`; a call of a tool before `initialize` is refused, those after it wait,
//! as many as a session lets wait, and a cancellation drops the call it names, the question staying. The question starts with `initialize`, which names the
//! client: the server offers the agent to each window ([`attach::offer`]), or, when the user kept Work here for that
//! client and that folder (`ai.projects`), to the window of that project first, which answers without asking. One wait,
//! [`ASK_WAIT`], from the first window asked. Nothing of the folder it started in is read meanwhile.
//!
//! **The answer.** The first window that answers Work here takes the agent: the server sends it what it kept and what
//! waits, in order, keeps from the client the answer of that `initialize`, which it gave already, and relays from then
//! on; the connections to the other windows close, and their question goes, also for a window that comes late. When
//! every window has left it, or none answered in the wait, a session of its own is made then and serves the same
//! messages; the first result of a tool says so, `tools/list` gives the same tools as before, and a tool of the window
//! that it does not have is `command.not_enabled`.
//!
//! **Threads.** One reads the lines of stdin, one waits for each window; they tell the thread of the server by one channel
//! with no room, so that what waits is never more than what a session holds (mcp.md 5). Once the answer is known, a
//! thread closes the windows that come late and passes the rest on; the thread that reads hands its reader over after the
//! line it is reading, and the server that took the agent reads what was kept, the lines read meanwhile, then that
//! reader.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use labcraft_engine::Session;
use labcraft_mcp::{Line, Message};
use serde_json::{Value, json};

use crate::attach::{self, Elsewhere, Entry, NotAttached};

/// How long the server waits for a window to answer *(proposed)* (mcp.md 1): the wait of the question of the window.
pub const ASK_WAIT: Duration = labcraft_engine::consent::ANSWER_WAIT;

/// What the instructions end with when a window may ask (mcp.md 4).
pub const ASKING: &str = "A window of LabCraft may ask the user whether you work on the project it shows. Your first tool call waits for \
                          that answer, and its result says on which project you work.";

/// What the first result of a tool starts with once the user chose `project` for an agent started in `folder` (mcp.md
/// 4): the window that took it says it.
pub fn chosen(project: &Path, folder: &Path) -> String {
    let (project, folder) = (crate::setup::plain(project), crate::setup::plain(folder));
    format!(
        "You work on `{project}`, which the user chose in LabCraft; you were started in `{folder}`. Paths are from `{project}`: call \
         `project_describe` to see its files."
    )
}

/// Makes the session of its own, when no window takes the agent; why it cannot otherwise (exit 2).
pub type MakeSession = Box<dyn FnOnce() -> Result<Session, labcraft_engine::CommandError> + Send>;

/// What `mcp` started elsewhere has: the folder it started in, the windows of the other projects, the projects kept,
/// and how to make its session of its own, for when no window takes the agent.
pub struct Asking {
    /// The canonical folder it started in.
    pub folder: PathBuf,
    pub windows: Vec<Entry>,
    /// `ai.projects`, as the settings of the user hold it.
    pub projects: Value,
    /// How long it waits for an answer: [`ASK_WAIT`], shorter in the tests.
    pub wait: Duration,
    pub session: MakeSession,
    /// `--allow-hardware` or `--allow-path` was given: attached, it says they are not used.
    pub rights: bool,
    /// The version the server gives at `initialize`.
    pub version: String,
    /// How deep a request may nest: `--max-nesting` and the envelope, as its session would read it.
    pub max_nesting: u32,
}

enum Event {
    Line(Vec<u8>),
    TooLong,
    End,
    /// The reader of stdin, handed over once the answer is known.
    Rest(Box<dyn BufRead + Send>),
    /// A window asks its user: its stream, to close it.
    Asking(usize, TcpStream),
    Here(usize, TcpStream),
    /// A window left it, or did not take the hello: why, when it says something to the user.
    Left(Option<String>),
    /// No process takes the port of that window: its file is left over from a window that did not close.
    NoWindow(usize),
}

/// A call of a tool that waits for the answer: its id and its line.
struct Held {
    id: Value,
    line: Vec<u8>,
}

/// What took the agent.
enum Taken {
    Window(usize, TcpStream),
    Itself,
}

/// Serves `input` and `output` as `mcp` started elsewhere does, until the input closes or the window that took the agent
/// closes the connection.
#[expect(clippy::disallowed_methods, reason = "the command line, never built for WASM")]
pub fn serve(asking: Asking, input: Box<dyn Read + Send>, output: Box<dyn Write + Send>) -> ExitCode {
    // No room: the thread that reads waits for the server to take each line, as a session reads one line at a time.
    let (events, received) = std::sync::mpsc::sync_channel(0);
    let handed = Arc::new(AtomicBool::new(false));
    let (reading, hand) = (events.clone(), handed.clone());
    let pump = std::thread::Builder::new().name("mcp stdin".to_owned()).spawn(move || {
        let mut input: Box<dyn BufRead + Send> = Box::new(BufReader::new(input));
        loop {
            let event = match labcraft_mcp::read_line(&mut input, labcraft_mcp::MAX_REQUEST) {
                Line::Text(line) => Event::Line(line),
                Line::TooLong => Event::TooLong,
                Line::End => Event::End,
            };
            let end = matches!(event, Event::End);
            if reading.send(event).is_err() || end {
                return;
            }
            if hand.load(Ordering::SeqCst) {
                let _ = reading.send(Event::Rest(input));
                return;
            }
        }
    });
    if pump.is_err() {
        return crate::mcp::internal_failure("no thread to read stdin");
    }
    let out = Out::new(output);
    let mut server = Undecided {
        out: out.clone(),
        init: None,
        initialized: None,
        held: Vec::new(),
        asked: None,
        pending: 0,
        streams: Vec::new(),
        gone: Vec::new(),
        client: None,
        kept: None,
        asking,
    };
    let taken = loop {
        let event = match server.deadline() {
            Some(deadline) => match received.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => break Taken::Itself,
                Err(RecvTimeoutError::Disconnected) => Event::End,
            },
            None => received.recv().unwrap_or(Event::End),
        };
        match event {
            Event::Line(line) => server.line(line, &events),
            Event::TooLong => out.fail(&Value::Null, labcraft_mcp::INVALID_REQUEST, labcraft_mcp::too_long(labcraft_mcp::MAX_REQUEST)),
            // The client went before the answer: what waits is dropped, as a session drops it, and the questions go.
            Event::End | Event::Rest(_) => {
                server.close_all(None);
                return ExitCode::SUCCESS;
            }
            Event::Asking(window, stream) => server.streams.push((window, stream)),
            Event::Here(window, stream) => break Taken::Window(window, stream),
            Event::Left(_) | Event::NoWindow(_) => {
                match event {
                    Event::Left(Some(why)) => {
                        let _ = writeln!(std::io::stderr(), "labcraft-cli mcp: {why}");
                    }
                    Event::NoWindow(window) => server.gone.push(window),
                    _ => {}
                }
                server.pending = server.pending.saturating_sub(1);
                if server.pending == 0 {
                    match server.kept.take() {
                        // The window of the project kept did not take it: the others are asked, in the same wait.
                        Some(kept) if server.asking.windows.len() > 1 => server.ask(&events, Some(kept)),
                        _ => break Taken::Itself,
                    }
                }
            }
        }
    };
    handed.store(true, Ordering::SeqCst);
    // Only the thread that reads and the windows still asked hold the channel now.
    drop(events);
    server.take(taken, received)
}

fn wrong_usage(why: &str) -> ExitCode {
    let _ = writeln!(std::io::stderr(), "error: {why}");
    ExitCode::from(2)
}

/// The server before the answer.
struct Undecided {
    out: Out,
    /// The `initialize` of the client, its id and its line, and its `notifications/initialized`.
    init: Option<(Value, Vec<u8>)>,
    initialized: Option<Vec<u8>>,
    held: Vec<Held>,
    /// When the windows were first asked: the one wait starts then.
    asked: Option<Instant>,
    /// The windows that have not answered.
    pending: usize,
    /// The streams of the windows that ask, to close them.
    streams: Vec<(usize, TcpStream)>,
    /// The windows whose port took no connection: left over, and not named to the agent.
    gone: Vec<usize>,
    /// The name of the client, from its `initialize`.
    client: Option<String>,
    /// The window of the project kept for the client in this folder, while it alone is asked.
    kept: Option<usize>,
    asking: Asking,
}

impl Undecided {
    fn deadline(&self) -> Option<Instant> {
        self.asked.map(|asked| asked + self.asking.wait)
    }

    fn answer(&self, id: &Value, result: Value) {
        self.out.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    /// One line of the client, before the answer.
    fn line(&mut self, line: Vec<u8>, events: &SyncSender<Event>) {
        match labcraft_mcp::message_of(&line, self.asking.max_nesting) {
            Message::Nothing => {}
            Message::Wrong { id, code, message } => self.out.fail(&id, code, message),
            Message::Request { id, method, params } => match method.as_str() {
                "initialize" => {
                    let instructions = labcraft_mcp::instructions_before_a_session(Some(ASKING));
                    self.answer(&id, labcraft_mcp::initialize_result(&params, &self.asking.version, &instructions));
                    // The first names the client, and starts the question; it is the one the server that takes the agent is
                    // given.
                    if self.init.is_none() {
                        let name = params.get("clientInfo").and_then(|info| info.get("name")).and_then(Value::as_str);
                        self.client = Some(labcraft_mcp::client_name(name));
                        self.kept = self.kept_window();
                        self.init = Some((id, line));
                        self.ask(events, None);
                    }
                }
                "ping" => self.answer(&id, json!({})),
                "tools/list" => self.answer(&id, labcraft_mcp::tools_list_of_a_window()),
                // The question starts with `initialize`, which names the client: a call before it is refused (mcp.md 1).
                "tools/call" if self.init.is_none() => {
                    self.out.fail(&id, labcraft_mcp::INVALID_REQUEST, "send `initialize` first".to_owned());
                }
                "tools/call" => self.hold(id, line),
                other => self.out.fail(&id, labcraft_mcp::METHOD_NOT_FOUND, labcraft_mcp::no_method(other)),
            },
            Message::Notification { method, params } => match method.as_str() {
                "notifications/initialized" if self.init.is_some() && self.initialized.is_none() => self.initialized = Some(line),
                // A cancellation drops the call it names, and the question stays (mcp.md 1).
                "notifications/cancelled" => {
                    if let Some(request) = params.get("requestId") {
                        self.held.retain(|held| held.id != *request);
                    }
                }
                // A notification gets no answer, and a session does nothing with another one.
                _ => {}
            },
        }
    }

    /// Keeps a call of a tool until the answer, as a session takes it: the first as the one that runs, the others as
    /// those that wait their turn, as many as a session lets wait; one more is answered "server busy".
    fn hold(&mut self, id: Value, line: Vec<u8>) {
        if let Some((_, waiting)) = self.held.split_first() {
            let bytes: usize = waiting.iter().map(|held| held.line.len()).sum();
            if !labcraft_mcp::may_wait(waiting.len(), bytes, line.len(), labcraft_mcp::MAX_REQUEST) {
                self.out.fail(&id, labcraft_mcp::BUSY, labcraft_mcp::busy(waiting.len(), bytes, labcraft_mcp::MAX_REQUEST));
                return;
            }
        }
        self.held.push(Held { id, line });
    }

    /// The window of the project that `ai.projects` keeps for the client started in this folder, when a window shows it.
    fn kept_window(&self) -> Option<usize> {
        let folder = self.asking.folder.to_string_lossy();
        let client = self.client.as_deref()?;
        let project = labcraft_engine::settings::kept_project(&self.asking.projects, client, &folder)?;
        self.asking.windows.iter().position(|entry| Path::new(&entry.project) == Path::new(project))
    }

    /// Offers the agent to the windows: to the window of the project kept alone, while there is one; to every window but
    /// `but` otherwise. The wait starts with the first.
    #[expect(clippy::disallowed_methods, reason = "the command line, never built for WASM")]
    fn ask(&mut self, events: &SyncSender<Event>, but: Option<usize>) {
        self.asked.get_or_insert_with(Instant::now);
        let deadline = self.deadline().unwrap_or_else(Instant::now);
        let client = self.client.clone().unwrap_or_else(|| labcraft_mcp::client_name(None));
        let folder = self.asking.folder.to_string_lossy().into_owned();
        let kept = if but.is_none() { self.kept } else { None };
        let asked: Vec<usize> = match kept {
            Some(window) => vec![window],
            None => (0..self.asking.windows.len()).filter(|window| Some(*window) != but).collect(),
        };
        self.kept = kept;
        self.pending = asked.len();
        for window in asked {
            let Some(entry) = self.asking.windows.get(window).cloned() else { continue };
            let elsewhere = Elsewhere { client: client.clone(), folder: folder.clone(), kept: kept.is_some() };
            let told = events.clone();
            let spawned = std::thread::Builder::new().name("mcp window".to_owned()).spawn(move || {
                let event = offer(window, &entry, &elsewhere, deadline, &told);
                let _ = told.send(event);
            });
            if spawned.is_err() {
                self.pending = self.pending.saturating_sub(1);
            }
        }
    }

    /// Closes the connections to the windows, but that of `kept`: their question goes.
    fn close_all(&mut self, kept: Option<usize>) {
        for (window, stream) in self.streams.drain(..) {
            if Some(window) != kept {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    /// What took the agent serves it, from what was kept and what waits.
    fn take(mut self, taken: Taken, received: Receiver<Event>) -> ExitCode {
        let chosen = match &taken {
            Taken::Window(window, _) => Some(*window),
            Taken::Itself => None,
        };
        self.close_all(chosen);
        let mut replay = Vec::new();
        let init_id = self.init.as_ref().map(|(id, _)| id.clone());
        for line in
            self.init.take().map(|(_, line)| line).into_iter().chain(self.initialized.take()).chain(self.held.iter().map(|held| held.line.clone()))
        {
            replay.extend_from_slice(&line);
            replay.push(b'\n');
        }
        // The windows that come late are closed at once, whatever the server that took the agent reads.
        let (forward, forwarded) = std::sync::mpsc::sync_channel(0);
        if std::thread::Builder::new().name("mcp late windows".to_owned()).spawn(move || close_late(&received, &forward)).is_err() {
            return crate::mcp::internal_failure("no thread to close the windows that come late");
        }
        self.out.drop_answer(init_id);
        let input = Replay { pending: replay, at: 0, received: forwarded, rest: None, out: self.out.clone() };
        match taken {
            Taken::Window(_, stream) => {
                if self.asking.rights {
                    let _ = writeln!(std::io::stderr(), "{}", crate::mcp::ASKED_IN_THE_WINDOW);
                }
                let mut output = self.out;
                match attach::relay(stream, Box::new(input), &mut output) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        let _ = writeln!(std::io::stderr(), "error: the window of LabCraft closed the connection: {error}");
                        ExitCode::FAILURE
                    }
                }
            }
            Taken::Itself => {
                // Made now: nothing of the folder it started in was read before. Unmade, each call that waits is told why.
                let session = match (self.asking.session)() {
                    Ok(session) => session,
                    Err(error) => {
                        for held in &self.held {
                            self.out.send(&json!({ "jsonrpc": "2.0", "id": held.id, "result": labcraft_mcp::tool_error(error.clone()) }));
                        }
                        return wrong_usage(&error.message);
                    }
                };
                let shown: Vec<Entry> = (self.asking.windows.iter().enumerate())
                    .filter(|(window, _)| !self.gone.contains(window))
                    .map(|(_, entry)| entry.clone())
                    .collect();
                let note = crate::mcp::note_of(&self.asking.folder, &shown);
                if let Some(note) = &note {
                    let _ = writeln!(std::io::stderr(), "labcraft-cli mcp: {note}");
                }
                let folder = crate::setup::plain(&self.asking.folder);
                let options = labcraft_mcp::Options {
                    viewer: false,
                    version: self.asking.version.clone(),
                    max_request: labcraft_mcp::MAX_REQUEST,
                    note: note.clone(),
                    first_result: note,
                    window_tools: Some(format!(
                        "a tool of a window of LabCraft; no window took this agent, and the server stayed headless on `{folder}`"
                    )),
                };
                let mut input = BufReader::new(input);
                labcraft_mcp::serve(session, &mut input, Box::new(self.out), &options);
                labcraft_engine::runs::let_go();
                ExitCode::SUCCESS
            }
        }
    }
}

/// After the answer: closes each window that comes late, so that its question goes at once, and passes what stdin says
/// on to the server that took the agent, until every thread that tells it has ended.
fn close_late(received: &Receiver<Event>, forward: &SyncSender<Event>) {
    for event in received {
        match event {
            Event::Asking(_, stream) | Event::Here(_, stream) => {
                let _ = stream.shutdown(Shutdown::Both);
            }
            Event::Left(_) | Event::NoWindow(_) => {}
            // The server that took the agent may have ended: what stdin says is then dropped.
            passed => {
                let _ = forward.send(passed);
            }
        }
    }
}

/// Offers the agent to the window of `entry`, and waits for its answer until `deadline` and the time to connect.
fn offer(window: usize, entry: &Entry, elsewhere: &Elsewhere, deadline: Instant, told: &SyncSender<Event>) -> Event {
    let shown = crate::setup::plain(Path::new(&entry.project));
    match attach::offer(entry, elsewhere) {
        Err(NotAttached::NoWindow) => Event::NoWindow(window),
        Err(NotAttached::Refused(why)) => Event::Left(Some(format!("the window of LabCraft that shows `{shown}` was not asked: {why}"))),
        Ok(mut stream) => {
            // Safe today because `elsewhere::serve` runs only under `labcraft-cli mcp`, which starts no process while
            // this clone is open (`whoami`/`icacls` in `attach::user_only` are window-only). If `mcp` ever spawns a
            // process here, replace `try_clone` with a shared `Arc<TcpStream>` like `libs/net/src/real.rs` (#676, #687).
            if let Ok(clone) = stream.try_clone() {
                let _ = told.send(Event::Asking(window, clone));
            }
            match attach::answer_of(&mut stream, deadline + attach::CONNECT_WAIT) {
                Ok(true) => Event::Here(window, stream),
                Ok(false) | Err(_) => Event::Left(None),
            }
        }
    }
}

/// What the server that took the agent reads: what was kept and what waits, the lines read meanwhile, then the reader of
/// stdin itself. A line too long read meanwhile is answered as a session answers it.
struct Replay {
    pending: Vec<u8>,
    at: usize,
    received: Receiver<Event>,
    rest: Option<Box<dyn BufRead + Send>>,
    out: Out,
}

impl Read for Replay {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if let Some(left) = self.pending.get(self.at..).filter(|left| !left.is_empty()) {
                let count = left.len().min(buffer.len());
                if let (Some(into), Some(from)) = (buffer.get_mut(..count), left.get(..count)) {
                    into.copy_from_slice(from);
                }
                self.at += count;
                return Ok(count);
            }
            if let Some(rest) = &mut self.rest {
                return rest.read(buffer);
            }
            match self.received.recv() {
                Ok(Event::Line(mut line)) => {
                    line.push(b'\n');
                    (self.pending, self.at) = (line, 0);
                }
                Ok(Event::TooLong) => {
                    self.out.fail(&Value::Null, labcraft_mcp::INVALID_REQUEST, labcraft_mcp::too_long(labcraft_mcp::MAX_REQUEST));
                }
                Ok(Event::Rest(rest)) => self.rest = Some(rest),
                Ok(Event::End) | Err(_) => return Ok(0),
                // Closed by the thread that passes the lines on.
                Ok(Event::Asking(..) | Event::Here(..) | Event::Left(_) | Event::NoWindow(_)) => {}
            }
        }
    }
}

/// What goes to the client, one whole line at a time, from the server before the answer, from the server that took the
/// agent, and from [`Replay`]: without the answer of the `initialize` that the client was given already.
#[derive(Clone)]
struct Out(Arc<Mutex<Lines>>);

struct Lines {
    out: Box<dyn Write + Send>,
    /// What came after the last whole line.
    partial: Vec<u8>,
    /// The id of the `initialize` replayed, until its answer went by.
    drop_id: Option<Value>,
}

impl Out {
    fn new(out: Box<dyn Write + Send>) -> Out {
        Out(Arc::new(Mutex::new(Lines { out, partial: Vec::new(), drop_id: None })))
    }

    fn lines(&self) -> std::sync::MutexGuard<'_, Lines> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The first line that comes from now on is dropped when it answers the request `id`.
    fn drop_answer(&self, id: Option<Value>) {
        self.lines().drop_id = id;
    }

    /// One message, as one whole line.
    fn send(&self, message: &Value) {
        let mut line = serde_json::to_vec(message).unwrap_or_default();
        line.push(b'\n');
        let mut lines = self.lines();
        let _ = lines.out.write_all(&line).and_then(|()| lines.out.flush());
    }

    fn fail(&self, id: &Value, code: i64, message: String) {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    }
}

impl Write for Out {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let mut lines = self.lines();
        lines.partial.extend_from_slice(buffer);
        while let Some(end) = lines.partial.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = lines.partial.drain(..=end).collect();
            if let Some(id) = lines.drop_id.take() {
                let answer: Option<Value> = serde_json::from_slice(&line).ok();
                if answer.is_some_and(|answer| answer.get("id") == Some(&id) && answer.get("method").is_none()) {
                    continue;
                }
            }
            lines.out.write_all(&line)?;
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.lines().out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a writer was given, shared with the test; it blocks while `held` is.
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>, Arc<AtomicBool>);

    impl Write for Shared {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            while self.1.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.0.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_answer_of_the_initialize_given_already_is_dropped_and_nothing_else() {
        let written = Shared::default();
        let mut output = Out::new(Box::new(written.clone()));
        output.drop_answer(Some(json!(1)));
        // In pieces, as the window sends it.
        output.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"res").unwrap();
        output.write_all(b"ult\":{}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}\n").unwrap();
        output.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n{\"jsonrpc\"").unwrap();
        // A line of its own goes between two whole lines, never inside one.
        output.fail(&Value::Null, -32600, "too long".to_owned());
        output.write_all(b":\"2.0\",\"id\":3,\"result\":{}}\n").unwrap();
        let text = String::from_utf8(written.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert_eq!(lines[0], "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}");
        assert_eq!(lines[1], "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}");
        assert!(lines[2].contains("too long"), "{text}");
        assert_eq!(lines[3], "{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{}}");
        // A first line that is not that answer goes through.
        let written = Shared::default();
        let mut output = Out::new(Box::new(written.clone()));
        output.drop_answer(Some(json!(1)));
        let notified = b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"id\":1}\n";
        output.write_all(notified).unwrap();
        assert_eq!(written.0.lock().unwrap().as_slice(), notified);
    }

    #[test]
    fn the_agent_is_told_the_project_chosen_and_the_folder_it_started_in() {
        let text = chosen(Path::new("/p/bench"), Path::new("/w/thread"));
        assert_eq!(
            text,
            "You work on `/p/bench`, which the user chose in LabCraft; you were started in `/w/thread`. Paths are from `/p/bench`: call \
             `project_describe` to see its files."
        );
    }

    /// What `serve` is given before the answer, in tests: no window, and a session that cannot be made.
    fn asking(wait: Duration) -> Asking {
        Asking {
            folder: PathBuf::from("/w/thread"),
            windows: Vec::new(),
            projects: Value::Null,
            wait,
            session: Box::new(|| Err(labcraft_engine::CommandError::new("path.not_found", "the root of the project cannot be read: gone"))),
            rights: false,
            version: "test".to_owned(),
            max_nesting: 300,
        }
    }

    /// The messages a writer was given.
    fn messages(written: &Shared) -> Vec<Value> {
        let text = String::from_utf8(written.0.lock().unwrap().clone()).unwrap();
        text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// Review of #303: the calls held take the count a session takes, one that runs and 16 that wait: the 18th is busy.
    #[test]
    fn the_calls_held_are_as_many_as_a_session_takes() {
        let written = Shared::default();
        let mut server = Undecided {
            out: Out::new(Box::new(written.clone())),
            init: None,
            initialized: None,
            held: Vec::new(),
            asked: None,
            pending: 0,
            streams: Vec::new(),
            gone: Vec::new(),
            client: None,
            kept: None,
            asking: asking(ASK_WAIT),
        };
        for id in 1..=18 {
            server.hold(json!(id), b"{}".to_vec());
        }
        assert_eq!(server.held.len(), labcraft_mcp::MAX_WAITING + 1);
        let answered = messages(&written);
        assert_eq!(answered.len(), 1, "{answered:?}");
        assert_eq!((answered[0]["id"].clone(), answered[0]["error"]["code"].clone()), (json!(18), json!(labcraft_mcp::BUSY)));
    }

    /// Stdin that says `lines`, then stays open until `ended`.
    struct Open(std::io::Cursor<Vec<u8>>, Arc<AtomicBool>);

    impl Read for Open {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let read = self.0.read(buffer)?;
            if read > 0 {
                return Ok(read);
            }
            while !self.1.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(0)
        }
    }

    /// Review of #303: when the session of its own cannot be made after the wait, each call held is told why, as a call
    /// that failed, and the server stops (exit 2).
    #[test]
    fn a_session_that_cannot_be_made_tells_each_call_held_why() {
        let lines = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } } }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "file_read", "arguments": { "path": "f.lcf" } } }),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "functions_list", "arguments": {} } }),
        ];
        let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let ended = Arc::new(AtomicBool::new(false));
        let written = Shared::default();
        let code = serve(
            asking(Duration::from_millis(200)),
            Box::new(Open(std::io::Cursor::new(text.into_bytes()), ended.clone())),
            Box::new(written.clone()),
        );
        ended.store(true, Ordering::SeqCst);
        assert_eq!(code, ExitCode::from(2));
        let answered = messages(&written);
        assert_eq!(answered.len(), 3, "{answered:?}");
        for (message, id) in answered.iter().skip(1).zip([2, 3]) {
            assert_eq!(message["id"], id);
            assert_eq!(message["result"]["isError"], true, "{message}");
            assert_eq!(message["result"]["structuredContent"]["error"]["code"], "path.not_found", "{message}");
        }
    }

    /// Pings of 1 MiB without end, counting what was read.
    struct Pings(Arc<std::sync::atomic::AtomicUsize>, Arc<AtomicBool>);

    impl Read for Pings {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.1.load(Ordering::SeqCst) {
                return Ok(0);
            }
            let line = format!("{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{{\"pad\":\"{}\"}}}}\n", "x".repeat(1 << 20));
            let read = self.0.fetch_add(0, Ordering::SeqCst);
            let at = read % line.len();
            let count = (line.len() - at).min(buffer.len());
            buffer[..count].copy_from_slice(&line.as_bytes()[at..at + count]);
            self.0.fetch_add(count, Ordering::SeqCst);
            Ok(count)
        }
    }

    /// Review of #303: a client that does not read what the server writes makes it stop reading, as a session does; what
    /// it read stays near one line, never the hundreds of MiB it sends. No session is made meanwhile.
    #[test]
    fn a_client_that_does_not_read_stops_the_server_reading() {
        let (read, ended, held) =
            (Arc::new(std::sync::atomic::AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(true)));
        let made = Arc::new(AtomicBool::new(false));
        let making = made.clone();
        let asking = Asking {
            folder: PathBuf::from("/w/thread"),
            windows: Vec::new(),
            projects: Value::Null,
            wait: ASK_WAIT,
            session: Box::new(move || {
                making.store(true, Ordering::SeqCst);
                Err(labcraft_engine::CommandError::internal("not in this test"))
            }),
            rights: false,
            version: "test".to_owned(),
            max_nesting: 300,
        };
        let output = Shared(Arc::default(), held.clone());
        let input = Pings(read.clone(), ended.clone());
        let serving = std::thread::spawn(move || serve(asking, Box::new(input), Box::new(output)));
        std::thread::sleep(Duration::from_millis(1500));
        let at_most = 4 * (1 << 20);
        assert!(read.load(Ordering::SeqCst) < at_most, "read {} bytes", read.load(Ordering::SeqCst));
        assert!(!made.load(Ordering::SeqCst), "no session before the answer");
        ended.store(true, Ordering::SeqCst);
        held.store(false, Ordering::SeqCst);
        assert_eq!(serving.join().unwrap(), ExitCode::SUCCESS);
    }
}
