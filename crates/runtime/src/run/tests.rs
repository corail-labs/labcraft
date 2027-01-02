//! Runs of small programs through `check`, `ir` and the scheduler. Every expected value is worked out by hand from the program
//! and the rules it cites (spec 8, 8.2; cli.md 6.2); the times are those of the waits written in it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::any::Any;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use labcraft_check::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, check_for_run};
use labcraft_ir::{ElementId, Node, Program, lower_for_run};
use labcraft_types::{Interner, Limits, Severity};

use super::{AbortBy, Control, Live, Native, Observer, PanelSetting, Pool, RealTime, Run, RunEnd, SetBy, Settings, Status, Wake, run};
use crate::fault::FaultCode;
use crate::io::{Allowed, Consent, Open, Question, Reach, Rights, StartedBy, open_real};
use crate::native::{CallContext, CallId, Context, HandleInfo, Key, LibraryCode, LibraryRun, Mode, NativeLibrary, NativeOutcome, Start, Step};
use crate::value::{Handle, Value};

const MS: i64 = 1_000_000;

mod channels;
mod events;
mod lost;
mod timings;

/// A library shipped for these tests: `bench.open` gives a handle, `bench.slow` holds the key of its handle for one second,
/// `bench.block` holds it while work that blocks waits for the gate of the test, `bench.close` closes it and is `always`.
/// `bench.connect` opens a real name as a transport of M4 does (io.md 3, 4), reaching no hardware: it notes the name.
/// `bench.touch` reaches a path as `file` would (io.md 5), in both modes, with the right of io.md 4, and notes it.
const BENCH: &[(&str, &str)] = &[
    ("port.lct", "labcraft 1\n\ntype port = opaque\n"),
    ("open.lcf", "labcraft 1\n\nextern rust(crate: \"test\", function: \"open\")\nfn open(err: error = none) -> (h: port, err: error)\n"),
    ("slow.lcf", "labcraft 1\n\nextern rust(crate: \"test\", function: \"slow\")\nfn slow(h: port, err: error = none) -> (h: port, err: error)\n"),
    ("block.lcf", "labcraft 1\n\nextern rust(crate: \"test\", function: \"block\")\nfn block(h: port, err: error = none) -> (h: port, err: error)\n"),
    ("close.lcf", "labcraft 1\n\nextern rust(crate: \"test\", function: \"close\")\nfn close(h: port, err: error = none) -> (err: error)\n"),
    (
        "connect.lcf",
        "labcraft 1\n\nextern rust(crate: \"test\", function: \"connect\")\nfn connect(name: string, err: error = none) -> (h: port, err: error)\n",
    ),
    ("touch.lcf", "labcraft 1\n\nextern rust(crate: \"test\", function: \"touch\")\nfn touch(path: string, err: error = none) -> (err: error)\n"),
];

/// What the work of `bench.block` waits for: it never waits more than 30 s, so that a test cannot hang.
#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Gate {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn pass(&self) {
        let open = self.open.lock().unwrap();
        let _held = self.changed.wait_timeout_while(open, Duration::from_secs(30), |open| !*open).unwrap();
    }
}

const MANIFEST: &str = "name = \"bench\"\nversion = \"0.1.0\"\ndescription = \"test\"\nalways = [\"close\"]\nresources = [\"port\"]\ncategories = [\"bench.not_found\", \"io.needs_real_time\", \"io.not_allowed\"]\n";

struct Shipped;

impl Libraries for Shipped {
    fn find(&self, name: &str, _: Origin) -> Found {
        if name != "bench" {
            return Found::NotFound;
        }
        let files = BENCH
            .iter()
            .map(|(file, text)| SourceFile { shown: format!("<labcraft>/bench/{file}"), content: Content::Bytes(Cow::Borrowed(text.as_bytes())) })
            .collect();
        Found::Library(Box::new(LibrarySource {
            files,
            manifest: Some(Ok(MANIFEST.to_owned())),
            ..LibrarySource::new("bench".to_owned(), "<labcraft>/bench".to_owned(), Origin::Shipped)
        }))
    }
}

/// What the test library saw: the calls cancelled and the handles released; what the work of `bench.block` waits for, whether
/// it panics, and what it gave back.
#[derive(Default)]
struct Seen {
    cancelled: Vec<u64>,
    released: Vec<u64>,
    gate: Option<Arc<Gate>>,
    panics: bool,
    resumed: Vec<u64>,
    /// The work of `bench.block` going now, and the most that went at once.
    inside: usize,
    most: usize,
    /// What each run of the library learnt as it started: whether a simulation file was given, and the mode.
    started: Vec<(bool, Mode)>,
    /// The real names that `bench.connect` reached: the hardware, were it real.
    reached: Vec<String>,
}

struct Bench(Arc<Mutex<Seen>>);

struct BenchRun {
    library: u32,
    mode: Mode,
    context: Context,
    /// What the work of a question returned, for each call of `connect` that asked.
    answers: HashMap<CallId, Box<dyn Any + Send>>,
    /// The name given to each call of `connect`.
    names: HashMap<CallId, String>,
    open: Vec<bool>,
    calls: HashMap<CallId, (String, Handle, u8)>,
    next: u64,
    seen: Arc<Mutex<Seen>>,
}

impl NativeLibrary for Bench {
    fn name(&self) -> &str {
        "bench"
    }
    fn codes(&self) -> &'static [LibraryCode] {
        &[]
    }
    fn start_run(&self, start: Start<'_>) -> Box<dyn LibraryRun> {
        self.0.lock().unwrap().started.push((start.context.simulation_file, start.mode));
        Box::new(BenchRun {
            library: start.library,
            mode: start.mode,
            context: start.context.clone(),
            answers: HashMap::new(),
            names: HashMap::new(),
            open: Vec::new(),
            calls: HashMap::new(),
            next: 0,
            seen: Arc::clone(&self.0),
        })
    }
}

impl BenchRun {
    /// io.md 3 and 4, as a transport applies them once it has read the name and has the transport: the file describes no
    /// device of `bench`, so with one the name is not found.
    fn connect(&mut self, call: CallId) -> Step {
        let name = self.names.get(&call).cloned().unwrap_or_default();
        let reach = Reach::Endpoint { endpoint: name.clone(), given: name.clone() };
        let open = match self.answers.remove(&call) {
            Some(done) => match self.context.answered(&reach, done) {
                Ok(()) => Open::Real,
                Err(outcome) => Open::Fail(outcome),
            },
            None => open_real(self.mode, &self.context, false, &reach),
        };
        let outcome = match open {
            Open::Ask(job) => return Step::Blocking(job),
            Open::Simulated | Open::Real => {
                self.seen.lock().unwrap().reached.push(name);
                self.open.push(true);
                let handle = Handle { library: self.library, number: self.open.len() as u64 };
                NativeOutcome::Outputs(vec![Value::Handle(handle), Value::NONE])
            }
            Open::NotFound => NativeOutcome::Fail { category: "bench.not_found", code: 0, message: format!("no device `{name}`") },
            Open::Fail(outcome) => outcome,
        };
        self.calls.remove(&call);
        self.names.remove(&call);
        Step::Done(outcome)
    }

    /// io.md 5: a path outside the project needs the right of io.md 4, in both modes; reaching it is noted.
    fn touch(&mut self, call: CallId) -> Step {
        let path = self.names.get(&call).cloned().unwrap_or_default();
        let reach = Reach::Path(std::path::PathBuf::from(&path));
        let judged = match self.answers.remove(&call) {
            Some(done) => self.context.answered(&reach, done),
            None => match self.context.judge(&reach) {
                crate::io::Judged::Allowed => Ok(()),
                crate::io::Judged::NotAllowed(outcome) => Err(outcome),
                crate::io::Judged::Ask(job) => return Step::Blocking(job),
            },
        };
        self.calls.remove(&call);
        self.names.remove(&call);
        Step::Done(match judged {
            Ok(()) => {
                self.seen.lock().unwrap().reached.push(path);
                NativeOutcome::Outputs(vec![Value::NONE])
            }
            Err(outcome) => outcome,
        })
    }
}

impl LibraryRun for BenchRun {
    fn call(&mut self, function: &str, inputs: Vec<Value>) -> Option<CallId> {
        let handle = match inputs.first() {
            Some(Value::Handle(handle)) => *handle,
            _ => Handle::INVALID,
        };
        self.next += 1;
        let id = CallId(self.next);
        if let Some(Value::String(name)) = inputs.first() {
            self.names.insert(id, name.to_string());
        }
        self.calls.insert(id, (function.to_owned(), handle, 0));
        Some(id)
    }

    fn step(&mut self, call: CallId, _: CallContext) -> Step {
        let Some((function, handle, phase)) = self.calls.get_mut(&call) else { return Step::Done(NativeOutcome::Outputs(vec![])) };
        let key = Key { library: self.library, id: handle.number };
        if function == "connect" {
            return self.connect(call);
        }
        if function == "touch" {
            return self.touch(call);
        }
        match (function.as_str(), *phase) {
            ("open", _) => {
                self.open.push(true);
                let handle = Handle { library: self.library, number: self.open.len() as u64 };
                self.calls.remove(&call);
                Step::Done(NativeOutcome::Outputs(vec![Value::Handle(handle), Value::NONE]))
            }
            ("slow", 0) => {
                *phase = 1;
                Step::Exclusive(key)
            }
            ("slow", 1) => {
                *phase = 2;
                Step::Sleep(1000 * MS)
            }
            ("slow", _) => {
                let handle = *handle;
                self.calls.remove(&call);
                Step::Done(NativeOutcome::Outputs(vec![Value::Handle(handle), Value::NONE]))
            }
            ("block", 0) => {
                *phase = 1;
                Step::Exclusive(key)
            }
            ("block", 1) => {
                *phase = 2;
                let (gate, panics) = {
                    let seen = self.seen.lock().unwrap();
                    (seen.gate.clone(), seen.panics)
                };
                let seen = Arc::clone(&self.seen);
                Step::Blocking(Box::new(move || {
                    assert!(!panics, "the work of `bench.block` panics, as the test asks");
                    {
                        let mut seen = seen.lock().unwrap();
                        seen.inside += 1;
                        seen.most = seen.most.max(seen.inside);
                    }
                    if let Some(gate) = gate {
                        gate.pass();
                    }
                    seen.lock().unwrap().inside -= 1;
                    Box::new(42_u64) as Box<dyn Any + Send>
                }))
            }
            ("block", _) => {
                let handle = *handle;
                self.calls.remove(&call);
                Step::Done(NativeOutcome::Outputs(vec![Value::Handle(handle), Value::NONE]))
            }
            _ => {
                let handle = *handle;
                self.calls.remove(&call);
                if let Some(open) = self.open.get_mut((handle.number as usize).wrapping_sub(1)) {
                    *open = false;
                }
                Step::Done(NativeOutcome::Outputs(vec![Value::NONE]))
            }
        }
    }

    fn resume(&mut self, call: CallId, done: Box<dyn Any + Send>) {
        match done.downcast::<u64>() {
            Ok(value) => self.seen.lock().unwrap().resumed.push(*value),
            Err(done) => {
                self.answers.insert(call, done);
            }
        }
    }

    fn cancel(&mut self, call: CallId) {
        self.calls.remove(&call);
        self.seen.lock().unwrap().cancelled.push(call.0);
    }

    fn describe(&self, handle: Handle) -> Option<HandleInfo> {
        let open = *self.open.get((handle.number as usize).checked_sub(1)?)?;
        Some(HandleInfo { kind: "handle", designates: format!("H{}", handle.number), open })
    }

    fn release(&mut self, handle: Handle) {
        if let Some(open) = self.open.get_mut((handle.number as usize).wrapping_sub(1)) {
            *open = false;
        }
        self.seen.lock().unwrap().released.push(handle.number);
    }
}

/// The files of a project, and its manifest if one is named `labcraft.toml`; the run starts at the first.
fn checked(files: &[(&str, &str)], names: &mut Interner) -> Checked {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    for (shown, text) in files {
        if *shown == "labcraft.toml" {
            root.manifest = Some(Ok((*text).to_owned()));
            continue;
        }
        root.files.push(SourceFile { shown: (*shown).to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) });
    }
    let checked = check_for_run(root, &Shipped, names, &Limits::default());
    let mut errors: Vec<_> = checked.report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == Severity::Error).collect();
    for dependency in &checked.dependencies {
        errors.extend(dependency.report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == Severity::Error));
    }
    assert!(errors.is_empty(), "{errors:?}");
    checked
}

/// The clock of these runs: real time never passes.
struct Still;

impl Control for Still {
    fn real_ns(&mut self) -> u64 {
        0
    }
}

/// What the run said, as text: `ran name at ms`.
struct Heard<'a> {
    events: Vec<String>,
    names: &'a Interner,
}

impl Observer for Heard<'_> {
    fn ran(&mut self, at: i64, _: u64, node: &Node, iter: &[u64], outputs: super::Outputs<'_>, _: &dyn crate::json::Describe) {
        let what = if outputs.skipped { "skipped" } else { "ran" };
        self.events.push(format!("{what} {}{iter:?} at {}", self.names.resolve(node.name), at / MS));
    }
}

struct Ran {
    end: RunEnd,
    events: Vec<String>,
    program: Program,
    names: Interner,
}

impl Ran {
    fn value(&self, index: usize) -> String {
        let function = &self.program.functions[0];
        let mut out = crate::text::Text::new(1 << 16);
        let writer = crate::text::Writer {
            env: crate::convert::Env { program: &self.program, names: &self.names },
            viewer: function.library,
            cut: false,
            units: crate::text::Units::Named,
        };
        writer.write(&mut out, &self.end.outputs[index], function.outputs[index].ty, None).unwrap();
        out.finish()
    }

    fn outputs(&self) -> Vec<String> {
        (0..self.end.outputs.len()).map(|index| self.value(index)).collect()
    }

    fn fault(&self) -> FaultCode {
        self.end.fault.as_ref().map(|fault| fault.fault.code).unwrap_or_else(|| panic!("no fault: {:?}", self.end.status))
    }
}

