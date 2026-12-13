//! The locks of `atomic` functions (spec 8.1, `docs/architecture.md` 10.4). One lock per handle, held by the frame of the
//! atomic call that took it, or by a native call for its own length. A call takes the locks of the handles its inputs
//! hold in one fixed order (the name of the library that made the handle, then its number), keeping those it has while it
//! waits for the next; at its release a lock passes at once to the call that has waited for it the longest, the first in
//! the global order among those that started to wait at one time. A lock is re-entrant for the branch of the call that
//! holds it: every node its body runs, at any depth. A run without an atomic call never fills the table, and a native call
//! looks at its inputs only while the table holds a lock.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::rc::Rc;

use labcraft_ir::{Body, ConstValue, Node, NodeKind, Region, Skip};
use labcraft_types::{Ty, TyId};

use super::{FrameId, Halt, LoopLink, Machine, Parent, Ready, State, Task, TaskId};
use crate::run::position::{Pos, compare};
use crate::value::{Handle, Value};

/// Who holds a lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::run) enum Owner {
    /// The call of an atomic function, by the number of its frame: re-entrant for every node its body runs.
    Frame(u64),
    /// A native call that waited for the lock, for its own length.
    Native(u64),
}

pub(in crate::run) struct Lock {
    owner: Owner,
    queue: BinaryHeap<LockWaiter>,
}

/// A call that waits for a lock, or on a queue (`channels.rs`, spec 8.3): the one that has waited the longest goes first, then
/// the first in the global order.
pub(in crate::run) struct LockWaiter {
    pub(in crate::run) since: i64,
    pub(in crate::run) pos: Pos,
    pub(in crate::run) seq: u64,
    pub(in crate::run) task: TaskId,
}

impl PartialEq for LockWaiter {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for LockWaiter {}

impl PartialOrd for LockWaiter {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LockWaiter {
    fn cmp(&self, other: &Self) -> Ordering {
        other.since.cmp(&self.since).then_with(|| compare(&other.pos, &self.pos)).then(other.seq.cmp(&self.seq))
    }
}

/// A call that takes its locks before it starts.
pub(in crate::run) struct Locking<'p> {
    owner: Owner,
    /// Where its branch is found: the frames from this one up are those of its calls.
    from: FrameId,
    /// The handles to take, in their order, of which those before `next` are held.
    handles: Vec<Handle>,
    next: usize,
    /// What it took, which it gives back when it ends.
    taken: Vec<Handle>,
    then: Then<'p>,
}

/// What a call does once it holds its locks.
pub(in crate::run) enum Then<'p> {
    /// The body of an atomic function starts, in the frame of its call.
    Body { frame: FrameId, region: &'p Region, inputs: Vec<Value>, loops: Option<Rc<LoopLink>> },
    /// A native call starts, holding the locks it waited for for its own length.
    Native { library: usize, function: &'p str, inputs: Vec<Value>, failed: (Vec<Value>, &'p Skip) },
}

