//! The question of io.md 4 in the window of the IDE (`docs/ide.md`, 8): a run started by an agent attached to the window
//! that opens a real endpoint, or a path outside the project or under a hidden name (io.md 5), waits while the window asks
//! the user. The [`Desk`] holds the questions that wait and the answers that hold for the window; the window shows the
//! questions over everything, and answers with `agents.answer_consent` (commands.md 6.7), which only it calls.
//!
//! - **Three answers**: For this run, Until the window closes, Refuse. An answer for a path holds for its folder, the one
//!   the question shows, except for a path under a hidden name, or in a folder too wide (the root of a disk, the home
//!   folder or a folder above it, as for `--allow-path`), where it holds for that file alone (decision of the owner,
//!   2026-11-28). Refuse holds for the rest of the run, For this run too; Until the window closes for the next runs of
//!   the client, until the window closes or opens another project, which makes another desk. An answer also settles
//!   the questions that wait and that it covers.
//! - **Unanswered in [`ANSWER_WAIT`]** *(proposed)*, the question is refused, and so is every later question of its run,
//!   at once (decision of the owner, 2026-11-28). The clock of the desk is the real clock of
//!   the session, which the tests replace.
//! - **Never kept**: the answers live in the desk, which lives as long as the project of the window; none is written in a
//!   setting. Disconnecting a client, or changing its policy, forgets its answers and refuses its questions that wait
//!   ([`Desk::forget`]). The policies do not reach here: under All, the question is still asked.
//! - **An abort** takes the question of its run away ([`Consent::withdraw`]), and the open is then refused; a later
//!   question of that run is refused at once.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use labcraft_runtime::io::{Consent, Question, Reach};

/// What the app gives the session for the runs of its agents (`Session::allow_agents`), here so that an app that holds a
/// desk needs no other crate.
pub use labcraft_runtime::io::Allowed;

use crate::runs::Clock;

/// How long a question waits for the user *(proposed)* (io.md 4): unanswered, it is refused.
pub const ANSWER_WAIT: Duration = Duration::from_secs(60);

/// How often a question that waits looks at the clock, which may be one that a test moves, and whether it is answered.
pub const LOOK: Duration = Duration::from_millis(100);

/// The id of the command of the window that answers a question (commands.md 6.7), which an agent never calls.
pub const ANSWER_COMMAND: &str = "agents.answer_consent";

/// The answers of the question (io.md 4; decision of the owner, 2026-11-19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsentAnswer {
    /// For this run: a new run asks again.
    ThisRun,
    /// Until the window closes, for this client: its next runs do not ask.
    UntilClosed,
    Refuse,
}

impl ConsentAnswer {
    pub const ALL: [ConsentAnswer; 3] = [ConsentAnswer::ThisRun, ConsentAnswer::UntilClosed, ConsentAnswer::Refuse];

    /// Its name in `agents.answer_consent`.
    pub fn as_str(self) -> &'static str {
        match self {
            ConsentAnswer::ThisRun => "run",
            ConsentAnswer::UntilClosed => "window",
            ConsentAnswer::Refuse => "refuse",
        }
    }

    pub fn named(name: &str) -> Option<ConsentAnswer> {
        ConsentAnswer::ALL.into_iter().find(|answer| answer.as_str() == name)
    }

    /// What its button says.
    pub fn label(self) -> &'static str {
        match self {
            ConsentAnswer::ThisRun => "For this run",
            ConsentAnswer::UntilClosed => "Until the window closes",
            ConsentAnswer::Refuse => "Refuse",
        }
    }
}

/// What a question is about, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reaches {
    /// The endpoint (`tcp:10.0.0.5:5025`) and the name the program gave for it, which may be the same text.
    Endpoint { endpoint: String, given: String },
    /// The path the run reaches, and what the answer holds for: the folder that holds it, or the path itself under a
    /// hidden name or in a folder too wide (`folder == path`).
    Path { path: PathBuf, folder: PathBuf },
}

