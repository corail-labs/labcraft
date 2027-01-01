//! Runs as tasks (`docs/commands.md`, sections 4 and 6.4; `docs/architecture.md`, 10.8). `run.start` judges the run on
//! the caller's thread, then runs it on a thread of its own and waits for it up to `wait`; one run at a time per session,
//! the reports of the last 16 kept. **A caller waits on the run, not in the session**: [`Runs`] is shared, and `run.wait`,
//! `run.status` and `run.abort` reach it through [`Runs::execute`] without the session, so an MCP server can answer them
//! while another request is waiting.
//!
//! Without threads (WASM), the commands of runs are not enabled, and [`run_to_end`] runs one on the caller's thread: the
//! same judging, the same run and the same report (decision of the owner, 2026-11-10).

// Without threads, what keeps runs as tasks is not used.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

pub(crate) mod convert;
mod json_text;
mod parts;
mod prepare;
mod read;
mod replay;
mod task;

#[cfg(test)]
pub(crate) use task::LABCRAFT_GITIGNORE;
pub use task::labcraft_folder;
pub(crate) use task::{hold, in_place, lock_of, own_folder, trace_path};
#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use labcraft_ir::Program;
use labcraft_runtime::run::{AbortBy, PanelStore, Pool, QueueStore, Wake};
use labcraft_types::Interner;
use serde_json::{Value as Json, json};

pub use prepare::{CommandLine, Outside};
pub use task::{Clock, Still, let_go};

use crate::error::CommandError;
#[cfg(not(target_arch = "wasm32"))]
use crate::history::Author;
use crate::params::{self, Params};
use crate::registry;
use crate::session::Session;
#[cfg(not(target_arch = "wasm32"))]
use prepare::with_line;
use prepare::{Ready, given, prepare, wait_param};
use task::{Alone, Finished, Request, Steer, execute};

/// The reports a session keeps *(proposed)*: an older id is `run.unknown`.
pub const KEPT_RUNS: usize = 16;

/// How long `run.status` waits for a run to say where it is, in milliseconds, before it answers with what it knows.
#[cfg(not(target_arch = "wasm32"))]
const PROGRESS_WAIT_MS: u64 = 250;

/// Numbers the sessions of a process, so that two of them never name a `.partial` alike (commands.md 8).
static SESSIONS: AtomicU64 = AtomicU64::new(1);

/// Whoever waits for a run in `run.start` or `run.wait`, as the MCP server does for a client (`docs/mcp.md`, 4): told
/// where the run is each second of the wait, if it asks, and able to stop waiting, the run going on. The wait asks
/// [`Waiter::stopped`] each time the runs change and each second; [`Runs::wake_waiters`] makes it ask at once.
pub trait Waiter: Sync {
    /// The caller no longer waits (a cancelled request): the wait ends with where the run is.
    fn stopped(&self) -> bool {
        false
    }

    /// Whether [`Waiter::progress`] is wanted, which costs asking the run where it is.
    fn wants_progress(&self) -> bool {
        false
    }

    /// Each second of the wait, where the run is: the report `running` of `run.status`.
    fn progress(&self, _report: &Json) {}

    /// Each second that a call of an agent waits for the end of a gesture of the user (architecture 12.5).
    fn waiting_for_the_user(&self) {}
}

/// A caller that waits to the end of `wait`, and is told nothing.
pub struct Patient;

impl Waiter for Patient {}

/// How long the wait goes before it tells a [`Waiter`] where the run is, in milliseconds.
#[cfg(not(target_arch = "wasm32"))]
const PROGRESS_EVERY_MS: u64 = 1000;

/// The runs of a session, shared with whoever waits for them.
#[derive(Clone, Default)]
pub struct Runs {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    /// The number of the session in its process.
    session: u64,
    /// The threads for the work of native calls that blocks, in real time (decision of the owner, 2026-11-11).
    pool: Pool,
}

impl Default for Shared {
    fn default() -> Self {
        Shared { state: Mutex::default(), changed: Condvar::new(), session: SESSIONS.fetch_add(1, Ordering::Relaxed), pool: Pool::default() }
    }
}

#[derive(Default)]
struct State {
    /// The number of the last run given: `r1`, `r2`…
    count: u64,
    going: Option<Arc<Going>>,
    /// The last runs that ended, the newest last.
    ended: VecDeque<Ended>,
    /// The run whose trace is the last of its file, by the file from the root.
    traces: HashMap<String, String>,
    /// The panel and the queues of the last run that ran, kept until the next run (commands.md 9.9).
    panel: Option<Shown>,
}

/// The panel of a run, as `run.panel` reads it, and its queues, as `run.queues` does: their stores, and what writes their answers.
#[derive(Clone)]
struct Shown {
    run: String,
    store: PanelStore,
    queues: QueueStore,
    program: Arc<Program>,
    names: Arc<Interner>,
}