fn run_with(source: &str, inputs: Vec<Value>, settings: Settings, seen: &Arc<Mutex<Seen>>) -> Ran {
    run_files(&[("f.lcf", source)], inputs, settings, seen)
}

fn run_files(files: &[(&str, &str)], inputs: Vec<Value>, settings: Settings, seen: &Arc<Mutex<Seen>>) -> Ran {
    run_controlled(files, inputs, settings, seen, &mut Still)
}

fn run_controlled(files: &[(&str, &str)], inputs: Vec<Value>, settings: Settings, seen: &Arc<Mutex<Seen>>, control: &mut dyn Control) -> Ran {
    run_in(files, inputs, settings, seen, control, Context::default())
}

/// A run with what the host says of it (io.md 7).
fn run_in(
    files: &[(&str, &str)],
    inputs: Vec<Value>,
    settings: Settings,
    seen: &Arc<Mutex<Seen>>,
    control: &mut dyn Control,
    context: Context,
) -> Ran {
    let mut names = Interner::new();
    let checked = checked(files, &mut names);
    let start = checked.files.iter().position(|file| file.shown == files[0].0).unwrap();
    let program = lower_for_run(&checked, start, &mut names).unwrap();
    let bench = Bench(Arc::clone(seen));
    let ids: Vec<_> = checked.libraries.iter().filter(|library| library.name == "bench").map(|library| library.id).collect();
    let natives: Vec<Native<'_>> = if ids.is_empty() { Vec::new() } else { vec![Native { libraries: &ids, native: &bench, simulation: None }] };
    let mut heard = Heard { events: Vec::new(), names: &names };
    let end = run(Run { program: &program, names: &names, files: &checked.files, natives: &natives, inputs, settings, context }, control, &mut heard);
    let events = heard.events;
    drop(natives);
    Ran { end, events, program, names }
}

fn ran(source: &str, inputs: Vec<Value>) -> Ran {
    run_with(source, inputs, Settings::default(), &Arc::default())
}

#[test]
fn a_function_gives_its_outputs() {
    let ran = ran(
        "labcraft 1\n\nuse core\n\nfn f(a: f64, b: f64) -> (s: f64, p: f64) {\n    s = core.add(a, b)\n    p = core.mul(s, b)\n}\n",
        vec![Value::F64(1.5), Value::F64(2.0)],
    );
    assert_eq!(ran.end.status, Status::Ok);
    // By hand: 1.5 + 2.0, then 3.5 × 2.0.
    assert_eq!(ran.outputs(), ["3.5", "7.0"]);
    assert_eq!(ran.end.nodes, 2);
    assert_eq!(ran.end.held, 0, "what the run counted is given back when it ends");
}

