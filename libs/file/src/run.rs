//! What one run of `file` holds: each call in progress as a state machine (`docs/architecture.md`, 10.6), in the order of
//! the checks of an open (io.md 3): `io.unsupported`, then the paths, then the right of the run (io.md 4 and 5), then the
//! keys of what the call touches, then its work on the system. Reading a path gives no error of its own, so `io.unsupported`
//! comes first with nothing to resolve. The paths are resolved as `Blocking` work, apart from the thread of the run in real
//! time, where an abort and the bounds of the run reach a call that waits for the system. Each call is judged as an open
//! (decision of the owner, 2026-11-29): nothing it allowed is kept, and the answers of the run are asked again.

use std::any::Any;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use labcraft_runtime::io::{self, Context, Judged, Reach, StartedBy};
use labcraft_runtime::native::{CallContext, CallId, HandleInfo, Job, Key, LibraryRun, NativeOutcome, Step};
use labcraft_runtime::{Handle, Value};

use crate::DENIED;
use crate::place::{self, Project, Target};
use crate::work::{self, Reserved, Worked};

/// The functions of libs/file; a write and an append take text or bytes alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    ReadText,
    ReadBytes,
    Write,
    Append,
    Exists,
    List,
    CreateFolder,
    Rename,
    Delete,
}

impl Kind {
    fn of(function: &str) -> Option<Kind> {
        Some(match function {
            "read_text" => Kind::ReadText,
            "read_bytes" => Kind::ReadBytes,
            "write_text" | "write_bytes" => Kind::Write,
            "append_text" | "append_bytes" => Kind::Append,
            "exists" => Kind::Exists,
            "list" => Kind::List,
            "create_folder" => Kind::CreateFolder,
            "rename" => Kind::Rename,
            "delete" => Kind::Delete,
            _ => return None,
        })
    }

    /// How many of its inputs are paths, first.
    fn paths(self) -> usize {
        if self == Kind::Rename { 2 } else { 1 }
    }

    /// Whether it acts on the entry of its paths, a link itself rather than what it leads to.
    pub(crate) fn on_entries(self) -> bool {
        matches!(self, Kind::Rename | Kind::Delete)
    }

    /// Whether it changes what the folder of its paths holds, which it then holds too, so that a `list` never sees half of
    /// it.
    fn changes_folder(self) -> bool {
        !matches!(self, Kind::ReadText | Kind::ReadBytes | Kind::Exists | Kind::List)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Nothing is done yet.
    Start,
    /// Its paths are resolved, once, as `Blocking` work.
    Resolving,
    /// The right of the run to each form that needs one (`reaches`), from `next`; a question may wait.
    Judging,
    /// It takes the keys of what it touches, from `next`, in their order.
    Locking,
    /// Its work runs.
    Working,
}

/// A call in progress.
struct FileCall {
    kind: Kind,
    /// Its paths, as the program gave them.
    given: Vec<String>,
    /// What a write or an append writes: the bytes of its `string` or its `bytes`.
    data: Arc<[u8]>,
    phase: Phase,
    targets: Vec<Target>,
    reaches: Vec<Reach>,
    keys: Vec<Key>,
    next: usize,
    /// What its `Blocking` work returned: the answer to a question, or the outcome of its work.
    done: Option<Box<dyn Any + Send>>,
}

/// One run of `file`.
pub struct FileRun {
    library: u32,
    context: Context,
    project: Project,
    /// What the reads in flight hold of the memory of the run, so that reads together stay within it.
    reserved: Reserved,
    calls: HashMap<CallId, FileCall>,
    next_call: u64,
}

/// What the resolution of the paths of a call returned.
struct Resolved(Vec<Target>);

impl FileRun {
    pub fn new(library: u32, context: Context) -> FileRun {
        let project = Project::of(context.project.as_deref());
        FileRun { library, context, project, reserved: Reserved::default(), calls: HashMap::new(), next_call: 0 }
    }

    fn agent(&self) -> bool {
        matches!(self.context.started_by, StartedBy::Agent { .. })
    }

