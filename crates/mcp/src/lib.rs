//! L7: the MCP server (`docs/mcp.md`; `docs/architecture.md`, 10.9). JSON-RPC 2.0 over stdio, one message per line, one
//! tool per enabled command of the registry, written by hand over `serde_json`, without an async runtime.
//!
//! **Two threads.** The caller's thread reads requests, bounded as mcp.md 5 says, and answers at once `initialize`,
//! `ping`, `tools/list`, and the tools that act on a run without the session (`run_status`, `run_panel`, `run_set_element`,
//! `run_abort`), so that an agent can always stop what it started. Every other tool call waits its turn in a queue of 16,
//! and a worker that holds the session runs them in order. Progress and cancellation are notifications; every message
//! goes out on the same output, one whole line at a time.
//!
//! **The end.** When the input closes, what waits in the queue is dropped, the request going stops waiting, a run still
//! going is aborted, and [`serve`] returns once its final report is written: its resources are released (spec 8.2).
//!
//! **Whose session.** The server does not own a session (architecture 12.8): an [`Executor`] runs each call, a session of
//! its own when headless ([`serve`]), the session of the window when attached to the IDE ([`serve_with`]), and a
//! [`Gate`] says whether the policy the user gave the client lets a call run (ide.md 8).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

pub mod lines;
mod tools;

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use labcraft_engine::registry::{self, Effect};
use labcraft_engine::workspace::Workspace;
use labcraft_engine::{Author, CommandError, JsonProblem, Runs, Session, Waiter};
use serde_json::{Map, Value as Json, json};

pub use lines::{Line, read_line};
use tools::Tool;

/// The revisions of MCP the server speaks, the latest first (`docs/mcp.md`, 1): not 2025-03-26, which requires batches.
pub const PROTOCOLS: [&str; 2] = ["2025-11-25", "2025-06-18"];

/// A request larger than this is refused before it is parsed *(proposed)* (`docs/mcp.md`, 5): above the 4 MiB of a
/// `file_write`, once quoted in JSON.
pub const MAX_REQUEST: usize = 16 * 1024 * 1024;

/// Levels of nesting a request has beyond `--max-nesting` *(proposed)*: the envelope of JSON-RPC and of the call, so that
/// an argument of any type that `check` accepts can be sent.
pub const NESTING_OF_THE_ENVELOPE: u32 = 16;

/// Requests that wait their turn while one runs *(proposed)*: one more gets "server busy".
pub const MAX_WAITING: usize = 16;

/// The codes of JSON-RPC (`docs/mcp.md`, 3), and the one of a server too busy.
pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
pub const BUSY: i64 = -32000;

/// What the server says of a request whose method it does not have, with [`METHOD_NOT_FOUND`].
pub fn no_method(method: &str) -> String {
    format!("the server has no method `{}`", labcraft_types::cut_text(method))
}

/// What the server says of a line longer than `max` bytes ([`Line::TooLong`]).
pub fn too_long(max: usize) -> String {
    format!("the request is larger than {max} bytes, and was dropped unread")
}

/// What the server says of a request that finds `waiting` requests of `bytes` bytes waiting already, at most
/// [`MAX_WAITING`] requests of `max` bytes in all.
pub fn busy(waiting: usize, bytes: usize, max: usize) -> String {
    format!(
        "server busy: {waiting} requests of {bytes} bytes wait already, and at most {MAX_WAITING} requests of {max} bytes in all wait; send this one again once one is answered"
    )
}

/// Whether one more request of `line` bytes must wait while `waiting` requests of `bytes` bytes wait already: the server is
/// busy otherwise.
pub fn may_wait(waiting: usize, bytes: usize, line: usize, max: usize) -> bool {
    waiting < MAX_WAITING && bytes.saturating_add(line) <= max
}

/// A line of the client, read as the server reads it (`docs/mcp.md`, 3 and 5).
#[derive(Debug, PartialEq)]
pub enum Message {
    /// A line of spaces, an answer of the client, or a notification that is not of JSON-RPC 2.0: nothing to do.
    Nothing,
    /// What is wrong with it, answered with this id, code and message.
    Wrong {
        id: Json,
        code: i64,
        message: String,
    },
    Notification {
        method: String,
        params: Json,
    },
    Request {
        id: Json,
        method: String,
        params: Json,
    },
}