#[test]
fn the_waits_of_two_branches_overlap() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    a = time.wait(100 ms)\n    b = time.wait(50 ms)\n    err = errors.merge(a, b)\n}\n";
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Ok);
    // Spec 8: both waits start at 0; `b` ends at 50 ms, `a` at 100 ms, and the clock ends at 100 ms, not 150 ms.
    assert_eq!(ran.events, ["ran b[] at 50", "ran a[] at 100", "ran err[] at 100"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn ready_nodes_run_in_the_global_order_and_a_seed_changes_only_the_interleaving() {
    let source = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (a: f64, b: f64, c: f64) {\n    b = core.add(x, 1.0)\n    a = core.add(x, 2.0)\n    c = core.add(a, b)\n}\n";
    let ordered = ran(source, vec![Value::F64(1.0)]);
    // Spec 5.2: among the lines whose inputs are there, by name in code point order, whatever the order of the file: `a`,
    // then `b`, then `c`, which waits for both.
    assert_eq!(ordered.events, ["ran a[] at 0", "ran b[] at 0", "ran c[] at 0"]);
    let mut orders = std::collections::BTreeSet::new();
    for seed in 0..20 {
        let settings = Settings { schedule_seed: Some(seed), ..Settings::default() };
        let seeded = run_with(source, vec![Value::F64(1.0)], settings, &Arc::default());
        assert_eq!(seeded.outputs(), ["3.0", "2.0", "5.0"], "seed {seed}");
        assert_eq!(seeded.events.last().map(String::as_str), Some("ran c[] at 0"));
        orders.insert(seeded.events.clone());
    }
    assert_eq!(orders.len(), 2, "over 20 seeds, both orders of `a` and `b`");
}

const COUNT: &str = "labcraft 1\n\nuse core\n\nfn f(stop_at: f64) -> (n: f64, total: f64, xs: [f64]) {\n    n, total, xs = loop carry n = 0.0, carry s = 0.0 {\n        m = core.add(n, 1.0)\n        done = core.ge(m, stop_at)\n        next n = m\n        next s = core.add(s, m)\n        collect m\n        until done\n    }\n}\n";

#[test]
fn a_loop_carries_collects_and_ends_on_its_condition() {
    let ran = ran(COUNT, vec![Value::F64(5.0)]);
    assert_eq!(ran.end.status, Status::Ok);
    // By hand: m = 1, 2, 3, 4, 5; the sum 15; the loop ends when m reaches 5.
    assert_eq!(ran.outputs(), ["5.0", "15.0", "[1.0, 2.0, 3.0, 4.0, 5.0]"]);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn a_loop_past_its_iterations_is_a_fault_at_the_loop() {
    let settings = Settings { max_iterations: Some(3), ..Settings::default() };
    let ran = run_with(COUNT, vec![Value::F64(5.0)], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Fault);
    assert_eq!(ran.fault(), FaultCode::Iterations);
    let fault = ran.end.fault.as_ref().unwrap();
    // The fourth iteration would pass the limit of 3; the message counts from 1 for a human.
    assert!(fault.fault.message.contains("at iteration 4"), "{}", fault.fault.message);
    assert_eq!(fault.iteration, Some(3), "from 0 in the report");
    assert_eq!(ran.names.resolve(fault.node.unwrap()), "n");
    assert!(ran.end.outputs.is_empty());
}

#[test]
fn the_limit_of_nodes_counts_every_node() {
    let settings = Settings { max_nodes: Some(1), ..Settings::default() };
    let source = "labcraft 1\n\nuse core\n\nfn f(a: f64) -> (s: f64) {\n    t = core.add(a, a)\n    s = core.add(t, a)\n}\n";
    let ran = run_with(source, vec![Value::F64(1.0)], settings, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Nodes);
    assert_eq!(ran.names.resolve(ran.end.fault.as_ref().unwrap().node.unwrap()), "s");
}

#[test]
fn a_call_too_deep_is_a_fault_and_never_the_stack() {
    let source = "labcraft 1\n\nuse core\n\nfn f(x: f64) -> (y: f64) {\n    y = f(x)\n}\n";
    let settings = Settings { max_call_depth: 10, ..Settings::default() };
    let ran = run_with(source, vec![Value::F64(1.0)], settings, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Depth);
    assert!(ran.end.fault.as_ref().unwrap().fault.message.contains("11 calls deep"));
    // The default limit, 1,024 frames on the heap.
    let ran = ran_deep(source);
    assert_eq!(ran.fault(), FaultCode::Depth);
}

fn ran_deep(source: &str) -> Ran {
    ran(source, vec![Value::F64(1.0)])
}

#[test]
fn a_timeout_aborts_and_waits_end_at_once() {
    let source = "labcraft 1\n\nuse time\n\nfn f() -> (err: error) {\n    err = time.wait(10 s)\n}\n";
    let settings = Settings { timeout: Some(1000 * MS), ..Settings::default() };
    let ran = run_with(source, vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Aborted);
    let abort = ran.end.abort.as_ref().unwrap();
    assert_eq!((abort.by, abort.at), (AbortBy::Timeout, 1000 * MS));
    // Spec 8.2: a wait ends at once, and nothing runs after the abort.
    assert_eq!(ran.end.clock, 1000 * MS);
    assert!(ran.events.is_empty());
    assert!(ran.end.outputs.is_empty());
}

const STOPPED: &str = "labcraft 1\n\nuse core\nuse time\nuse ui\n\nfn f() -> (n: f64, err: error) {\n    n, err = loop carry n = 0.0, carry e = none {\n        e1 = time.wait(100 ms, err: e)\n        stop = ui.get(stop_switch, after: e1)\n        next n = core.add(n, 1.0)\n        next e = e1\n        until stop\n    }\n}\n\npanel {\n    control stop_switch: switch\n}\n";

#[test]
fn a_switch_set_during_the_run_stops_the_loop_through_the_diagram() {
    let settings = Settings {
        panel: vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 250 * MS, by: SetBy::Set }],
        ..Settings::default()
    };
    let ran = run_with(STOPPED, vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    // Iterations end at 100, 200 and 300 ms; the setting at 250 ms is seen by the read at 300 ms, so three iterations.
    assert_eq!(ran.outputs()[0], "3.0");
    assert_eq!(ran.end.clock, 300 * MS);
    assert!(ran.end.panel[0].applied);
}

#[test]
fn a_setting_after_the_end_never_applies() {
    let settings = Settings {
        panel: vec![
            PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 0, by: SetBy::Set },
            PanelSetting { element: ElementId(0), value: Value::Bool(false), at: 5000 * MS, by: SetBy::Set },
        ],
        ..Settings::default()
    };
    let ran = run_with(STOPPED, vec![], settings, &Arc::default());
    // Set at 0 ms: the first read, at 100 ms, sees it.
    assert_eq!(ran.outputs()[0], "1.0");
    assert_eq!(ran.end.panel.iter().map(|applied| applied.applied).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn a_node_after_an_error_skips_and_the_run_ends_in_error() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    e1 = errors.make(code: 7, message: \"no\", category: io.timeout)\n    err = time.wait(1 s, err: e1)\n}\n";
    let ran = ran(source, vec![]);
    assert_eq!(ran.end.status, Status::Error);
    // Spec 7.2: the wait skips, passes on the error, and takes no time.
    assert_eq!(ran.events, ["ran e1[] at 0", "skipped err[] at 0"]);
    assert_eq!(ran.end.clock, 0);
    assert!(ran.outputs()[0].starts_with("io.timeout"), "{:?}", ran.outputs());
}

#[test]
fn the_memory_of_a_run_is_bounded() {
    let source = "labcraft 1\n\nuse array\n\nfn f(n: i32) -> (xs: [f64], err: error) {\n    xs, err = array.repeat(1.5, n)\n}\n";
    let settings = Settings { max_memory: 1 << 20, ..Settings::default() };
    // 100,000 items of 24 bytes each (16 for a value, 8 for an `f64`): 2.4 MB, past 1 MiB.
    let ran = run_with(source, vec![Value::I32(100_000)], settings.clone(), &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Memory);
    assert_eq!(ran.end.held, 0);
    let ran = run_with(source, vec![Value::I32(1000)], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn the_bytes_made_count_copies_and_not_changes_in_place() {
    // An array of 1,000 `f64` is 16 + 1,000 x 24 = 24,016 bytes (cli.md 6.2). Read only by `array.set`, it changes in place
    // and makes nothing: the loop reaches its limit of 50 iterations. Read by `array.len` too, each iteration copies it:
    // the array and four copies make 120,080 bytes, past 100,000, in iteration 3 from 0.
    let in_place = "labcraft 1\n\nuse array\n\nfn f() -> (a: [f64], err: error) {\n    big, e = array.repeat(0.0, 1000)\n    a, err = loop carry xs = big, carry g = e {\n        b, h = array.set(xs, 0, 1.0, err: g)\n        next g = h\n        next xs = b\n        until false\n    }\n}\n";
    let copies = "labcraft 1\n\nuse array\n\nfn f() -> (a: [f64], err: error, k: i32) {\n    big, e = array.repeat(0.0, 1000)\n    a, err, k = loop carry xs = big, carry g = e, carry n = 0 {\n        b, h = array.set(xs, 0, 1.0, err: g)\n        l = array.len(xs)\n        next g = h\n        next n = l\n        next xs = b\n        until false\n    }\n}\n";
    let settings = Settings { max_made: Some(100_000), max_iterations: Some(50), ..Settings::default() };
    let ran = run_with(in_place, vec![], settings.clone(), &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Iterations);
    assert_eq!(ran.end.held, 0);
    let ran = run_with(copies, vec![], settings.clone(), &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Made);
    assert_eq!(ran.end.held, 0);
    let message = format!("{:?}", ran.end);
    assert!(message.contains("made 120080 bytes of values, past its limit of 100000"), "{message}");
    // No limit, as in real time by default: the loop reaches its limit of iterations.
    let ran = run_with(copies, vec![], Settings { max_made: None, ..settings.clone() }, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Iterations);
    // A part read out of a value is no copy: the value still holds it. The row and the array of two rows make 24,016 and
    // 16 + 2 x 24,016 = 48,048 bytes, 72,064 in all, under 100,000; each `array.get` makes nothing, so the loop reaches its
    // limit of 50 iterations.
    let parts = "labcraft 1\n\nuse array\n\nfn f() -> (k: i32) {\n    row, e = array.repeat(0.0, 1000)\n    rows, g = array.repeat(row, 2, err: e)\n    k = loop carry n = 0 {\n        x, h = array.get(rows, 0, err: g)\n        l = array.len(x)\n        next n = l\n        until false\n    }\n}\n";
    let ran = run_with(parts, vec![], settings.clone(), &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Iterations);
    // A value built again around parts it shares counts its own level and the place of each part, not the parts: each
    // `array.concat` of two rows that `row` still holds makes 16 + 2 x 16 = 48 bytes, not 16 + 2 x 24,016. With the row,
    // 24,016 + 50 x 48 = 26,416 bytes, under 100,000: the loop reaches its limit of 50 iterations.
    let shared = "labcraft 1\n\nuse array\n\nfn f() -> (k: i32) {\n    row, e = array.repeat(0.0, 1000)\n    k = loop carry n = 0 {\n        m = array.concat([row], [row])\n        l = array.len(m)\n        next n = l\n        until false\n    }\n}\n";
    let ran = run_with(shared, vec![], settings, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Iterations);
}

#[test]
fn a_for_gives_its_carries_and_collects_in_the_order_of_its_iterations() {
    let source = "labcraft 1\n\nuse core\n\nfn f(xs: [f64]) -> (total: f64, doubled: [f64], indices: [i32]) {\n    total, doubled, indices = for x in xs, i in 0..10, carry acc = 0.0 {\n        d = core.mul(x, 2.0)\n        next acc = core.add(acc, x)\n        collect d\n        collect i\n    }\n}\n";
    let ran = ran(source, vec![Value::array(vec![Value::F64(1.0), Value::F64(2.5), Value::F64(4.0)])]);
    // Spec 6.2: the clauses advance together and stop at the shortest, three elements.
    assert_eq!(ran.outputs(), ["7.5", "[2.0, 5.0, 8.0]", "[0, 1, 2]"]);
}

#[test]
fn a_last_gives_the_value_of_the_last_iteration_or_the_default_of_its_type() {
    // Spec 6.2: `collect` and `last` give their outputs after the carries, in the order of their lines.
    let source = "labcraft 1\n\nuse core\n\nfn f(xs: [f64]) -> (total: f64, top: f64, doubled: [f64]) {\n    total, top, doubled = for x in xs, carry acc = 0.0 {\n        d = core.mul(x, 2.0)\n        next acc = core.add(acc, x)\n        last d\n        collect d\n    }\n}\n";
    let three = ran(source, vec![Value::array(vec![Value::F64(1.0), Value::F64(2.5), Value::F64(4.0)])]);
    assert_eq!(three.outputs(), ["7.5", "8.0", "[2.0, 5.0, 8.0]"]);
    // No iteration: the default value of the type (spec 7.2), `0.0` for an `f64`, `0` for an `i32`.
    assert_eq!(ran(source, vec![Value::array(Vec::new())]).outputs(), ["0.0", "0.0", "[]"]);
    let none = "labcraft 1\n\nfn f(n: i32) -> (k: i32) {\n    k = for i in 0..n {\n        last i\n    }\n}\n";
    assert_eq!(ran(none, vec![Value::I32(0)]).outputs(), ["0"]);
    assert_eq!(ran(none, vec![Value::I32(4)]).outputs(), ["3"]);
}

#[test]
fn a_for_with_until_ends_after_the_iteration_where_it_is_true() {
    // The example of spec 6.2, in `f64`: the sums are 1.0, 1.5 then 2.25, past 2.0 at the third reading, which ends the `for`
    // and which the carry, the `collect` and the `last` keep.
    let source = "labcraft 1\n\nuse core\n\nfn f(xs: [f64]) -> (total: f64, kept: [f64], at: f64) {\n    total, kept, at = for x in xs, carry acc = 0.0 {\n        sum = core.add(acc, x)\n        full = core.gt(sum, 2.0)\n        next acc = sum\n        collect x\n        last x\n        until full\n    }\n}\n";
    let four = ran(source, vec![Value::array(vec![Value::F64(1.0), Value::F64(0.5), Value::F64(0.75), Value::F64(3.0)])]);
    assert_eq!(four.outputs(), ["2.25", "[1.0, 0.5, 0.75]", "0.75"]);
    // No sum past 2.0: the whole array, as a `for` without `until`; none at all: no iteration, the default values.
    assert_eq!(ran(source, vec![Value::array(vec![Value::F64(0.5), Value::F64(0.5)])]).outputs(), ["1.0", "[0.5, 0.5]", "0.5"]);
    assert_eq!(ran(source, vec![Value::array(Vec::new())]).outputs(), ["0.0", "[]", "0.0"]);
    // True at the first iteration: one iteration runs.
    assert_eq!(ran(source, vec![Value::array(vec![Value::F64(5.0), Value::F64(1.0)])]).outputs(), ["5.0", "[5.0]", "5.0"]);
}

#[test]
fn an_error_carry_does_not_stop_a_for() {
    // Spec 6.3 (Q-7): only a `loop` stops on an error in a carry; this `for` runs its three iterations.
    let source = "labcraft 1\n\nuse errors\n\nfn f(xs: [f64]) -> (seen: [f64], failed: error) {\n    failed, seen = for x in xs, carry e = none {\n        e1 = errors.make(code: 7, message: \"no\", category: io.timeout)\n        next e = e1\n        collect x\n    }\n}\n";
    let ran = ran(source, vec![Value::array(vec![Value::F64(1.0), Value::F64(2.0), Value::F64(3.0)])]);
    assert_eq!(ran.outputs()[0], "[1.0, 2.0, 3.0]");
    // With an `until` (0.7.0): the error held from the first iteration stops nothing either, and the `until`, true at the
    // third of four, ends it after that one.
    let source = "labcraft 1\n\nuse core\nuse errors\n\nfn f(xs: [f64]) -> (seen: [f64], failed: error) {\n    failed, seen = for x in xs, carry e = none {\n        done = core.ge(x, 3.0)\n        e1 = errors.make(code: 7, message: \"no\", category: io.timeout)\n        next e = e1\n        collect x\n        until done\n    }\n}\n";
    let four = vec![Value::F64(1.0), Value::F64(2.0), Value::F64(3.0), Value::F64(4.0)];
    let ran = run_with(source, vec![Value::array(four)], Settings::default(), &Arc::default());
    assert_eq!(ran.outputs()[0], "[1.0, 2.0, 3.0]");
}

#[test]
fn a_last_of_a_loop_is_the_value_of_the_iteration_that_ended_it() {
    // Spec 6.3: `until` reads the current `k`; the iteration with `k` = 3 ends the loop, its square is 9, its `next` 4.
    let source = "labcraft 1\n\nuse core\n\nfn f() -> (count: i32, squared: i32) {\n    count, squared = loop carry k = 1 {\n        sq = core.mul(k, k)\n        done = core.ge(k, 3)\n        next k = core.add(k, 1)\n        last sq\n        until done\n    }\n}\n";
    assert_eq!(ran(source, Vec::new()).outputs(), ["4", "9"]);
}

#[test]
fn a_last_of_a_parallel_for_is_the_last_by_index() {
    // The second iteration ends first and the first last: the output is that of the third, the last by index (spec 6.2).
    let source = "labcraft 1\n\nuse time\n\nfn f(waits: [duration]) -> (at_last: duration) {\n    at_last = for parallel w in waits {\n        e = time.wait(w)\n        last w\n    }\n}\n";
    let waits = vec![Value::Duration(300 * MS), Value::Duration(100 * MS), Value::Duration(200 * MS)];
    assert_eq!(ran(source, vec![Value::array(waits)]).outputs(), ["0.2 s"]);
}

#[test]
fn the_iterations_of_a_parallel_for_wait_side_by_side() {
    let source = "labcraft 1\n\nuse time\n\nfn f(waits: [duration]) -> (errs: [error]) {\n    errs = for parallel w in waits {\n        e = time.wait(w)\n        collect e\n    }\n}\n";
    let waits = vec![Value::Duration(300 * MS), Value::Duration(100 * MS), Value::Duration(200 * MS)];
    let ran = ran(source, vec![Value::array(waits)]);
    assert_eq!(ran.end.status, Status::Ok);
    // Each iteration at its own pace: the second ends first; the loop ends with the longest, at 300 ms, its collect in the
    // order of the iterations.
    assert_eq!(ran.events, ["ran e[1] at 100", "ran e[2] at 200", "ran e[0] at 300", "ran errs[] at 300"]);
    assert_eq!(ran.outputs(), ["[none, none, none]"]);
}

#[test]
fn a_match_runs_the_arm_its_selector_takes() {
    let source = "labcraft 1\n\nuse core\n\nfn f(n: i32) -> (name: string) {\n    name = match n {\n        0 => {\n            yield \"zero\"\n        }\n        1..=9 => {\n            yield \"digit\"\n        }\n        _ => {\n            yield \"more\"\n        }\n    }\n}\n";
    for (n, expected) in [(0, "zero"), (7, "digit"), (10, "more")] {
        assert_eq!(ran(source, vec![Value::I32(n)]).outputs(), [expected], "{n}");
    }
}

#[test]
fn a_call_of_the_default_of_a_function_type_fails_with_an_error() {
    let source = "labcraft 1\n\nuse array\nuse core\n\nfn f() -> (y: f64, err: error, e1: error) {\n    g, e1 = array.get([twice], 3)\n    y, err = core.call(g, 1.0, none)\n}\n";
    let twice =
        "labcraft 1\n\nuse core\n\nfn twice(x: f64, err: error = none) -> (y: f64, err: error) {\n    y = core.mul(x, 2.0)\n    err = err\n}\n";
    let ran = run_files(&[("f.lcf", source), ("twice.lcf", twice)], vec![], Settings::default(), &Arc::default());
    // `array.get` past the end gives the default of `fn(f64, error) -> (f64, error)` (Q-21): calling it runs nothing, its
    // `f64` takes its default, its `error` the new error.
    assert_eq!(ran.end.status, Status::Error);
    let outputs = ran.outputs();
    assert_eq!(outputs[0], "0.0");
    assert!(outputs[1].starts_with("core.invalid_function"), "{outputs:?}");
}

const SLOW: &str = "labcraft 1\n\nuse bench\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    h2, e2 = bench.slow(h, err: e1)\n    err = bench.close(h2, err: e2)\n}\n";

#[test]
fn a_native_call_takes_its_time_on_the_clock() {
    let seen = Arc::default();
    let ran = run_with(SLOW, vec![], Settings::default(), &seen);
    assert_eq!(ran.end.status, Status::Ok);
    assert_eq!(ran.end.clock, 1000 * MS);
    assert_eq!(ran.end.resources.len(), 1);
    // The program closed it; the runtime released nothing.
    assert!(!ran.end.resources[0].info.as_ref().unwrap().open);
    assert!(seen.lock().unwrap().released.is_empty());
}

#[test]
fn two_calls_on_one_key_take_turns() {
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    a, ea = bench.slow(h, err: e1)\n    b, eb = bench.slow(h, err: e1)\n    ca = bench.close(a, err: ea)\n    err = errors.merge(ca, eb)\n}\n";
    let ran = run_with(source, vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    // `a` comes first in the global order and holds the key for 1 s; `b` takes it then, and `close` of `a` runs at 1 s while
    // `b` holds it, since `close` takes no key here: 2 s in all.
    assert_eq!(ran.end.clock, 2000 * MS);
    assert_eq!(ran.events, ["ran h[] at 0", "ran a[] at 1000", "ran ca[] at 1000", "ran b[] at 2000", "ran err[] at 2000"]);
}

/// A project whose `hold` and `nested` are marked `atomic` (spec 8.1): two `bench.slow` on its port, 2 s in all, the port
/// of `nested` in an array of arrays.
const ATOMIC: &[(&str, &str)] = &[
    ("labcraft.toml", "atomic = [\"hold\", \"nested\"]\n"),
    (
        "nested.lcf",
        "labcraft 1\n\nuse array\nuse bench\n\nfn nested(hs: [[bench.port]], err: error = none) -> (err: error) {\n    row, e1 = array.get(hs, 0, err: err)\n    h, e2 = array.get(row, 0, err: e1)\n    h1, e3 = bench.slow(h, err: e2)\n    _, e4 = bench.slow(h1, err: e3)\n    err = e4\n}\n",
    ),
    (
        "hold.lcf",
        "labcraft 1\n\nuse bench\n\nfn hold(h: bench.port, err: error = none) -> (h: bench.port, err: error) {\n    h1, e1 = bench.slow(h, err: err)\n    h2, e2 = bench.slow(h1, err: e1)\n    h = h2\n    err = e2\n}\n",
    ),
];

fn run_atomic(source: &str, settings: Settings, seen: &Arc<Mutex<Seen>>) -> Ran {
    let files: Vec<(&str, &str)> = std::iter::once(("f.lcf", source)).chain(ATOMIC.iter().copied()).collect();
    run_files(&files, vec![], settings, seen)
}

#[test]
fn a_native_call_of_another_branch_waits_for_the_whole_body_of_an_atomic_call() {
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    a, ea = hold(h, err: e1)\n    b, eb = bench.slow(h, err: e1)\n    both = errors.merge(ea, eb)\n    err = bench.close(a, err: both)\n}\n";
    let ran = run_atomic(source, Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    // `a` comes first in the global order and takes the lock of `h` at 0: its two calls run 0–1 s and 1–2 s. `b` waits for
    // the lock, not only for the key, which the first call of `a` gives back at 1 s: it runs 2–3 s, and `close` at 3 s.
    assert_eq!(ran.end.clock, 3000 * MS);
    assert_eq!(
        ran.events,
        ["ran h[] at 0", "ran h1[] at 1000", "ran h2[] at 2000", "ran a[] at 2000", "ran b[] at 3000", "ran both[] at 3000", "ran err[] at 3000"]
    );
}

#[test]
fn an_array_of_arrays_holds_the_lock_of_its_resources() {
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    a = nested([[h]], err: e1)\n    b, eb = bench.slow(h, err: e1)\n    both = errors.merge(a, eb)\n    err = bench.close(b, err: both)\n}\n";
    let ran = run_atomic(source, Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    // Spec 8.1: an array at any depth holds its resources. `a` takes the lock of `h` at 0, through `[[h]]`, and its two calls
    // run 0–1 s and 1–2 s; `b` waits for the lock until `a` ends at 2 s, and runs 2–3 s; `close` at 3 s.
    assert_eq!(ran.end.clock, 3000 * MS);
    let ends: Vec<&str> =
        ran.events.iter().map(String::as_str).filter(|event| event.starts_with("ran a[]") || event.starts_with("ran b[]")).collect();
    assert_eq!(ends, ["ran a[] at 2000", "ran b[] at 3000"]);
}

#[test]
fn a_released_lock_goes_to_the_call_that_waited_the_longest() {
    let source = "labcraft 1\n\nuse bench\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    a, ea = hold(h, err: e1)\n    w = time.wait(500 ms, err: e1)\n    b, eb = hold(h, err: w)\n    c, ec = hold(h, err: e1)\n    ab = errors.merge(ea, eb)\n    all = errors.merge(ab, ec)\n    err = bench.close(a, err: all)\n}\n";
    let ran = run_atomic(source, Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok);
    // `a` holds the lock 0–2 s; `c` waits from 0, `b` from 500 ms, though `b` comes first in the global order: at 2 s the
    // lock goes to `c`, 2–4 s, then to `b`, 4–6 s (decision of the owner, 2026-11-29).
    assert_eq!(ran.end.clock, 6000 * MS);
    let ends: Vec<&str> =
        ran.events.iter().map(String::as_str).filter(|event| ["ran a[]", "ran b[]", "ran c[]"].iter().any(|call| event.starts_with(call))).collect();
    assert_eq!(ends, ["ran a[] at 2000", "ran c[] at 4000", "ran b[] at 6000"]);
}

#[test]
fn an_abort_ends_a_wait_for_a_lock_at_once() {
    let seen = Arc::default();
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    a, ea = hold(h, err: e1)\n    b, eb = hold(h, err: e1)\n    both = errors.merge(ea, eb)\n    err = bench.close(a, err: both)\n}\n";
    let settings = Settings { timeout: Some(500 * MS), ..Settings::default() };
    let ran = run_atomic(source, settings, &seen);
    assert_eq!(ran.end.status, Status::Aborted);
    // Spec 8.2: `b`, which waits for the lock, ends at once; the call of `a` in progress ends at 1 s, within the grace; the
    // runtime then releases `h`, which no call that waits holds as leaked.
    assert_eq!(ran.end.clock, 1000 * MS);
    assert_eq!(seen.lock().unwrap().released, [1]);
    assert!(ran.end.resources[0].released && !ran.end.resources[0].leaked);
}

#[test]
fn an_abort_lets_a_call_end_in_the_grace_period_then_releases_what_is_open() {
    let seen = Arc::default();
    let settings = Settings { timeout: Some(500 * MS), ..Settings::default() };
    let ran = run_with(SLOW, vec![], settings, &seen);
    assert_eq!(ran.end.status, Status::Aborted);
    // Spec 8.2: the call in progress ends at 1 s, within the 5 s of grace; `close` never runs; the runtime releases `h`.
    assert_eq!(ran.end.abort.as_ref().unwrap().at, 500 * MS);
    assert_eq!(ran.end.clock, 1000 * MS);
    assert_eq!(seen.lock().unwrap().released, [1]);
    assert!(ran.end.resources[0].released && !ran.end.resources[0].leaked);
}

#[test]
fn a_call_past_the_grace_period_is_abandoned_and_its_resource_leaked() {
    let seen = Arc::default();
    let settings = Settings { timeout: Some(500 * MS), grace: 200 * MS, ..Settings::default() };
    let ran = run_with(SLOW, vec![], settings, &seen);
    assert_eq!(ran.end.status, Status::Aborted);
    // The grace period ends at 700 ms with the call still going: cancelled, its handle leaked and not released.
    assert_eq!(ran.end.clock, 700 * MS);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.cancelled.len(), 1);
    assert!(seen.released.is_empty());
    assert!(ran.end.resources[0].leaked);
}

/// A second Ctrl-C, before the run is aborted: the grace period is over as soon as it starts.
struct GraceOver;

impl Control for GraceOver {
    fn real_ns(&mut self) -> u64 {
        0
    }
    fn grace_over(&mut self) -> bool {
        true
    }
}

#[test]
fn a_grace_period_ended_from_outside_abandons_the_call_at_once() {
    let seen = Arc::default();
    let settings = Settings { timeout: Some(500 * MS), ..Settings::default() };
    let ran = run_controlled(&[("f.lcf", SLOW)], vec![], settings, &seen, &mut GraceOver);
    assert_eq!(ran.end.status, Status::Aborted);
    // cli.md 6.5: the call that would end at 1 s is abandoned at the abort, 500 ms, not at the end of the 5 s of grace.
    assert_eq!(ran.end.clock, 500 * MS);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.cancelled.len(), 1);
    assert!(seen.released.is_empty());
    assert!(ran.end.resources[0].leaked);
}

#[test]
fn a_fault_releases_what_the_run_opened() {
    let seen = Arc::default();
    let source = "labcraft 1\n\nuse bench\nuse core\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    x = core.to_i32(1e20)\n    err = bench.close(h, err: e1, after: x)\n}\n";
    let ran = run_with(source, vec![], Settings::default(), &seen);
    // `core.to_i32` of 1e20 is beyond the `i32`: `LC8008` (Q-25); `close` does not run, the runtime releases `h`.
    assert_eq!(ran.fault(), FaultCode::OutOfRange);
    assert_eq!(seen.lock().unwrap().released, [1]);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn positions_compare_element_by_element_and_a_start_comes_first() {
    use super::position::{child, compare, indices, root};
    use std::cmp::Ordering;
    let top = root();
    let call = child(&top, 3);
    let inside = child(&call, 0);
    let later = child(&top, 4);
    let iteration = child(&child(&top, 3), 1);
    // [3, 0] after [3], the start of it; [3, 0] before [4]; [3, 1] after [3, 0] though made apart from it.
    assert_eq!(indices(&inside), [3, 0]);
    assert_eq!(compare(&call, &inside), Ordering::Less);
    assert_eq!(compare(&inside, &later), Ordering::Less);
    assert_eq!(compare(&later, &inside), Ordering::Greater);
    assert_eq!(compare(&iteration, &later), Ordering::Less);
    assert_eq!(compare(&inside, &inside), Ordering::Equal);
}

#[test]
fn an_always_call_passes_on_the_error_it_received() {
    let source = "labcraft 1

use bench
use errors

fn f() -> (err: error) {
    h, e1 = bench.open()
    e2 = errors.make(code: 3, message: \"late\", category: io.timeout, after: e1)
    err = bench.close(h, err: e2)
}
";
    let ran = run_with(source, vec![], Settings::default(), &Arc::default());
    // Spec 7.2: `close` is `always` in the manifest of `bench`: it runs, closes the handle, and its `err` passes on the error.
    assert_eq!(ran.end.status, Status::Error);
    assert!(ran.outputs()[0].starts_with("io.timeout"), "{:?}", ran.outputs());
    assert!(!ran.end.resources[0].info.as_ref().unwrap().open);
}

#[test]
fn positions_made_apart_compare_by_their_outermost_difference() {
    use super::position::{child, compare, root};
    use std::cmp::Ordering;
    let top = root();
    let one = child(&child(&top, 3), 1);
    let zero = child(&child(&top, 3), 0);
    // [3, 1] after [3, 0], though their steps [3] were made apart; [2, 9] before [3, 0].
    assert_eq!(compare(&one, &zero), Ordering::Greater);
    assert_eq!(compare(&child(&child(&top, 2), 9), &zero), Ordering::Less);
}

#[test]
fn a_function_with_a_variadic_parameter_takes_its_arguments_as_one_array() {
    let total = "labcraft 1\n\nuse array\n\nfn total(xs: f64...) -> (sum: f64) {\n    sum = array.sum(xs)\n}\n";
    let main = "labcraft 1\n\nfn f() -> (s: f64) {\n    s = total(1.0, 2.0, 3.5)\n}\n";
    let ran = run_files(&[("f.lcf", main), ("total.lcf", total)], vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // By hand: 1.0 + 2.0 + 3.5.
    assert_eq!(ran.outputs(), ["6.5"]);
}

#[test]
fn a_wait_of_nothing_keeps_its_place_in_the_global_order() {
    let source = "labcraft 1\n\nuse core\nuse time\n\nfn f(x: f64) -> (b: f64, c: f64) {\n    a0 = time.wait(0 s)\n    b = core.add(x, 1.0, after: a0)\n    c = core.add(x, 2.0)\n}\n";
    let ran = ran(source, vec![Value::F64(0.0)]);
    // Spec 5.2: `a0` < `b` < `c`, and `b` waits for `a0`. Spec 8: `a0` ends at 0 ms, and `b`, ready then, comes before `c`
    // in the global order, so it runs before `c`, not after every node ready at that time.
    assert_eq!(ran.events, ["ran a0[] at 0", "ran b[] at 0", "ran c[] at 0"].map(String::from));
}

#[test]
fn a_setting_and_a_timeout_at_one_time_apply_in_that_order() {
    let settings = Settings {
        timeout: Some(150 * MS),
        panel: vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 150 * MS, by: SetBy::Set }],
        ..Settings::default()
    };
    let ran = run_with(STOPPED, vec![], settings, &Arc::default());
    // cli.md 6.2: at 150 ms the setting applies first, then the timeout aborts, before any node of that time.
    assert_eq!(ran.end.status, Status::Aborted);
    assert!(ran.end.panel[0].applied);
    assert_eq!(ran.end.clock, 150 * MS);
}

#[test]
fn a_timeout_past_the_end_of_the_clock_is_a_fault() {
    let settings = Settings { timeout: Some(super::CLOCK_END + 1), ..Settings::default() };
    let ran = run_with(STOPPED, vec![], settings, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Clock);
}

#[test]
fn a_run_deep_in_calls_and_loops_ends_without_a_recursion_of_its_own() {
    let source = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    done = true\n    y = loop carry a = x {\n        b = loop carry c = a {\n            d = f(c)\n            next c = d\n            until done\n        }\n        next a = b\n        until done\n    }\n}\n";
    let settings = Settings { max_call_depth: 4096, ..Settings::default() };
    // 4,096 calls, each in two loops: positions 5 steps deeper at each call, 20,480 in all, freed without recursing on the
    // stack of a test thread.
    let ran = run_with(source, vec![Value::F64(1.0)], settings, &Arc::default());
    assert_eq!(ran.fault(), FaultCode::Depth);
}

// Real time ----------------------------------------------------------------------------------------------------------------

/// Real time on a clock of the test, so that what is asserted does not depend on the speed of the machine: a wait jumps to
/// the time it waits for, or to the next thing the test makes happen; only a wait for the pool with nothing else to come
/// waits for real, after opening the gate of the work.
#[derive(Default)]
struct Virtual {
    now: u64,
    abort_at: Option<u64>,
    grace_over_at: Option<u64>,
    /// `run.set_element`, by the time it is given, in order.
    live: Vec<(u64, Live)>,
    applied: Vec<(u64, Option<i64>)>,
    refused: Vec<(u64, FaultCode)>,
    gate: Option<Arc<Gate>>,
    /// How late each wait wakes, as the tick of a system makes it.
    late: u64,
}

impl Control for Virtual {
    fn real_ns(&mut self) -> u64 {
        self.now
    }

    fn abort(&mut self) -> Option<AbortBy> {
        let due = self.abort_at.is_some_and(|at| self.now >= at);
        due.then(|| {
            self.abort_at = None;
            AbortBy::Interrupt
        })
    }

    fn grace_over(&mut self) -> bool {
        self.grace_over_at.is_some_and(|at| self.now >= at)
    }

    fn wait(&mut self, wake: &Wake, seen: u64, until: Option<u64>) {
        if wake.seen() != seen || until.is_some_and(|until| until <= self.now) {
            return;
        }
        let next =
            [until, self.abort_at, self.grace_over_at, self.live.first().map(|(at, _)| *at)].into_iter().flatten().filter(|at| *at > self.now).min();
        match next {
            Some(at) => self.now = at + self.late,
            None => {
                if let Some(gate) = self.gate.take() {
                    gate.open();
                }
                wake.wait(seen, Some(Duration::from_secs(30)));
            }
        }
    }

    fn live(&mut self) -> Vec<Live> {
        let due = self.live.iter().take_while(|(at, _)| *at <= self.now).count();
        self.live.drain(..due).map(|(_, live)| live).collect()
    }

    fn applied(&mut self, tag: u64, at: Option<i64>) {
        self.applied.push((tag, at));
    }

    fn close_live(&mut self) -> Vec<Live> {
        self.live.drain(..).map(|(_, live)| live).collect()
    }

    fn refused(&mut self, tag: u64, fault: &crate::fault::Fault) {
        self.refused.push((tag, fault.code));
    }
}

/// The settings of a run in real time (cli.md 6.2): no limit of iterations, nodes or real time unless one is given.
fn real_time(epoch: i64) -> Settings {
    Settings {
        max_iterations: None,
        max_nodes: None,
        max_real_time: None,
        real_time: Some(RealTime { pool: Pool::default(), wake: Wake::default(), epoch }),
        ..Settings::default()
    }
}

fn run_real(source: &str, settings: Settings, seen: &Arc<Mutex<Seen>>, control: &mut Virtual) -> Ran {
    run_controlled(&[("f.lcf", source)], vec![], settings, seen, control)
}

#[test]
fn in_real_time_the_waits_of_two_branches_overlap_on_the_real_clock() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    a = time.wait(100 ms)\n    b = time.wait(50 ms)\n    err = errors.merge(a, b)\n}\n";
    let ran = run_real(source, real_time(0), &Arc::default(), &mut Virtual::default());
    assert_eq!(ran.end.status, Status::Ok);
    // As in deterministic mode (spec 8), on the real clock: both waits start at 0, the clock ends at 100 ms, not 150 ms.
    assert_eq!(ran.events, ["ran b[] at 50", "ran a[] at 100", "ran err[] at 100"]);
    assert_eq!(ran.end.clock, 100 * MS);
}

