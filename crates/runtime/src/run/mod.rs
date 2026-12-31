//! A run of a program (`docs/architecture.md`, 10.4 and 10.5; spec 8): the scheduler, which runs the ready node first in the
//! global order, on a simulated clock in deterministic mode or on the real one in real time, and the interpreter, which runs
//! each node by its kind. It ends in one of the statuses of spec 8.2: `ok` or `error` when the function finishes, `aborted`,
//! `fault`.
//!
//! **One thread runs the diagram**: the scheduler and the nodes share it. A native call does not block in deterministic
//! mode: it says how long it waits, and its node sleeps that long, so the waits of parallel branches overlap and a replay is
//! exact. In real time the same sleeps wait on the real clock, and the work of a call that blocks runs on a thread of the
//! [`Pool`], its end coming back to the scheduler, which [`Wake`] wakes. Calls are frames on the heap, not calls of the
//! interpreter on the stack.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use labcraft_check::CheckedFile;
use labcraft_graph::Id;
use labcraft_ir::{ElementId, FunctionId, Node, Program};
use labcraft_types::{Interner, LibraryId, Name};

use crate::fault::Fault;
use crate::json::Describe;
use crate::native::{ConsoleLines, Context, HandleInfo, InstrumentLog, Logs, NativeLibrary, Simulation};
pub use crate::pool::Pool;
use crate::value::{Handle, Place, Value};

mod depths;
mod lost;
mod machine;
mod memory;
mod nodes;
mod plan;
mod position;
mod store;
#[cfg(test)]
mod tests;

pub use depths::{QueueStore, QueuesRead};
pub use lost::{LOST_MAX, Lost, LostAt};
pub use memory::NODE_COST;
pub use store::{Changed, PanelRead, PanelStore, Points};

/// The end of the clock of a run, 2^62 ns, about 146 years *(proposed, cli.md 6.2)*: past it, `LC8007`.
pub const CLOCK_END: i64 = 1 << 62;

/// The default of `--max-made` in deterministic mode, 1 GiB *(proposed, cli.md 6.2)*: about 1 s of copies of a large array
/// on a runner of CI, where 2 GiB took up to 2.09 s and 4 GiB 2.8 s on a desktop machine (decisions of the owner, 2026-11-11).
pub const MAX_MADE: u64 = 1 << 30;

/// What a wait in real time leaves to the high-resolution timer: a little more than the tick of Windows.
pub const COARSE: u64 = 16_000_000;

/// How a run is bounded and what it is given besides its inputs (cli.md 6.2). The defaults are those of a deterministic run.
#[derive(Clone, Debug)]
pub struct Settings {
    /// `--schedule-seed`: the order among the nodes ready at one time is drawn from it instead of the global order.
    pub schedule_seed: Option<u64>,
    /// `--timeout`, in nanoseconds on the clock of the run: an abort when it is reached.
    pub timeout: Option<i64>,
    /// `--max-iterations`: of each `loop`, counted again each time the loop starts.
    pub max_iterations: Option<u64>,
    /// `--max-nodes`: nodes run in all, skipped ones and the nodes of calls included.
    pub max_nodes: Option<u64>,
    /// `--max-call-depth`: the top-level function is at depth 1.
    pub max_call_depth: u32,
    /// `--max-memory`, in bytes of logical size.
    pub max_memory: u64,
    /// `--max-made`: the bytes of logical size of the values the nodes make, in all (`run::memory`).
    pub max_made: Option<u64>,
    /// `--max-real-time`, in nanoseconds of real time.
    pub max_real_time: Option<u64>,
    /// What a native call in progress is given to end after an abort or a fault, on the clock of the run *(proposed, 5 s)*.
    pub grace: i64,
    /// The settings of panel elements of the top-level function (`--set`, `set` of `run.start`), in the order given.
    pub panel: Vec<PanelSetting>,
    /// A run in real time; deterministic mode without it.
    pub real_time: Option<RealTime>,
    /// Where the run keeps the panel of its top-level call for whoever watches it while it goes (architecture 13.3); none for a
    /// run that no one watches.
    pub store: Option<PanelStore>,
    /// Where the run says how many values its queues hold, for whoever watches it while it goes (architecture 14.2).
    pub queues: Option<QueueStore>,
}