/// What names the `.partial` of a run: its process and its session (commands.md 8).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tag {
    pub process: u32,
    pub session: u64,
}

/// A run going, from the moment its id is given: `run.status` and `run.abort` reach it while it is judged.
struct Going {
    id: String,
    function: String,
    /// `file`, `inline` or `none`.
    trace: &'static str,
    /// Its `.partial` from the root, with `trace: file`, once `prepare` has found its folder.
    partial: Mutex<Option<String>>,
    abort: Mutex<Option<AbortBy>>,
    /// The grace period ended from outside: a second Ctrl-C.
    grace_over: AtomicBool,
    wanted: AtomicBool,
    /// The last `running` report it wrote, and how many it wrote.
    progress: Mutex<(Json, u64)>,
    /// `mode: "real_time"`: only such a run takes `run.set_element`.
    real_time: bool,
    /// Wakes its scheduler when something reaches it from outside.
    wake: Wake,
    /// The settings of `run.set_element` on their way, and their answers.
    live: Mutex<LiveQueue>,
    /// Settings wait in `live`: the run looks there only then.
    live_waiting: AtomicBool,
    shared: Arc<Shared>,
    /// The question of the window, for a run of an agent: an abort takes its question away (io.md 4).
    consent: Mutex<Option<Arc<dyn labcraft_runtime::io::Consent>>>,
}

/// What a session has of a run whose panel or queues are read.
enum Kept {
    /// Its stores, and whether it ended.
    Shown(Shown, bool),
    /// It is still judged, and has none yet.
    Judged(String),
}

/// The settings of `run.set_element` given to a run, which it takes between two nodes, and what it answered for each.
#[derive(Default)]
struct LiveQueue {
    requests: Vec<Request>,
    /// The run ended: no more settings.
    closed: bool,
    replies: HashMap<u64, Result<Json, CommandError>>,
    next: u64,
}

impl Steer for Going {
    fn abort(&self) -> Option<AbortBy> {
        self.abort.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn wants_progress(&self) -> bool {
        self.wanted.swap(false, Ordering::SeqCst)
    }

    fn grace_over(&self) -> bool {
        self.grace_over.load(Ordering::SeqCst)
    }

    fn progress(&self, report: Json) {
        let mut progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        progress.0 = report;
        progress.1 += 1;
        drop(progress);
        self.shared.changed.notify_all();
    }

    fn wake(&self) -> Wake {
        self.wake.clone()
    }

    fn live(&self) -> Vec<Request> {
        if !self.live_waiting.swap(false, Ordering::SeqCst) {
            return Vec::new();
        }
        std::mem::take(&mut self.live.lock().unwrap_or_else(PoisonError::into_inner).requests)
    }

    fn close_live(&self) -> Vec<Request> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.closed = true;
        std::mem::take(&mut live.requests)
    }

    fn reply(&self, tag: u64, reply: Result<Json, CommandError>) {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).replies.insert(tag, reply);
        // Through the lock of the state, so that a caller that has just found no answer is already waiting.
        drop(self.shared.lock());
        self.shared.changed.notify_all();
    }
}

impl Going {
    fn new(id: &str, function: &str, shared: &Arc<Shared>, trace: &'static str, real_time: bool) -> Going {
        // What `run.status` says while the run is judged.
        let judged = json!({
            "schema": "labcraft-run/1", "status": "running", "run": id, "function": function, "mode": mode_name(real_time), "outputs": [],
            "clock": clock_zero(real_time), "resources": { "opened": 0, "open": [], "leaked": [] }, "loops": []
        });
        Going {
            id: id.to_owned(),
            function: function.to_owned(),
            trace,
            partial: Mutex::new(None),
            abort: Mutex::new(None),
            grace_over: AtomicBool::new(false),
            wanted: AtomicBool::new(false),
            progress: Mutex::new((judged, 0)),
            real_time,
            wake: Wake::default(),
            live: Mutex::default(),
            live_waiting: AtomicBool::new(false),
            shared: Arc::clone(shared),
            consent: Mutex::new(None),
        }
    }

    /// Asks the run to abort, and takes its question away, if one waits: in deterministic mode the thread of the run is
    /// the one that waits for the answer, and would not see the abort until it came.
    fn ask_abort(&self, by: AbortBy) {
        *self.abort.lock().unwrap_or_else(PoisonError::into_inner) = Some(by);
        self.wake.wake();
        self.withdraw_question();
    }

    /// Takes the question of the run away, if one waits, and refuses those it would still ask: it is aborted, or it
    /// ended, for any reason (a fault, a timeout), while the work of a call may still wait for an answer (io.md 4).
    fn withdraw_question(&self) {
        let consent = self.consent.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(consent) = consent {
            consent.withdraw(&self.id);
        }
    }