#[test]
fn in_real_time_time_now_counts_from_the_start_of_the_run() {
    let source = "labcraft 1\n\nuse time\n\nfn f() -> (t: timestamp, err: error) {\n    err = time.wait(20 ms)\n    t, _ = time.now(after: err)\n}\n";
    // 2026-11-11T00:00:00Z, in nanoseconds since 1970: 20,768 days of 86,400 s (Python's `datetime`, by subtraction).
    let epoch = 20_768 * 86_400 * 1_000 * MS;
    let ran = run_real(source, real_time(epoch), &Arc::default(), &mut Virtual::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert!(matches!(ran.end.outputs[0], Value::Timestamp(ns) if ns == epoch + 20 * MS), "{:?}", ran.end.outputs[0]);
    assert_eq!(ran.outputs()[0], "2026-11-11T00:00:00.020000000Z");
}

/// Spec 7.2 and A.2: with an error on `err`, both still read the clock and pass that error on, where `time.wait` is skipped.
#[test]
fn the_clock_is_read_after_an_error_too() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn f() -> (t0: timestamp, t1: timestamp, d: duration, err: error) {\n    e1 = time.wait(20 ms)\n    t0, e2 = time.now(err: e1)\n    w = time.wait(30 ms, err: e2)\n    e3 = errors.make(io.timeout, message: \"late\", after: w)\n    t1, e4 = time.now(err: e3)\n    d, e5 = time.elapsed(t0, err: e4)\n    err = time.wait(40 ms, err: e5)\n}\n";
    let ran = ran(source, vec![]);
    // By hand: 20 ms at `t0`, 20 + 30 = 50 ms at `t1`, 30 ms between; the last wait is skipped, so the clock ends at 50 ms.
    let outputs = &ran.end.outputs;
    assert!(matches!(outputs[0], Value::Timestamp(ns) if ns == 20 * MS), "{:?}", outputs[0]);
    assert!(matches!(outputs[1], Value::Timestamp(ns) if ns == 50 * MS), "{:?}", outputs[1]);
    assert!(matches!(outputs[2], Value::Duration(ns) if ns == 30 * MS), "{:?}", outputs[2]);
    assert_eq!(outputs[3].as_error().map(|error| (&*error.category, &*error.message)), Some(("io.timeout", "late")));
    assert_eq!(ran.end.clock, 50 * MS);
}

const BLOCKED: &str = "labcraft 1\n\nuse bench\nuse errors\nuse time\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    b, eb = bench.block(h, err: e1)\n    w = time.wait(100 ms)\n    c = bench.close(b, err: eb)\n    err = errors.merge(c, w)\n}\n";

#[test]
fn work_that_blocks_runs_on_the_pool_while_the_other_branches_go_on() {
    let gate = Arc::new(Gate::default());
    let seen = Arc::new(Mutex::new(Seen { gate: Some(Arc::clone(&gate)), ..Seen::default() }));
    let mut control = Virtual { gate: Some(gate), ..Virtual::default() };
    let ran = run_real(BLOCKED, real_time(0), &seen, &mut control);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // `b` blocks from 0 ms; `w` ends at 100 ms meanwhile (D-12); then the gate opens, the work returns, `b` and what follows
    // end at 100 ms.
    assert_eq!(ran.events, ["ran h[] at 0", "ran w[] at 100", "ran b[] at 100", "ran c[] at 100", "ran err[] at 100"]);
    assert_eq!(seen.lock().unwrap().resumed, [42]);
    assert!(!ran.end.resources[0].info.as_ref().unwrap().open);
}

#[test]
fn in_deterministic_mode_work_that_blocks_runs_at_once_on_the_thread_of_the_run() {
    let seen = Arc::default();
    let ran = run_with(BLOCKED, vec![], Settings::default(), &seen);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // In the global order: `h`, then `b`, whose work takes no simulated time, then `w` starts, `c` runs at 0, `w` ends at 100.
    assert_eq!(ran.events, ["ran h[] at 0", "ran b[] at 0", "ran c[] at 0", "ran w[] at 100", "ran err[] at 100"]);
    assert_eq!(seen.lock().unwrap().resumed, [42]);
}

const BLOCKS: &str = "labcraft 1\n\nuse bench\n\nfn f() -> (err: error) {\n    h, e1 = bench.open()\n    b, eb = bench.block(h, err: e1)\n    err = bench.close(b, err: eb)\n}\n";

#[test]
fn an_abort_abandons_work_still_on_the_pool_when_the_grace_period_ends() {
    let gate = Arc::new(Gate::default());
    let seen = Arc::new(Mutex::new(Seen { gate: Some(Arc::clone(&gate)), ..Seen::default() }));
    let mut control = Virtual { abort_at: Some(10_000_000), ..Virtual::default() };
    let ran = run_real(BLOCKS, real_time(0), &seen, &mut control);
    gate.open();
    assert_eq!(ran.end.status, Status::Aborted);
    // Spec 8.2: Ctrl-C at 10 ms; the work never returns, so the call is abandoned when the 5 s of grace end, at 5,010 ms, and
    // its handle leaked, not released.
    assert_eq!(ran.end.abort.as_ref().unwrap().at, 10 * MS);
    assert_eq!(ran.end.clock, 5010 * MS);
    let seen = seen.lock().unwrap();
    assert_eq!((seen.cancelled.len(), seen.released.len()), (1, 0));
    assert!(ran.end.resources[0].leaked);
}

#[test]
fn a_second_interrupt_abandons_work_on_the_pool_at_once() {
    let gate = Arc::new(Gate::default());
    let seen = Arc::new(Mutex::new(Seen { gate: Some(Arc::clone(&gate)), ..Seen::default() }));
    let mut control = Virtual { abort_at: Some(10_000_000), grace_over_at: Some(1_010_000_000), ..Virtual::default() };
    let ran = run_real(BLOCKS, real_time(0), &seen, &mut control);
    gate.open();
    assert_eq!(ran.end.status, Status::Aborted);
    // cli.md 6.5: the second Ctrl-C, at 1,010 ms, ends the grace period there, not at 5,010 ms.
    assert_eq!(ran.end.clock, 1010 * MS);
    assert!(ran.end.resources[0].leaked);
}

#[test]
fn work_that_panics_is_a_fault_at_its_node_in_both_modes() {
    for real in [true, false] {
        let seen = Arc::new(Mutex::new(Seen { panics: true, ..Seen::default() }));
        let settings = if real { real_time(0) } else { Settings::default() };
        let ran = run_controlled(&[("f.lcf", BLOCKS)], vec![], settings, &seen, &mut Virtual::default());
        // 10.4: a panic on a thread of the pool is caught there, and ends the run with `LC8004`; the runtime releases `h`.
        assert_eq!(ran.fault(), FaultCode::Bug, "real time: {real}");
        assert_eq!(ran.end.fault.as_ref().unwrap().node.map(|node| ran.names.resolve(node).to_owned()).as_deref(), Some("b"));
        assert_eq!(seen.lock().unwrap().released, [1], "real time: {real}");
    }
}

#[test]
fn a_setting_of_run_set_element_is_seen_by_the_reads_that_start_after_it() {
    let live = Live { tag: 7, element: ElementId(0), value: Value::Bool(true) };
    let mut control = Virtual { live: vec![(250_000_000, live)], ..Virtual::default() };
    let ran = run_real(STOPPED, real_time(0), &Arc::default(), &mut control);
    assert_eq!(ran.end.status, Status::Ok);
    // Given at 250 ms, between the reads of 200 and 300 ms: the read at 300 ms sees it, so three iterations.
    assert_eq!(ran.outputs()[0], "3.0");
    assert_eq!(ran.end.clock, 300 * MS);
    let applied = &ran.end.panel[0];
    assert!(applied.applied && applied.setting.by == SetBy::RunSetElement && applied.setting.at == 250 * MS);
    assert_eq!(control.applied, [(7, Some(250 * MS))]);
}

#[test]
fn a_setting_of_run_set_element_given_as_the_run_ends_never_applies() {
    let mut settings = real_time(0);
    settings.panel = vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 0, by: SetBy::Set }];
    let live = Live { tag: 9, element: ElementId(0), value: Value::Bool(false) };
    let mut control = Virtual { live: vec![(5000 * 1_000_000, live)], ..Virtual::default() };
    let ran = run_real(STOPPED, settings, &Arc::default(), &mut control);
    // The `set` at 0 ms stops the loop at its first read, 100 ms; the setting due at 5 s is never taken.
    assert_eq!(ran.end.clock, 100 * MS);
    assert_eq!(
        ran.end.panel.iter().map(|applied| (applied.setting.by, applied.applied)).collect::<Vec<_>>(),
        [(SetBy::Set, true), (SetBy::RunSetElement, false)]
    );
    assert_eq!(control.applied, [(9, None)]);
}