/// What a run in real time is given (spec 8, cli.md 6.2): the pool for the work that blocks, what wakes its scheduler, and the
/// time of its start, on which `time.now` counts.
#[derive(Clone, Debug)]
pub struct RealTime {
    pub pool: Pool,
    pub wake: Wake,
    /// The UTC time of the start of the run, in nanoseconds since 1970-01-01T00:00:00Z: `time.now` gives it plus the clock
    /// of the run, which is monotonic, so that it never goes back when the system sets its time.
    pub epoch: i64,
}

/// What wakes the scheduler of a run in real time while it waits for the clock: the end of work on the pool, and what
/// [`Control`] reaches it with from outside (an abort, `run.set_element`, `run.status`), which wakes it after it is given.
#[derive(Clone, Default)]
pub struct Wake(Arc<Woken>);

#[derive(Default)]
struct Woken {
    count: Mutex<u64>,
    changed: Condvar,
}

impl std::fmt::Debug for Wake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Wake").field(&self.seen()).finish()
    }
}

impl Wake {
    /// Wakes the scheduler, now or at its next wait.
    pub fn wake(&self) {
        let mut count = self.0.count.lock().unwrap_or_else(PoisonError::into_inner);
        *count = count.wrapping_add(1);
        drop(count);
        self.0.changed.notify_all();
    }

    /// How many times it was woken: what a wait starts from, so that a wake given before the wait is not lost.
    pub fn seen(&self) -> u64 {
        *self.0.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until it is woken after `seen`, or `timeout` has passed.
    pub fn wait(&self, seen: u64, timeout: Option<Duration>) {
        let count = self.0.count.lock().unwrap_or_else(PoisonError::into_inner);
        match timeout {
            Some(timeout) => {
                let (held, _) = self.0.changed.wait_timeout_while(count, timeout, |count| *count == seen).unwrap_or_else(PoisonError::into_inner);
                drop(held);
            }
            None => drop(self.0.changed.wait_while(count, |count| *count == seen).unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

/// A setting of `run.set_element`, judged by the app, which the scheduler applies when it takes it (commands.md 6.4). `tag`
/// tells the app which one applied.
#[derive(Clone, Debug)]
pub struct Live {
    pub tag: u64,
    pub element: ElementId,
    /// In the type of the element.
    pub value: Value,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            schedule_seed: None,
            timeout: None,
            max_iterations: Some(10_000),
            max_nodes: Some(1_000_000),
            max_call_depth: 1024,
            max_memory: 1 << 30,
            max_made: Some(MAX_MADE),
            max_real_time: Some(600_000_000_000),
            grace: 5_000_000_000,
            panel: Vec::new(),
            real_time: None,
            store: None,
            queues: None,
        }
    }
}

/// A panel element of the top-level function set at a time of the run (cli.md 6.4).
#[derive(Clone, Debug)]
pub struct PanelSetting {
    pub element: ElementId,
    /// In the type of the element, converted by the caller.
    pub value: Value,
    /// Nanoseconds on the clock of the run.
    pub at: i64,
    pub by: SetBy,
}

/// What changed a panel element (commands.md 8, the event `set`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetBy {
    /// `ui.set`, a node of the program.
    Program,
    /// `--set`, or the `set` of `run.start`.
    Set,
    /// `run.set_element`, while the run goes.
    RunSetElement,
}

/// What asked for an abort (commands.md 7, `abort.by`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbortBy {
    Request,
    Timeout,
    Interrupt,
}

/// What a run asks of the app around it: the runtime never reads a clock itself (10.4).
pub trait Control {
    /// The real time since the run started, in nanoseconds: what `--max-real-time` bounds.
    fn real_ns(&mut self) -> u64;
    /// An abort asked from outside since the last time it was asked: Ctrl-C, `run.abort`.
    fn abort(&mut self) -> Option<AbortBy> {
        None
    }
    /// Whether someone waits for where the run is (`run.status`, commands.md 4): asked between two nodes, it costs nothing
    /// when it says no, and [`Control::progress`] follows when it says yes.
    fn wants_progress(&mut self) -> bool {
        false
    }
    /// Whether the grace period after an abort was ended from outside (a second Ctrl-C, cli.md 6.5): the native calls still
    /// going are abandoned at once, and their resources reported as leaked.
    fn grace_over(&mut self) -> bool {
        false
    }
    /// Where the run is: its clock, the resources it opened so far, and each loop going.
    fn progress(&mut self, _progress: Progress) {}
    /// In real time, waits until the real time `until` (from the start of the run, as [`Control::real_ns`] counts) or until
    /// `wake` is woken after `seen`; without `until`, until it is woken. It may return early: the scheduler asks again.
    ///
    /// A condition variable wakes on the tick of the system, 15.6 ms on Windows by default, so it waits until [`COARSE`]
    /// before `until`, and a sleep of the high-resolution timer does the rest, which a wake reaches after it: at most
    /// [`COARSE`] late.
    fn wait(&mut self, wake: &Wake, seen: u64, until: Option<u64>) {
        let Some(until) = until else { return wake.wait(seen, None) };
        let left = until.saturating_sub(self.real_ns());
        if left > COARSE {
            wake.wait(seen, Some(Duration::from_nanos(left - COARSE)));
        } else if left > 0 {
            std::thread::sleep(Duration::from_nanos(left));
        }
    }
    /// The settings of `run.set_element` given since the last time it was asked, in the order given (real time only).
    fn live(&mut self) -> Vec<Live> {
        Vec::new()
    }
    /// A setting of [`Control::live`] applied at `at` on the clock of the run, or never, when the run ended first.
    fn applied(&mut self, tag: u64, at: Option<i64>) {
        let _ = (tag, at);
    }
    /// A setting of [`Control::live`] that the run refused, and goes on: its value does not fit in the memory of the run
    /// (`LC8005`; decision of the owner, 2026-11-11).
    fn refused(&mut self, tag: u64, fault: &Fault) {
        let _ = (tag, fault);
    }
    /// As the run ends: the settings given that it did not take, and no more of them.
    fn close_live(&mut self) -> Vec<Live> {
        Vec::new()
    }
}

/// Where a run is while it goes on (commands.md 4, `running`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Nanoseconds on the clock of the run.
    pub clock: i64,
    /// The resources opened so far.
    pub opened: usize,
    /// Each loop going, outermost first.
    pub loops: Vec<LoopAt>,
    /// The lines the program wrote so far with `console.write_line`.
    pub console: ConsoleLines,
}