impl<'p> Machine<'p, '_> {
    /// Whether a call by this node may take or wait for a lock: a call of an atomic function always, a native call only while
    /// the table holds a lock, so that a run without an atomic call pays nothing; a call of a function written in LabCraft
    /// that is not atomic never waits, its native calls do (spec 8.1).
    pub(in crate::run) fn may_lock(&self, node: &Node, inputs: &[Value]) -> bool {
        let program = self.program;
        let callee = match &node.kind {
            NodeKind::Call { function, .. } | NodeKind::Native { function, .. } => Some(*function),
            _ if node.skip == Skip::ByCallee => match inputs.first() {
                Some(Value::Function(id)) => match program.constants.get(id.0 as usize).map(|constant| &constant.value) {
                    Some(ConstValue::Function(function)) => Some(*function),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        match callee.and_then(|function| program.functions.get(function.0 as usize)) {
            Some(function) if function.atomic => true,
            Some(function) => matches!(function.body, Body::Native { .. }) && !self.locks.is_empty(),
            None => false,
        }
    }

    /// The handles of a resource type in the inputs that the node `holds` (ir.md 5), each value walked along its type, in
    /// the order the locks are taken, each once. An invalid handle, the default of an opaque type, holds no lock.
    pub(in crate::run) fn handles_held(&mut self, node: &Node, inputs: &[Value]) -> Vec<Handle> {
        let program = self.program;
        let env = self.env();
        let mut found = Vec::new();
        let mut pending: Vec<(&Value, TyId)> =
            node.holds.iter().filter_map(|at| Some((inputs.get(*at as usize)?, node.inputs.get(*at as usize)?.ty))).collect();
        while let Some((value, ty)) = pending.pop() {
            if program.resources.contains(&ty) {
                if let Value::Handle(handle) = value
                    && handle.is_valid()
                {
                    found.push(*handle);
                }
                continue;
            }
            if !program.holds_resource(ty, &mut self.holds) {
                continue;
            }
            match (env.ty(ty), value) {
                (Ty::Struct(fields), Value::Struct(values)) => pending.extend(values.iter().zip(fields.iter().map(|(_, field)| *field))),
                (Ty::Enum(variants), Value::Variant(variant)) => {
                    if let Some(declared) = variants.get(variant.index as usize) {
                        pending.extend(variant.values.iter().zip(declared.values.iter().copied()));
                    }
                }
                // An array at any depth: an item that is itself an array keeps the type of the whole, the others take its
                // innermost element, which is no array (`[[visa.Session]]`, `[visa.Session; 2]`).
                (Ty::Array { .. }, Value::Array(_) | Value::Grid(_)) => {
                    let element = innermost(env, ty);
                    let items = match value {
                        Value::Array(items) => items.items(),
                        Value::Grid(grid) => grid.items(),
                        _ => &[],
                    };
                    pending.extend(items.iter().map(|item| (item, if matches!(item, Value::Array(_) | Value::Grid(_)) { ty } else { element })));
                }
                // A waveform is `t0`, `dt`, `samples` (value.rs). A `queue<T>` or a `ref<T>` has no value at run time before M2,
                // so nothing of theirs is walked.
                (Ty::Waveform(element), Value::Struct(values)) => {
                    if let Some(Value::Array(samples)) = values.get(2) {
                        pending.extend(samples.items().iter().map(|sample| (sample, *element)));
                    }
                }
                _ => {}
            }
        }
        let natives = &self.natives;
        found.sort_by(|a, b| {
            let name = |handle: &Handle| natives.get(handle.library as usize).map_or("", |slot| slot.name.as_str());
            name(a).cmp(name(b)).then(a.library.cmp(&b.library)).then(a.number.cmp(&b.number))
        });
        found.dedup();
        found
    }

    /// Whether a native call of the branch of this frame must wait: another branch holds a lock of one of its handles.
    pub(in crate::run) fn must_wait(&self, from: FrameId, handles: &[Handle]) -> bool {
        handles.iter().any(|handle| self.locks.get(handle).is_some_and(|lock| !self.reentrant(lock.owner, from)))
    }

    /// An owner for a native call that waits.
    pub(in crate::run) fn native_owner(&mut self) -> Owner {
        self.next_owner = self.next_owner.wrapping_add(1);
        Owner::Native(self.next_owner)
    }

    /// A call that takes its locks, then goes on as `then` says: at once if none is held by another branch.
    pub(in crate::run) fn lock_then(
        &mut self,
        (instance, node, pos): (usize, u32, Pos),
        owner: Owner,
        from: FrameId,
        handles: Vec<Handle>,
        then: Then<'p>,
    ) -> Result<(), Halt> {
        let locking = Locking { owner, from, handles, next: 0, taken: Vec::new(), then };
        let task = self.new_task(Task { instance, node, pos, state: State::Locking(Box::new(locking)) });
        self.take_locks(task)
    }

    /// Takes the next locks of a call, in their order, until one is held by another branch, which it then waits for; once it
    /// holds them all, the call goes on.
    pub(in crate::run) fn take_locks(&mut self, task: TaskId) -> Result<(), Halt> {
        loop {
            let Some(Task { pos, state: State::Locking(locking), .. }) = self.task(task) else { return Ok(()) };
            let Some(handle) = locking.handles.get(locking.next).copied() else { break };
            let (owner, from, pos) = (locking.owner, locking.from, Rc::clone(pos));
            let mut took = false;
            match self.locks.get(&handle).map(|lock| lock.owner) {
                None => {
                    self.locks.insert(handle, Lock { owner, queue: BinaryHeap::new() });
                    took = true;
                }
                // Given to it at a release, or held by its own branch: it takes nothing.
                Some(held) if held == owner || self.reentrant(held, from) => {}
                Some(_) => {
                    self.seq = self.seq.wrapping_add(1);
                    let waiter = LockWaiter { since: self.now, pos, seq: self.seq, task };
                    if let Some(lock) = self.locks.get_mut(&handle) {
                        lock.queue.push(waiter);
                    }
                    return Ok(());
                }
            }
            if let Some(Task { state: State::Locking(locking), .. }) = self.task_mut(task) {
                if took {
                    locking.taken.push(handle);
                }
                locking.next += 1;
            }
        }
        let Some(Task { instance, node, pos, state }) = self.take_task(task) else { return Ok(()) };
        let State::Locking(locking) = state else { return Ok(()) };
        let Locking { taken, then, .. } = *locking;
        match then {
            Then::Body { frame, region, inputs, loops } => {
                if let Some(found) = self.frames.get_mut(frame).and_then(Option::as_mut) {
                    found.locks = taken;
                }
                // Its body starts now: the outputs that are an input or a constant are produced.
                if let Some(function) = self.frame(frame).map(|found| found.function) {
                    self.outputs_at_start(frame, function, region, &inputs).map_err(|fault| self.halt(instance, node, fault))?;
                }
                // The task of the call, to which the instance of its body gives its results.
                let again = self.new_task(Task { instance, node, pos: Rc::clone(&pos), state: State::Call { frame } });
                self.new_instance(region, inputs, frame, pos, Rc::from([]), loops, Parent::Task(again))
                    .map_err(|fault| self.halt(instance, node, fault))?;
                Ok(())
            }
            Then::Native { library, function, inputs, failed } => self.start_native(instance, node, pos, library, function, inputs, failed, taken),
        }
    }

    /// A lock given back passes at once to the call that has waited for it the longest (spec 8.1), or leaves the table.
    pub(super) fn release_lock(&mut self, handle: Handle) {
        loop {
            let Some(waiter) = self.locks.get_mut(&handle).and_then(|lock| lock.queue.pop()) else {
                self.locks.remove(&handle);
                return;
            };
            let Some(Task { state: State::Locking(locking), .. }) = self.task_mut(waiter.task) else { continue };
            let owner = locking.owner;
            locking.taken.push(handle);
            if let Some(lock) = self.locks.get_mut(&handle) {
                lock.owner = owner;
            }
            self.push_ready(waiter.pos, Ready::Resume(waiter.task));
            return;
        }
    }

    /// Where the resource was opened whose lock a waiting task waits for, for `waits` of the report (spec 8.3).
    pub(in crate::run) fn lock_waited(&self, task: TaskId) -> Option<crate::run::MadeAt> {
        let Some(Task { state: State::Locking(locking), .. }) = self.task(task) else { return None };
        let handle = locking.handles.get(locking.next)?;
        let opened = self.opened.get(*self.opened_index.get(handle)?)?;
        Some(crate::run::MadeAt { function: opened.function, node: opened.node, origin: opened.origin })
    }

    /// Whether a lock held by `owner` is re-entrant for the branch of the frame `from`: one of the calls it runs in holds it.
    fn reentrant(&self, owner: Owner, from: FrameId) -> bool {
        let Owner::Frame(number) = owner else { return false };
        let mut at = Some(from);
        while let Some(id) = at {
            let Some(frame) = self.frame(id) else { return false };
            if frame.number == number {
                return true;
            }
            at = frame.parent;
        }
        false
    }
}

/// The element of an array type that is itself no array, through every dimension.
fn innermost(env: crate::convert::Env<'_>, ty: TyId) -> TyId {
    let mut current = ty;
    // The table interns its types, so an array type never holds itself: the walk ends.
    while let Ty::Array { element, .. } = env.ty(current) {
        current = *element;
    }
    current
}