impl Reaches {
    /// What `reach` is about, for a run on `project`, the home folder being `home`, both in the form of [`real`]. A path
    /// is taken in that form too, so that what an answer covers compares whatever form the run gave; none when it has no
    /// such form (`..` below what exists), and the open is then refused without a question.
    fn of(reach: &Reach, project: Option<&Path>, home: Option<&Path>) -> Option<Reaches> {
        Some(match reach {
            Reach::Endpoint { endpoint, given } => Reaches::Endpoint { endpoint: endpoint.clone(), given: given.clone() },
            Reach::Path(given) => {
                let path = real(given)?;
                let folder = covered(&path, project, home).to_path_buf();
                Reaches::Path { path, folder }
            }
        })
    }

    /// Whether an answer about `self` holds for `other`: the same endpoint, or a path under the folder it covers.
    fn covers(&self, other: &Reaches) -> bool {
        match (self, other) {
            (Reaches::Endpoint { endpoint: given, .. }, Reaches::Endpoint { endpoint, .. }) => given == endpoint,
            // Not a hidden name below the folder, which asks its own question (decision of the owner, 2026-11-28).
            (Reaches::Path { folder, .. }, Reaches::Path { path, .. }) => path.strip_prefix(folder).is_ok_and(|below| !hidden(below)),
            (Reaches::Endpoint { .. }, Reaches::Path { .. }) | (Reaches::Path { .. }, Reaches::Endpoint { .. }) => false,
        }
    }
}

/// Whether `path` holds a hidden name: a folder or a file whose name starts with `.` (io.md 5).
fn hidden(path: &Path) -> bool {
    path.components().any(|part| matches!(part, std::path::Component::Normal(name) if name.to_string_lossy().starts_with('.')))
}

/// `path` in one form, so that two names of one file compare alike: the part that exists made canonical (its links, its
/// `..`, its case on a system that ignores it, `\\?\` on Windows), then the rest as given; none when the rest holds `..`,
/// which could climb out of a folder an answer covers, or when nothing of it exists. A host without a file system (WASM)
/// has no run that asks.
pub fn real(path: &Path) -> Option<PathBuf> {
    let mut existing = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(existing) {
            let mut real = canonical;
            real.extend(rest.iter().rev());
            return Some(real);
        }
        match existing.components().next_back()? {
            std::path::Component::Normal(name) => rest.push(name.to_os_string()),
            std::path::Component::CurDir => {}
            _ => return None,
        }
        existing = existing.parent()?;
    }
}

/// What an answer about `path` holds for (decision of the owner, 2026-11-28): the folder that holds it; the path alone
/// when it is under a hidden name (io.md 5: a name that starts with `.`, below the project when it is in it), or when
/// that folder is too wide (the rule of `--allow-path`, [`crate::paths::too_wide`]).
fn covered<'a>(path: &'a Path, project: Option<&Path>, home: Option<&Path>) -> &'a Path {
    let below = project.and_then(|project| path.strip_prefix(project).ok()).unwrap_or(path);
    let Some(folder) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) else { return path };
    if hidden(below) || crate::paths::too_wide(folder, home).is_some() { path } else { folder }
}

/// A question that waits for the user, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// Its number, which `agents.answer_consent` gives back.
    pub id: u64,
    /// The run that asks (`r3`).
    pub run: String,
    /// The client that started it, by the name its steps are signed with.
    pub client: String,
    pub project: Option<PathBuf>,
    pub reaches: Reaches,
    /// How long it still waits, in seconds.
    pub seconds_left: u64,
}

/// An answer that holds: for `run` alone (For this run, Refuse), or for every run of `client` (Until the window closes),
/// about what `reaches` covers; it allows, or refuses.
struct Rule {
    run: Option<String>,
    client: String,
    reaches: Reaches,
    allows: bool,
}

impl Rule {
    fn covers(&self, run: &str, client: &str, reaches: &Reaches) -> bool {
        self.reaches.covers(reaches) && self.client == client && self.run.as_deref().is_none_or(|given| given == run)
    }
}

/// The runs aborted that the desk remembers *(proposed)*: a session runs one at a time, so a few are plenty.
const ABORTED_KEPT: usize = 64;

struct Waiting {
    asked: Asked,
    /// When it was asked, on the clock of the desk, in nanoseconds.
    at: u64,
    /// Its answer: the user's, whose rule [`Desk::answer`] made; Refuse when its run ended or its client was forgotten; or
    /// that of another question which covers it. Only the user's makes a rule, so that a question settled by another
    /// widens nothing.
    answer: Option<ConsentAnswer>,
}