/// Reads a line of the client, `bytes`, nested at most `max_nesting` levels ([`Served::max_nesting`]).
pub fn message_of(bytes: &[u8], max_nesting: u32) -> Message {
    let wrong = |id: &Json, code: i64, message: &str| Message::Wrong { id: id.clone(), code, message: message.to_owned() };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Message::Nothing;
    }
    let Ok(text) = std::str::from_utf8(bytes) else { return wrong(&Json::Null, PARSE_ERROR, "the request is not UTF-8") };
    let message = match labcraft_engine::read_json(text, max_nesting) {
        Ok(message) => message,
        Err(JsonProblem::TooDeep) => {
            return wrong(&Json::Null, INVALID_REQUEST, &format!("the request nests deeper than {max_nesting} levels (`--max-nesting` and 16)"));
        }
        Err(JsonProblem::Malformed(why)) => return wrong(&Json::Null, PARSE_ERROR, &format!("the request is not JSON: {why}")),
    };
    let Json::Object(mut message) = message else {
        let why = if message.is_array() { "a batch of messages is not accepted (MCP from 2025-06-18)" } else { "a message is an object" };
        return wrong(&Json::Null, INVALID_REQUEST, why);
    };
    let id = message.get("id");
    if let Some(id) = id
        && !(id.is_string() || id.is_number())
    {
        return wrong(&Json::Null, INVALID_REQUEST, "the `id` of a request is a string or a number");
    }
    let Some(method) = message.get("method").and_then(Json::as_str) else {
        // An answer of the client, to a request that the server never sends: nothing to do.
        if id.is_some() && (message.contains_key("result") || message.contains_key("error")) {
            return Message::Nothing;
        }
        return wrong(id.unwrap_or(&Json::Null), INVALID_REQUEST, "a request has a `method`");
    };
    if message.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
        // A notification gets no answer, even when it is wrong.
        return match id {
            Some(id) => wrong(id, INVALID_REQUEST, "a message of JSON-RPC 2.0 has `\"jsonrpc\": \"2.0\"`"),
            None => Message::Nothing,
        };
    }
    let (id, method) = (id.cloned(), method.to_owned());
    let params = message.remove("params").unwrap_or_else(|| Json::Object(Map::new()));
    match id {
        None => Message::Notification { method, params },
        Some(id) => Message::Request { id, method, params },
    }
}

/// What the app tells the server.
pub struct Options {
    /// A viewer serves the session: the `view.*` commands are tools too. Headless in M0b.
    pub viewer: bool,
    /// The name and version the server gives at `initialize`.
    pub version: String,
    /// The bound of a request, in bytes: [`MAX_REQUEST`].
    pub max_request: usize,
    /// What the server says of where it works, after its instructions: a project that no window shows (mcp.md 1).
    pub note: Option<String>,
    /// The text that the first result of a tool starts with: on which project the agent of a server started elsewhere
    /// works (mcp.md 1 and 4).
    pub first_result: Option<String>,
    /// Why a tool of the window, which the client was listed while the windows were asked, is not served here: a call of
    /// it is `command.not_enabled`, with this message, and `tools/list` still gives the tools of a window, the same list
    /// for the life of the server (mcp.md 1).
    pub window_tools: Option<String>,
}

impl Default for Options {
    fn default() -> Options {
        Options { viewer: false, version: String::new(), max_request: MAX_REQUEST, note: None, first_result: None, window_tools: None }
    }
}

/// The instructions of the server that serves `served` (`docs/mcp.md`, 4), then `note`.
fn instructions_of(served: &Served, note: Option<&str>) -> String {
    let mut instructions = tools::instructions(&served.tools);
    if let Some(note) = note {
        instructions.push(' ');
        instructions.push_str(note);
    }
    instructions
}

/// The result of `initialize`, whose `params` the client gave: the revision of the protocol, the capabilities, the
/// name and `version` of the server, and `instructions`.
pub fn initialize_result(params: &Json, version: &str, instructions: &str) -> Json {
    let asked = params.get("protocolVersion").and_then(Json::as_str);
    let [latest, _] = PROTOCOLS;
    let protocol = PROTOCOLS.into_iter().find(|protocol| Some(*protocol) == asked).unwrap_or(latest);
    json!({
        "protocolVersion": protocol,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "labcraft", "title": "LabCraft", "version": version },
        "instructions": instructions,
    })
}