#[test]
fn in_real_time_a_timeout_counts_real_time() {
    let mut settings = real_time(0);
    settings.timeout = Some(150 * MS);
    let ran = run_real(STOPPED, settings, &Arc::default(), &mut Virtual::default());
    assert_eq!(ran.end.status, Status::Aborted);
    // cli.md 6.2: the loop waits until 200 ms; the timeout at 150 ms aborts it there, and no native call is in progress.
    let abort = ran.end.abort.as_ref().unwrap();
    assert_eq!((abort.by, abort.at, ran.end.clock), (AbortBy::Timeout, 150 * MS, 150 * MS));
}

/// `STOPPED`, with a `text_box` that nothing reads, `ElementId(1)`.
const STOPPED_WITH_A_NOTE: &str = "labcraft 1

use core
use time
use ui

fn f() -> (n: f64, err: error) {
    n, err = loop carry n = 0.0, carry e = none {
        e1 = time.wait(100 ms, err: e)
        stop = ui.get(stop_switch, after: e1)
        next n = core.add(n, 1.0)
        next e = e1
        until stop
    }
}

panel {
    control stop_switch: switch
    control note: text_box
}
";

#[test]
fn a_setting_of_run_set_element_that_does_not_fit_is_refused_and_the_run_goes_on() {
    let mut settings = real_time(0);
    settings.max_memory = 1 << 20;
    // Two settings in one pass, at 50 ms: a text of 2 MiB, past the 1 MiB of the run, then the switch.
    let big = Live { tag: 1, element: ElementId(1), value: Value::string("x".repeat(2 << 20)) };
    let stop = Live { tag: 2, element: ElementId(0), value: Value::Bool(true) };
    let mut control = Virtual { live: vec![(50 * 1_000_000, big), (50 * 1_000_000, stop)], ..Virtual::default() };
    let ran = run_real(STOPPED_WITH_A_NOTE, settings, &Arc::default(), &mut control);
    // Decision of the owner, 2026-11-11: the first is refused, `LC8005`, and the run goes on; the second applies, and the
    // read at 100 ms stops the loop.
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.outputs()[0], "1.0");
    assert_eq!(control.refused, [(1, FaultCode::Memory)]);
    assert_eq!(control.applied, [(2, Some(50 * MS))]);
    assert_eq!(ran.end.panel.len(), 1);
    assert_eq!(ran.end.held, 0, "what the panel kept is given back when the run ends");
}

#[test]
fn the_values_a_panel_keeps_count_in_the_memory_of_the_run() {
    let mut settings = real_time(0);
    settings.max_memory = 1 << 20;
    // Three texts of 400,000 bytes, at 10, 20 and 30 ms: `panel` keeps each, so the third would hold 1.2 MB, past 1 MiB,
    // although the element holds only the last.
    let note = |tag: u64, letter: &str| Live { tag, element: ElementId(1), value: Value::string(letter.repeat(400_000)) };
    let stop = Live { tag: 4, element: ElementId(0), value: Value::Bool(true) };
    let live = vec![(10 * 1_000_000, note(1, "a")), (20 * 1_000_000, note(2, "b")), (30 * 1_000_000, note(3, "c")), (40 * 1_000_000, stop)];
    let mut control = Virtual { live, ..Virtual::default() };
    let ran = run_real(STOPPED_WITH_A_NOTE, settings, &Arc::default(), &mut control);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(control.refused, [(3, FaultCode::Memory)]);
    assert_eq!(control.applied, [(1, Some(10 * MS)), (2, Some(20 * MS)), (4, Some(40 * MS))]);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn in_real_time_a_setting_of_set_is_dated_when_it_applies() {
    let mut settings = real_time(0);
    settings.panel = vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 150 * MS, by: SetBy::Set }];
    // Each wait wakes 5 ms late: the reads come at 105 and 210 ms, and the setting due at 150 ms applies at 155 ms, the
    // time `panel` gives (decision of the owner, 2026-11-11), not the time it was given for.
    let mut control = Virtual { late: 5 * 1_000_000, ..Virtual::default() };
    let ran = run_real(STOPPED, settings, &Arc::default(), &mut control);
    assert_eq!(ran.end.status, Status::Ok);
    assert_eq!(ran.outputs()[0], "2.0");
    assert!(ran.end.panel[0].applied);
    assert_eq!(ran.end.panel[0].setting.at, 155 * MS);
}

// Real I/O (io.md 3, 4, 7): what a library learns of its run, and the table of what a real name reaches -------------------

/// `bench.connect` of a real name, its error the output of the function.
const CONNECT: &str =
    "labcraft 1\n\nuse bench\n\nfn f() -> (err: error) {\n    h, e = bench.connect(\"tcp:10.0.0.5:5025\")\n    err = bench.close(h, err: e)\n}\n";

/// The category of the error the function gave, `none` when there is none.
fn category(ran: &Ran) -> String {
    match &ran.end.outputs[0] {
        Value::Error(Some(error)) => error.category.to_string(),
        other => format!("{other:?}"),
    }
}

fn code(ran: &Ran) -> i64 {
    match &ran.end.outputs[0] {
        Value::Error(Some(error)) => error.code,
        _ => 0,
    }
}

fn connect_in(settings: Settings, context: Context, seen: &Arc<Mutex<Seen>>) -> Ran {
    run_in(&[("f.lcf", CONNECT)], vec![], settings, seen, &mut Virtual::default(), context)
}

fn agent(allowed: Allowed) -> Context {
    Context {
        started_by: StartedBy::Agent { client: "client".to_owned(), rights: Rights::of_run(allowed, "r1", "client", None) },
        ..Context::default()
    }
}

