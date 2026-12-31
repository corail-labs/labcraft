//! The scheduler (`docs/architecture.md`, 10.4): the ready nodes by their position, the sleepers by their time, the keys of
//! native calls, the locks of `atomic` functions (`locks`), the frames of calls and the instances of regions, and how a run
//! winds down after an abort or a fault.

use std::any::Any;
use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use labcraft_check::primitives::primitive;
use labcraft_ir::{ConstId, FunctionId, Gather, Node, NodeKind, PortOf, Program, Region, Skip, Source};
use labcraft_trace::value::{ARRAY_HEAD, ARRAY_MAX};
use labcraft_types::panel::Press;
use labcraft_types::{Interner, Name, Ty};

use super::lost::Losses;
use super::memory::{Memory, NODE_COST};
use super::plan::Plan;
use super::position::{Pos, child, compare, root};
use super::{
    AbortAt, AbortBy, Applied, CLOCK_END, Control, FaultAt, Live, LoopAt, Observer, Outputs, PanelSetting, PanelStore, Progress, RealTime, Resource,
    Run, RunEnd, SetBy, Settings, Status, WaitAt,
};
use crate::convert::{Env, constant, read};
use crate::fault::{Fault, FaultCode};
use crate::json::Describe;
use crate::native::{CallContext, CallId, ConsoleLines, HandleInfo, Job, Key, LibraryRun, LogBudget, Mode, NativeOutcome, Start, Step};
use crate::pool::Work;
use crate::value::{ErrorData, Handle, Origin, Place, Value};

mod channels;
mod events;
mod locks;

pub(super) use locks::{Lock, Locking, Owner, Then};

pub(super) type InstanceId = usize;
pub(super) type TaskId = usize;
pub(super) type FrameId = usize;

/// A fault where it happened.
pub(super) type Halt = Box<FaultAt>;

/// What the scheduler runs next.
#[derive(Clone, Copy, Debug)]
pub(super) enum Ready {
    /// A node whose inputs are all there.
    Start { instance: InstanceId, node: u32 },
    /// A node that waited: a native call goes on, a `time.wait` ends.
    Resume(TaskId),
}

#[derive(Debug)]
struct Ticket {
    pos: Pos,
    seq: u64,
    what: Ready,
}

impl PartialEq for Ticket {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Ticket {}

impl PartialOrd for Ticket {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ticket {
    /// The first in the global order is the greatest, for the heap.
    fn cmp(&self, other: &Self) -> Ordering {
        compare(&other.pos, &self.pos).then(other.seq.cmp(&self.seq))
    }
}

/// SplitMix64 (Steele, Lea and Flood, 2014): the draw of a schedule seed.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// The ready nodes: by position in a heap, or, with a schedule seed, in a list where one is drawn and swapped with the last.
enum ReadyQueue {
    Ordered(BinaryHeap<Ticket>),
    Drawn(Vec<Ticket>, SplitMix64),
}

impl ReadyQueue {
    fn push(&mut self, ticket: Ticket) {
        match self {
            ReadyQueue::Ordered(heap) => heap.push(ticket),
            ReadyQueue::Drawn(list, _) => list.push(ticket),
        }
    }

    fn pop(&mut self) -> Option<Ticket> {
        match self {
            ReadyQueue::Ordered(heap) => heap.pop(),
            ReadyQueue::Drawn(list, draw) => {
                if list.is_empty() {
                    return None;
                }
                let length = u64::try_from(list.len()).unwrap_or(u64::MAX);
                let index = usize::try_from(draw.next() % length).unwrap_or(0);
                Some(list.swap_remove(index))
            }
        }
    }

    fn drain(&mut self) -> Vec<Ticket> {
        match self {
            ReadyQueue::Ordered(heap) => std::mem::take(heap).into_vec(),
            ReadyQueue::Drawn(list, _) => std::mem::take(list),
        }
    }
}

/// The loops around an instance, innermost first, through the frames of calls.
#[derive(Debug)]
pub(super) struct LoopLink {
    pub(super) function: FunctionId,
    pub(super) node: Name,
    pub(super) iteration: u64,
    /// A `for parallel`, whose iterations each have what a `notifier.wait` node remembers (spec 8.3).
    pub(super) parallel: bool,
    pub(super) parent: Option<Rc<LoopLink>>,
}

impl Drop for LoopLink {
    fn drop(&mut self) {
        let mut next = self.parent.take();
        while let Some(link) = next {
            match Rc::try_unwrap(link) {
                Ok(mut found) => next = found.parent.take(),
                Err(_) => break,
            }
        }
    }
}

/// A call waiting for a key, by its position: the first in the global order gets it.
struct Waiter {
    pos: Pos,
    seq: u64,
    task: TaskId,
}

impl PartialEq for Waiter {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Waiter {}

impl PartialOrd for Waiter {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiter {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(&other.pos, &self.pos).then(other.seq.cmp(&self.seq))
    }
}

/// Who an instance gives its results to.
#[derive(Clone, Copy, Debug)]
pub(super) enum Parent {
    Top,
    Task(TaskId),
}

/// One run of a region: the values of its arguments and of the outputs of its nodes, and what each node still waits for.
pub(super) struct Instance<'p> {
    pub(super) region: &'p Region,
    pub(super) plan: Rc<Plan>,
    slots: Vec<Option<Value>>,
    left: Vec<u32>,
    missing: Vec<u32>,
    pending: usize,
    pub(super) frame: FrameId,
    pub(super) pos: Pos,
    pub(super) iter: Rc<[u64]>,
    pub(super) loops: Option<Rc<LoopLink>>,
    pub(super) parent: Parent,
    cost: u64,
    /// The first arguments are not counted: the elements of the arrays of the `in` clauses of a `for`, which count in them.
    free: usize,
}

/// One call of a function written in LabCraft.
pub(super) struct Frame {
    pub(super) function: FunctionId,
    pub(super) number: u64,
    pub(super) depth: u32,
    /// By element: what the panel of this call holds (spec 10), which is what a read sees. An element parameter holds nothing here.
    pub(super) panel: Vec<Option<Value>>,
    /// By element parameter, in their order: the frame and the element where it lives, which a read or a write reaches (spec 10.1).
    /// Empty for the function that the run starts, whose element parameters are elements of its own.
    passed: Vec<(FrameId, labcraft_ir::ElementId)>,
    /// The `released` buttons held down and not released yet, which read `false` until then (spec 10).
    down: Vec<labcraft_ir::ElementId>,
    parent: Option<FrameId>,
    /// The node of the caller that made this call.
    site: Option<Place>,
    /// The callers of an error made in this frame, made once.
    callers: Option<Arc<[Place]>>,
    /// The locks of `atomic` functions this call took (spec 8.1), released when it ends.
    locks: Vec<Handle>,
    /// What each `notifier.wait` node of this call has seen (spec 8.3): the notifier it last read, and how many sends.
    seen: HashMap<channels::SeenKey, (usize, u64)>,
}

/// A node that does not end when it starts.
pub(super) struct Task<'p> {
    pub(super) instance: InstanceId,
    pub(super) node: u32,
    pub(super) pos: Pos,
    pub(super) state: State<'p>,
}

pub(super) enum State<'p> {
    /// A call of a function written in LabCraft, which runs in its frame.
    Call {
        frame: FrameId,
    },
    /// The arm of a `match` or a `handle` runs.
    Arm,
    /// `time.wait` sleeps.
    Wait,
    Native(NativeCall<'p>),
    /// A call of an atomic function, or a native call, that waits for the locks of its resources before it starts (8.1).
    Locking(Box<Locking<'p>>),
    Loop(LoopState<'p>),
    For(ForState<'p>),
    /// A call of `queue` or `notifier` that waits on its table (spec 8.3).
    Channel(Box<channels::ChannelWait<'p>>),
}

pub(super) struct NativeCall<'p> {
    pub(super) library: usize,
    pub(super) call: CallId,
    /// The number of the work it gave the pool, while that work goes on.
    pub(super) blocked: Option<u64>,
    pub(super) held: Vec<Key>,
    /// The locks of `atomic` functions it waited for, which it holds for its own length (spec 8.1).
    pub(super) locks: Vec<Handle>,
    /// The inputs as the skip reads them, for the outputs of a call that fails (spec 7.2).
    pub(super) inputs: Vec<Value>,
    pub(super) skip: &'p Skip,
}

pub(super) struct LoopState<'p> {
    pub(super) region: &'p Region,
    pub(super) iteration: u64,
    pub(super) carries: usize,
    /// The values passed in, which each iteration reads.
    pub(super) passed: Vec<Value>,
    pub(super) gathered: Vec<Gathered>,
    pub(super) continue_on_error: bool,
}

/// What a `collect` or a `last` line of a loop holds between its iterations (spec 6.2).
pub(super) enum Gathered {
    /// By iteration: a parallel `for` ends its iterations in any order.
    Each(Vec<Option<Value>>),
    /// The value of the iteration of the highest index so far, with that index; `default` when none ran.
    Last { kept: Option<(u64, Value)>, default: ConstId },
}

impl Gathered {
    pub(super) fn of(gathers: &[Gather]) -> Vec<Self> {
        gathers
            .iter()
            .map(|gather| match gather {
                Gather::Collect => Self::Each(Vec::new()),
                Gather::Last { default } => Self::Last { kept: None, default: *default },
            })
            .collect()
    }

    /// Keeps the value of iteration `at`, and gives back the value that it holds no more, to release: the one a later
    /// iteration of a `last` replaces, or this one, when a parallel `for` ended a later iteration first.
    pub(super) fn keep(&mut self, at: u64, value: Value) -> Option<Value> {
        match self {
            Self::Each(values) => {
                let at = usize::try_from(at).unwrap_or(usize::MAX);
                if values.len() <= at {
                    values.resize(at.saturating_add(1), None);
                }
                if let Some(place) = values.get_mut(at) {
                    *place = Some(value);
                }
                None
            }
            Self::Last { kept, .. } => match kept {
                Some((index, _)) if *index > at => Some(value),
                _ => kept.replace((at, value)).map(|(_, old)| old),
            },
        }
    }
}

pub(super) enum Clause {
    Each(Value),
    Range { low: i128, kind: labcraft_types::NumberKind },
}

pub(super) struct ForState<'p> {
    pub(super) region: &'p Region,
    pub(super) parallel: bool,
    /// Iterations started.
    pub(super) iteration: u64,
    /// Iterations ended.
    pub(super) ended: u64,
    pub(super) count: u64,
    /// Its region gives the condition of an `until` after the carries (spec 6.2, 0.7.0).
    pub(super) until: bool,
    pub(super) clauses: Vec<Clause>,
    /// The carries between two iterations, which the next one takes; never counted here, since an instance counts them.
    pub(super) carries: Vec<Value>,
    pub(super) carry_count: usize,
    pub(super) passed: Vec<Value>,
    /// By `collect` or `last`, in their order.
    pub(super) gathered: Vec<Gathered>,
}

pub(super) struct NativeSlot {
    name: String,
    run: Box<dyn LibraryRun>,
}

/// The libraries of the run, which say what a handle is when the trace writes it. A panic of one is caught: the handle then
/// shows only its type.
pub(super) struct Described<'a>(pub(super) &'a [NativeSlot]);

impl Describe for Described<'_> {
    fn describe(&self, handle: Handle) -> Option<HandleInfo> {
        let slot = self.0.get(handle.library as usize)?;
        catch_unwind(AssertUnwindSafe(|| slot.run.describe(handle))).ok().flatten()
    }
}