    /// As the run ends: the settings it never took are answered, and no more are taken.
    fn close(&self) {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        live.closed = true;
        for request in std::mem::take(&mut live.requests) {
            live.replies.insert(request.tag, Err(unknown(format!("`{}` ended before it took the setting", self.id))));
        }
    }
}

fn mode_name(real_time: bool) -> &'static str {
    if real_time { "real_time" } else { "deterministic" }
}

/// `clock` of a report before its run starts (commands.md 7): `simulated_ms` in deterministic mode only.
fn clock_zero(real_time: bool) -> Json {
    if real_time { json!({ "real_ms": 0 }) } else { json!({ "simulated_ms": 0.0, "real_ms": 0 }) }
}

/// A run that ended.
struct Ended {
    id: String,
    function: String,
    /// As text: a report held as a tree of JSON takes many times its text.
    report: Arc<str>,
    /// The text of each output, for the human form of the command line.
    texts: Vec<Option<String>>,
    /// Its trace file, from the root, if it wrote one.
    trace_file: Option<String>,
    /// `file`, `inline` or `none`.
    trace: &'static str,
}

/// Which run a command acts on.
enum Found {
    Going(Arc<Going>),
    Ended(Arc<str>),
}

fn parsed(report: &str) -> Json {
    serde_json::from_str(report).unwrap_or(Json::Null)
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    /// The run of this id, or without one the run going, or else the last that ended.
    fn find(&self, id: Option<&str>) -> Result<Found, CommandError> {
        match id {
            Some(id) => {
                if let Some(going) = self.going.as_ref().filter(|going| going.id == id) {
                    return Ok(Found::Going(Arc::clone(going)));
                }
                match self.ended.iter().find(|ended| ended.id == id) {
                    Some(ended) => Ok(Found::Ended(Arc::clone(&ended.report))),
                    None => Err(unknown(format!("this session knows no run `{id}`: it keeps its last {KEPT_RUNS} runs"))),
                }
            }
            None => match (&self.going, self.ended.back()) {
                (Some(going), _) => Ok(Found::Going(Arc::clone(going))),
                (None, Some(ended)) => Ok(Found::Ended(Arc::clone(&ended.report))),
                (None, None) => Err(unknown("this session has run nothing yet")),
            },
        }
    }

    fn end(&mut self, going: &Going, finished: Finished, trace: &'static str) {
        going.close();
        if self.going.as_ref().is_some_and(|current| current.id == going.id) {
            self.going = None;
        }
        if let Some(file) = &finished.trace_file {
            self.traces.insert(file.clone(), going.id.clone());
        }
        if self.ended.len() >= KEPT_RUNS {
            self.ended.pop_front();
        }
        self.ended.push_back(Ended {
            id: going.id.clone(),
            function: going.function.clone(),
            report: Arc::from(finished.report.to_string()),
            texts: finished.texts,
            trace_file: finished.trace_file,
            trace,
        });
    }
}

pub(crate) fn unknown(message: impl Into<String>) -> CommandError {
    CommandError::new("run.unknown", message)
}

fn trace_name(mode: prepare::TraceMode) -> &'static str {
    match mode {
        prepare::TraceMode::File => "file",
        prepare::TraceMode::Inline => "inline",
        prepare::TraceMode::None => "none",
    }
}

impl Runs {
    /// The commands of runs that need no session: `run.wait`, `run.status`, `run.panel`, `run.queues`, `run.abort`, `run.set_element` and `run.trace`, judged against
    /// the registry and bounded as [`Session::execute`] bounds a result. `run.trace` reads through the workspace.
    pub fn execute(&self, ws: &dyn crate::workspace::Workspace, root: &std::path::Path, id: &str, params: &Json) -> Result<Json, CommandError> {
        self.execute_waiting(ws, root, id, params, &Patient)
    }

    /// As [`Runs::execute`], with whoever waits in `run.wait`: told where the run is each second, and able to stop
    /// waiting (`docs/mcp.md`, 4). An agent attached to the IDE waits here, off the thread of the window's session.
    pub fn execute_waiting(
        &self,
        ws: &dyn crate::workspace::Workspace,
        root: &std::path::Path,
        id: &str,
        params: &Json,
        waiter: &dyn Waiter,
    ) -> Result<Json, CommandError> {
        let Some(command) = registry::command(id).filter(|command| {
            matches!(command.id, "run.wait" | "run.status" | "run.panel" | "run.queues" | "run.abort" | "run.trace" | "run.set_element")
        }) else {
            return Err(CommandError::new("command.unknown", format!("`{id}` is not a command of runs that answers without the session")));
        };
        if let Some(planned) = not_enabled_here() {
            return Err(CommandError::new("command.not_enabled", format!("`{id}` is not enabled: {planned}")));
        }
        let params = params::judge(command, params)?;
        // A panic is caught here as the session catches one (commands.md 3): the caller holds no session to do it.
        crate::panics::guarded(id, || self.dispatch(ws, root, command.id, &params, 64, waiter)).unwrap_or_else(Err)
    }