    /// The key of a path: a hash of its text in lowercase, the same for a file whatever its case on a system that ignores
    /// it. Two paths that share a key (another case on a system that does not ignore it, or two hashes that meet) only wait
    /// for each other.
    fn key(&self, path: &Path) -> Key {
        // FNV-1a, 64 bits: its seed is fixed, so a key is the same at each call of the run.
        let id = path
            .to_string_lossy()
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
        Key { library: self.library, id }
    }

    fn advance(&mut self, id: CallId, cx: CallContext) -> Step {
        let Some(mut call) = self.calls.remove(&id) else {
            return Step::Done(NativeOutcome::Fail { category: DENIED, code: 0, message: "a call that is not in progress".to_owned() });
        };
        let step = self.step_call(&mut call, cx);
        if !matches!(step, Step::Done(_)) {
            self.calls.insert(id, call);
        }
        step
    }

    fn step_call(&mut self, call: &mut FileCall, cx: CallContext) -> Step {
        let mut done = call.done.take();
        loop {
            match call.phase {
                Phase::Start => {
                    if cfg!(target_arch = "wasm32") {
                        return Step::Done(io::unsupported("this host has no files: `file` needs a system with a file system"));
                    }
                    let agent = self.agent();
                    // A form that Windows reads otherwise is refused to an agent from its text, before any call to the system
                    // touches it: a path of another machine would have the system reach it (decision of the owner, 2026-11-29).
                    if cfg!(windows)
                        && agent
                        && let Some((given, why)) = call.given.iter().find_map(|given| place::windows_form(given).map(|why| (given, why)))
                    {
                        return Step::Done(io::not_allowed(&format!("`{given}`: {why}")));
                    }
                    call.phase = Phase::Resolving;
                    let (project, given, kind) = (self.project.clone(), call.given.clone(), call.kind);
                    return Step::Blocking(Box::new(move || {
                        let targets = given.iter().map(|given| place::resolve(&project, given, kind, agent)).collect();
                        Box::new(Resolved(targets)) as Box<dyn Any + Send>
                    }));
                }
                Phase::Resolving => {
                    let Some(resolved) = done.take().and_then(|done| done.downcast::<Resolved>().ok()) else {
                        return Step::Done(NativeOutcome::Fail { category: DENIED, code: 0, message: "the paths were not resolved".to_owned() });
                    };
                    call.targets = resolved.0;
                    match self.reaches(call.kind, &call.targets) {
                        Ok(reaches) => call.reaches = reaches,
                        Err(outcome) => return Step::Done(outcome),
                    }
                    (call.phase, call.next) = (Phase::Judging, 0);
                }
                Phase::Judging => {
                    if let Some(answer) = done.take() {
                        let Some(reach) = call.reaches.get(call.next) else { return Step::Done(io::not_allowed("a path that asked no question")) };
                        if let Err(outcome) = self.context.answered(reach, answer) {
                            return Step::Done(outcome);
                        }
                        call.next += 1;
                    }
                    while let Some(reach) = call.reaches.get(call.next) {
                        match self.context.judge(reach) {
                            Judged::Allowed => call.next += 1,
                            Judged::NotAllowed(outcome) => return Step::Done(outcome),
                            Judged::Ask(job) => return Step::Blocking(job),
                        }
                    }
                    call.keys = self.keys_of(call.kind, &call.targets);
                    (call.phase, call.next) = (Phase::Locking, 0);
                }
                Phase::Locking => {
                    if let Some(key) = call.keys.get(call.next) {
                        call.next += 1;
                        return Step::Exclusive(*key);
                    }
                    call.phase = Phase::Working;
                    return Step::Blocking(job(call, cx.room, &self.reserved));
                }
                Phase::Working => {
                    // What a read held of the memory of the run goes back as the call ends, its value then held by the run.
                    return Step::Done(match done.take().and_then(|done| done.downcast::<Worked>().ok()) {
                        Some(worked) => {
                            let Worked { outcome, held } = *worked;
                            drop(held);
                            outcome
                        }
                        None => NativeOutcome::Fail { category: DENIED, code: 0, message: "the work of the call did not end".to_owned() },
                    });
                }
            }
        }
    }