/// The result of a call of a tool that `error` refused (`docs/mcp.md`, 3): a failed call that the model reads.
pub fn tool_error(error: CommandError) -> Json {
    tools::result_of(Err(error))
}

/// The result of `tools/list` of a server attached to a window, known without a session: what a client started elsewhere
/// is listed while the windows are asked (mcp.md 1).
pub fn tools_list_of_a_window() -> Json {
    tools_list_of(&tools::tools_of_a_window())
}

fn tools_list_of(tools: &[Tool]) -> Json {
    json!({ "tools": tools.iter().map(tools::listed).collect::<Vec<_>>() })
}

/// The instructions of a server, before a session is made, as a window would give them (`docs/mcp.md`, 4); then `note`.
pub fn instructions_before_a_session(note: Option<&str>) -> String {
    let mut instructions = tools::instructions(&tools::tools_of_a_window());
    if let Some(note) = note {
        instructions.push(' ');
        instructions.push_str(note);
    }
    instructions
}

/// `result`, a result of `tools/call`, with `text` before what it says: a block of text of its own, first, and the field
/// `notice` of its structured content, which some clients give the agent in place of the blocks (`docs/mcp.md`, 4).
fn starting_with(mut result: Json, text: &str) -> Json {
    if let Some(content) = result.get_mut("content").and_then(Json::as_array_mut) {
        content.insert(0, json!({ "type": "text", "text": text }));
    }
    if let Some(structured) = result.get_mut("structuredContent").and_then(Json::as_object_mut) {
        structured.insert("notice".to_owned(), Json::String(text.to_owned()));
    }
    result
}

/// What runs the calls of a client (architecture 12.8): a session of its own, headless, or the session of the window,
/// reached through the control channel. It runs on the worker of the server, one call at a time.
pub trait Executor: Send {
    /// Runs a call of `author`; `waiter` waits for a run in `run.start` and `run.wait`.
    fn execute(&mut self, author: &Author, id: &str, params: &Json, waiter: &dyn Waiter) -> Result<Json, CommandError>;

    /// The input closed and nothing more runs: what the client started is stopped, and its final report waited for.
    fn closed(&mut self, served: &Served);
}

impl Executor for Session {
    fn execute(&mut self, author: &Author, id: &str, params: &Json, waiter: &dyn Waiter) -> Result<Json, CommandError> {
        self.execute_waiting_as(author, id, params, waiter)
    }

    /// A session of its own: a run still going is the client's, and is aborted.
    fn closed(&mut self, served: &Served) {
        let _ = served.runs.execute(&*served.ws, &served.root, "run.abort", &json!({}));
    }
}

/// Whether a call may run now (ide.md 8): headless, every call ([`Open`]); attached to the IDE, by the policy the user
/// gave the client, which may wait for the user's answer. Refused, the call is `agent.not_allowed`.
pub trait Gate: Sync {
    /// The client named itself at `initialize`: the author of its calls from now on, which the gate may change (two
    /// clients of one name attached to a window are `agent` and `agent 2`), and the first connection asks (ide.md 8).
    fn introduce(&self, author: Author) -> Author {
        author
    }

    /// Whether a call that waits its turn may run: it may wait for the user's answer, as long as `waiter` still waits
    /// (a cancelled request, or the end of the input, stops it).
    fn allow(&self, author: &Author, id: &str, params: &Json, waiter: &dyn Waiter) -> Result<(), CommandError>;

    /// Whether a call that the server answers at once (`run.status`, `run.abort`, `run.set_element`) may run: judged
    /// without waiting, so that an agent can always stop what it started (`docs/mcp.md`, 5).
    fn allow_at_once(&self, author: &Author, id: &str, params: &Json) -> Result<(), CommandError>;
}

/// The gate of a server with a session of its own: the agent started it, every call runs (D-18).
pub struct Open;

impl Gate for Open {
    fn allow(&self, _: &Author, _: &str, _: &Json, _: &dyn Waiter) -> Result<(), CommandError> {
        Ok(())
    }

    fn allow_at_once(&self, _: &Author, _: &str, _: &Json) -> Result<(), CommandError> {
        Ok(())
    }
}