    /// Makes every wait ask its [`Waiter`] at once whether it still waits: a request was cancelled. The lock is taken
    /// first, so that a wait that has just found its waiter still waiting is waiting on the condition when it is told.
    pub fn wake_waiters(&self) {
        let state = self.shared.lock();
        drop(state);
        self.shared.changed.notify_all();
    }

    pub(crate) fn dispatch(
        &self,
        ws: &dyn crate::workspace::Workspace,
        root: &std::path::Path,
        id: &str,
        params: &Params,
        max_nesting: u32,
        waiter: &dyn Waiter,
    ) -> Result<Json, CommandError> {
        let run = params.str("run");
        match id {
            "run.wait" => self.wait(run, wait_param(params, max_nesting)?, waiter),
            "run.status" => self.status(run),
            "run.panel" => self.panel(run, params.u64("since").unwrap_or(0)),
            "run.queues" => self.queues(run),
            "run.abort" => self.abort(run),
            "run.set_element" => self.set_element(run, params),
            "run.trace" => read::trace(self, ws, root, params),
            other => Err(CommandError::internal(format!("`{other}` is no command of runs"))),
        }
    }

    /// The report of the run when it ends within `wait_ns`, or `running`.
    fn wait(&self, id: Option<&str>, wait_ns: i64, waiter: &dyn Waiter) -> Result<Json, CommandError> {
        let found = self.shared.lock().find(id)?;
        match found {
            Found::Ended(report) => Ok(parsed(&report)),
            Found::Going(going) => Ok(self.wait_for(&going, wait_ns, waiter)),
        }
    }