struct Opened {
    handle: Handle,
    function: FunctionId,
    node: Option<Name>,
    origin: Option<labcraft_graph::Id>,
    /// The calls that led to the node, innermost first: only those a report shows, all of them up to `ARRAY_MAX`, else
    /// the first `ARRAY_HEAD`, so that a deep open keeps 64 places at most, not one per frame above it.
    callers: Arc<[Place]>,
    /// How many calls led there.
    callers_len: usize,
    released: bool,
    leaked: bool,
}

/// Work of the pool that ended: what it returned, or nothing when it panicked.
struct JobDone {
    task: TaskId,
    serial: u64,
    out: Option<Box<dyn Any + Send>>,
}

enum Ending {
    Finished(Vec<Value>),
    Aborted(AbortAt),
    Faulted(FaultAt),
}

pub(super) struct Machine<'p, 'o> {
    pub(super) program: &'p Program,
    pub(super) names: &'p Interner,
    pub(super) settings: Settings,
    control: &'o mut dyn Control,
    pub(super) observer: &'o mut dyn Observer,
    pub(super) now: i64,
    seq: u64,
    ready: ReadyQueue,
    sleepers: BinaryHeap<Reverse<(i64, u64, TaskId)>>,
    instances: Vec<Option<Instance<'p>>>,
    free_instances: Vec<InstanceId>,
    pub(super) tasks: Vec<Option<Task<'p>>>,
    free_tasks: Vec<TaskId>,
    pub(super) frames: Vec<Option<Frame>>,
    free_frames: Vec<FrameId>,
    next_frame: u64,
    plans: HashMap<*const Region, Rc<Plan>>,
    pub(super) memory: Memory,
    pub(super) nodes_run: u64,
    pub(super) natives: Vec<NativeSlot>,
    pub(super) native_of: HashMap<labcraft_types::LibraryId, usize>,
    holders: HashMap<Key, TaskId>,
    waiting: HashMap<Key, BinaryHeap<Waiter>>,
    /// The locks of `atomic` functions, by handle (spec 8.1, architecture 10.4): empty in a run without an atomic call.
    locks: HashMap<Handle, Lock>,
    /// The queues and the notifiers of the run, by their number less one (spec 8.3).
    queues: Vec<channels::QueueEntry>,
    notifiers: Vec<channels::NotifierEntry>,
    /// The timeouts of the calls that wait on a queue or a notifier, by their time (spec 8.3): they come after every node
    /// ready at their time, so that a value put at a time is there for a call that waited until that time.
    timeouts: BinaryHeap<Reverse<(i64, u64, TaskId)>>,
    /// How many calls wait on a queue or a notifier.
    channel_waits: usize,
    /// How many of `timeouts` something freed first.
    stale_timeouts: usize,
    /// What waited when the run ended on a deadlock or an abort.
    waits: Vec<WaitAt>,
    /// By function: its `events` nodes, found once as the run starts (spec 6.5).
    events_nodes: Vec<Rc<[&'p Node]>>,
    /// The queue of each `events` of each call, by its frame and its node.
    event_queues: HashMap<(FrameId, labcraft_graph::Id), events::EventQueue<'p>>,
    /// By element, where it lives: the `events` that name it, by their frame, their node and the arm of the element.
    listeners: HashMap<(FrameId, labcraft_ir::ElementId), Vec<events::Listener>>,
    /// The `events` that dropped events, as their calls ended.
    dropped_at: Vec<super::DroppedAt>,
    /// The errors that came out of an `err` output wired nowhere (spec 7.5), and what they and the logs may keep.
    losses: Losses,
    budget: LogBudget,
    /// The notifier that the `notifier.send` that ends now gave a value: the `ran` of its node is what an event of it comes from.
    sent: Option<usize>,
    /// Which types hold a resource, found once each.
    holds: labcraft_ir::Holds,
    /// The owner that each native call that waits for a lock is given.
    next_owner: u64,
    opened: Vec<Opened>,
    opened_index: HashMap<Handle, usize>,
    /// The settings of `set`, by time, of which those before `next_setting` have applied.
    panel: Vec<Applied>,
    next_setting: usize,
    /// The settings that applied, in the order they applied: those of `set` and of `run.set_element`.
    applied: Vec<Applied>,
    /// The settings of `run.set_element` taken that never applied, a fault ending the run first.
    never: Vec<Applied>,
    /// In real time: the pool, what wakes the scheduler, and the time of the start.
    real_time: Option<RealTime>,
    /// What the store of the panel let go at its last change, given back to the memory of the run: kept to spare a buffer each
    /// time.
    gone: Vec<Value>,
    /// By function: its outputs that an indicator shows, by their index among the results of its body, and that element (spec
    /// 10). Found once, as the run starts, so that a node that ends asks nothing more of a function without one.
    indicators: Vec<Vec<(usize, labcraft_ir::ElementId)>>,
    /// The work of the pool that ended, which the scheduler takes when it wakes.
    jobs: Arc<Mutex<Vec<JobDone>>>,
    /// Calls whose work is on the pool.
    blocked: usize,
    /// The real time spent waiting for the human's answer to a question of io.md 4, in deterministic mode, where the
    /// thread of the run waits for it: not counted by `--max-real-time` (decision of the owner, 2026-11-28).
    asked_ns: u64,
    serial: u64,
    done: Vec<InstanceId>,
    ending: Option<Ending>,
    stopping: bool,
    /// For each function: its name as reports show it, and the file it is in.
    shown: Vec<(Arc<str>, Arc<str>)>,
    files: &'p [labcraft_check::CheckedFile],
    inputs: Vec<Value>,
    pub(super) err_name: Option<Name>,
    /// A library that panicked as its run started.
    broken: Option<String>,
}

impl ForState<'_> {
    pub(super) fn carries_count(&self) -> usize {
        self.carry_count
    }
}

impl<'p, 'o> Machine<'p, 'o> {
    pub(super) fn new(run: Run<'p>, control: &'o mut dyn Control, observer: &'o mut dyn Observer) -> Self {
        let Run { program, names, files, natives, inputs, mut settings, context } = run;
        let real_time = settings.real_time.take();
        let mode = if real_time.is_some() { Mode::RealTime } else { Mode::Deterministic };
        let budget = LogBudget::of_run(settings.max_memory);
        let mut native_of = HashMap::new();
        let mut slots = Vec::with_capacity(natives.len());
        let mut broken = None;
        // A handle carries the index of its library among those of the run, which is its place here: a library that panics
        // as it starts ends the run before anything runs.
        for (index, native) in natives.iter().enumerate() {
            let number = u32::try_from(index).unwrap_or(u32::MAX);
            match catch_unwind(AssertUnwindSafe(|| {
                native.native.start_run(Start { library: number, simulation: native.simulation, budget: budget.clone(), mode, context: &context })
            })) {
                Ok(run) => {
                    for library in native.libraries {
                        native_of.insert(*library, slots.len());
                    }
                    slots.push(NativeSlot { name: native.native.name().to_owned(), run });
                }
                Err(_) => {
                    broken = Some(native.native.name().to_owned());
                    break;
                }
            }
        }
        let shown = program
            .functions
            .iter()
            .map(|function| {
                let file = files.get(function.file as usize).map_or("", |file| file.shown.as_str());
                (Arc::from(&*function.shown), Arc::from(file))
            })
            .collect();
        let mut panel: Vec<Applied> = std::mem::take(&mut settings.panel).into_iter().map(|setting| Applied { setting, applied: false }).collect();
        panel.sort_by_key(|applied| applied.setting.at);
        let ready = match settings.schedule_seed {
            Some(seed) => ReadyQueue::Drawn(Vec::new(), SplitMix64(seed)),
            None => ReadyQueue::Ordered(BinaryHeap::new()),
        };
        Machine {
            program,
            names,
            memory: Memory::new(settings.max_memory, settings.max_made),
            settings,
            control,
            observer,
            now: 0,
            seq: 0,
            ready,
            sleepers: BinaryHeap::new(),
            instances: Vec::new(),
            free_instances: Vec::new(),
            tasks: Vec::new(),
            free_tasks: Vec::new(),
            frames: Vec::new(),
            free_frames: Vec::new(),
            next_frame: 0,
            plans: HashMap::new(),
            nodes_run: 0,
            natives: slots,
            native_of,
            holders: HashMap::new(),
            waiting: HashMap::new(),
            locks: HashMap::new(),
            queues: Vec::new(),
            notifiers: Vec::new(),
            timeouts: BinaryHeap::new(),
            channel_waits: 0,
            stale_timeouts: 0,
            waits: Vec::new(),
            events_nodes: Vec::new(),
            event_queues: HashMap::new(),
            listeners: HashMap::new(),
            dropped_at: Vec::new(),
            losses: Losses::default(),
            budget,
            sent: None,
            holds: labcraft_ir::Holds::default(),
            next_owner: 0,
            opened: Vec::new(),
            opened_index: HashMap::new(),
            panel,
            next_setting: 0,
            applied: Vec::new(),
            never: Vec::new(),
            real_time,
            gone: Vec::new(),
            indicators: Vec::new(),
            jobs: Arc::default(),
            blocked: 0,
            asked_ns: 0,
            serial: 0,
            done: Vec::new(),
            ending: None,
            stopping: false,
            shown,
            files,
            inputs,
            err_name: names.find("err"),
            broken,
        }
    }