#[derive(Default)]
struct State {
    next: u64,
    waiting: Vec<Waiting>,
    /// The answers that hold. Those of one run are kept only for the run that asks last, since a session runs one at a
    /// time.
    rules: Vec<Rule>,
    /// The runs aborted, the oldest first: a question they still ask is refused at once.
    aborted: std::collections::VecDeque<String>,
    /// The runs one of whose questions went unanswered, the oldest first: the user is not at the window, so the run asks
    /// nothing more, and what no answer allows already is refused at once (decision of the owner, 2026-11-28).
    unanswered: std::collections::VecDeque<String>,
}

/// Remembers `run` in `runs`, the oldest forgotten past [`ABORTED_KEPT`].
fn remember(runs: &mut std::collections::VecDeque<String>, run: &str) {
    if !runs.iter().any(|kept| kept == run) {
        if runs.len() >= ABORTED_KEPT {
            runs.pop_front();
        }
        runs.push_back(run.to_owned());
    }
}

/// The questions of the window about what the runs of its agents reach, and the answers that hold. It is apart from the
/// questions of the app about the agents (`apps/labcraft`, `Agents`), so that it is tested on a clock of its own.
pub struct Desk {
    wait: Duration,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    changed: Condvar,
    /// The questions changed since the window last looked.
    asked: AtomicBool,
    /// Asks the window for a frame: a question came or went.
    wake: Box<dyn Fn() + Send + Sync>,
    /// The home folder of the user, canonical: an answer never covers it, nor a folder above it.
    home: Option<PathBuf>,
}

impl Desk {
    /// A desk whose questions wait `wait` on `clock` ([`ANSWER_WAIT`] on the real clock in the app).
    pub fn new(wait: Duration, clock: Arc<dyn Clock>, wake: Box<dyn Fn() + Send + Sync>) -> Desk {
        Desk { wait, clock, state: Mutex::new(State::default()), changed: Condvar::new(), asked: AtomicBool::new(false), wake, home: None }
    }