#[test]
fn without_a_simulation_file_a_real_name_needs_real_time_at_once() {
    let seen = Arc::default();
    let ran = connect_in(Settings::default(), Context::default(), &seen);
    // io.md 3, deterministic mode without `--sim`: `io.needs_real_time` at the open, code 0 (io.md 7), with the clock still at
    // 0, and nothing reached.
    assert_eq!(ran.end.status, Status::Error);
    assert_eq!((category(&ran).as_str(), code(&ran)), ("io.needs_real_time", 0));
    assert_eq!(ran.end.clock, 0);
    let Value::Error(Some(error)) = &ran.end.outputs[0] else { panic!("{:?}", ran.end.outputs) };
    assert!(error.message.contains("--real-time"), "{}", error.message);
    let seen = seen.lock().unwrap();
    assert!(seen.reached.is_empty());
    assert_eq!(seen.started, [(false, Mode::Deterministic)]);
}

#[test]
fn in_real_time_a_run_of_the_human_reaches_the_hardware() {
    let seen = Arc::default();
    let ran = connect_in(real_time(0), Context::default(), &seen);
    // io.md 3, real time without `--sim`; io.md 4, the human has every right. The library learns that no file was given.
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.outputs);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.reached, ["tcp:10.0.0.5:5025"]);
    assert_eq!(seen.started, [(false, Mode::RealTime)]);
}

#[test]
fn with_a_simulation_file_a_real_name_it_does_not_describe_is_not_found() {
    for settings in [Settings::default(), real_time(0)] {
        let seen = Arc::default();
        let context = Context { simulation_file: true, ..Context::default() };
        let ran = connect_in(settings, context, &seen);
        // io.md 3: with `--sim`, the file is the whole bench, in both modes: the category of the library, never the hardware.
        assert_eq!(category(&ran), "bench.not_found");
        let seen = seen.lock().unwrap();
        assert!(seen.reached.is_empty());
        assert!(seen.started[0].0, "the library is told a file was given");
    }
}

#[test]
fn an_agent_without_the_right_gets_not_allowed() {
    let seen = Arc::default();
    let ran = connect_in(real_time(0), agent(Allowed { server: true, ..Allowed::default() }), &seen);
    // io.md 4: a run of an agent on `labcraft-cli mcp` with no `--allow-hardware`: `io.not_allowed`, code 0, on a wire, and
    // its message says how the endpoint is allowed.
    assert_eq!(ran.end.status, Status::Error);
    assert_eq!((category(&ran).as_str(), code(&ran)), ("io.not_allowed", 0));
    let Value::Error(Some(error)) = &ran.end.outputs[0] else { panic!("{:?}", ran.end.outputs) };
    assert!(error.message.contains("--allow-hardware tcp:10.0.0.5:5025"), "{}", error.message);
    assert!(seen.lock().unwrap().reached.is_empty());
    // Allowed by name, it reaches it.
    let seen = Arc::default();
    let allowed = Allowed { endpoints: ["tcp:10.0.0.5:5025".to_owned()].into(), server: true, ..Allowed::default() };
    let ran = connect_in(real_time(0), agent(allowed), &seen);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.outputs);
    assert_eq!(seen.lock().unwrap().reached, ["tcp:10.0.0.5:5025"]);
}

/// The question of the window, answered at once with `yes`, and how many times it was asked.
struct Answers {
    yes: bool,
    asked: Mutex<Vec<String>>,
}

impl Consent for Answers {
    fn ask(&self, question: &Question<'_>) -> bool {
        let Reach::Endpoint { endpoint, .. } = question.reach else { return false };
        self.asked.lock().unwrap().push(endpoint.clone());
        self.yes
    }
}

/// Two branches open one endpoint, then another.
const TWICE: &str = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    a, ea = bench.connect(\"tcp:10.0.0.5:5025\")\n    b, eb = bench.connect(\"tcp:10.0.0.5:5025\")\n    c, ec = bench.connect(\"tcp:10.0.0.6:502\", err: ea)\n    err = errors.merge(ea, eb, ec)\n}\n";

#[test]
fn the_host_is_asked_at_each_open_and_a_refusal_holds_for_the_run() {
    for yes in [true, false] {
        let seen = Arc::default();
        let consent = Arc::new(Answers { yes, asked: Mutex::default() });
        let context = agent(Allowed { consent: Some(Arc::clone(&consent) as Arc<dyn Consent>), ..Allowed::default() });
        let ran = run_in(&[("f.lcf", TWICE)], vec![], real_time(0), &seen, &mut Virtual::default(), context);
        // io.md 4: the right is judged once per endpoint and per run: `a` and `b` share one question; `c`, after `a`, asks its
        // own, or skips on the error of a refused `a` (spec 7.2).
        let asked = consent.asked.lock().unwrap().clone();
        // Allowed, each open asks the host again (review of #239), unless it waited for the answer to another: `a` and `b`
        // ask once or twice, `c` once. Refused, the refusal holds for the run.
        if yes {
            let first = asked.iter().filter(|endpoint| *endpoint == "tcp:10.0.0.5:5025").count();
            assert!((1..=2).contains(&first), "{asked:?}");
            assert_eq!(asked.iter().filter(|endpoint| *endpoint == "tcp:10.0.0.6:502").count(), 1, "{asked:?}");
        } else {
            assert_eq!(asked, ["tcp:10.0.0.5:5025"]);
        }
        let reached = seen.lock().unwrap().reached.len();
        if yes {
            assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.outputs);
            assert_eq!(reached, 3);
        } else {
            // Refused, each open fails with `io.not_allowed`, whose message names the window; `c` skips on the error of `a`.
            assert_eq!(category(&ran), "io.not_allowed");
            assert_eq!(reached, 0);
        }
    }
}

#[test]
fn in_deterministic_mode_an_agent_is_asked_nothing_for_a_real_name() {
    let seen = Arc::default();
    let consent = Arc::new(Answers { yes: true, asked: Mutex::default() });
    let context = agent(Allowed { consent: Some(Arc::clone(&consent) as Arc<dyn Consent>), ..Allowed::default() });
    let ran = connect_in(Settings::default(), context, &seen);
    // io.md 3, the order of the checks: `io.needs_real_time` before any right, so no question whose answer could not be used.
    assert_eq!(category(&ran), "io.needs_real_time");
    assert!(consent.asked.lock().unwrap().is_empty());
}

/// The question of the window, answered yes after `waits` of real time, as a user who takes time to answer.
struct Slow {
    waits: Duration,
    asked: Mutex<Vec<String>>,
}

impl Consent for Slow {
    fn ask(&self, question: &Question<'_>) -> bool {
        std::thread::sleep(self.waits);
        let Reach::Path(path) = question.reach else { return false };
        self.asked.lock().unwrap().push(path.display().to_string());
        true
    }
}

/// io.md 4: while a question waits in deterministic mode, no node runs and the clock of the run does not move, so that the
/// result does not depend on when the human answers. By hand from the program: `a` waits 1 s of the run clock and ends at
/// 1000 ms; `t` reaches the path once the question is answered, which took real time, not run time, so it ends at 1000 ms
/// too; `err` waits 1 s more, to 2000 ms. The issue's 10 s of real time are 300 ms here, which prove the same: real time
/// spent on the question is no time of the run.
#[test]
fn in_deterministic_mode_a_question_that_waits_stops_the_clock_of_the_run() {
    let source = "labcraft 1\n\nuse bench\nuse time\n\nfn f() -> (err: error) {\n    a = time.wait(1 s)\n    t = bench.touch(\"/outside/log.csv\", err: a)\n    err = time.wait(1 s, err: t)\n}\n";
    let seen = Arc::default();
    let consent = Arc::new(Slow { waits: Duration::from_millis(300), asked: Mutex::default() });
    let context = agent(Allowed { consent: Some(Arc::clone(&consent) as Arc<dyn Consent>), ..Allowed::default() });
    let ran = run_in(&[("f.lcf", source)], vec![], Settings::default(), &seen, &mut Still, context);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.outputs);
    assert_eq!(ran.events, ["ran a[] at 1000", "ran t[] at 1000", "ran err[] at 2000"]);
    assert_eq!(ran.end.clock, 2000 * MS);
    assert_eq!(*consent.asked.lock().unwrap(), ["/outside/log.csv"]);
    assert_eq!(seen.lock().unwrap().reached, ["/outside/log.csv"]);
}

/// A real clock that the test moves, as the host's would.
struct Ticking(Arc<std::sync::atomic::AtomicU64>);