    /// Waits for a run going, on its own condition, up to `wait_ns` of real time: the session goes on answering meanwhile.
    /// Each second from the start, the waiter is told where the run is if it asks, and the wait ends early if it stopped
    /// waiting. A run that went away without a report, refused as it was judged, ends the wait with what it last said.
    #[cfg(not(target_arch = "wasm32"))]
    #[expect(clippy::disallowed_methods, reason = "the wait of a run, never built for WASM, where the clock traps")]
    fn wait_for(&self, going: &Arc<Going>, wait_ns: i64, waiter: &dyn Waiter) -> Json {
        let start = std::time::Instant::now();
        let deadline = start + std::time::Duration::from_nanos(u64::try_from(wait_ns).unwrap_or(0));
        let every = std::time::Duration::from_millis(PROGRESS_EVERY_MS);
        let mut tick = start + every;
        loop {
            let now = std::time::Instant::now();
            let slice = deadline.min(tick).saturating_duration_since(now);
            let state = self.shared.lock();
            let going_on = |state: &mut State| state.going.as_ref().is_some_and(|current| current.id == going.id) && !waiter.stopped();
            let (state, _) = self.shared.changed.wait_timeout_while(state, slice, going_on).unwrap_or_else(PoisonError::into_inner);
            if let Some(ended) = state.ended.iter().find(|ended| ended.id == going.id) {
                return parsed(&ended.report);
            }
            let gone = !state.going.as_ref().is_some_and(|current| current.id == going.id);
            drop(state);
            if gone || waiter.stopped() || std::time::Instant::now() >= deadline {
                return self.progress_of(going);
            }
            if std::time::Instant::now() < tick {
                continue;
            }
            tick += every;
            if waiter.wants_progress() {
                let report = self.progress_of(going);
                if report.get("status").and_then(Json::as_str) != Some("running") {
                    return report;
                }
                waiter.progress(&report);
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn wait_for(&self, going: &Arc<Going>, _: i64, _: &dyn Waiter) -> Json {
        self.progress_of(going)
    }

    /// Asks the run where it is, and waits a little for its answer; the last one it gave otherwise.
    fn progress_of(&self, going: &Arc<Going>) -> Json {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let seen = going.progress.lock().unwrap_or_else(PoisonError::into_inner).1;
            going.wanted.store(true, Ordering::SeqCst);
            going.wake.wake();
            let state = self.shared.lock();
            let wait = std::time::Duration::from_millis(PROGRESS_WAIT_MS);
            let (state, _) = self
                .shared
                .changed
                .wait_timeout_while(state, wait, |state| {
                    let going_on = state.going.as_ref().is_some_and(|current| current.id == going.id);
                    going_on && going.progress.lock().unwrap_or_else(PoisonError::into_inner).1 == seen
                })
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(ended) = state.ended.iter().find(|ended| ended.id == going.id) {
                return parsed(&ended.report);
            }
        }
        going.progress.lock().unwrap_or_else(PoisonError::into_inner).0.clone()
    }

    fn status(&self, id: Option<&str>) -> Result<Json, CommandError> {
        let found = self.shared.lock().find(id)?;
        match found {
            Found::Ended(report) => Ok(parsed(&report)),
            Found::Going(going) => Ok(self.progress_of(&going)),
        }
    }

    /// Aborts the run going (spec 8.2) and waits for its final report; a run that ended is left as it is.
    fn abort(&self, id: Option<&str>) -> Result<Json, CommandError> {
        let found = self.shared.lock().find(id)?;
        match found {
            Found::Ended(report) => Ok(parsed(&report)),
            Found::Going(going) => {
                going.ask_abort(AbortBy::Request);
                loop {
                    let report = self.wait_for(&going, prepare::WAIT_MAX_NS, &Patient);
                    if report.get("status").and_then(Json::as_str) != Some("running") {
                        return Ok(report);
                    }
                    // Refused as it was judged, after this abort found it: it never ran, and has no report.
                    let state = self.shared.lock();
                    let gone = !state.going.as_ref().is_some_and(|current| current.id == going.id);
                    if gone && !state.ended.iter().any(|ended| ended.id == going.id) {
                        return Err(unknown(format!("`{}` was refused before it ran, and has no report: `run.start` gave why", going.id)));
                    }
                }
            }
        }
    }

    /// The elements of the panel of a run that changed after `since` (commands.md 9.9): a copy of its store, written outside its
    /// lock, so that the run never waits for it. A run still judged has no panel yet, and gives none.
    fn panel(&self, id: Option<&str>, since: u64) -> Result<Json, CommandError> {
        let shown = match self.shown(id, "panel")? {
            Kept::Shown(shown, _) => shown,
            Kept::Judged(run) => return Ok(json!({ "run": run, "seq": since, "ended": false, "more": false, "elements": [] })),
        };
        let read = shown.store.read(since, labcraft_runtime::report::RESULT_MAX);
        let answer = labcraft_runtime::report::panel_answer(&shown.program, &shown.names, &shown.run, &read, labcraft_runtime::report::RESULT_MAX);
        serde_json::from_str(&answer).map_err(|error| CommandError::internal(format!("the answer of `run.panel` is not JSON: {error}")))
    }

    /// The queues of a run (commands.md 6.4), those open with how many values each holds: a copy of its store, which the run never
    /// waits for. A run still judged has made none.
    fn queues(&self, id: Option<&str>) -> Result<Json, CommandError> {
        let (shown, ended) = match self.shown(id, "queues")? {
            Kept::Shown(shown, ended) => (shown, ended),
            Kept::Judged(run) => return Ok(json!({ "run": run, "ended": false, "made": 0, "open": [] })),
        };
        let read = shown.queues.read(labcraft_runtime::report::CHANNELS_MAX);
        let answer = labcraft_runtime::report::queues_answer(&shown.program, &shown.names, &shown.run, ended, &read);
        serde_json::from_str(&answer).map_err(|error| CommandError::internal(format!("the answer of `run.queues` is not JSON: {error}")))
    }

    /// What is kept of the run `id`, or of the last one, to read its panel or its queues (`what`).
    fn shown(&self, id: Option<&str>, what: &str) -> Result<Kept, CommandError> {
        let state = self.shared.lock();
        let going = state.going.as_ref().map(|going| going.id.clone());
        let Some(run) = id.map(str::to_owned).or_else(|| going.clone()).or_else(|| state.panel.as_ref().map(|shown| shown.run.clone())) else {
            return Err(unknown("this session has run nothing yet"));
        };
        let shown = state.panel.clone().filter(|shown| shown.run == run);
        drop(state);
        let is_going = going.as_deref() == Some(run.as_str());
        match shown {
            Some(shown) => Ok(Kept::Shown(shown, !is_going)),
            None if is_going => Ok(Kept::Judged(run)),
            None => Err(unknown(format!(
                "the {what} of `{run}` {} not kept: a session keeps the {what} of its last run, until the next one",
                if what == "panel" { "is" } else { "are" }
            ))),
        }
    }

    /// Sets a panel element of the run going, in real time (commands.md 6.4): the run judges it as `set` is judged, applies it
    /// between two nodes, and the answer is its entry of `panel`, with `applied: false` when the run ended first.
    fn set_element(&self, id: Option<&str>, params: &Params) -> Result<Json, CommandError> {
        let going = match self.shared.lock().find(id)? {
            Found::Going(going) => going,
            Found::Ended(_) => return Err(unknown("no run is going: `run.set_element` sets an element of a run while it goes")),
        };
        if !going.real_time {
            let message = format!(
                "`{}` runs in deterministic mode, where the time a call arrives would date the change: give it to `run.start` in `set`, at its time on the simulated clock",
                going.id
            );
            return Err(CommandError::new("command.not_enabled", message));
        }
        let element = params.str("element").unwrap_or_default().to_owned();
        let value = params.get("value").cloned().unwrap_or(Json::Null);
        let tag = {
            let mut live = going.live.lock().unwrap_or_else(PoisonError::into_inner);
            if live.closed {
                // The run takes no more settings and is writing its report: answered once it has ended, as if the setting
                // came just after, so that `run.status` never says `running` after this answer.
                drop(live);
                let mut state = self.shared.lock();
                while state.going.as_ref().is_some_and(|current| current.id == going.id) {
                    state = self.shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
                return Err(unknown("no run is going: `run.set_element` sets an element of a run while it goes"));
            }
            live.next += 1;
            let tag = live.next;
            live.requests.push(Request { tag, element, value });
            tag
        };
        going.live_waiting.store(true, Ordering::SeqCst);
        going.wake.wake();
        let answered = |going: &Going| going.live.lock().unwrap_or_else(PoisonError::into_inner).replies.remove(&tag);
        let mut state = self.shared.lock();
        loop {
            if let Some(reply) = answered(&going) {
                return reply;
            }
            // A run that ended without answering (a bug of the runtime, caught) leaves the setting unapplied.
            if !state.going.as_ref().is_some_and(|current| current.id == going.id) {
                drop(state);
                return answered(&going).unwrap_or_else(|| Err(unknown(format!("`{}` ended before it took the setting", going.id))));
            }
            state = self.shared.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The text of each output of a run that ended, as the language writes a constant (cli.md 6.7), in the order of the
    /// signature; `None` for one that has no text, which holds a session or a function.
    pub fn output_texts(&self, id: &str) -> Option<Vec<Option<String>>> {
        self.shared.lock().ended.iter().find(|ended| ended.id == id).map(|ended| ended.texts.clone())
    }

    /// Aborts the run going, if one is, as when the client goes away (commands.md 4): its report is kept.
    pub fn abort_going(&self) {
        if let Some(going) = self.shared.lock().going.clone() {
            going.ask_abort(AbortBy::Interrupt);
        }
    }

    /// Ends the grace period of the run going, aborted or not yet (a second Ctrl-C, cli.md 6.5): the native calls still
    /// going are abandoned at once, and their resources reported as leaked. The report is still written.
    pub fn end_grace(&self) {
        if let Some(going) = self.shared.lock().going.clone() {
            going.grace_over.store(true, Ordering::SeqCst);
            going.wake.wake();
        }
    }

    /// The trace of a run, to read, from the root: the file of the run while it is the last of its file, the `.partial`
    /// of the run going, or why there is none. `last` is the file of a function that `run.trace` names.
    pub(crate) fn trace_of(&self, id: Option<&str>, last: Option<String>) -> Result<String, CommandError> {
        if let Some(last) = last {
            return Ok(last);
        }
        let state = self.shared.lock();
        if let Some(going) = state.going.as_ref().filter(|going| id.is_none_or(|id| going.id == id)) {
            let partial = going.partial.lock().unwrap_or_else(PoisonError::into_inner).clone();
            return match (going.trace, partial) {
                ("file", Some(partial)) => Ok(partial),
                ("file", None) => Err(unknown(format!("`{}` is being checked, and has written no trace yet", going.id))),
                ("inline", _) => Err(unknown(format!("`{}` gives its trace inline, in its report", going.id))),
                _ => Err(unknown(format!("`{}` runs with `trace: none`", going.id))),
            };
        }
        let ended = match id {
            Some(id) => state.ended.iter().find(|ended| ended.id == id),
            None => state.ended.back(),
        };
        let Some(ended) = ended else {
            return Err(unknown(match id {
                Some(id) => format!("this session knows no run `{id}`"),
                None => "this session has run nothing yet".to_owned(),
            }));
        };
        match (ended.trace, &ended.trace_file) {
            ("file", Some(file)) if state.traces.get(file) == Some(&ended.id) => Ok(file.clone()),
            ("file", Some(_)) => {
                Err(unknown(format!("the trace of `{}` is no longer the last of `{}`: a later run replaced it", ended.id, ended.function)))
            }
            ("file", None) => Err(unknown(format!("`{}` wrote no trace: its report says why", ended.id))),
            ("inline", _) => Err(unknown(format!("`{}` gave its trace inline, in its report", ended.id))),
            _ => Err(unknown(format!("`{}` ran with `trace: none`", ended.id))),
        }
    }

    /// Starts a run on a thread of its own, and waits for it up to `wait`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start(&self, session: &Session, author: &Author, params: &Params, texts: bool, waiter: &dyn Waiter) -> Result<Json, CommandError> {
        self.start_with(session, author, params, CommandLine { texts, ..Default::default() }, waiter)
    }

    /// As [`Runs::start`], with what the command line gives beyond the parameters.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start_with(
        &self,
        session: &Session,
        author: &Author,
        params: &Params,
        line: CommandLine,
        waiter: &dyn Waiter,
    ) -> Result<Json, CommandError> {
        let max_nesting = session.config.limits.max_nesting();
        let mut given = with_line(given(params, max_nesting, session.config.limits.max_file_size)?, line, max_nesting)?;
        if given.real_time && !session.config.clock.moves() {
            return Err(CommandError::of("command.not_enabled", "mode", "a run in real time needs a clock that moves, which this session has not"));
        }
        let trace = trace_name(given.trace);
        let going = {
            let mut state = self.shared.lock();
            if let Some(going) = &state.going {
                let mut busy = CommandError::new(
                    "run.busy",
                    format!("`{}` is going: one run at a time in a session; follow it with `run.wait`, or stop it with `run.abort`", going.id),
                );
                busy.run = Some(going.id.as_str().into());
                return Err(busy);
            }
            state.count += 1;
            let going = Arc::new(Going::new(&format!("r{}", state.count), &given.function, &self.shared, trace, given.real_time));
            state.going = Some(Arc::clone(&going));
            going
        };
        given.by = started_by(session, author, &going.id);
        if matches!(author, Author::Agent(_)) {
            (*going.consent.lock().unwrap_or_else(PoisonError::into_inner)).clone_from(&session.agents.consent);
        }
        let ready = match prepare(session, &given, &going.id) {
            Ok(ready) => ready,
            Err(error) => {
                let mut state = self.shared.lock();
                state.going = None;
                state.count -= 1;
                drop(state);
                self.shared.changed.notify_all();
                return Err(error);
            }
        };
        let mut prepared = match ready {
            Ready::Refused(report) => {
                let mut state = self.shared.lock();
                state.panel = None;
                state.end(&going, Finished { report: report.clone(), texts: Vec::new(), trace_file: None }, trace);
                drop(state);
                self.shared.changed.notify_all();
                return Ok(report);
            }
            Ready::Run(prepared) => prepared,
        };
        let store = PanelStore::default();
        prepared.settings.store = Some(store.clone());
        let queues = QueueStore::default();
        prepared.settings.queues = Some(queues.clone());
        let shown =
            Shown { run: going.id.clone(), store: store.clone(), queues, program: Arc::clone(&prepared.program), names: Arc::clone(&prepared.names) };
        self.shared.lock().panel = Some(shown);
        let tag = Tag { process: session.config.process, session: self.shared.session };
        *going.partial.lock().unwrap_or_else(PoisonError::into_inner) = Some(task::partial_of(&prepared.trace_file, tag, &going.id));
        let ws = Arc::clone(&session.ws);
        let root = session.root.clone();
        let clock = Arc::clone(&session.config.clock);
        let shared = Arc::clone(&self.shared);
        let running = Arc::clone(&going);
        let awake = given.real_time.then(|| stay_awake(&clock));
        let work = move || {
            let pool = &shared.pool;
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute(*prepared, &ws, &root, &*clock, &*running, tag, pool)));
            drop(awake);
            // A run that a bug of the runtime ended has not said so to its store.
            store.end();
            let finished = outcome.unwrap_or_else(|_| Finished {
                texts: Vec::new(),
                report: json!({
                    "schema": "labcraft-run/1", "status": "fault", "run": running.id, "function": running.function, "mode": mode_name(running.real_time),
                    "outputs": [], "clock": clock_zero(running.real_time), "resources": { "opened": 0, "open": [], "leaked": [] },
                    "fault": { "code": "LC8004", "message": format!("a bug of the runtime, caught: {}", crate::panics::last_panic()), "function": running.function, "node": null },
                    "check": { "summary": {}, "diagnostics": [] }
                }),
                trace_file: None,
            });
            running.withdraw_question();
            shared.lock().end(&running, finished, trace);
            shared.changed.notify_all();
        };
        let spawned = std::thread::Builder::new().name(format!("run {}", going.id)).stack_size(labcraft_format::STACK_SIZE).spawn(work);
        if let Err(error) = spawned {
            let mut state = self.shared.lock();
            state.going = None;
            state.panel = None;
            drop(state);
            self.shared.changed.notify_all();
            return Err(CommandError::internal(format!("the thread of the run could not start: {error}")));
        }
        Ok(self.wait_for(&going, given.wait, waiter))
    }

    fn tag(&self, process: u32) -> Tag {
        Tag { process, session: self.shared.session }
    }

    /// The number of the session in its process, which names its `.partial` files and its journal.
    pub(crate) fn session_number(&self) -> u64 {
        self.shared.session
    }
}

/// Asks the system to stay awake until what this gives is dropped, on a thread of its own: a request of Windows belongs to
/// the thread that makes it, and a system slow to answer never delays the run. Without that thread, the run goes on as
/// where the system refuses.
#[cfg(not(target_arch = "wasm32"))]
fn stay_awake(clock: &Arc<dyn Clock>) -> std::sync::mpsc::Sender<()> {
    let (held, ended) = std::sync::mpsc::channel();
    let clock = Arc::clone(clock);
    let _ = std::thread::Builder::new().name("stay awake".to_owned()).spawn(move || {
        let _request = clock.stay_awake();
        // Nothing is ever sent: this ends as the run drops its side.
        let _ = ended.recv();
    });
    held
}

/// Why a text is not the JSON it should be.
#[derive(Debug, PartialEq, Eq)]
pub enum JsonProblem {
    /// Not JSON, a key given twice, or a number that no `f64` holds: why, in a sentence.
    Malformed(String),
    /// Nested deeper than the bound.
    TooDeep,
}

/// Reads `text` as one JSON value, nested at most `max_nesting` levels, without recursion, a key given twice refused at
/// any depth: as the command line reads `--args`, and the MCP server a request (`docs/mcp.md`, 5).
pub fn read_json(text: &str, max_nesting: u32) -> Result<Json, JsonProblem> {
    json_text::parse(text, max_nesting).map(|parsed| parsed.value).map_err(|bad| match bad {
        json_text::Bad::TooDeep => JsonProblem::TooDeep,
        json_text::Bad::Syntax(at) => JsonProblem::Malformed(format!("not JSON at byte {at}")),
        json_text::Bad::Twice(key, _) => JsonProblem::Malformed(format!("the key `{}` is given twice", labcraft_types::cut_text(&key))),
        json_text::Bad::OutOfRange(range) => JsonProblem::Malformed(format!("the number at byte {} is out of range", range.start)),
    })
}

/// A duration of the command line, `30s`, `"500 ms"`, `@0s` (cli.md 6.2), in nanoseconds; why it is none otherwise.
pub fn duration_ns(text: &str) -> Result<i64, String> {
    convert::duration_text(text, 64).map_err(|problem| problem.message)
}

/// The report of a run refused before any session could start, with its diagnostics: a `FOLDER` that does not read.
pub fn refused_report(function: &str, real_time: bool, diagnostics: Vec<Json>) -> Json {
    prepare::refused_in("r1", function, real_time, parts::CheckPart::of_problems(diagnostics))
}

/// Who starts the run `run` (io.md 4): an MCP client is an agent, with what the session allows agents and no answer yet; the
/// window and the command line are the human.
#[cfg(not(target_arch = "wasm32"))]
fn started_by(session: &Session, author: &Author, run: &str) -> labcraft_runtime::io::StartedBy {
    use labcraft_runtime::io::{Rights, StartedBy};
    match author {
        Author::Agent(client) => {
            StartedBy::Agent { client: client.clone(), rights: Rights::of_run(session.agents.clone(), run, client, Some(&session.root)) }
        }
        Author::User | Author::External => StartedBy::Human,
    }
}

/// Why the commands of runs cannot run here, if they cannot.
pub fn not_enabled_here() -> Option<&'static str> {
    if cfg!(target_arch = "wasm32") { Some("runs need threads, which the WASM build of M0 does not have (D-22)") } else { None }
}

/// Runs `run.start` to its end on the caller's thread, whatever `wait`: the commands of runs without threads, and the
/// corpus of runs in WASM. The same judging, run and report as [`Runs`] gives; nothing is kept.
pub fn run_to_end(session: &Session, params: &Json) -> Result<Json, CommandError> {
    let Some(command) = registry::command("run.start") else { return Err(CommandError::internal("`run.start` is not registered")) };
    let params = params::judge(command, params)?;
    let given = given(&params, session.config.limits.max_nesting(), session.config.limits.max_file_size)?;
    if given.real_time {
        return Err(CommandError::of(
            "command.not_enabled",
            "mode",
            "a run in real time needs threads, which a run to its end on this thread has not",
        ));
    }
    let tag = session.runs().tag(session.config.process);
    let report = match prepare(session, &given, "r1")? {
        Ready::Refused(report) => report,
        Ready::Run(prepared) => {
            execute(*prepared, &session.ws, &session.root, &*session.config.clock, &Alone, tag, &session.runs().shared.pool).report
        }
    };
    Ok(crate::bound::fit(report, crate::bound::MAX_RESULT))
}