/// The effects of a call (commands.md 1), by which a policy judges it (ide.md 8): those of the command, of the one that
/// `commands.execute` runs, of each one of `commands.batch`. `history.undo` and `history.redo` count as `files`. A
/// command that is not known has none: it will fail without running.
pub fn effects_of(id: &str, params: &Json) -> Vec<Effect> {
    let mut effects = Vec::new();
    let mut add = |id: &str| {
        if matches!(id, "history.undo" | "history.redo") {
            effects.push(Effect::Files);
        }
        if let Some(command) = registry::command(id) {
            effects.extend_from_slice(command.effects);
        }
    };
    match id {
        "commands.execute" => add(params.get("id").and_then(Json::as_str).unwrap_or_default()),
        "commands.batch" => {
            for item in params.get("commands").and_then(Json::as_array).into_iter().flatten() {
                add(item.get("id").and_then(Json::as_str).unwrap_or_default());
            }
        }
        other => add(other),
    }
    effects.sort_by_key(|effect| effect.as_str());
    effects.dedup();
    effects
}

/// What the server reads of the session before it serves, and keeps: the tools, the bound of nesting, and what answers
/// the calls on a run that need no session.
#[derive(Clone)]
pub struct Served {
    tools: Vec<Tool>,
    max_nesting: u32,
    pub runs: Runs,
    pub ws: Arc<dyn Workspace>,
    pub root: PathBuf,
}

impl Served {
    /// How deep a request may nest: `--max-nesting` and the envelope.
    pub fn max_nesting(&self) -> u32 {
        self.max_nesting
    }

    /// What `session` serves; `viewer`: a window serves it, and its commands are tools too (`Options::viewer`).
    pub fn of(session: &Session, viewer: bool) -> Served {
        Served {
            tools: tools::tools_of(session, viewer),
            max_nesting: session.config().limits.max_nesting().saturating_add(NESTING_OF_THE_ENVELOPE),
            runs: session.runs(),
            ws: session.shared_workspace(),
            root: session.root().to_path_buf(),
        }
    }
}

/// A tool call that waits its turn, or runs. It keeps the text of its request, read again by the worker: a request of
/// many small values takes far more memory read than as text, so the queue holds text (`docs/mcp.md`, 5).
struct Job {
    id: Json,
    command: &'static str,
    line: Vec<u8>,
    progress: Option<Json>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Job>,
    /// The bytes of the requests waiting, at most the bound of one request.
    waiting_bytes: usize,
    /// The id of the call that runs, and its flag.
    current: Option<(Json, Arc<AtomicBool>)>,
    closing: bool,
}

/// What the two threads share.
struct Shared<'a> {
    out: Mutex<Box<dyn Write + Send + 'a>>,
    /// The output cannot be written any more: the server ends, as when the input closes.
    broken: AtomicBool,
    queue: Mutex<Queue>,
    ready: Condvar,
    runs: Runs,
    /// The author of every call, from the name the client gives at `initialize` (commands.md 9.5).
    author: Mutex<Author>,
    /// What the first result of a tool starts with, until it is sent ([`Options::first_result`]).
    first_result: Mutex<Option<String>>,
}

impl Shared<'_> {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes one message, as one line.
    fn send(&self, message: &Json) {
        let mut line = serde_json::to_string(message).unwrap_or_default();
        line.push('\n');
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        if out.write_all(line.as_bytes()).and_then(|()| out.flush()).is_err() {
            self.broken.store(true, Ordering::SeqCst);
        }
    }

    fn answer(&self, id: &Json, result: Json) {
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    /// Answers a call of a tool: the first one starts with [`Options::first_result`].
    fn answer_tool(&self, id: &Json, result: Json) {
        let first = self.first_result.lock().unwrap_or_else(PoisonError::into_inner).take();
        let result = match first {
            Some(text) => starting_with(result, &text),
            None => result,
        };
        self.answer(id, result);
    }

    fn fail(&self, id: &Json, code: i64, message: impl Into<String>) {
        let message: String = message.into();
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    }
}

/// What waits for a run on behalf of a client: told where it is each second when the call carries a `progressToken`,
/// and stopped by a cancellation or by the end of the input.
struct Client<'s, 'a> {
    shared: &'s Shared<'a>,
    cancelled: &'s AtomicBool,
    token: Option<&'s Json>,
    sent: AtomicU64,
}

impl Waiter for Client<'_, '_> {
    fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn wants_progress(&self) -> bool {
        self.token.is_some()
    }