impl Control for Ticking {
    fn real_ns(&mut self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// The question of the window, answered yes once `waits` of real time passed on the clock of the run.
struct Advancing {
    clock: Arc<std::sync::atomic::AtomicU64>,
    waits: u64,
}

impl Consent for Advancing {
    fn ask(&self, _: &Question<'_>) -> bool {
        self.clock.fetch_add(self.waits, std::sync::atomic::Ordering::SeqCst);
        true
    }
}

/// io.md 4 (decision of the owner, 2026-11-28): the real time a question waits for its answer is no time of the run, so
/// `--max-real-time` does not count it. By hand: the run allows 10 s of real time; the question waits 20 s of it; the rest
/// of the run takes none, so the run ends `ok`, where counting the wait would give the fault `LC8006` (cli.md 6.4).
#[test]
fn the_wait_for_an_answer_does_not_count_toward_max_real_time() {
    let source = "labcraft 1

use bench
use time

fn f() -> (err: error) {
    a = time.wait(1 s)
    t = bench.touch(\"/outside/log.csv\", err: a)
    err = time.wait(1 s, err: t)
}
";
    let clock = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let consent = Arc::new(Advancing { clock: Arc::clone(&clock), waits: 20_000 * MS as u64 });
    let context = agent(Allowed { consent: Some(consent as Arc<dyn Consent>), ..Allowed::default() });
    let settings = Settings { max_real_time: Some(10_000 * MS as u64), ..Settings::default() };
    let ran = run_in(&[("f.lcf", source)], vec![], settings, &Arc::default(), &mut Ticking(clock), context);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.events, ["ran a[] at 1000", "ran t[] at 1000", "ran err[] at 2000"]);
}

#[test]
fn calls_on_one_key_never_overlap_and_a_call_on_another_runs_meanwhile() {
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h1, e1 = bench.open()\n    h2, e2 = bench.open()\n    a, ea = bench.block(h1, err: e1)\n    b, eb = bench.block(h1, err: e1)\n    s, es = bench.slow(h2, err: e2)\n    err = errors.merge(ea, eb, es)\n}\n";
    let gate = Arc::new(Gate::default());
    let seen = Arc::new(Mutex::new(Seen { gate: Some(Arc::clone(&gate)), ..Seen::default() }));
    let mut control = Virtual { gate: Some(gate), ..Virtual::default() };
    let ran = run_real(source, real_time(0), &seen, &mut control);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    // io.md 7: `a` holds the key of `h1` while its work waits, so `b` waits for it; `s`, on `h2`, takes its 1 s meanwhile.
    // The gate opens once nothing else is to come, at 1 s: `a` ends, then `b` runs its work alone.
    assert_eq!(ran.events, ["ran h1[] at 0", "ran h2[] at 0", "ran s[] at 1000", "ran a[] at 1000", "ran b[] at 1000", "ran err[] at 1000"]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.most, 1, "the work of `a` and of `b` never went at once");
    assert_eq!(seen.resumed, [42, 42]);
}

#[test]
fn after_an_abort_during_work_that_blocks_each_open_resource_is_released_once_or_leaked() {
    let source = "labcraft 1\n\nuse bench\nuse errors\n\nfn f() -> (err: error) {\n    h1, e1 = bench.open()\n    h2, e2 = bench.open()\n    a, ea = bench.block(h1, err: e1)\n    m = errors.merge(ea, e2)\n    err = bench.close(h2, err: m)\n}\n";
    let gate = Arc::new(Gate::default());
    let seen = Arc::new(Mutex::new(Seen { gate: Some(Arc::clone(&gate)), ..Seen::default() }));
    let mut control = Virtual { abort_at: Some(10_000_000), ..Virtual::default() };
    let ran = run_real(source, real_time(0), &seen, &mut control);
    gate.open();
    assert_eq!(ran.end.status, Status::Aborted);
    // Spec 8.2: the work of `a` never returns within the 5 s of grace, so `h1`, which it holds, is leaked, never released;
    // `h2`, open and held by no call, is released by its library, once.
    let seen = seen.lock().unwrap();
    assert_eq!(seen.released, [2]);
    assert_eq!(seen.cancelled.len(), 1);
    let flags: Vec<(bool, bool)> = ran.end.resources.iter().map(|resource| (resource.released, resource.leaked)).collect();
    assert_eq!(flags, [(false, true), (true, false)]);
}

// The modes of a button (spec 10) ------------------------------------------------------------------------------------------

/// Five reads of a `button`, at 0, 100, 200, 300 and 400 ms, its `mode:` as written; the outputs are what each read saw.
fn button_reads(mode: &str) -> String {
    format!(
        "labcraft 1\n\nuse time\nuse ui\n\nfn f() -> (a: bool, b: bool, c: bool, d: bool, e: bool) {{\n    a = ui.get(go)\n    w1 = time.wait(100 ms, after: a)\n    b = ui.get(go, after: w1)\n    w2 = time.wait(100 ms, err: w1)\n    c = ui.get(go, after: w2)\n    w3 = time.wait(100 ms, err: w2)\n    d = ui.get(go, after: w3)\n    w4 = time.wait(100 ms, err: w3)\n    e = ui.get(go, after: w4)\n}}\n\npanel {{\n    control go: button{mode}\n}}\n"
    )
}

/// What the five reads saw when the button is written at these times (ms), as `PanelSetting`s of `--set`. No time is that of a read.
fn button_seen(mode: &str, written: &[(i64, bool)]) -> Vec<String> {
    let panel =
        written.iter().map(|(at, value)| PanelSetting { element: ElementId(0), value: Value::Bool(*value), at: at * MS, by: SetBy::Set }).collect();
    let ran = run_with(&button_reads(mode), vec![], Settings { panel, ..Settings::default() }, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert!(ran.end.panel.iter().all(|applied| applied.applied), "every setting is before the last read");
    ran.outputs()
}

#[test]
fn a_latched_button_is_read_true_once() {
    // A press at 50 ms is true for the read of 100 ms, and false for the next ones (the behaviour of M0).
    for mode in ["", "(mode: latched)"] {
        assert_eq!(button_seen(mode, &[(50, true)]), ["false", "true", "false", "false", "false"], "{mode}");
        // Pressed twice before a read, it is still one press.
        assert_eq!(button_seen(mode, &[(50, true), (60, true)]), ["false", "true", "false", "false", "false"], "{mode}");
        // Pressed again after a read: one more read.
        assert_eq!(button_seen(mode, &[(50, true), (150, true)]), ["false", "true", "true", "false", "false"], "{mode}");
        // A `false` written is a value like another, as in M0: it replaces a press that nothing has read.
        assert_eq!(button_seen(mode, &[(50, true), (80, false)]), ["false"; 5], "{mode}");
        assert_eq!(button_seen(mode, &[]), ["false"; 5], "{mode}: never pressed");
    }
}

#[test]
fn a_held_button_is_read_as_it_is() {
    // Down from 50 to 250 ms: the reads of 100 and 200 ms see it, none resets it, and the read of 300 ms sees it released.
    assert_eq!(button_seen("(mode: held)", &[(50, true), (250, false)]), ["false", "true", "true", "false", "false"]);
    // Never released: true for every read after the press.
    assert_eq!(button_seen("(mode: held)", &[(150, true)]), ["false", "false", "true", "true", "true"]);
    // A press shorter than the time between two reads is not seen, as of a hand too quick for a poll.
    assert_eq!(button_seen("(mode: held)", &[(110, true), (120, false)]), ["false"; 5]);
    assert_eq!(button_seen("(mode: held)", &[]), ["false"; 5]);
}

#[test]
fn a_released_button_counts_a_press_when_it_is_released() {
    // Down from 50 to 250 ms reads `false` while it is down; its release at 250 ms makes the read of 300 ms `true`, once.
    assert_eq!(button_seen("(mode: released)", &[(50, true), (250, false)]), ["false", "false", "false", "true", "false"]);
    // Never released: it never counts.
    assert_eq!(button_seen("(mode: released)", &[(50, true)]), ["false"; 5]);
    // Pressed and released between two reads: the next read is `true`, and the one after `false`.
    assert_eq!(button_seen("(mode: released)", &[(110, true), (120, false)]), ["false", "false", "true", "false", "false"]);
    // A release that was no press changes nothing.
    assert_eq!(button_seen("(mode: released)", &[(50, false)]), ["false"; 5]);
    assert_eq!(button_seen("(mode: released)", &[(50, false), (150, true), (160, false)]), ["false", "false", "true", "false", "false"]);
}

#[test]
fn a_press_of_a_released_button_that_no_read_took_stays() {
    // Pressed and released at 50 and 60 ms (`true` until read), pressed again at 70 ms: the read of 100 ms takes the first press,
    // the second is held down, so the read of 200 ms sees `false`, and its release at 250 ms is seen at 300 ms.
    let seen = button_seen("(mode: released)", &[(50, true), (60, false), (70, true), (250, false)]);
    assert_eq!(seen, ["false", "true", "false", "true", "false"]);
    // Pressed again before the read, and not released: the first press still counts.
    assert_eq!(button_seen("(mode: released)", &[(50, true), (60, false), (70, true)]), ["false", "true", "false", "false", "false"]);
    // Two presses released before one read are one `true`: the press is a state of the element, not a count.
    assert_eq!(button_seen("(mode: released)", &[(50, true), (60, false), (70, true), (80, false)]), ["false", "true", "false", "false", "false"]);
}

#[test]
fn a_run_set_element_presses_and_releases_as_a_setting() {
    let down = Live { tag: 1, element: ElementId(0), value: Value::Bool(true) };
    let up = Live { tag: 2, element: ElementId(0), value: Value::Bool(false) };
    let mut control = Virtual { live: vec![(150 * MS as u64, down), (250 * MS as u64, up)], ..Virtual::default() };
    let ran = run_real(&button_reads("(mode: released)"), real_time(0), &Arc::default(), &mut control);
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.outputs(), ["false", "false", "false", "true", "false"]);
    assert_eq!(ran.end.panel.iter().map(|applied| (applied.setting.by, applied.applied)).collect::<Vec<_>>(), [(SetBy::RunSetElement, true); 2]);
    let mut control =
        Virtual { live: vec![(150 * MS as u64, Live { tag: 3, element: ElementId(0), value: Value::Bool(true) })], ..Virtual::default() };
    let ran = run_real(&button_reads("(mode: held)"), real_time(0), &Arc::default(), &mut control);
    assert_eq!(ran.outputs(), ["false", "false", "true", "true", "true"], "held: it stays down");
}

/// A program that writes the button with `ui.set` and reads it at once: whoever writes presses with `true` and releases with `false`.
fn button_written(mode: &str) -> String {
    format!(
        "labcraft 1\n\nuse ui\n\nfn f() -> (a: bool, b: bool, c: bool) {{\n    t = true\n    s1 = ui.set(go, t)\n    a = ui.get(go, after: s1)\n    n = false\n    s2 = ui.set(go, n, after: a)\n    b = ui.get(go, after: s2)\n    c = ui.get(go, after: b)\n}}\n\npanel {{\n    control go: button{mode}\n}}\n"
    )
}

#[test]
fn a_button_written_by_the_program_follows_its_mode() {
    let seen = |mode: &str| {
        let ran = run_with(&button_written(mode), vec![], Settings::default(), &Arc::default());
        assert_eq!(ran.end.status, Status::Ok, "{mode}: {:?}", ran.end.fault);
        ran.outputs()
    };
    assert_eq!(seen("(mode: released)"), ["false", "true", "false"], "pressed by `true`, counted by `false`, taken once");
    assert_eq!(seen("(mode: held)"), ["true", "false", "false"], "down, then up");
    assert_eq!(seen(""), ["true", "false", "false"], "latched: read once, then the `false` written");
}

/// A `false` that the program writes on a `latched` button clears a press not read yet (spec 10), so a program can reset it.
#[test]
fn a_false_written_clears_a_latched_press_not_read_yet() {
    let program = "labcraft 1\n\nuse ui\n\nfn f() -> (a: bool) {\n    a = ui.get(go, after: s)\n    n = false\n    s = ui.set(go, n)\n}\n\npanel {\n    control go: button(default: true)\n}\n";
    let ran = run_with(program, vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(ran.outputs(), ["false"]);
}

/// `default: true` is the state of a button when the call starts (spec 10): held down for `held`, a press not read yet for
/// `latched` and `released`. Two reads, then a release written by the program, then a third read.
#[test]
fn a_default_true_is_the_state_of_the_button_at_the_start() {
    let program = |mode: &str| {
        format!(
            "labcraft 1\n\nuse ui\n\nfn f() -> (a: bool, b: bool, c: bool) {{\n    a = ui.get(go)\n    b = ui.get(go, after: a)\n    n = false\n    s = ui.set(go, n, after: b)\n    c = ui.get(go, after: s)\n}}\n\npanel {{\n    control go: button(default: true{mode})\n}}\n"
        )
    };
    let seen = |mode: &str| {
        let ran = run_with(&program(mode), vec![], Settings::default(), &Arc::default());
        assert_eq!(ran.end.status, Status::Ok, "{mode}: {:?}", ran.end.fault);
        ran.outputs()
    };
    assert_eq!(seen(""), ["true", "false", "false"], "latched: the press is read once");
    assert_eq!(seen(", mode: held"), ["true", "true", "false"], "held down until released");
    // Not held down at the start, so the release counts nothing.
    assert_eq!(seen(", mode: released"), ["true", "false", "false"], "released: the press is read once");
}

// Element parameters (spec 10.1): the element of the top is reached through any depth of calls.

const WAIT_FOR: &str = "labcraft 1\n\nuse core\nuse time\nuse ui\n\nfn wait_for(stop: element bool) -> (reads: i32) {\n    reads = loop carry n = 0 {\n        m = core.add(n, 1)\n        waited = time.wait(100 ms)\n        pressed = ui.get(stop, after: waited)\n        next n = m\n        until pressed\n    }\n}\n";
const MIDDLE: &str = "labcraft 1\n\nfn middle(halt: element bool) -> (reads: i32) {\n    reads = inner(stop: halt)\n}\n";
const INNER: &str = "labcraft 1\n\nuse core\nuse time\nuse ui\n\nfn inner(stop: element bool) -> (reads: i32) {\n    reads = loop carry n = 0 {\n        m = core.add(n, 1)\n        waited = time.wait(100 ms)\n        pressed = ui.get(stop, after: waited)\n        next n = m\n        until pressed\n    }\n}\n";
const TOP: &str = "labcraft 1\n\nfn top() -> (reads: i32) {\n    reads = middle(halt: press)\n}\n\npanel {\n    control press: button\n}\n";

/// The `set` events the run told: frame, element, time in ms and what set it.
#[derive(Default)]
struct Sets(Vec<SetSeen>);

type SetSeen = (u64, u32, i64, SetBy);

impl Observer for Sets {
    fn set(&mut self, at: i64, frame: u64, element: ElementId, _: &Value, by: SetBy, _: &dyn crate::json::Describe) {
        self.0.push((frame, element.0, at / MS, by));
    }
}

fn run_sets(files: &[(&str, &str)], settings: Settings) -> (RunEnd, Vec<SetSeen>, Interner) {
    run_sets_with(files, vec![], settings)
}

fn run_sets_with(files: &[(&str, &str)], inputs: Vec<Value>, settings: Settings) -> (RunEnd, Vec<SetSeen>, Interner) {
    let mut names = Interner::new();
    let checked = checked(files, &mut names);
    let start = checked.files.iter().position(|file| file.shown == files[0].0).unwrap();
    let program = lower_for_run(&checked, start, &mut names).unwrap();
    let mut sets = Sets::default();
    let run = Run { program: &program, names: &names, files: &checked.files, natives: &[], inputs, settings, context: Context::default() };
    let end = run_observed(run, &mut sets);
    (end, sets.0, names)
}

fn run_observed(run_it: Run<'_>, sets: &mut Sets) -> RunEnd {
    run(run_it, &mut Still, sets)
}

#[test]
fn a_press_passed_through_three_levels_is_seen_by_the_innermost_and_traced_at_the_top() {
    let settings = Settings {
        panel: vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 250 * MS, by: SetBy::Set }],
        ..Settings::default()
    };
    let (end, sets, _) = run_sets(&[("top.lcf", TOP), ("middle.lcf", MIDDLE), ("inner.lcf", INNER)], settings);
    assert_eq!(end.status, Status::Ok);
    // Reads at 100, 200 and 300 ms; the press at 250 ms is the third read's, as for a switch in the loop above.
    assert_eq!(end.clock, 300 * MS);
    assert!(matches!(end.outputs[0], Value::I32(3)), "{:?}", end.outputs);
    // Frame 0 is the top and element 0 its `press`: the trace names where the element lives, not the frame that reads it.
    assert_eq!(sets, [(0, 0, 250, SetBy::Set)]);
}

#[test]
fn a_function_with_an_element_parameter_run_directly_takes_a_set_on_its_own_element() {
    let settings = Settings {
        panel: vec![PanelSetting { element: ElementId(0), value: Value::Bool(true), at: 250 * MS, by: SetBy::Set }],
        ..Settings::default()
    };
    let (end, sets, _) = run_sets(&[("wait_for.lcf", WAIT_FOR)], settings);
    assert_eq!(end.status, Status::Ok);
    assert_eq!(end.clock, 300 * MS);
    assert!(matches!(end.outputs[0], Value::I32(3)), "{:?}", end.outputs);
    assert!(end.panel[0].applied);
    assert_eq!(sets, [(0, 0, 250, SetBy::Set)]);
}

#[test]
fn a_write_of_an_element_parameter_two_levels_down_is_traced_at_the_top() {
    let writer = "labcraft 1\n\nuse ui\n\nfn writer(lamp: element bool) -> (done: bool) {\n    done = ui.set(lamp, true)\n}\n";
    let relay = "labcraft 1\n\nfn relay(lamp: element bool) -> (done: bool) {\n    done = writer(lamp: lamp)\n}\n";
    let top = "labcraft 1\n\nuse ui\n\nfn top() -> (on: bool) {\n    done = relay(lamp: light)\n    on = ui.get(light, after: done)\n}\n\npanel {\n    indicator light: led\n}\n";
    let (end, sets, _) = run_sets(&[("top.lcf", top), ("relay.lcf", relay), ("writer.lcf", writer)], Settings::default());
    assert_eq!(end.status, Status::Ok);
    assert!(matches!(end.outputs[0], Value::Bool(true)), "{:?}", end.outputs);
    assert_eq!(sets, [(0, 0, 0, SetBy::Program)]);
}

/// A callee with an element of its own writes the second element of its caller: each write goes to its own element, by its place
/// (spec 10.1). The caller's elements are `first` (0) and `second` (1) in the order of its panel; the callee's own `mine` is its 0.
#[test]
fn an_element_passed_from_a_second_place_beside_an_element_of_the_callee() {
    let writer = "labcraft 1\n\nuse ui\n\nfn writer(lamp: element bool) -> (done: bool) {\n    own = ui.set(mine, true)\n    done = ui.set(lamp, true, after: own)\n}\n\npanel {\n    indicator mine: led\n}\n";
    let top = "labcraft 1\n\nuse ui\n\nfn top() -> (a: bool, b: bool) {\n    done = writer(lamp: second)\n    a = ui.get(first, after: done)\n    b = ui.get(second, after: done)\n}\n\npanel {\n    indicator first: led(default: false)\n    indicator second: led\n}\n";
    let (end, sets, _) = run_sets(&[("top.lcf", top), ("writer.lcf", writer)], Settings::default());
    assert_eq!(end.status, Status::Ok);
    assert!(matches!(end.outputs.as_slice(), [Value::Bool(false), Value::Bool(true)]), "{:?}", end.outputs);
    // The callee's own element in its frame (1), then the caller's second element in the frame of the run (0).
    assert_eq!(sets, [(1, 0, 0, SetBy::Program), (0, 1, 0, SetBy::Program)]);
}