/// A native library of the run, by the ids of its libraries in the table of types, with what it judged of its section of the
/// simulation file. A native library gives the bodies of its sub-libraries too (`labcraft-visa` those of `visa.sim`): one
/// run of it serves them all, so that they share its handles and its instruments.
pub struct Native<'a> {
    /// The library and those of its sub-libraries that the program reaches.
    pub libraries: &'a [LibraryId],
    pub native: &'a dyn NativeLibrary,
    pub simulation: Option<&'a Simulation>,
}

/// The calling node of a frame, for the event `call`.
pub struct Caller<'a> {
    pub frame: u64,
    pub node: &'a Node,
    pub iter: &'a [u64],
}

/// What the run tells as it goes: the trace hears it (commands.md 8). `iter` gives the iteration of each loop of the function
/// around the node, outermost first, from 0. Frame 0 is the top-level function.
pub trait Observer {
    fn call(&mut self, at: i64, frame: u64, caller: Option<Caller<'_>>, function: FunctionId, inputs: &[Value], handles: &dyn Describe) {
        let _ = (at, frame, caller, function, inputs, handles);
    }
    /// A node ended: it ran, or it skipped on an error of its `err` input (spec 7.2).
    fn ran(&mut self, at: i64, frame: u64, node: &Node, iter: &[u64], outputs: Outputs<'_>, handles: &dyn Describe) {
        let _ = (at, frame, node, iter, outputs, handles);
    }
    /// A `match` or a `handle` took the arm at this index.
    fn arm(&mut self, at: i64, frame: u64, node: &Node, iter: &[u64], arm: usize) {
        let _ = (at, frame, node, iter, arm);
    }
    /// An `events` took the arm at this index (spec 6.5): the event it took, none for its `timeout`.
    #[allow(clippy::too_many_arguments)]
    fn event_arm(&mut self, at: i64, frame: u64, node: &Node, iter: &[u64], arm: usize, event: Option<EventValue<'_>>, handles: &dyn Describe) {
        let _ = (at, frame, node, iter, arm, event, handles);
    }
    /// An `events` dropped the oldest event of its queue, of the source of the arm at this index (spec 6.5).
    #[allow(clippy::too_many_arguments)]
    fn dropped(&mut self, at: i64, frame: u64, node: &Node, iter: &[u64], arm: usize, event: EventValue<'_>, handles: &dyn Describe) {
        let _ = (at, frame, node, iter, arm, event, handles);
    }
    /// The number of the last event it wrote, as the trace numbers it (`seq`), which the `from` of an event of an `events` gives;
    /// none when it numbers none, or has stopped writing.
    fn last(&self) -> Option<u64> {
        None
    }
    fn set(&mut self, at: i64, frame: u64, element: ElementId, value: &Value, by: SetBy, handles: &dyn Describe) {
        let _ = (at, frame, element, value, by, handles);
    }
}