    fn progress(&self, report: &Json) {
        self.tell(&tools::progress_message(report));
    }

    fn waiting_for_the_user(&self) {
        self.tell("waiting for the user");
    }
}

impl Client<'_, '_> {
    /// A progress notification, when the call carries a `progressToken`.
    fn tell(&self, message: &str) {
        let Some(token) = self.token else { return };
        let progress = self.sent.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.send(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": { "progressToken": token, "progress": progress, "message": message },
        }));
    }
}

/// Serves `session` on `input` and `output` until the input closes. The caller runs it on a thread of
/// `format::STACK_SIZE`, the stack that reading a request as deep as `--max-nesting` allows takes.
pub fn serve(mut session: Session, input: &mut dyn BufRead, output: Box<dyn Write + Send + '_>, options: &Options) {
    let served = Served::of(&session, options.viewer);
    serve_with(&mut session, &served, &Open, input, output, options);
}

/// Serves the calls of a client through `executor`, each first allowed by `gate`, until the input closes; then
/// [`Executor::closed`]. On a thread of `format::STACK_SIZE`, as [`serve`].
pub fn serve_with(
    executor: &mut dyn Executor,
    served: &Served,
    gate: &dyn Gate,
    input: &mut dyn BufRead,
    output: Box<dyn Write + Send + '_>,
    options: &Options,
) {
    let instructions = instructions_of(served, options.note.as_deref());
    let shared = Shared {
        out: Mutex::new(output),
        broken: AtomicBool::new(false),
        queue: Mutex::new(Queue::default()),
        ready: Condvar::new(),
        runs: served.runs.clone(),
        author: Mutex::new(author_of(None)),
        first_result: Mutex::new(options.first_result.clone()),
    };
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("mcp session".to_owned())
            .stack_size(labcraft_format::STACK_SIZE)
            .spawn_scoped(scope, || work(&mut *executor, gate, &shared, served.max_nesting, options.viewer));
        let reader = Reader {
            shared: &shared,
            tools: &served.tools,
            instructions: &instructions,
            max_nesting: served.max_nesting,
            ws: &*served.ws,
            root: &served.root,
            gate,
            options,
        };
        // Closed even if reading panics, so that the worker ends and the scope can join it.
        let closer = Closer(&shared);
        if worker.is_ok() {
            reader.read(input);
        }
        drop(closer);
        if let Ok(worker) = worker {
            let _ = worker.join();
        }
    });
    // The call going has ended: what the client started is stopped, and its final report waited for.
    executor.closed(served);
}

/// Closes the server as it goes away.
struct Closer<'s, 'a>(&'s Shared<'a>);

impl Drop for Closer<'_, '_> {
    fn drop(&mut self) {
        close(self.0);
    }
}

/// The input closed: nothing more runs.
fn close(shared: &Shared<'_>) {
    let mut queue = shared.queue();
    queue.closing = true;
    queue.waiting.clear();
    queue.waiting_bytes = 0;
    if let Some((_, cancelled)) = &queue.current {
        cancelled.store(true, Ordering::SeqCst);
    }
    drop(queue);
    shared.ready.notify_all();
    shared.runs.wake_waiters();
}