    /// The home folder of the user, which the app knows: an answer about a path in it, or above it, covers that file
    /// alone. Taken in the form of [`real`], as the paths it is compared with.
    pub fn with_home(mut self, home: Option<PathBuf>) -> Desk {
        self.home = home.map(|home| real(&home).unwrap_or(home));
        self
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn questions_changed(&self) {
        self.asked.store(true, Ordering::SeqCst);
        self.changed.notify_all();
        (self.wake)();
    }

    fn left(&self, at: u64) -> Duration {
        let elapsed = Duration::from_nanos(self.clock.real_ns().saturating_sub(at));
        self.wait.saturating_sub(elapsed)
    }

    /// Whether the questions changed since the last call: the window takes them again.
    pub fn take_changed(&self) -> bool {
        self.asked.swap(false, Ordering::SeqCst)
    }

    /// The questions that wait for the user, the oldest first, with the seconds each has left.
    pub fn pending(&self) -> Vec<Asked> {
        let state = self.lock();
        state
            .waiting
            .iter()
            .filter(|waiting| waiting.answer.is_none())
            .filter_map(|waiting| {
                let left = self.left(waiting.at);
                // Rounded up, so that it never says 0 s while it still waits.
                let seconds_left = left.as_secs().saturating_add(u64::from(left.subsec_nanos() > 0));
                (!left.is_zero()).then(|| Asked { seconds_left, ..waiting.asked.clone() })
            })
            .collect()
    }

    /// The user answers the question `id`: whether it was still waiting. One answered, gone or expired is let be.
    pub fn answer(&self, id: u64, answer: ConsentAnswer) -> bool {
        let mut state = self.lock();
        let Some(waiting) = state.waiting.iter_mut().find(|waiting| waiting.asked.id == id && waiting.answer.is_none()) else {
            return false;
        };
        if self.left(waiting.at).is_zero() {
            return false;
        }
        waiting.answer = Some(answer);
        // The rule of the answer, made now under the lock, so that a client forgotten right after loses it: For this run
        // and Refuse for the run (a second file of a folder refused is refused without a question, decision of the owner,
        // 2026-11-28), Until the window closes for the client.
        let asked = waiting.asked.clone();
        let run = match answer {
            ConsentAnswer::ThisRun | ConsentAnswer::Refuse => Some(asked.run),
            ConsentAnswer::UntilClosed => None,
        };
        let rule = Rule { run, client: asked.client, reaches: asked.reaches, allows: answer != ConsentAnswer::Refuse };
        // The questions that wait and that it covers are settled with it; theirs make no rule, so nothing widens.
        for other in state.waiting.iter_mut().filter(|other| other.answer.is_none()) {
            if rule.covers(&other.asked.run, &other.asked.client, &other.asked.reaches) {
                other.answer = Some(answer);
            }
        }
        state.rules.push(rule);
        drop(state);
        self.questions_changed();
        true
    }

    /// Forgets the answers given for `client`, and refuses its questions that wait: it was disconnected, or its policy
    /// changed (io.md 4).
    pub fn forget(&self, client: &str) {
        self.forget_where(|given| given == client);
    }

    /// Forgets every answer and refuses every question: AI was turned off, every agent disconnected.
    pub fn forget_all(&self) {
        self.forget_where(|_| true);
    }

    fn forget_where(&self, of: impl Fn(&str) -> bool) {
        let mut state = self.lock();
        state.rules.retain(|rule| !of(&rule.client));
        let mut any = false;
        for waiting in state.waiting.iter_mut().filter(|waiting| waiting.answer.is_none() && of(&waiting.asked.client)) {
            waiting.answer = Some(ConsentAnswer::Refuse);
            any = true;
        }
        drop(state);
        if any {
            self.questions_changed();
        }
    }
}

impl Consent for Desk {
    /// Asks, and waits for the answer, its expiry or the abort of the run: whether it is allowed.
    fn ask(&self, question: &Question<'_>) -> bool {
        let project = question.project.map(|project| real(project).unwrap_or_else(|| project.to_path_buf()));
        let Some(reaches) = Reaches::of(question.reach, project.as_deref(), self.home.as_deref()) else { return false };
        let mut state = self.lock();
        if state.aborted.iter().any(|run| run == question.run) {
            return false;
        }
        state.rules.retain(|rule| rule.run.as_deref().is_none_or(|run| run == question.run));
        // A refusal first: it holds for this run, whatever a wider answer allows.
        let held = |allows: bool| state.rules.iter().any(|rule| rule.allows == allows && rule.covers(question.run, question.client, &reaches));
        if held(false) {
            return false;
        }
        if held(true) {
            return true;
        }
        if state.unanswered.iter().any(|run| run == question.run) {
            return false;
        }
        state.next = state.next.wrapping_add(1);
        let id = state.next;
        let asked = Asked {
            id,
            run: question.run.to_owned(),
            client: question.client.to_owned(),
            project: question.project.map(Path::to_path_buf),
            reaches: reaches.clone(),
            seconds_left: self.wait.as_secs(),
        };
        state.waiting.push(Waiting { asked, at: self.clock.real_ns(), answer: None });
        drop(state);
        self.questions_changed();
        let mut state = self.lock();
        loop {
            let Some(at) = state.waiting.iter().position(|waiting| waiting.asked.id == id) else { return false };
            let Some(waiting) = state.waiting.get(at) else { return false };
            let (answer, left) = (waiting.answer, self.left(waiting.at));
            if answer.is_some() || left.is_zero() {
                state.waiting.remove(at);
                // Unanswered: the run asks nothing more, and its other questions are refused with it.
                if answer.is_none() {
                    remember(&mut state.unanswered, question.run);
                    for other in state.waiting.iter_mut().filter(|other| other.asked.run == question.run && other.answer.is_none()) {
                        other.answer = Some(ConsentAnswer::Refuse);
                    }
                }
                drop(state);
                self.questions_changed();
                return answer.is_some_and(|answer| answer != ConsentAnswer::Refuse);
            }
            state = self.changed.wait_timeout(state, left.min(LOOK)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// The run was aborted, or ended: its question is refused, and goes, and a later one is refused at once.
    fn withdraw(&self, run: &str) {
        let mut state = self.lock();
        remember(&mut state.aborted, run);
        let mut any = false;
        for waiting in state.waiting.iter_mut().filter(|waiting| waiting.asked.run == run && waiting.answer.is_none()) {
            waiting.answer = Some(ConsentAnswer::Refuse);
            any = true;
        }
        drop(state);
        if any {
            self.questions_changed();
        }
    }
}

#[cfg(test)]
mod tests;