/// An event of an `events` (spec 6.5): its value, and the number of the event of the trace that made it ([`Observer::last`]).
#[derive(Clone, Copy, Debug)]
pub struct EventValue<'a> {
    pub value: &'a Value,
    pub from: Option<u64>,
}

/// What a node gave when it ended: its outputs, in the order of its signature, and whether it skipped (spec 7.2), when they
/// are its defaults and the error passed on.
#[derive(Clone, Copy, Debug)]
pub struct Outputs<'a> {
    pub values: &'a [Value],
    pub skipped: bool,
}

/// An observer that hears nothing.
pub struct Unobserved;

impl Observer for Unobserved {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// The function finished with an error on its output `err` (spec 7.5).
    Error,
    Aborted,
    Fault,
}

/// A loop where it was: its function, its node, and its iteration, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopAt {
    pub function: FunctionId,
    pub node: Name,
    pub iteration: u64,
}

/// Where a fault happened (commands.md 7, `fault`).
#[derive(Clone, Debug)]
pub struct FaultAt {
    pub fault: Fault,
    pub function: FunctionId,
    /// `None` for a fault at no node: a bug found between nodes.
    pub node: Option<Name>,
    /// The statement of the node, in the file of its function.
    pub origin: Option<Id>,
    /// The loops around it, from the top-level function down, outermost first.
    pub loops: Vec<LoopAt>,
    /// For `LC8001`, the iteration of the loop itself that would pass the limit, from 0.
    pub iteration: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct AbortAt {
    pub by: AbortBy,
    /// Nanoseconds on the clock of the run.
    pub at: i64,
    /// Each loop going when the abort came, outermost first.
    pub loops: Vec<LoopAt>,
}

/// Where a queue or a notifier was made (commands.md 7): the node of its `queue.new` or `notifier.new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeAt {
    pub function: FunctionId,
    pub node: Option<Name>,
    pub origin: Option<Id>,
}

/// A queue that is not closed: as the run ended (commands.md 7, `queues`), or as a read of the [`QueueStore`] found it.
#[derive(Clone, Debug)]
pub struct OpenQueue {
    pub made: MadeAt,
    /// How many values it still held.
    pub items: u64,
    /// How many it can hold.
    pub capacity: u64,
}

/// What a task waited for when the run ended (commands.md 7, `waits`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitFor {
    /// A queue, empty for a `queue.dequeue`, full for a `queue.enqueue`.
    Queue {
        made: MadeAt,
        full: bool,
    },
    Notifier {
        made: MadeAt,
    },
    /// The lock of the resource opened there (spec 8.1).
    Lock {
        made: MadeAt,
    },
    /// A `time.wait`, for the time it still had to sleep.
    Timeout {
        ns: i64,
    },
    /// An `events` (spec 6.5), by the names of its sources other than its `timeout`, in the order of its arms.
    Events {
        sources: Vec<Name>,
    },
}