    pub(super) fn env(&self) -> Env<'p> {
        Env { program: self.program, names: self.names }
    }

    // The run ------------------------------------------------------------------------------------------------------------

    pub(super) fn go(mut self) -> RunEnd {
        let result = self.start_top().and_then(|()| self.drain()).and_then(|()| self.schedule());
        if let Err(fault) = result {
            self.ending = Some(Ending::Faulted(*fault));
        }
        if !matches!(self.ending, Some(Ending::Finished(_))) {
            self.wind_down();
        }
        self.end()
    }

    fn start_top(&mut self) -> Result<(), Halt> {
        if let Some(library) = &self.broken {
            return Err(self.halt_at(None, panicked(library)));
        }
        if self.settings.timeout.is_some_and(|timeout| timeout > CLOCK_END) {
            let fault = Fault::new(FaultCode::Clock, "the timeout of the run is past the end of its clock, 2^62 ns (cli.md 6.2)");
            return Err(self.halt_at(None, fault));
        }
        let program = self.program;
        let top = FunctionId(0);
        let Some(function) = program.functions.first() else { return Err(self.halt_at(None, Fault::bug("a program without a function"))) };
        let labcraft_ir::Body::Region(region) = &function.body else {
            return Err(self.halt_at(None, Fault::bug("a run starts at a function written in LabCraft, and this one is `extern`")));
        };
        let inputs = std::mem::take(&mut self.inputs);
        if inputs.len() != function.inputs.len() {
            return Err(self.halt_at(None, Fault::bug("the inputs of a run, not those of its function")));
        }
        self.indicators = program.functions.iter().map(indicators_of).collect();
        self.events_nodes = program.functions.iter().map(|function| events::events_nodes(&function.body)).collect();
        let frame = self.new_frame(top, None, None, 1, &inputs, Vec::new()).map_err(|fault| self.halt_at(None, fault))?;
        self.start_store(frame).map_err(|fault| self.halt_at(None, fault))?;
        let number = self.frame(frame).map_or(0, |frame| frame.number);
        self.observer.call(self.now, number, None, top, &inputs, &Described(&self.natives));
        self.outputs_at_start(frame, top, region, &inputs).map_err(|fault| self.halt_at(None, fault))?;
        self.new_instance(region, inputs, frame, root(), Rc::from([]), None, Parent::Top).map_err(|fault| self.halt_at(None, fault))?;
        Ok(())
    }

    /// Runs until the function ends, an abort, or a fault. In real time the clock is read between two nodes, and what is due
    /// by then (the settings, the timeout, the sleepers, the work of the pool, the settings of `run.set_element`) is taken
    /// before the next node; with no node ready, the scheduler waits until the next time it knows of, or until it is woken.
    fn schedule(&mut self) -> Result<(), Halt> {
        self.tick();
        self.at_this_time()?;
        loop {
            if self.ending.is_some() {
                return Ok(());
            }
            // Taken before what can wake it is looked at, so that a wake that comes in between ends the wait at once.
            let seen = self.real_time.as_ref().map(|real| real.wake.seen());
            // The clock first, so that an abort is dated when it is seen.
            self.tick();
            if let Some(by) = self.control.abort() {
                self.abort(by);
                return Ok(());
            }
            if seen.is_some() {
                self.take_live()?;
                self.jobs_done()?;
                self.at_this_time()?;
                if self.ending.is_some() {
                    return Ok(());
                }
                self.wake_sleepers();
            }
            if self.control.wants_progress() {
                let progress = Progress { clock: self.now, opened: self.opened.len(), loops: self.loops_going(), console: self.console() };
                self.control.progress(progress);
            }
            if let Some(ticket) = self.ready.pop() {
                self.check_real_time(&ticket)?;
                self.run_ticket(ticket)?;
                self.drain()?;
                continue;
            }
            // Every node ready at this time has run: the timeouts of this time come now.
            if self.time_out() {
                continue;
            }
            let sleeper = self.sleepers.peek().map(|Reverse((wake, _, _))| *wake);
            let wake = [sleeper, self.next_timeout()].into_iter().flatten().min();
            let next_setting = self.panel.get(self.next_setting).map(|applied| applied.setting.at);
            if let Some(seen) = seen {
                let until = [wake, next_setting, self.settings.timeout].into_iter().flatten().min();
                if until.is_none() && self.blocked == 0 && self.channel_waits == 0 {
                    return Err(self.waits_for_nothing());
                }
                self.wait(seen, until);
                continue;
            }
            // A setting still to come can change what the loops read: no deadlock before it (spec 8.3).
            let Some(wake) = wake.or(next_setting) else {
                return Err(if self.channel_waits > 0 { self.deadlock() } else { self.waits_for_nothing() });
            };
            let next = [Some(wake), next_setting, self.settings.timeout].into_iter().flatten().min().unwrap_or(wake);
            self.now = self.now.max(next);
            self.at_this_time()?;
            if self.ending.is_some() {
                return Ok(());
            }
            self.wake_sleepers();
        }
    }

    /// In real time, the clock of the run follows the real one, never back, and never past its end.
    fn tick(&mut self) {
        if self.real_time.is_some() {
            let real = i64::try_from(self.control.real_ns()).unwrap_or(i64::MAX).min(CLOCK_END);
            self.now = self.now.max(real);
        }
    }

    /// In real time, waits until `until` on the clock of the run, or until something wakes the scheduler.
    fn wait(&mut self, seen: u64, until: Option<i64>) {
        let Some(wake) = self.real_time.as_ref().map(|real| real.wake.clone()) else { return };
        self.control.wait(&wake, seen, until.map(|until| u64::try_from(until).unwrap_or(0)));
    }

    /// The time `time.now` gives: the clock of the run, from 1970-01-01T00:00:00Z in deterministic mode (Q-21), from the
    /// start of the run in real time.
    pub(super) fn time(&self) -> i64 {
        let epoch = self.real_time.as_ref().map_or(0, |real| real.epoch);
        epoch.saturating_add(self.now)
    }

    /// The settings of `run.set_element`, applied now, before the nodes ready now: the reads that start after it see it. A
    /// value that does not fit in the memory of the run is refused and the run goes on (decision of the owner, 2026-11-11);
    /// every setting taken gets its answer, those after a fault that they never applied.
    fn take_live(&mut self) -> Result<(), Halt> {
        let mut taken = self.control.live().into_iter();
        while let Some(Live { tag, element, value }) = taken.next() {
            let setting = PanelSetting { element, value, at: self.now, by: SetBy::RunSetElement };
            match self.apply(setting.clone()) {
                Ok(()) => self.control.applied(tag, Some(self.now)),
                Err(fault) if fault.code == FaultCode::Memory => self.control.refused(tag, &fault),
                Err(fault) => {
                    // That one and those after it never apply, and `panel` of the report says so, as their answers do.
                    self.never.push(Applied { setting, applied: false });
                    self.control.applied(tag, None);
                    for Live { tag, element, value } in taken {
                        let setting = PanelSetting { element, value, at: self.now, by: SetBy::RunSetElement };
                        self.never.push(Applied { setting, applied: false });
                        self.control.applied(tag, None);
                    }
                    return Err(self.halt_at(None, fault));
                }
            }
        }
        Ok(())
    }

    /// Applies a setting of the top-level panel now, and keeps it for `panel` of the report, where its value counts in the
    /// memory of the run until the run ends, as a wire's does: once, however many hold it.
    fn apply(&mut self, mut setting: PanelSetting) -> Result<(), Fault> {
        if !self.memory.hold(&setting.value) {
            return Err(memory_fault("a panel element", crate::value::logical_size(&setting.value)));
        }
        if let Err(fault) = self.set_element(0, setting.element, setting.value.clone(), setting.by) {
            self.memory.release(&setting.value);
            return Err(fault);
        }
        setting.at = self.now;
        self.applied.push(Applied { setting, applied: true });
        Ok(())
    }

    /// The work of the pool that ended: each call is given what its work returned, and steps on in its place among the ready
    /// nodes. Work that panicked is the fault `LC8004` at its node, after every other has been taken.
    fn jobs_done(&mut self) -> Result<(), Halt> {
        if self.blocked == 0 {
            return Ok(());
        }
        let done = std::mem::take(&mut *self.jobs.lock().unwrap_or_else(PoisonError::into_inner));
        let mut fault = None;
        for JobDone { task, serial, out } in done {
            let Some(Task { instance, node, pos, state: State::Native(call) }) = self.task_mut(task) else { continue };
            if call.blocked != Some(serial) {
                continue;
            }
            call.blocked = None;
            let (instance, node, pos, library, id) = (*instance, *node, Rc::clone(pos), call.library, call.call);
            self.blocked = self.blocked.saturating_sub(1);
            let resumed = match (out, self.natives.get_mut(library)) {
                (Some(out), Some(slot)) => catch_unwind(AssertUnwindSafe(|| slot.run.resume(id, out))).is_ok(),
                _ => false,
            };
            if resumed {
                self.push_ready(pos, Ready::Resume(task));
                continue;
            }
            self.drop_call(task);
            if !self.stopping && fault.is_none() {
                let name = self.natives.get(library).map_or_else(String::new, |slot| slot.name.clone());
                fault = Some(self.halt(instance, node, panicked(&name)));
            }
        }
        fault.map_or(Ok(()), Err)
    }

    /// At one time on the clock: the settings of that time, then the timeout, before the nodes (cli.md 6.2).
    fn at_this_time(&mut self) -> Result<(), Halt> {
        while let Some(applied) = self.panel.get(self.next_setting) {
            if applied.setting.at > self.now {
                break;
            }
            // Dated when it applies, which in real time can be a little after the time it was given for.
            let setting = applied.setting.clone();
            self.apply(setting).map_err(|fault| self.halt_at(None, fault))?;
            self.next_setting += 1;
        }
        if self.settings.timeout.is_some_and(|timeout| timeout <= self.now) {
            self.abort(AbortBy::Timeout);
        }
        Ok(())
    }

    fn wake_sleepers(&mut self) {
        while let Some(Reverse((wake, _, task))) = self.sleepers.peek().copied() {
            if wake > self.now {
                break;
            }
            self.sleepers.pop();
            if let Some(pos) = self.task(task).map(|task| Rc::clone(&task.pos)) {
                self.push_ready(pos, Ready::Resume(task));
            }
        }
    }

    /// The real time the run took, what `--max-real-time` bounds: less the time it waited for the human's answers.
    fn real_ns_run(&mut self) -> u64 {
        self.control.real_ns().saturating_sub(self.asked_ns)
    }

    fn check_real_time(&mut self, ticket: &Ticket) -> Result<(), Halt> {
        let Some(limit) = self.settings.max_real_time else { return Ok(()) };
        if self.real_ns_run() <= limit {
            return Ok(());
        }
        let fault = Fault::new(
            FaultCode::RealTime,
            format!("the run has taken more than {} s of real time (--max-real-time), which depends on the speed of the machine", limit as f64 / 1e9),
        );
        Err(match ticket.what {
            Ready::Start { instance, node } => self.halt(instance, node, fault),
            Ready::Resume(task) => match self.task(task).map(|task| (task.instance, task.node)) {
                Some((instance, node)) => self.halt(instance, node, fault),
                None => self.halt_at(None, fault),
            },
        })
    }

    fn run_ticket(&mut self, ticket: Ticket) -> Result<(), Halt> {
        match ticket.what {
            Ready::Start { instance, node } => super::nodes::start(self, instance, node, ticket.pos),
            Ready::Resume(task) => match self.task(task).map(|task| &task.state) {
                Some(State::Wait) => {
                    let Some(task) = self.take_task(task) else { return Ok(()) };
                    self.finish(task.instance, task.node, vec![Value::NONE], false)
                }
                Some(State::Locking(_)) => self.take_locks(task),
                Some(State::Channel(_)) => self.channel_resume(task),
                Some(_) => self.step_native(task),
                None => Ok(()),
            },
        }
    }

    /// No task is ready or asleep, and the function has not ended: a bug of the runtime (`LC8004`), at a call that waits for
    /// a lock if one does, since no deadlock can wait for one (spec 8.1, architecture 10.4).
    fn waits_for_nothing(&self) -> Halt {
        let waiting = self.tasks.iter().flatten().find(|task| matches!(task.state, State::Locking(_)));
        match waiting {
            Some(task) => {
                let message = "calls wait for the lock of an `atomic` function while no task is ready or asleep (spec 8.1)";
                self.halt(task.instance, task.node, Fault::bug(message))
            }
            None => self.halt_at(None, Fault::bug("the run waits for nothing, and its function has not ended")),
        }
    }

    /// The instances whose nodes have all ended give their results, iteratively, since an end can end what contains it.
    pub(super) fn drain(&mut self) -> Result<(), Halt> {
        while let Some(instance) = self.done.pop() {
            if self.ending.is_some() {
                return Ok(());
            }
            super::nodes::complete(self, instance)?;
        }
        Ok(())
    }

    pub(super) fn finished(&mut self, outputs: Vec<Value>) {
        self.ending = Some(Ending::Finished(outputs));
    }

    fn abort(&mut self, by: AbortBy) {
        if self.ending.is_some() {
            return;
        }
        let loops = self.loops_going();
        // The report of an abort names each wait (spec 8.3).
        self.waits = self.waits_now();
        self.ending = Some(Ending::Aborted(AbortAt { by, at: self.now, loops }));
    }

    /// Each loop that runs, outermost first: by the position of its node.
    fn loops_going(&self) -> Vec<LoopAt> {
        let mut going: Vec<(Pos, LoopAt)> = self
            .tasks
            .iter()
            .flatten()
            .filter_map(|task| {
                let iteration = match &task.state {
                    State::Loop(state) => state.iteration,
                    State::For(state) if state.parallel => state.ended,
                    State::For(state) => state.iteration.saturating_sub(1),
                    _ => return None,
                };
                let instance = self.instance(task.instance)?;
                let node = instance.region.nodes.get(task.node as usize)?;
                let function = self.frame(instance.frame)?.function;
                Some((Rc::clone(&task.pos), LoopAt { function, node: node.name, iteration }))
            })
            .collect();
        going.sort_by(|a, b| compare(&a.0, &b.0));
        going.into_iter().map(|(_, at)| at).collect()
    }

    // Winding down (spec 8.2) ------------------------------------------------------------------------------------------------

    /// After an abort or a fault: no node starts, waits end at once, native calls in progress go on until the grace period
    /// ends, on the clock of the run; those still going then are abandoned, and their resources reported as leaked. Then each
    /// resource the run opened is released by its library.
    fn wind_down(&mut self) {
        self.stopping = true;
        // The waits for a lock end at once, and the table goes with the run (spec 8.2); so do the waits on a queue or a
        // notifier, and their timeouts.
        self.locks.clear();
        self.timeouts.clear();
        let deadline = self.now.saturating_add(self.settings.grace.max(0)).min(CLOCK_END);
        let natives: Vec<Ticket> = self.ready.drain().into_iter().filter(|ticket| self.is_native(ticket.what)).collect();
        for ticket in natives {
            self.ready.push(ticket);
        }
        let sleeping: Vec<Reverse<(i64, u64, TaskId)>> =
            std::mem::take(&mut self.sleepers).into_iter().filter(|Reverse((_, _, task))| self.is_native(Ready::Resume(*task))).collect();
        self.sleepers = sleeping.into_iter().collect();
        // Ended from outside, the grace period ends now, not at its deadline.
        let mut cut = false;
        loop {
            let seen = self.real_time.as_ref().map(|real| real.wake.seen());
            self.tick();
            // A library that never ends a call, asking to wait 0 ns again and again, is stopped by the real time of the run.
            if self.settings.max_real_time.is_some_and(|limit| self.real_ns_run() > limit) {
                break;
            }
            if self.control.grace_over() {
                cut = true;
                break;
            }
            if seen.is_some() {
                let _ = self.jobs_done();
                if self.now >= deadline {
                    break;
                }
                self.wake_sleepers();
            }
            if let Some(ticket) = self.ready.pop() {
                if let Ready::Resume(task) = ticket.what {
                    let _ = self.step_native(task);
                }
                continue;
            }
            let wake = self.sleepers.peek().map(|Reverse((wake, _, _))| *wake).filter(|wake| *wake <= deadline);
            if let Some(seen) = seen {
                // A call that sleeps past the deadline, or whose work is on the pool, is waited for until the deadline.
                if self.sleepers.is_empty() && self.blocked == 0 {
                    break;
                }
                self.wait(seen, Some(wake.unwrap_or(deadline)));
                continue;
            }
            match wake {
                Some(wake) => {
                    self.now = self.now.max(wake);
                    self.wake_sleepers();
                }
                None => break,
            }
        }
        let abandoned: Vec<TaskId> = (0..self.tasks.len()).filter(|task| self.is_native(Ready::Resume(*task))).collect();
        if !abandoned.is_empty() && !cut {
            self.now = self.now.max(deadline);
        }
        for task in abandoned {
            let Some(Task { state: State::Native(call), .. }) = self.take_task(task) else { continue };
            if let Some(slot) = self.natives.get_mut(call.library) {
                let _ = catch_unwind(AssertUnwindSafe(|| slot.run.cancel(call.call)));
            }
            self.release_native(&call);
            for handle in handles_in(&call.inputs) {
                if let Some(index) = self.opened_index.get(&handle).copied()
                    && let Some(opened) = self.opened.get_mut(index)
                {
                    opened.leaked = true;
                }
            }
        }
        for index in 0..self.opened.len() {
            let Some(opened) = self.opened.get(index) else { continue };
            if opened.leaked {
                continue;
            }
            let handle = opened.handle;
            let Some(slot) = self.natives.get_mut(handle.library as usize) else { continue };
            let open = catch_unwind(AssertUnwindSafe(|| slot.run.describe(handle))).ok().flatten().is_some_and(|info| info.open);
            if open {
                let _ = catch_unwind(AssertUnwindSafe(|| slot.run.release(handle)));
                if let Some(opened) = self.opened.get_mut(index) {
                    opened.released = true;
                }
            }
        }
    }

    fn is_native(&self, what: Ready) -> bool {
        match what {
            Ready::Resume(task) => matches!(self.task(task).map(|task| &task.state), Some(State::Native(_))),
            Ready::Start { .. } => false,
        }
    }

    fn end(mut self) -> RunEnd {
        let (status, outputs, fault, abort) = match self.ending.take() {
            Some(Ending::Finished(outputs)) => {
                let failed = self.program.functions.first().is_some_and(|function| {
                    function.outputs.iter().zip(&outputs).any(|(port, value)| Some(port.name) == self.err_name && value.as_error().is_some())
                });
                (if failed { Status::Error } else { Status::Ok }, outputs, None, None)
            }
            Some(Ending::Aborted(abort)) => (Status::Aborted, Vec::new(), None, Some(abort)),
            Some(Ending::Faulted(fault)) => (Status::Fault, Vec::new(), Some(fault), None),
            None => {
                let fault = *self.halt_at(None, Fault::bug("a run that ended without a status"));
                (Status::Fault, Vec::new(), Some(fault), None)
            }
        };
        let reported = self.program.functions.first().and_then(|function| {
            let mut ports = function.outputs.iter().zip(&outputs);
            ports.find(|(port, _)| Some(port.name) == self.err_name).and_then(|(_, value)| value.as_error())
        });
        let lost = std::mem::take(&mut self.losses).end(reported.map(Arc::as_ref));
        let resources = self
            .opened
            .iter()
            .map(|opened| {
                let info = self
                    .natives
                    .get(opened.handle.library as usize)
                    .and_then(|slot| catch_unwind(AssertUnwindSafe(|| slot.run.describe(opened.handle))).ok().flatten());
                Resource {
                    handle: opened.handle,
                    info,
                    function: opened.function,
                    node: opened.node,
                    origin: opened.origin,
                    callers: Arc::clone(&opened.callers),
                    callers_len: opened.callers_len,
                    released: opened.released,
                    leaked: opened.leaked,
                }
            })
            .collect();
        let mut instruments = Vec::new();
        let mut logs = Vec::new();
        for slot in &self.natives {
            if let Ok(mut logged) = catch_unwind(AssertUnwindSafe(|| slot.run.instruments())) {
                instruments.append(&mut logged);
            }
            if let Ok(kept) = catch_unwind(AssertUnwindSafe(|| slot.run.logs()))
                && (!kept.entries.is_empty() || kept.more > 0)
            {
                logs.push((slot.name.clone(), kept));
            }
        }
        instruments.sort_by(|a, b| a.resource.cmp(&b.resource));
        let console = self.console();
        // The settings in the order they applied, then those that never did: `set` after the end, and `run.set_element`
        // given as the run ended.
        let mut panel = std::mem::take(&mut self.applied);
        for applied in &panel {
            self.memory.release(&applied.setting.value);
        }
        let pending = std::mem::take(&mut self.panel);
        panel.extend(pending.into_iter().skip(self.next_setting));
        panel.append(&mut self.never);
        for Live { tag, element, value } in self.control.close_live() {
            self.control.applied(tag, None);
            panel.push(Applied { setting: PanelSetting { element, value, at: self.now, by: SetBy::RunSetElement }, applied: false });
        }
        self.with_store(PanelStore::close);
        self.release_open();
        let queues_made = u64::try_from(self.queues.len()).unwrap_or(u64::MAX);
        let open_queues = self.open_queues();
        self.release_channels();
        let waits = std::mem::take(&mut self.waits);
        let events = std::mem::take(&mut self.dropped_at);
        RunEnd {
            status,
            outputs,
            fault,
            abort,
            clock: self.now,
            resources,
            instruments,
            logs,
            console,
            panel,
            queues_made,
            open_queues,
            waits,
            events,
            lost,
            nodes: self.nodes_run,
            held: self.memory.held(),
        }
    }

    /// Gives back the memory still held by instances, frames and tasks left open when a run stops on a fault or an abort.
    fn release_open(&mut self) {
        for instance in std::mem::take(&mut self.instances).into_iter().flatten() {
            self.release_instance(&instance);
        }
        for id in 0..self.frames.len() {
            self.end_frame(id);
        }
        for task in std::mem::take(&mut self.tasks).into_iter().flatten() {
            match task.state {
                State::Native(call) => self.release_native(&call),
                State::Loop(state) => {
                    self.release_values(&state.passed);
                    self.release_gathered(&state.gathered);
                }
                State::For(state) => {
                    self.release_for_held(&state);
                    self.release_gathered(&state.gathered);
                }
                State::Channel(wait) => self.release_wait(&wait),
                State::Call { .. } | State::Arm | State::Wait | State::Locking(_) => {}
            }
        }
    }

    fn release_instance(&mut self, found: &Instance<'_>) {
        for value in found.slots.iter().skip(found.free).flatten() {
            self.memory.release(value);
        }
        self.memory.refund(found.cost);
    }

    fn release_native(&mut self, call: &NativeCall<'_>) {
        self.release_values(&call.inputs);
    }

    pub(super) fn release_values(&mut self, values: &[Value]) {
        for value in values {
            self.memory.release(value);
        }
    }

    pub(super) fn release_for_held(&mut self, state: &ForState<'_>) {
        for clause in &state.clauses {
            if let Clause::Each(array) = clause {
                self.memory.release(array);
            }
        }
        self.release_values(&state.passed);
    }

    pub(super) fn release_gathered(&mut self, gathered: &[Gathered]) {
        for entry in gathered {
            match entry {
                Gathered::Each(values) => {
                    for value in values.iter().flatten() {
                        self.memory.release(value);
                    }
                }
                Gathered::Last { kept: Some((_, value)), .. } => self.memory.release(value),
                Gathered::Last { kept: None, .. } => {}
            }
        }
    }

    /// What the libraries of the run kept of the console so far, in the order of the libraries.
    fn console(&self) -> ConsoleLines {
        let mut lines = ConsoleLines::default();
        for slot in &self.natives {
            if let Ok(kept) = catch_unwind(AssertUnwindSafe(|| slot.run.console())) {
                lines.append(kept);
            }
        }
        lines
    }

    // Faults -------------------------------------------------------------------------------------------------------------

    /// A fault at a node of an instance: its function, its line, the loops around it.
    pub(super) fn halt(&self, instance: InstanceId, node: u32, fault: Fault) -> Halt {
        let Some(found) = self.instance(instance) else { return self.halt_at(None, fault) };
        let function = self.frame(found.frame).map_or(FunctionId(0), |frame| frame.function);
        let loops = loops_of(found.loops.as_ref());
        match found.region.nodes.get(node as usize) {
            Some(node) => Box::new(FaultAt { fault, function, node: Some(node.name), origin: Some(node.origin), loops, iteration: None }),
            None => Box::new(FaultAt { fault, function, node: None, origin: None, loops, iteration: None }),
        }
    }

    /// A fault at no node: the top-level function.
    pub(super) fn halt_at(&self, function: Option<FunctionId>, fault: Fault) -> Halt {
        Box::new(FaultAt { fault, function: function.unwrap_or(FunctionId(0)), node: None, origin: None, loops: Vec::new(), iteration: None })
    }

    // Instances ----------------------------------------------------------------------------------------------------------

    fn plan(&mut self, region: &'p Region) -> Result<Rc<Plan>, Fault> {
        let key: *const Region = region;
        if let Some(plan) = self.plans.get(&key) {
            return Ok(Rc::clone(plan));
        }
        let plan = Rc::new(Plan::new(region)?);
        self.plans.insert(key, Rc::clone(&plan));
        Ok(plan)
    }

    /// Starts a region on its arguments: it counts 256 bytes for itself and for each of its nodes (cli.md 6.2), its nodes
    /// that wait for none are ready, and a region of no node ends at once.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_instance(
        &mut self,
        region: &'p Region,
        args: Vec<Value>,
        frame: FrameId,
        pos: Pos,
        iter: Rc<[u64]>,
        loops: Option<Rc<LoopLink>>,
        parent: Parent,
    ) -> Result<InstanceId, Fault> {
        self.new_instance_with(region, args, 0, frame, pos, iter, loops, parent)
    }

    /// [`Self::new_instance`], whose first `free` arguments are not counted.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_instance_with(
        &mut self,
        region: &'p Region,
        args: Vec<Value>,
        free: usize,
        frame: FrameId,
        pos: Pos,
        iter: Rc<[u64]>,
        loops: Option<Rc<LoopLink>>,
        parent: Parent,
    ) -> Result<InstanceId, Fault> {
        if args.len() != region.args.len() {
            return Err(Fault::bug("a region started with the wrong number of arguments"));
        }
        let plan = self.plan(region)?;
        let cost = NODE_COST.saturating_mul(u64::try_from(region.nodes.len()).unwrap_or(u64::MAX).saturating_add(1));
        if !self.memory.charge(cost) {
            return Err(memory_fault("a region that starts", cost));
        }
        let mut slots: Vec<Option<Value>> = vec![None; plan.slots];
        for (index, value) in args.into_iter().enumerate() {
            let reads = plan.reads.get(index).copied().unwrap_or(0);
            if reads == 0 {
                continue;
            }
            if index >= free && !self.memory.hold(&value) {
                for held in slots.iter().skip(free).flatten() {
                    self.memory.release(held);
                }
                self.memory.refund(cost);
                return Err(memory_fault("the values that enter a region", crate::value::logical_size(&value)));
            }
            if let Some(slot) = slots.get_mut(index) {
                *slot = Some(value);
            }
        }
        let instance = Instance {
            region,
            left: plan.reads.clone(),
            missing: plan.missing.clone(),
            pending: region.nodes.len(),
            plan: Rc::clone(&plan),
            slots,
            frame,
            pos,
            iter,
            loops,
            parent,
            cost,
            free,
        };
        let id = match self.free_instances.pop() {
            Some(id) => {
                if let Some(slot) = self.instances.get_mut(id) {
                    *slot = Some(instance);
                }
                id
            }
            None => {
                self.instances.push(Some(instance));
                self.instances.len() - 1
            }
        };
        if region.nodes.is_empty() {
            self.done.push(id);
        }
        for node in &plan.starts {
            self.ready_node(id, *node);
        }
        Ok(id)
    }

    pub(super) fn instance(&self, id: InstanceId) -> Option<&Instance<'p>> {
        self.instances.get(id).and_then(Option::as_ref)
    }

    fn instance_mut(&mut self, id: InstanceId) -> Option<&mut Instance<'p>> {
        self.instances.get_mut(id).and_then(Option::as_mut)
    }

    fn ready_node(&mut self, instance: InstanceId, node: u32) {
        let Some(found) = self.instance(instance) else { return };
        let Some(position) = found.region.nodes.get(node as usize).map(|node| node.position) else { return };
        let pos = child(&found.pos, u64::from(position));
        self.push_ready(pos, Ready::Start { instance, node });
    }

    fn push_ready(&mut self, pos: Pos, what: Ready) {
        self.seq = self.seq.wrapping_add(1);
        self.ready.push(Ticket { pos, seq: self.seq, what });
    }

    /// Reads one input of a node: the last read of a wire takes its value, so that a body can change it in place (D-11).
    pub(super) fn take(&mut self, instance: InstanceId, used: &labcraft_ir::Use) -> Result<Value, Fault> {
        let raw = match &used.source {
            Source::Const(id) => constant(self.env(), *id)?,
            Source::Array(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.take(instance, item)?);
                }
                return super::nodes::array_of(self.env(), values, used.ty);
            }
            source => {
                let Some(found) = self.instances.get_mut(instance).and_then(Option::as_mut) else {
                    return Err(Fault::bug("a read in a region that has ended"));
                };
                let slot = found.plan.slot(source).ok_or_else(|| Fault::bug("a read of a value that its region has not"))?;
                let left = found.left.get_mut(slot).ok_or_else(|| Fault::bug("a read past the slots of a region"))?;
                *left = left.saturating_sub(1);
                let last = *left == 0;
                let counted = slot >= found.free;
                let value = found.slots.get_mut(slot).ok_or_else(|| Fault::bug("a read past the slots of a region"))?;
                if last {
                    let value = value.take().ok_or_else(|| Fault::bug("a value read before it was made, or once too often"))?;
                    if counted {
                        self.memory.release_taken(&value);
                    }
                    value
                } else {
                    value.clone().ok_or_else(|| Fault::bug("a value read before it was made"))?
                }
            }
        };
        read(&raw, used)
    }

    /// A node ended: its outputs are counted and kept for their reads, and the nodes that waited for it count down.
    pub(super) fn finish(&mut self, instance: InstanceId, node: u32, outputs: Vec<Value>, skipped: bool) -> Result<(), Halt> {
        let sent = self.sent.take();
        if self.stopping {
            return Ok(());
        }
        let Some(found) = self.instance(instance) else { return Err(self.halt_at(None, Fault::bug("a node of a region that has ended"))) };
        let region = found.region;
        let plan = Rc::clone(&found.plan);
        let frame_number = self.frame(found.frame).map_or(0, |frame| frame.number);
        let iter = Rc::clone(&found.iter);
        let Some(the_node) = region.nodes.get(node as usize) else { return Err(self.halt(instance, node, Fault::bug("no such node"))) };
        if outputs.len() != the_node.outputs.len() {
            let message =
                format!("node `{}` gave {} values for {} outputs", self.names.resolve(the_node.name), outputs.len(), the_node.outputs.len());
            return Err(self.halt(instance, node, Fault::bug(message)));
        }
        for (index, value) in outputs.iter().enumerate() {
            if !self.memory.hold_output(value) {
                for held in outputs.iter().take(index) {
                    self.memory.release(held);
                }
                let size = crate::value::logical_size(value);
                return Err(self.halt(instance, node, memory_fault("the outputs of this node", size)));
            }
        }
        if let Some((made, limit)) = self.memory.made_over() {
            for value in &outputs {
                self.memory.release(value);
            }
            let message = format!("the nodes of the run have made {made} bytes of values, past its limit of {limit} (--max-made)");
            return Err(self.halt(instance, node, Fault::new(FaultCode::Made, message)));
        }
        self.observer.ran(self.now, frame_number, the_node, &iter, Outputs { values: &outputs, skipped }, &Described(&self.natives));
        if let Some(notifier) = sent {
            let from = self.observer.last();
            self.sent_from(notifier, from);
        }
        if outputs.iter().any(|value| value.as_error().is_some())
            && let Some(at) = self.err_output(the_node)
            && plan.goes_nowhere(node, at)
            && let Some(error) = outputs.get(at).and_then(Value::as_error)
            && let Some(function) = self.instance(instance).and_then(|found| self.frame(found.frame)).map(|frame| frame.function)
        {
            self.losses.add(function, the_node, error, &self.budget, (self.program, self.names));
        }
        // A node of the body of a call, not of a structure inside it, whose function shows outputs.
        if let Some(frame) = self.instance(instance).map(|found| found.frame)
            && let Some(function) = self.frame(frame).map(|found| found.function)
            && self.indicators.get(function.0 as usize).is_some_and(|shown| !shown.is_empty())
            && self
                .program
                .functions
                .get(function.0 as usize)
                .is_some_and(|declared| matches!(&declared.body, labcraft_ir::Body::Region(body) if std::ptr::eq(body, region)))
            && let Err(fault) = self.outputs_of_node(frame, function, region, node, &outputs)
        {
            for value in &outputs {
                self.memory.release(value);
            }
            return Err(self.halt(instance, node, fault));
        }
        let start = plan.outputs(node).unwrap_or(0);
        for (index, value) in outputs.into_iter().enumerate() {
            let slot = start + index;
            if plan.reads.get(slot).copied().unwrap_or(0) == 0 {
                self.memory.release(&value);
                continue;
            }
            if let Some(place) = self.instance_mut(instance).and_then(|found| found.slots.get_mut(slot)) {
                *place = Some(value);
            }
        }
        let mut ready = Vec::new();
        let mut ended = false;
        let dependents = plan.dependents.get(node as usize).map_or(&[][..], Vec::as_slice);
        if let Some(found) = self.instances.get_mut(instance).and_then(Option::as_mut) {
            for &dependent in dependents {
                if let Some(missing) = found.missing.get_mut(dependent as usize) {
                    *missing = missing.saturating_sub(1);
                    if *missing == 0 {
                        ready.push(dependent);
                    }
                }
            }
            found.pending = found.pending.saturating_sub(1);
            ended = found.pending == 0;
        }
        for dependent in ready {
            self.ready_node(instance, dependent);
        }
        if ended {
            self.done.push(instance);
        }
        Ok(())
    }

    /// Where the `err` output of a node is, as `LC4101` judges it (spec 7.5): that of the function or of the primitive that it calls by name.
    fn err_output(&self, node: &Node) -> Option<usize> {
        match &node.kind {
            NodeKind::Native { function, .. } | NodeKind::Call { function, .. } => {
                self.program.functions.get(function.0 as usize)?.outputs.iter().position(|port| Some(port.name) == self.err_name)
            }
            NodeKind::Primitive { library, name, .. } => {
                primitive(*library, self.names.resolve(*name))?.outputs?.iter().position(|output| *output == "err")
            }
            _ => None,
        }
    }

    /// The results of an instance whose nodes have all ended; the instance is gone after.
    pub(super) fn results(&mut self, instance: InstanceId) -> Result<(Vec<Value>, Parent), Fault> {
        let region = self.instance(instance).map(|found| found.region).ok_or_else(|| Fault::bug("the results of a region that has ended"))?;
        let mut results = Vec::with_capacity(region.results.len());
        for used in &region.results {
            results.push(self.take(instance, used)?);
        }
        let found = self.instances.get_mut(instance).and_then(Option::take).ok_or_else(|| Fault::bug("a region that ends twice"))?;
        self.release_instance(&found);
        self.free_instances.push(instance);
        Ok((results, found.parent))
    }

    // Tasks --------------------------------------------------------------------------------------------------------------

    pub(super) fn new_task(&mut self, task: Task<'p>) -> TaskId {
        match self.free_tasks.pop() {
            Some(id) => {
                if let Some(slot) = self.tasks.get_mut(id) {
                    *slot = Some(task);
                }
                id
            }
            None => {
                self.tasks.push(Some(task));
                self.tasks.len() - 1
            }
        }
    }

    pub(super) fn task(&self, id: TaskId) -> Option<&Task<'p>> {
        self.tasks.get(id).and_then(Option::as_ref)
    }

    pub(super) fn task_mut(&mut self, id: TaskId) -> Option<&mut Task<'p>> {
        self.tasks.get_mut(id).and_then(Option::as_mut)
    }

    pub(super) fn take_task(&mut self, id: TaskId) -> Option<Task<'p>> {
        let task = self.tasks.get_mut(id).and_then(Option::take)?;
        self.free_tasks.push(id);
        Some(task)
    }

    /// The time on the clock of the run that a wait of `ns` from now ends at: past its end, `LC8007`.
    pub(super) fn wake_at(&self, ns: i64) -> Result<i64, Fault> {
        self.now.checked_add(ns.max(0)).filter(|wake| *wake <= CLOCK_END).ok_or_else(|| {
            Fault::new(FaultCode::Clock, format!("a wait of {} s would take the clock of the run past its end, 2^62 ns", ns as f64 / 1e9))
        })
    }

    /// A node sleeps for `ns` on the clock of the run: past its end, `LC8007`.
    pub(super) fn sleep(&mut self, task: TaskId, ns: i64) -> Result<(), Fault> {
        let wake = self.wake_at(ns)?;
        if wake == self.now {
            // Ready again at this time: it takes its place among the ready nodes (spec 8), rather than after all of them.
            if let Some(pos) = self.task(task).map(|task| Rc::clone(&task.pos)) {
                self.push_ready(pos, Ready::Resume(task));
            }
            return Ok(());
        }
        self.seq = self.seq.wrapping_add(1);
        self.sleepers.push(Reverse((wake, self.seq, task)));
        Ok(())
    }

    // Native calls -------------------------------------------------------------------------------------------------------

    /// Starts a call of an `extern rust` function in its library, then steps it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn start_native(
        &mut self,
        instance: InstanceId,
        node: u32,
        pos: Pos,
        library: usize,
        function: &str,
        inputs: Vec<Value>,
        failed: (Vec<Value>, &'p Skip),
        locks: Vec<Handle>,
    ) -> Result<(), Halt> {
        let Some(slot) = self.natives.get_mut(library) else { return Err(self.halt(instance, node, Fault::bug("a native call of no library"))) };
        let started = catch_unwind(AssertUnwindSafe(|| slot.run.call(function, inputs)));
        let name = slot.name.clone();
        let call = match started {
            Ok(Some(call)) => call,
            Ok(None) => {
                let message = format!("the library `{name}` has no native function `{function}`");
                return Err(self.halt(instance, node, Fault::bug(message)));
            }
            Err(_) => return Err(self.halt(instance, node, panicked(&name))),
        };
        let (inputs, skip) = failed;
        // What the library was given stays held while the call goes on: what it does not keep, it lets go when the call ends.
        for (at, value) in inputs.iter().enumerate() {
            if !self.memory.hold(value) {
                for held in inputs.iter().take(at) {
                    self.memory.release(held);
                }
                if let Some(slot) = self.natives.get_mut(library) {
                    let _ = catch_unwind(AssertUnwindSafe(|| slot.run.cancel(call)));
                }
                return Err(self.halt(instance, node, memory_fault("the inputs of a native call", crate::value::logical_size(value))));
            }
        }
        let task = self.new_task(Task {
            instance,
            node,
            pos,
            state: State::Native(NativeCall { library, call, blocked: None, held: Vec::new(), locks, inputs, skip }),
        });
        self.step_native(task)
    }

    /// Asks a call for its next steps until it waits or ends.
    fn step_native(&mut self, task: TaskId) -> Result<(), Halt> {
        loop {
            let Some(Task { instance, node, state: State::Native(call), .. }) = self.task(task) else { return Ok(()) };
            let (instance, node, library, id) = (*instance, *node, call.library, call.call);
            let (now, room) = (self.now, self.memory.room());
            let Some(slot) = self.natives.get_mut(library) else { return Err(self.halt(instance, node, Fault::bug("a native call of no library"))) };
            let step = match catch_unwind(AssertUnwindSafe(|| slot.run.step(id, CallContext { now, room }))) {
                Ok(step) => step,
                Err(_) => {
                    let fault = panicked(&slot.name);
                    self.drop_call(task);
                    if self.stopping {
                        return Ok(());
                    }
                    return Err(self.halt(instance, node, fault));
                }
            };
            match step {
                Step::Sleep(ns) => {
                    return self.sleep(task, ns).map_err(|fault| self.halt(instance, node, fault));
                }
                Step::Exclusive(key) => match self.holders.get(&key) {
                    Some(holder) if *holder != task => {
                        let pos = self.task(task).map(|task| Rc::clone(&task.pos)).unwrap_or_else(root);
                        self.seq = self.seq.wrapping_add(1);
                        let seq = self.seq;
                        self.waiting.entry(key).or_default().push(Waiter { pos, seq, task });
                        return Ok(());
                    }
                    Some(_) => {}
                    None => {
                        self.holders.insert(key, task);
                        if let Some(Task { state: State::Native(call), .. }) = self.task_mut(task) {
                            call.held.push(key);
                        }
                    }
                },
                Step::Release(key) => {
                    if let Some(Task { state: State::Native(call), .. }) = self.task_mut(task) {
                        call.held.retain(|held| *held != key);
                    }
                    self.give(key);
                }
                Step::Blocking(job) => {
                    if !self.block(task, job)? {
                        return Ok(());
                    }
                }
                Step::Done(outcome) => {
                    let Some(Task { state: State::Native(call), .. }) = self.take_task(task) else { return Ok(()) };
                    for key in &call.held {
                        self.give(*key);
                    }
                    for handle in &call.locks {
                        self.release_lock(*handle);
                    }
                    for value in &call.inputs {
                        self.memory.release(value);
                    }
                    return self.native_done(instance, node, call, outcome);
                }
            }
        }
    }

    /// The work of a call that blocks: on the pool in real time, its call waiting for it; at once on this thread otherwise,
    /// the call then given what it returned. Whether the call steps on at once.
    fn block(&mut self, task: TaskId, job: Job) -> Result<bool, Halt> {
        let Some(Task { instance, node, state: State::Native(call), .. }) = self.task(task) else { return Ok(false) };
        let (instance, node, library, id) = (*instance, *node, call.library, call.call);
        if let Some((pool, wake)) = self.real_time.as_ref().map(|real| (real.pool.clone(), real.wake.clone())) {
            self.serial = self.serial.wrapping_add(1);
            let serial = self.serial;
            if let Some(Task { state: State::Native(call), .. }) = self.task_mut(task) {
                call.blocked = Some(serial);
            }
            self.blocked += 1;
            let jobs = Arc::clone(&self.jobs);
            let work: Work = Box::new(move || {
                let out = catch_unwind(AssertUnwindSafe(job)).ok();
                jobs.lock().unwrap_or_else(PoisonError::into_inner).push(JobDone { task, serial, out });
                wake.wake();
            });
            // No thread could start: the work runs here, and the scheduler takes its end as any other.
            if let Err(work) = pool.submit(work) {
                work();
            }
            return Ok(false);
        }
        let before = self.control.real_ns();
        let out = catch_unwind(AssertUnwindSafe(job));
        if out.as_ref().is_ok_and(|done| crate::io::is_answer(&**done)) {
            self.asked_ns = self.asked_ns.saturating_add(self.control.real_ns().saturating_sub(before));
        }
        let Some(slot) = self.natives.get_mut(library) else { return Err(self.halt(instance, node, Fault::bug("a native call of no library"))) };
        let resumed = match out {
            Ok(out) => catch_unwind(AssertUnwindSafe(|| slot.run.resume(id, out))).is_ok(),
            Err(_) => false,
        };
        if resumed {
            return Ok(true);
        }
        let fault = panicked(&slot.name);
        self.drop_call(task);
        if self.stopping {
            return Ok(false);
        }
        Err(self.halt(instance, node, fault))
    }

    /// A call whose library panicked ends there: it gives back its keys and what it held, and the resources it was given are
    /// released with the others, as after any fault (10.4), rather than left as leaked.
    fn drop_call(&mut self, task: TaskId) {
        let Some(Task { state: State::Native(call), .. }) = self.take_task(task) else { return };
        if call.blocked.is_some() {
            self.blocked = self.blocked.saturating_sub(1);
        }
        for key in &call.held {
            self.give(*key);
        }
        for handle in &call.locks {
            self.release_lock(*handle);
        }
        for value in &call.inputs {
            self.memory.release(value);
        }
    }

    /// A key given back goes to the call that waits for it first in the global order.
    fn give(&mut self, key: Key) {
        self.holders.remove(&key);
        let Some(waiters) = self.waiting.get_mut(&key) else { return };
        // A waiter whose call has ended since is passed over: each is popped once, so a hand-over costs a step of a heap.
        let mut first = None;
        while let Some(waiter) = waiters.pop() {
            if matches!(self.tasks.get(waiter.task), Some(Some(Task { state: State::Native(_), .. }))) {
                first = Some(waiter);
                break;
            }
        }
        if waiters.is_empty() {
            self.waiting.remove(&key);
        }
        let Some(Waiter { pos, task: waiter, .. }) = first else { return };
        self.holders.insert(key, waiter);
        if let Some(Task { state: State::Native(call), .. }) = self.task_mut(waiter) {
            call.held.push(key);
        }
        self.push_ready(pos, Ready::Resume(waiter));
    }

    fn native_done(&mut self, instance: InstanceId, node: u32, call: NativeCall<'p>, outcome: NativeOutcome) -> Result<(), Halt> {
        let outputs = match outcome {
            NativeOutcome::Outputs(mut outputs) => {
                self.record_handles(instance, node, &outputs);
                // An `always` node that ran passes on the error it received on its `err` output (spec 7.2): the library does
                // not see it.
                if let Skip::OnError { err, always: true, through, .. } = call.skip
                    && let Some(received) = call.inputs.get(*err as usize).filter(|value| value.as_error().is_some())
                {
                    for (output, passes) in outputs.iter_mut().zip(through) {
                        if *passes == Some(*err) {
                            *output = received.clone();
                        }
                    }
                }
                outputs
            }
            NativeOutcome::Fail { category, code, message } => {
                if self.stopping {
                    return Ok(());
                }
                let error = self.error_at(instance, node, category, code, message);
                let types = self.output_types(instance, node);
                let env = self.env();
                let host = super::nodes::Quiet { room: self.memory.room() };
                labcraft_ir_outputs(env, call.skip, &call.inputs, &types, error, &host).map_err(|fault| self.halt(instance, node, fault))?
            }
            NativeOutcome::Memory(message) => {
                if self.stopping {
                    return Ok(());
                }
                return Err(self.halt(instance, node, Fault::memory(message)));
            }
        };
        self.finish(instance, node, outputs, false)
    }

    pub(super) fn output_types(&self, instance: InstanceId, node: u32) -> Vec<labcraft_types::TyId> {
        self.instance(instance)
            .and_then(|found| found.region.nodes.get(node as usize))
            .map(|node| node.outputs.iter().map(|output| output.ty).collect())
            .unwrap_or_default()
    }

    fn record_handles(&mut self, instance: InstanceId, node: u32, outputs: &[Value]) {
        let found = self.instance(instance);
        let frame = found.map(|found| found.frame);
        let function = frame.and_then(|frame| self.frame(frame)).map_or(FunctionId(0), |frame| frame.function);
        let (name, origin) =
            found.and_then(|found| found.region.nodes.get(node as usize)).map_or((None, None), |node| (Some(node.name), Some(node.origin)));
        for handle in handles_in(outputs) {
            if self.opened_index.contains_key(&handle) || self.natives.get(handle.library as usize).is_none() {
                continue;
            }
            let (callers, callers_len) = frame.map_or_else(|| (Arc::from([]), 0), |frame| self.callers_shown(frame));
            self.opened_index.insert(handle, self.opened.len());
            self.opened.push(Opened { handle, function, node: name, origin, callers, callers_len, released: false, leaked: false });
        }
    }

    // Frames, panels and errors ------------------------------------------------------------------------------------------

    /// A frame for a call: its panel starts from its inputs and the defaults of its elements (spec 10). `passed` are the elements of
    /// its callers that its element parameters are, where each lives (10.1).
    pub(super) fn new_frame(
        &mut self,
        function: FunctionId,
        parent: Option<FrameId>,
        site: Option<Place>,
        depth: u32,
        inputs: &[Value],
        passed: Vec<(FrameId, labcraft_ir::ElementId)>,
    ) -> Result<FrameId, Fault> {
        let declared = self.program.functions.get(function.0 as usize).ok_or_else(|| Fault::bug("a call of no function"))?;
        if !self.memory.charge(NODE_COST) {
            return Err(memory_fault("a call", NODE_COST));
        }
        let mut panel = Vec::with_capacity(declared.elements.len());
        let filled: Result<(), Fault> = (|| {
            for element in &declared.elements {
                let value = match (element.port, element.default) {
                    // That of a caller, which holds its value.
                    _ if element.passed.is_some_and(|place| (place as usize) < passed.len()) => None,
                    (Some(labcraft_ir::PortOf::Input(index)), _) => inputs.get(index as usize).cloned(),
                    (_, Some(default)) => Some(constant(self.env(), default)?),
                    _ => None,
                };
                if let Some(value) = &value
                    && !self.memory.hold(value)
                {
                    return Err(memory_fault("the panel of a call", crate::value::logical_size(value)));
                }
                panel.push(value);
            }
            Ok(())
        })();
        if let Err(fault) = filled {
            for held in panel.iter().flatten() {
                self.memory.release(held);
            }
            self.memory.refund(NODE_COST);
            return Err(fault);
        }
        let frame = Frame {
            function,
            number: self.next_frame,
            depth,
            panel,
            passed,
            down: Vec::new(),
            parent,
            site,
            callers: None,
            locks: Vec::new(),
            seen: HashMap::new(),
        };
        self.next_frame += 1;
        let id = match self.free_frames.pop() {
            Some(id) => {
                if let Some(slot) = self.frames.get_mut(id) {
                    *slot = Some(frame);
                }
                id
            }
            None => {
                self.frames.push(Some(frame));
                self.frames.len() - 1
            }
        };
        // Its `events` keep the events of their sources from now on (spec 6.5).
        self.listen(id);
        Ok(id)
    }

    pub(super) fn frame(&self, id: FrameId) -> Option<&Frame> {
        self.frames.get(id).and_then(Option::as_ref)
    }

    pub(super) fn end_frame(&mut self, id: FrameId) {
        self.unlisten(id);
        let Some(frame) = self.frames.get_mut(id).and_then(Option::take) else { return };
        for value in frame.panel.iter().flatten() {
            self.memory.release(value);
        }
        // Released at the end of the body, whatever ends it (spec 8.1).
        for handle in &frame.locks {
            self.release_lock(*handle);
        }
        self.memory.refund(NODE_COST);
        self.free_frames.push(id);
    }

    /// Where an element of the panel of a frame lives: an element parameter is the element of a caller, which the call found (10.1).
    pub(super) fn owner(&self, frame: FrameId, element: labcraft_ir::ElementId) -> (FrameId, labcraft_ir::ElementId) {
        let Some(found) = self.frame(frame) else { return (frame, element) };
        let place = self
            .program
            .functions
            .get(found.function.0 as usize)
            .and_then(|function| function.elements.get(element.0 as usize))
            .and_then(|declared| declared.passed);
        place.and_then(|place| found.passed.get(place as usize).copied()).unwrap_or((frame, element))
    }

    /// How an element of the panel of a frame reads a press, if it is a `button` (spec 10).
    fn press(&self, frame: FrameId, element: labcraft_ir::ElementId) -> Result<Option<Press>, Fault> {
        let function = self.frame(frame).map(|frame| frame.function).ok_or_else(|| Fault::bug("a panel of no call"))?;
        Ok(self
            .program
            .functions
            .get(function.0 as usize)
            .and_then(|function| function.elements.get(element.0 as usize))
            .and_then(|element| element.press))
    }

    /// Reads an element of the panel of a frame: the press of a `latched` or a `released` button is seen by one read (spec 10).
    pub(super) fn element(&mut self, frame: FrameId, element: labcraft_ir::ElementId) -> Result<Value, Fault> {
        let (frame, element) = self.owner(frame, element);
        let taken = self.press(frame, element)?.is_some_and(Press::is_taken_by_a_read);
        let Some(Some(found)) = self.frames.get_mut(frame) else { return Err(Fault::bug("a panel of no call")) };
        let slot = found.panel.get_mut(element.0 as usize).ok_or_else(|| Fault::bug("an element that its panel has not"))?;
        let value = slot.clone().ok_or_else(|| Fault::bug("an element whose type is not settled, read"))?;
        if taken && matches!(value, Value::Bool(true)) {
            *slot = Some(Value::Bool(false));
            // The store shows what a read sees: the press taken (decision of the owner, 2026-12-04).
            if self.store_holds(frame, element) > 0 {
                if !self.memory.hold(&Value::Bool(false)) {
                    return Err(memory_fault("a panel element", crate::value::logical_size(&Value::Bool(false))));
                }
                let now = self.now;
                self.with_store(|store, gone| store.take_press(element, now, gone));
            }
        }
        Ok(value)
    }

    /// Writes an element of the panel of a frame. Whoever writes a `button` presses it with `true` and releases it with `false`, as
    /// the user does (decision of the owner, 2026-12-04): a `released` button reads `false` while it is held down, and its press counts
    /// when it is released. The trace keeps what was written.
    pub(super) fn set_element(&mut self, frame: FrameId, element: labcraft_ir::ElementId, value: Value, by: SetBy) -> Result<(), Fault> {
        // The trace names the element where it lives, in the frame of its call (decision of the owner, 2026-12-04).
        let (frame, element) = self.owner(frame, element);
        let press = self.press(frame, element)?;
        let Some(Some(found)) = self.frames.get_mut(frame) else { return Err(Fault::bug("a panel of no call")) };
        if element.0 as usize >= found.panel.len() {
            return Err(Fault::bug("an element that its panel has not"));
        }
        let number = found.number;
        let read: Option<Value> = match (press, &value) {
            (Some(press), Value::Bool(pressed)) => {
                let was_down = found.down.contains(&element);
                let (down, read) = press.on_write(was_down, *pressed);
                if down && !was_down {
                    found.down.push(element);
                } else if was_down && !down {
                    found.down.retain(|held| *held != element);
                }
                read.map(Value::Bool)
            }
            _ => Some(value.clone()),
        };
        // What a button reads decides its event (spec 6.5).
        let pressed = matches!(read, Some(Value::Bool(true)));
        if let Some(read) = read {
            self.put_element(frame, element, read, by)?;
        }
        self.observer.set(self.now, number, element, &value, by, &Described(&self.natives));
        // A setting from outside is an event of each `events` that names the element; a `ui.set` of the program never is.
        if !matches!(by, SetBy::Program) {
            let from = self.observer.last();
            let read = pressed.then_some(Value::Bool(true));
            self.heard((frame, element), press, (&value, read.as_ref()), from)?;
        }
        Ok(())
    }

    /// Puts what a read of an element will see in the panel of its call, held by it and by the store that whoever watches the run
    /// sees.
    fn put_element(&mut self, frame: FrameId, element: labcraft_ir::ElementId, read: Value, by: SetBy) -> Result<(), Fault> {
        let has = self.frame(frame).is_some_and(|found| (element.0 as usize) < found.panel.len());
        if !has {
            return Err(Fault::bug("an element that its panel has not"));
        }
        let holds = self.store_holds(frame, element);
        if !self.memory.hold_times(&read, 1 + holds) {
            return Err(memory_fault("a panel element", crate::value::logical_size(&read)));
        }
        let kept = (holds > 0).then(|| read.clone());
        let slot = self.frames.get_mut(frame).and_then(Option::as_mut).and_then(|found| found.panel.get_mut(element.0 as usize));
        if let Some(old) = slot.and_then(|slot| slot.replace(read)) {
            self.memory.release(&old);
        }
        if let Some(kept) = kept {
            let now = self.now;
            self.with_store(|store, gone| store.set(element, kept, now, by, gone));
        }
        Ok(())
    }

    /// How many places of the store of the panel hold a value set of this element, which the caller holds for them: none for an
    /// element that the store does not show (not of the top-level call, or a run without a store), one for its value, and one more
    /// for a `chart`, whose history holds it too.
    fn store_holds(&self, frame: FrameId, element: labcraft_ir::ElementId) -> usize {
        if self.settings.store.is_none() {
            return 0;
        }
        let declared = self
            .frame(frame)
            .filter(|found| found.parent.is_none())
            .and_then(|found| self.program.functions.get(found.function.0 as usize))
            .and_then(|function| function.elements.get(element.0 as usize));
        declared.map_or(0, |declared| 1 + usize::from(declared.history.is_some()))
    }

    /// Gives the store of the panel, when the run has one, what `act` does, and gives back to the memory of the run the values the
    /// store lets go.
    fn with_store(&mut self, act: impl FnOnce(&PanelStore, &mut Vec<Value>)) {
        let mut gone = std::mem::take(&mut self.gone);
        if let Some(store) = &self.settings.store {
            act(store, &mut gone);
        }
        gone.drain(..).for_each(|value| self.memory.release(&value));
        self.gone = gone;
    }

    /// The store of the panel, as the top-level call starts: each element with the value it starts with, held for the store, and
    /// for a `chart` held again for its history.
    fn start_store(&mut self, frame: FrameId) -> Result<(), Fault> {
        if self.settings.store.is_none() {
            return Ok(());
        }
        let program = self.program;
        let Some(found) = self.frame(frame) else { return Ok(()) };
        let Some(declared) = program.functions.get(found.function.0 as usize) else { return Ok(()) };
        let (values, number) = (found.panel.clone(), found.number);
        let mut elements = Vec::with_capacity(values.len());
        for (value, element) in values.into_iter().zip(&declared.elements) {
            let keeps = element.history.and_then(|points| usize::try_from(points).ok());
            if let Some(value) = &value
                && !self.memory.hold_times(value, 1 + usize::from(keeps.is_some()))
            {
                // What it held for the elements before goes back.
                for (held, keeps) in elements.iter().filter_map(|(held, keeps): &(Option<Value>, Option<usize>)| Some((held.as_ref()?, keeps))) {
                    (0..1 + usize::from(keeps.is_some())).for_each(|_| self.memory.release(held));
                }
                return Err(memory_fault("the panel of a call", crate::value::logical_size(value)));
            }
            elements.push((value, keeps));
        }
        self.with_store(|store, gone| store.start(number, elements, gone));
        Ok(())
    }

    /// The outputs of a call that are an input or a constant, shown on their indicators as the call starts (spec 10).
    pub(super) fn outputs_at_start(&mut self, frame: FrameId, function: FunctionId, region: &Region, inputs: &[Value]) -> Result<(), Fault> {
        let Some(indicators) = self.indicators.get_mut(function.0 as usize).map(std::mem::take) else { return Ok(()) };
        let shown = indicators.iter().try_for_each(|&(index, element)| {
            let Some(used) = region.results.get(index) else { return Ok(()) };
            let raw = match &used.source {
                Source::Arg(input) => inputs.get(*input as usize).cloned(),
                Source::Const(id) => Some(constant(self.env(), *id)?),
                _ => None,
            };
            match raw {
                Some(raw) => self.show_output(frame, element, read(&raw, used)?),
                None => Ok(()),
            }
        });
        if let Some(slot) = self.indicators.get_mut(function.0 as usize) {
            *slot = indicators;
        }
        shown
    }

    /// The outputs of a call that the node `node` of its body gives, shown on their indicators as it ends (spec 10).
    fn outputs_of_node(&mut self, frame: FrameId, function: FunctionId, region: &Region, node: u32, outputs: &[Value]) -> Result<(), Fault> {
        let Some(indicators) = self.indicators.get_mut(function.0 as usize).map(std::mem::take) else { return Ok(()) };
        let shown = indicators.iter().try_for_each(|&(index, element)| {
            if let Some(used) = region.results.get(index)
                && let Source::Out { node: from, output } = used.source
                && from == node
                && let Some(raw) = outputs.get(output as usize)
            {
                self.show_output(frame, element, read(raw, used)?)?;
            }
            Ok(())
        });
        if let Some(slot) = self.indicators.get_mut(function.0 as usize) {
            *slot = indicators;
        }
        shown
    }

    /// Shows an output of a call on its indicator when it is produced (spec 10), as a write of the program: in the panel of the
    /// call, which a read sees, and, for the top-level call, in the store, set by `program`. Neither the trace nor the report holds
    /// it, since the outputs are there already (decisions of the owner, 2026-12-05, #557).
    fn show_output(&mut self, frame: FrameId, element: labcraft_ir::ElementId, value: Value) -> Result<(), Fault> {
        self.put_element(frame, element, value, SetBy::Program)
    }

    /// Where a node is, as an error names it (commands.md 5).
    pub(super) fn place(&self, function: FunctionId, node: &Node) -> Place {
        let (shown, file) = self.shown.get(function.0 as usize).cloned().unwrap_or_else(|| (Arc::from(""), Arc::from("")));
        let line = self
            .program
            .functions
            .get(function.0 as usize)
            .and_then(|function| self.files.get(function.file as usize))
            .and_then(|file| file.source_map.span(node.origin))
            .map_or(0, |span| u64::from(span.start.line));
        Place { function: shown, node: Arc::from(self.names.resolve(node.name)), file, line }
    }

    pub(super) fn frame_parent(&self, id: FrameId) -> Option<FrameId> {
        self.frame(id).and_then(|frame| frame.parent)
    }

    /// The callers of a frame, innermost first, as they are now, without keeping them.
    pub(super) fn callers_now(&self, frame: FrameId) -> Arc<[Place]> {
        if let Some(callers) = self.frame(frame).and_then(|frame| frame.callers.clone()) {
            return callers;
        }
        let mut places = Vec::new();
        let mut at = Some(frame);
        while let Some(id) = at {
            let Some(found) = self.frame(id) else { break };
            if let Some(site) = &found.site {
                places.push(site.clone());
            }
            at = found.parent;
        }
        places.into()
    }

    /// The callers of a frame that a report shows, innermost first (all up to `ARRAY_MAX`, else the first `ARRAY_HEAD`),
    /// and how many there are: a walk up the frames that keeps no more than it shows.
    fn callers_shown(&self, frame: FrameId) -> (Arc<[Place]>, usize) {
        let sites = || {
            let mut at = Some(frame);
            std::iter::from_fn(move || {
                while let Some(id) = at {
                    let found = self.frame(id)?;
                    at = found.parent;
                    if let Some(site) = &found.site {
                        return Some(site);
                    }
                }
                None
            })
        };
        let len = sites().count();
        let shown = if len > ARRAY_MAX { ARRAY_HEAD } else { len };
        (sites().take(shown).cloned().collect(), len)
    }

    /// The callers of a frame, innermost first, made once for the frame.
    fn callers(&mut self, frame: FrameId) -> Arc<[Place]> {
        let callers = self.callers_now(frame);
        if let Some(Some(found)) = self.frames.get_mut(frame)
            && found.callers.is_none()
        {
            found.callers = Some(Arc::clone(&callers));
        }
        callers
    }

    /// A new error, made at a node: its origin is the node, then the calls that led to it.
    pub(super) fn error_at(&mut self, instance: InstanceId, node: u32, category: &str, code: i64, message: String) -> Value {
        let found = self.instance(instance).map(|found| (found.frame, found.region));
        let origin = found.and_then(|(frame, region)| {
            let function = self.frame(frame)?.function;
            let node = region.nodes.get(node as usize)?;
            Some((frame, self.place(function, node)))
        });
        let origin = origin.map(|(frame, place)| Arc::new(Origin { place, callers: self.callers(frame) }));
        Value::error(ErrorData { category: Arc::from(category), code, message: Arc::from(message), origin, others: Arc::default() })
    }

    pub(super) fn is_error_type(&self, ty: labcraft_types::TyId) -> bool {
        matches!(self.env().ty(ty), Ty::ErrorValue)
    }
}