// The store of the panel (architecture 13.3) ---------------------------------------------------------------------------------

/// A loop that sets a `numeric` and a `chart` of 3 points, `n` times, with no wait.
const SETS: &str = "labcraft 1\n\nuse ui\n\nfn f(n: i32) -> (k: i32) {\n    k = for i in 0..n {\n        shown = ui.set(count, i)\n        drawn = ui.set(trend, i)\n        last i\n    }\n}\n\npanel {\n    indicator count: numeric\n    indicator trend: chart(history: 3)\n}\n";

fn i32_of(value: Option<&Value>) -> i32 {
    match value {
        Some(Value::I32(n)) => *n,
        other => panic!("not an i32: {other:?}"),
    }
}

#[test]
fn a_run_leaves_in_its_store_the_last_value_of_each_element_and_the_history_of_a_chart() {
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_with(SETS, vec![Value::I32(1000)], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    let read = store.read(0, usize::MAX);
    // By hand: two starting values, then 1,000 iterations of two sets each.
    assert_eq!(read.seq, 2002);
    assert!(read.ended);
    assert_eq!(read.elements.len(), 2, "each element once");
    let of = |element: u32| read.elements.iter().find(|changed| changed.element == ElementId(element)).unwrap();
    let count = of(0);
    assert_eq!((i32_of(count.value.as_ref()), count.by, count.at), (999, Some(SetBy::Program), Some(0)));
    let trend = of(1);
    assert_eq!(read.elements.last().map(|changed| changed.seq), Some(2002), "in the order of their changes");
    let points = trend.points.clone().unwrap_or_default();
    assert_eq!(points.added.iter().map(|point| i32_of(Some(point))).collect::<Vec<_>>(), [997, 998, 999], "its last 3 points");
    assert!(points.from_start);
    assert_eq!(ran.end.held, 0, "what the store holds no longer counts once the run ends");
}

#[test]
fn the_memory_of_the_run_does_not_grow_with_the_values_a_chart_is_given() {
    // Each value set is a new array of 1,000 numbers, some 16 kB: 2,000 of them would pass 1 MiB many times over, while the
    // history of 500 points keeps one of them.
    let source = "labcraft 1\n\nuse array\nuse ui\n\nfn f(n: i32) -> (k: i32) {\n    k = for i in 0..n {\n        row, e = array.repeat(i, 1000)\n        drawn = ui.set(trend, row)\n        last i\n    }\n}\n\npanel {\n    indicator trend: chart\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), max_memory: 1 << 20, ..Settings::default() };
    let ran = run_with(source, vec![Value::I32(2000)], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    assert_eq!(store.read(0, usize::MAX).elements[0].points.clone().unwrap_or_default().kept, 1);
    assert_eq!(ran.end.held, 0);
}

#[test]
fn the_history_of_a_chart_counts_in_the_memory_of_the_run() {
    // 200 arrays of 1,000 numbers, some 16 kB each: the panel holds the last one, well within 1 MiB; a history of 100,000
    // points keeps 100 of them, past 1 MiB, so the run that has a store stops with `LC8005`.
    let source = "labcraft 1\n\nuse array\nuse ui\n\nfn f(n: i32) -> (k: i32) {\n    k = for i in 0..n {\n        row, e = array.repeat(i, 1000)\n        drawn = ui.set(trend, row)\n        last i\n    }\n}\n\npanel {\n    indicator trend: chart(history: 100000)\n}\n";
    let alone = run_with(source, vec![Value::I32(200)], Settings { max_memory: 1 << 20, ..Settings::default() }, &Arc::default());
    assert_eq!(alone.end.status, Status::Ok, "{:?}", alone.end.fault);
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), max_memory: 1 << 20, ..Settings::default() };
    let watched = run_with(source, vec![Value::I32(200)], settings, &Arc::default());
    assert_eq!(watched.fault(), FaultCode::Memory);
    assert_eq!(watched.end.held, 0);
}

#[test]
fn the_store_shows_a_press_taken_by_a_read() {
    let source = "labcraft 1\n\nuse ui\n\nfn f() -> (a: bool) {\n    a = ui.get(go)\n}\n\npanel {\n    control go: button(default: true)\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_with(source, vec![], settings, &Arc::default());
    assert_eq!(ran.outputs(), ["true"]);
    let read = store.read(0, usize::MAX);
    let go = &read.elements[0];
    // Pressed when the call starts, then taken by the read (decision of the owner, 2026-12-04).
    assert_eq!((go.value.clone().map(|value| matches!(value, Value::Bool(false))), go.by, go.at), (Some(true), Some(SetBy::Program), Some(0)));
}

#[test]
fn an_element_passed_down_is_set_in_the_store_of_the_top_level_call() {
    let top = "labcraft 1\n\nfn f() -> (k: i32) {\n    k = put(shown: progress)\n}\n\npanel {\n    indicator progress: numeric\n}\n";
    let put = "labcraft 1\n\nuse ui\n\nfn put(shown: element i32) -> (k: i32) {\n    seven = 7\n    k = ui.set(shown, seven)\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_files(&[("f.lcf", top), ("put.lcf", put)], vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    let read = store.read(0, usize::MAX);
    assert_eq!(read.elements.len(), 1, "the panel of the top-level call only");
    assert_eq!(i32_of(read.elements[0].value.as_ref()), 7);
}

#[test]
fn an_indicator_of_an_output_shows_it_when_it_is_produced() {
    // The program of #557, then a wait of 100 ms after `on`: `y` and `on` are produced at 0 ms, the call ends at 100 ms.
    let source = "labcraft 1\n\nuse core\nuse time\n\nfn panelled(x: f64 = 100, gain: f64 = 5) -> (y: f64, on: bool, done: error) {\n    y = core.mul(x, gain)\n    on = core.gt(y, gain)\n    done = time.wait(100 ms, after: on)\n}\n\npanel {\n    control x: numeric\n    control gain: numeric\n    indicator y: numeric\n    indicator on: led\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let (end, sets, _) = run_sets_with(&[("panelled.lcf", source)], vec![Value::F64(100.0), Value::F64(5.0)], settings);
    assert_eq!(end.status, Status::Ok, "{:?}", end.fault);
    let read = store.read(0, usize::MAX);
    let of = |element: u32| read.elements.iter().find(|changed| changed.element == ElementId(element)).unwrap();
    // By hand: 100 × 5 = 500, and 500 > 5; both when their node ends, at 0 ms, set by the program (decision of the owner).
    let y = of(2);
    assert!(matches!(y.value, Some(Value::F64(v)) if v == 500.0), "{:?}", y.value);
    assert_eq!((y.by, y.at), (Some(SetBy::Program), Some(0)));
    let on = of(3);
    assert!(matches!(on.value, Some(Value::Bool(true))), "{:?}", on.value);
    assert_eq!((on.by, on.at), (Some(SetBy::Program), Some(0)));
    // Neither the trace nor the report hears it: the store alone (decision of the owner, 2026-12-05).
    assert_eq!(sets, []);
    assert!(end.panel.is_empty());
    assert_eq!(end.held, 0);
}

#[test]
fn a_read_of_the_indicator_of_an_output_sees_the_output_once_it_is_produced() {
    // Without a store as well: what a read sees does not depend on whoever watches (decision of the owner, 2026-12-05).
    let source = "labcraft 1\n\nuse core\nuse ui\n\nfn f(x: f64 = 3) -> (y: f64, seen: f64) {\n    y = core.mul(x, 2.0)\n    seen = ui.get(y, after: y)\n}\n\npanel {\n    indicator y: numeric\n}\n";
    for store in [None, Some(super::PanelStore::default())] {
        let ran = run_with(source, vec![Value::F64(3.0)], Settings { store, ..Settings::default() }, &Arc::default());
        assert_eq!(ran.outputs(), ["6.0", "6.0"], "by hand: 3 × 2, then the read after it");
    }
}

#[test]
fn a_read_of_the_indicator_of_an_output_sees_it_in_a_call_below_the_top_too() {
    // The same function called by another: its own panel, which no store shows, still holds the output for its read (spec 10).
    let top = "labcraft 1\n\nfn top() -> (y: f64, seen: f64) {\n    y, seen = f(x: 3.0)\n}\n";
    let f = "labcraft 1\n\nuse core\nuse ui\n\nfn f(x: f64) -> (y: f64, seen: f64) {\n    y = core.mul(x, 2.0)\n    seen = ui.get(y, after: y)\n}\n\npanel {\n    indicator y: numeric\n}\n";
    let ran = run_files(&[("top.lcf", top), ("f.lcf", f)], vec![], Settings::default(), &Arc::default());
    assert_eq!(ran.outputs(), ["6.0", "6.0"], "by hand: 3 × 2, then the read after it");
}

#[test]
fn an_output_that_is_an_input_or_a_constant_shows_as_the_call_starts() {
    let source = "labcraft 1\n\nuse time\n\nfn f(x: f64 = 2) -> (same: f64, seven: i32, done: error) {\n    same = x\n    seven = 7\n    done = time.wait(100 ms)\n}\n\npanel {\n    indicator same: numeric\n    indicator seven: numeric\n}\n";
    let store = super::PanelStore::default();
    let (end, _, _) = run_sets_with(&[("f.lcf", source)], vec![Value::F64(2.0)], Settings { store: Some(store.clone()), ..Settings::default() });
    assert_eq!(end.status, Status::Ok, "{:?}", end.fault);
    let read = store.read(0, usize::MAX);
    assert!(matches!(read.elements[0].value, Some(Value::F64(v)) if v == 2.0), "{:?}", read.elements[0].value);
    assert!(matches!(read.elements[1].value, Some(Value::I32(7))), "{:?}", read.elements[1].value);
    assert!(read.elements.iter().all(|changed| changed.by == Some(SetBy::Program) && changed.at == Some(0)));
}

/// The answer of `run.panel` for a run of [`SETS`], read from `since`, within `limit` bytes.
fn answer_of(ran: &Ran, store: &super::PanelStore, since: u64, limit: usize) -> serde_json::Value {
    let text = crate::report::panel_answer(&ran.program, &ran.names, "r1", &store.read(since, usize::MAX), limit);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}"))
}

#[test]
fn an_answer_too_large_stops_between_two_elements_and_goes_on_from_there() {
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_with(SETS, vec![Value::I32(10)], settings, &Arc::default());
    let whole = answer_of(&ran, &store, 0, crate::report::RESULT_MAX);
    // By hand: 2 starting values, then 10 iterations of two sets; the chart, set first each time, comes first.
    assert_eq!((&whole["seq"], &whole["more"], &whole["ended"]), (&serde_json::json!(22), &serde_json::json!(false), &serde_json::json!(true)));
    let names = |answer: &serde_json::Value| -> Vec<String> {
        answer["elements"].as_array().unwrap().iter().map(|element| element["element"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(&whole), ["trend", "count"]);
    // Room for one element only: the first comes, `more` says the rest, and `seq` is where the next call goes on.
    let first = answer_of(&ran, &store, 0, 400);
    assert_eq!((names(&first), &first["more"]), (vec!["trend".to_owned()], &serde_json::json!(true)), "{first}");
    let next = answer_of(&ran, &store, first["seq"].as_u64().unwrap(), 400);
    assert_eq!((names(&next), &next["more"], &next["seq"]), (vec!["count".to_owned()], &serde_json::json!(false), &serde_json::json!(22)), "{next}");
}

#[test]
fn an_answer_gives_each_value_whole_and_cuts_only_an_element_larger_than_it() {
    // An array of 100 items, which a report shows as `$len` and `$head`.
    let source = "labcraft 1\n\nuse array\nuse ui\n\nfn f() -> (k: i32) {\n    row, e = array.repeat(7, 100)\n    drawn = ui.set(trend, row)\n    k = 1\n}\n\npanel {\n    indicator trend: chart\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_with(source, vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    let answer = answer_of(&ran, &store, 0, crate::report::RESULT_MAX);
    let points = answer["elements"][0]["points"].as_array().unwrap();
    assert_eq!(points.last().and_then(serde_json::Value::as_array).map(Vec::len), Some(100), "{answer}");
    // Larger than the answer can hold: alone, and cut to fit.
    let cut = answer_of(&ran, &store, 0, 300);
    assert!(cut.to_string().contains("$cut"), "{cut}");
    assert_eq!(cut["more"], false);
}

#[test]
fn a_chart_larger_than_the_answer_gives_its_newest_points_as_its_whole_history() {
    // Five arrays of 100 items, i then i: some 201 bytes of JSON each. Within 800 bytes, less the 256 the answer keeps for its
    // end and some 55 for its start, two fit: those of 3 and 4, the newest, which the reader takes as the whole history.
    let source = "labcraft 1\n\nuse array\nuse ui\n\nfn f() -> (k: i32) {\n    k = for i in 0..5 {\n        row, e = array.repeat(i, 100)\n        drawn = ui.set(trend, row)\n        last i\n    }\n}\n\npanel {\n    indicator trend: chart(history: 500)\n}\n";
    let store = super::PanelStore::default();
    let settings = Settings { store: Some(store.clone()), ..Settings::default() };
    let ran = run_with(source, vec![], settings, &Arc::default());
    assert_eq!(ran.end.status, Status::Ok, "{:?}", ran.end.fault);
    let answer = answer_of(&ran, &store, 0, 800);
    let trend = &answer["elements"][0];
    let firsts: Vec<_> = trend["points"].as_array().unwrap().iter().map(|point| point[0].clone()).collect();
    assert_eq!(firsts, [serde_json::json!(3), serde_json::json!(4)], "{answer}");
    assert_eq!((&trend["from_start"], &trend["kept"], &answer["more"]), (&serde_json::json!(true), &serde_json::json!(2), &serde_json::json!(false)));
    assert!(!answer.to_string().contains("$cut"), "{answer}");
}