/// The worker: the calls of the queue, in order, on the session.
fn work(executor: &mut dyn Executor, gate: &dyn Gate, shared: &Shared<'_>, max_nesting: u32, viewer: bool) {
    loop {
        let job = {
            let mut queue = shared.queue();
            loop {
                if queue.closing {
                    return;
                }
                if let Some(job) = queue.waiting.pop_front() {
                    queue.waiting_bytes = queue.waiting_bytes.saturating_sub(job.line.len());
                    queue.current = Some((job.id.clone(), Arc::clone(&job.cancelled)));
                    break job;
                }
                queue = shared.ready.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let client = Client { shared, cancelled: &job.cancelled, token: job.progress.as_ref(), sent: AtomicU64::new(0) };
        let author = shared.author.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let outcome = match arguments_of(&job.line, max_nesting) {
            Some(arguments) => match not_a_tool(&arguments, job.command, viewer) {
                Some(refused) => Err(refused),
                None => {
                    gate.allow(&author, job.command, &arguments, &client).and_then(|()| executor.execute(&author, job.command, &arguments, &client))
                }
            },
            None => Err(CommandError::internal("a request read once did not read again")),
        };
        shared.queue().current = None;
        // A cancelled request gets no answer (MCP).
        if !job.cancelled.load(Ordering::SeqCst) {
            shared.answer_tool(&job.id, tools::result_of(outcome));
        }
    }
}

/// The author of the calls of a client, from its `clientInfo.name`: an agent, by that name, cut as a message is. A client
/// with no name, or one that takes the name of the user or of an external write, is `agent`, so that a step is never shown
/// as the user's when an agent made it.
fn author_of(name: Option<&str>) -> Author {
    Author::Agent(client_name(name))
}

/// The bytes of a client name that a key of `ai.policies` and `ai.projects` holds (`crates/engine/src/settings.rs`).
const MAX_CLIENT_BYTES: usize = 256;

/// The name of a client, from its `clientInfo.name`, as its calls are signed and as `ai.policies` and `ai.projects` key
/// it: `agent` for none, or for one that takes the name of the user or of an external write. It is cut as a text of a
/// report is, then to at most 256 bytes at a character, ending with `…`, so that the settings can always key it.
pub fn client_name(name: Option<&str>) -> String {
    let name = name.map(str::trim).filter(|name| !name.is_empty() && !["user", "external"].iter().any(|taken| name.eq_ignore_ascii_case(taken)));
    name.map_or_else(|| "agent".to_owned(), |name| cut_to_key(labcraft_types::cut_text(name).into_owned()))
}

/// `name` itself when it holds at most `MAX_CLIENT_BYTES` bytes; otherwise its longest start that leaves room for `…`.
fn cut_to_key(name: String) -> String {
    if name.len() <= MAX_CLIENT_BYTES {
        return name;
    }
    let room = MAX_CLIENT_BYTES - '\u{2026}'.len_utf8();
    let end = name.char_indices().map(|(start, _)| start).take_while(|&start| start <= room).last().unwrap_or(0);
    format!("{}\u{2026}", name.get(..end).unwrap_or_default())
}

/// What `commands_execute` reaches is what a tool would: not a command of the window when no viewer serves the session
/// (section 2).
fn not_a_tool(arguments: &Json, command: &str, viewer: bool) -> Option<labcraft_engine::CommandError> {
    if command != "commands.execute" || viewer {
        return None;
    }
    let id = arguments.get("id").and_then(Json::as_str)?;
    let window = registry::command(id).is_some_and(|command| command.window);
    window.then(|| {
        labcraft_engine::CommandError::new(
            "command.not_enabled",
            format!("`{id}` is a command of the window, which a server with no window does not give"),
        )
    })
}

/// The `arguments` of a call, read again from its request; `{}` when it has none.
fn arguments_of(line: &[u8], max_nesting: u32) -> Option<Json> {
    let text = std::str::from_utf8(line).ok()?;
    let Json::Object(mut message) = labcraft_engine::read_json(text, max_nesting).ok()? else { return None };
    let Some(Json::Object(mut params)) = message.remove("params") else { return None };
    Some(params.remove("arguments").unwrap_or_else(|| Json::Object(Map::new())))
}

/// The thread that reads.
struct Reader<'r, 'a> {
    shared: &'r Shared<'a>,
    tools: &'r [Tool],
    instructions: &'r str,
    max_nesting: u32,
    ws: &'r dyn Workspace,
    root: &'r Path,
    gate: &'r dyn Gate,
    options: &'r Options,
}

impl Reader<'_, '_> {
    fn read(&self, input: &mut dyn BufRead) {
        let mut input = input;
        while !self.shared.broken.load(Ordering::SeqCst) {
            match read_line(&mut input, self.options.max_request) {
                Line::End => return,
                Line::TooLong => self.shared.fail(&Json::Null, INVALID_REQUEST, too_long(self.options.max_request)),
                Line::Text(bytes) => self.take(&bytes),
            }
        }
    }

    /// One line of the input.
    fn take(&self, bytes: &[u8]) {
        match message_of(bytes, self.max_nesting) {
            Message::Nothing => {}
            Message::Wrong { id, code, message } => self.shared.fail(&id, code, message),
            Message::Notification { method, params } => self.notified(&method, &params),
            Message::Request { id, method, params } => self.requested(&id, &method, params, bytes),
        }
    }

    /// A notification gets no answer, even when it is wrong.
    fn notified(&self, method: &str, params: &Json) {
        if method == "notifications/cancelled"
            && let Some(request) = params.get("requestId")
        {
            let mut queue = self.shared.queue();
            let before = queue.waiting.len();
            queue.waiting.retain(|job| job.id != *request);
            queue.waiting_bytes = queue.waiting.iter().map(|job| job.line.len()).sum();
            if queue.waiting.len() == before
                && let Some((current, cancelled)) = &queue.current
                && current == request
            {
                cancelled.store(true, Ordering::SeqCst);
                drop(queue);
                self.shared.runs.wake_waiters();
            }
        }
    }

    fn requested(&self, id: &Json, method: &str, params: Json, line: &[u8]) {
        match method {
            "initialize" => {
                let name = params.get("clientInfo").and_then(|info| info.get("name")).and_then(Json::as_str);
                *self.shared.author.lock().unwrap_or_else(PoisonError::into_inner) = self.gate.introduce(author_of(name));
                self.shared.answer(id, initialize_result(&params, &self.options.version, self.instructions));
            }
            "ping" => self.shared.answer(id, json!({})),
            // A server started elsewhere lists the tools of a window for its whole life (`listChanged: false`).
            "tools/list" if self.options.window_tools.is_some() => self.shared.answer(id, tools_list_of_a_window()),
            "tools/list" => self.shared.answer(id, tools_list_of(self.tools)),
            "tools/call" => self.call(id, params, line),
            _ => self.shared.fail(id, METHOD_NOT_FOUND, no_method(method)),
        }
    }

    fn call(&self, id: &Json, mut params: Json, line: &[u8]) {
        let Some(name) = params.get("name").and_then(Json::as_str) else {
            return self.shared.fail(id, INVALID_PARAMS, "`tools/call` names its tool in `name`");
        };
        let Some(tool) = self.tools.iter().find(|tool| tool.name == name) else {
            // A tool of the window, listed while the windows were asked, on a server that stayed on its folder.
            if let Some(why) = &self.options.window_tools
                && tools::tools_of_a_window().iter().any(|tool| tool.name == name)
            {
                let refused = CommandError::new("command.not_enabled", format!("`{}`: {why}", labcraft_types::cut_text(name)));
                return self.shared.answer_tool(id, tools::result_of(Err(refused)));
            }
            let names: Vec<&str> = self.tools.iter().map(|tool| tool.name.as_str()).collect();
            let message = format!("no tool is named `{}`{}", labcraft_types::cut_text(name), labcraft_engine::error::did_you_mean(name, &names));
            return self.shared.fail(id, INVALID_PARAMS, message);
        };
        let at_once = tool.command.at_once;
        let command = tool.command.id;
        let progress = params.get("_meta").and_then(|meta| meta.get("progressToken")).filter(|token| token.is_string() || token.is_number()).cloned();
        // Wrong arguments are the command's to judge, and come back as a failed call that the model reads (SEP-1303).
        let arguments = params.as_object_mut().and_then(|params| params.remove("arguments"));
        // Answered on the thread that reads requests, never queued, so that an agent can always stop what it started
        // (`docs/mcp.md`, 5): the registry says which (architecture 12.5). They wait on the run, never on the session.
        if at_once {
            let arguments = arguments.unwrap_or_else(|| Json::Object(Map::new()));
            let author = self.shared.author.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let outcome = self
                .gate
                .allow_at_once(&author, command, &arguments)
                .and_then(|()| self.shared.runs.execute(self.ws, self.root, command, &arguments));
            return self.shared.answer_tool(id, tools::result_of(outcome));
        }
        // The worker reads the request again: what was read here goes before the request waits.
        drop(arguments);
        drop(params);
        let mut queue = self.shared.queue();
        if !may_wait(queue.waiting.len(), queue.waiting_bytes, line.len(), self.options.max_request) {
            let message = busy(queue.waiting.len(), queue.waiting_bytes, self.options.max_request);
            drop(queue);
            return self.shared.fail(id, BUSY, message);
        }
        queue.waiting_bytes += line.len();
        queue.waiting.push_back(Job { id: id.clone(), command, line: line.to_vec(), progress, cancelled: Arc::new(AtomicBool::new(false)) });
        drop(queue);
        self.shared.ready.notify_all();
    }
}

#[cfg(test)]
mod tests;