fn loops_of(link: Option<&Rc<LoopLink>>) -> Vec<LoopAt> {
    let mut loops = Vec::new();
    let mut at = link;
    while let Some(found) = at {
        loops.push(LoopAt { function: found.function, node: found.node, iteration: found.iteration });
        at = found.parent.as_ref();
    }
    loops.reverse();
    loops
}

pub(super) fn memory_fault(what: &str, size: u64) -> Fault {
    Fault::memory(format!("{what} would hold {size} more bytes, beyond the memory of the run (--max-memory, cli.md 6.2)"))
}

pub(super) fn panicked(library: &str) -> Fault {
    Fault::bug(format!("the library `{library}` panicked; this is a bug of the library"))
}

/// The handles a value holds, at any depth, with an explicit stack.
fn handles_in(values: &[Value]) -> Vec<Handle> {
    let mut found = Vec::new();
    let mut pending: Vec<&Value> = values.iter().collect();
    while let Some(value) = pending.pop() {
        match value {
            Value::Handle(handle) if handle.is_valid() => found.push(*handle),
            Value::Array(items) => pending.extend(items.items()),
            Value::Grid(grid) => pending.extend(grid.items()),
            Value::Struct(fields) => pending.extend(fields.iter()),
            Value::Variant(variant) => pending.extend(variant.values.iter()),
            _ => {}
        }
    }
    found
}

/// The outputs of a function that an indicator shows, by their index, and that element (spec 10).
fn indicators_of(function: &labcraft_ir::Function) -> Vec<(usize, labcraft_ir::ElementId)> {
    let mut found = Vec::new();
    for (place, element) in function.elements.iter().enumerate() {
        if let Some(PortOf::Output(output)) = element.port
            && let Ok(place) = u32::try_from(place)
        {
            found.push((output as usize, labcraft_ir::ElementId(place)));
        }
    }
    found
}

fn labcraft_ir_outputs(
    env: Env<'_>,
    skip: &Skip,
    inputs: &[Value],
    types: &[labcraft_types::TyId],
    error: Value,
    host: &dyn crate::primitives::Host,
) -> Result<Vec<Value>, Fault> {
    crate::primitives::outputs_on_error(env, skip, inputs, types, Some(error), host)
}