    /// What the run must have the right to reach (io.md 5): nothing for the human; for an agent, each form of a path that is
    /// not inside the project or is under a hidden name. A path with no real form is refused to an agent without a question.
    fn reaches(&self, kind: Kind, targets: &[Target]) -> Result<Vec<Reach>, NativeOutcome> {
        if !self.agent() {
            return Ok(Vec::new());
        }
        let mut reaches = Vec::new();
        for target in targets {
            if target.inside(&self.project, kind.on_entries()) {
                continue;
            }
            if target.dangling {
                return Err(io::not_allowed(&format!(
                    "`{}`: it is a link that leads nowhere, which this call would follow where nothing judged it (io.md 5)",
                    target.given
                )));
            }
            if target.formless {
                return Err(io::not_allowed(&format!(
                    "`{}`: a `..` of it climbs from a folder that does not exist, or it goes through a link that leads nowhere, so it has no real form to judge (io.md 4)",
                    target.given
                )));
            }
            for form in &target.judged {
                let reach = Reach::Path(form.clone());
                if !reaches.contains(&reach) {
                    reaches.push(reach);
                }
            }
        }
        Ok(reaches)
    }

    /// The keys of what the call touches, in their order, each once: its paths, and their folders when it changes what they
    /// hold. Every call takes its keys in that one order, so two calls never wait for each other.
    fn keys_of(&self, kind: Kind, targets: &[Target]) -> Vec<Key> {
        let folders = targets.iter().filter(|_| kind.changes_folder()).filter_map(|target| target.path.parent());
        let mut keys: Vec<Key> = targets.iter().map(|target| target.path.as_path()).chain(folders).map(|path| self.key(path)).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }
}

/// The work of the call on the system: a read takes its bytes from the room the step sees, `room`, less what the reads of
/// the run held then and took since.
fn job(call: &FileCall, room: u64, reserved: &Reserved) -> Job {
    let (kind, targets, data, room) = (call.kind, call.targets.clone(), Arc::clone(&call.data), reserved.room(room));
    Box::new(move || Box::new(work::work(kind, &targets, &data, &room)) as Box<dyn Any + Send>)
}

impl LibraryRun for FileRun {
    fn call(&mut self, function: &str, inputs: Vec<Value>) -> Option<CallId> {
        let kind = Kind::of(function)?;
        let text = |at: usize| match inputs.get(at) {
            Some(Value::String(text)) => text.to_string(),
            _ => String::new(),
        };
        let given: Vec<String> = (0..kind.paths()).map(text).collect();
        let data: Arc<[u8]> = match (kind, inputs.get(1)) {
            (Kind::Write | Kind::Append, Some(Value::String(text))) => Arc::from(text.as_bytes()),
            (Kind::Write | Kind::Append, Some(Value::Bytes(bytes))) => Arc::clone(bytes),
            _ => Arc::from(&[][..]),
        };
        let id = CallId(self.next_call);
        self.next_call = self.next_call.saturating_add(1);
        let call =
            FileCall { kind, given, data, phase: Phase::Start, targets: Vec::new(), reaches: Vec::new(), keys: Vec::new(), next: 0, done: None };
        self.calls.insert(id, call);
        Some(id)
    }

    fn step(&mut self, call: CallId, cx: CallContext) -> Step {
        self.advance(call, cx)
    }

    fn resume(&mut self, call: CallId, done: Box<dyn Any + Send>) {
        if let Some(call) = self.calls.get_mut(&call) {
            call.done = Some(done);
        }
    }

    fn cancel(&mut self, call: CallId) {
        self.calls.remove(&call);
    }

    /// `file` makes no handle: a file is a resource without one (spec 8.1).
    fn describe(&self, _: Handle) -> Option<HandleInfo> {
        None
    }

    fn release(&mut self, _: Handle) {}
}