/// An `events` that dropped events past the bound of its queue (spec 6.5, commands.md 7, `events`).
#[derive(Clone, Debug)]
pub struct DroppedAt {
    pub function: FunctionId,
    pub node: Name,
    pub origin: Id,
    /// The number of the frame of its call, as the trace numbers it.
    pub frame: u64,
    /// How many it dropped, by source, in the order of its arms: only the sources that dropped one.
    pub dropped: Vec<(Name, u64)>,
}

/// A task that waited when the run ended, on a deadlock (`LC8010`) or an abort (spec 8.3).
#[derive(Clone, Debug)]
pub struct WaitAt {
    pub function: FunctionId,
    pub node: Option<Name>,
    /// The loops around it, outermost first.
    pub loops: Vec<LoopAt>,
    pub what: WaitFor,
}

/// A resource the run opened (spec 8.1): a handle that a native call gave.
#[derive(Clone, Debug)]
pub struct Resource {
    pub handle: Handle,
    /// What its library says of it when the run ended.
    pub info: Option<HandleInfo>,
    /// The node that opened it.
    pub function: FunctionId,
    pub node: Option<Name>,
    pub origin: Option<Id>,
    /// The calls that led to that node, innermost first, as for the origin of an error: only those a report shows
    /// ([`Opened`]), of `callers_len`.
    pub callers: Arc<[Place]>,
    pub callers_len: usize,
    /// An abort or a fault closed it through its library.
    pub released: bool,
    /// A call that held it was abandoned when the grace period ended.
    pub leaked: bool,
}

/// A setting of the panel, and whether it applied before the run ended.
#[derive(Clone, Debug)]
pub struct Applied {
    pub setting: PanelSetting,
    pub applied: bool,
}

/// How a run ended: what its report says (commands.md 7).
#[derive(Debug)]
pub struct RunEnd {
    pub status: Status,
    /// The outputs of the function, in the order of its signature; none when it did not finish.
    pub outputs: Vec<Value>,
    pub fault: Option<FaultAt>,
    pub abort: Option<AbortAt>,
    /// The clock of the run when it ended, in nanoseconds.
    pub clock: i64,
    /// In the order they were opened.
    pub resources: Vec<Resource>,
    /// Of every library, in code point order of their resources.
    pub instruments: Vec<InstrumentLog>,
    /// What each library kept of the values it was given, by its name.
    pub logs: Vec<(String, Logs)>,
    /// The lines the program wrote with `console.write_line`.
    pub console: ConsoleLines,
    pub panel: Vec<Applied>,
    /// How many queues `queue.new` made (spec 8.3).
    pub queues_made: u64,
    /// The queues never closed, in the order they were made.
    pub open_queues: Vec<OpenQueue>,
    /// On a deadlock or an abort, each task that waited, in the global order.
    pub waits: Vec<WaitAt>,
    /// Each `events` that dropped events, in the order its call ended (spec 6.5).
    pub events: Vec<DroppedAt>,
    /// The errors that came out of an `err` output wired nowhere (spec 7.5).
    pub lost: Lost,
    /// Nodes run, skipped ones included.
    pub nodes: u64,
    /// The logical size still counted when the run ended: 0 for every end, since what the run held is given back.
    pub held: u64,
}

/// What a run is given.
pub struct Run<'a> {
    pub program: &'a Program,
    pub names: &'a Interner,
    /// The files of the `Checked` the program was lowered from, which name where an error was made.
    pub files: &'a [CheckedFile],
    pub natives: &'a [Native<'a>],
    /// The inputs of the top-level function, in the order of its signature, in their types.
    pub inputs: Vec<Value>,
    pub settings: Settings,
    /// What its libraries learn of it besides their sections (io.md 7): the mode is that of the settings.
    pub context: Context,
}

/// Runs `functions[0]` of the program to its end, in deterministic mode, or in real time with [`Settings::real_time`]. It
/// never panics: a panic of a primitive or of a
/// native library is caught and ends the run with the fault `LC8004`.
pub fn run(run: Run<'_>, control: &mut dyn Control, observer: &mut dyn Observer) -> RunEnd {
    machine::Machine::new(run, control, observer).go()
}
