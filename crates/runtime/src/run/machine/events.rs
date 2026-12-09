//! The `events` structures of a run (spec 6.5; `docs/architecture.md` 14.2). Each `events` of a call keeps a queue from the start
//! of its frame to its end: [`Machine::listen`] registers its elements with the frame that owns each, so that a setting from
//! outside (`apply`: `--set`, `run.set_element`, the window) pushes an event onto the queue of every structure that names its
//! element, and a `ui.set` of the program, which never comes here, pushes none. A notifier is not queued: the structure compares
//! the sends of its notifier with those it has seen, as `notifier.wait` does. A run of the structure takes the oldest event, by
//! the order they came, or waits in the tables of `channels.rs`, its `timeout` arm among the timeouts.

use std::collections::VecDeque;
use std::rc::Rc;

use labcraft_graph::Id;
use labcraft_ir::{Arm, Body, ElementId, EventSource, FunctionId, Node, NodeKind, Region};
use labcraft_types::Name;
use labcraft_types::panel::Press;

use super::channels::{ChannelWait, On, index_of};
use super::{Described, FrameId, Halt, InstanceId, Machine, Parent, State, Task, TaskId, memory_fault};
use crate::fault::Fault;
use crate::run::position::Pos;
use crate::run::{DroppedAt, EventValue};
use crate::value::Value;

/// How many events the queue of an `events` keeps (spec 6.5, *proposed*): past it, the oldest is dropped and counted.
pub(in crate::run) const KEPT: usize = 64;

/// An `events` that names an element: its frame, its node and the arm of the element.
pub(in crate::run) type Listener = (FrameId, Id, usize);

/// An event kept in the queue of an `events`: the arm of its source, its value, the order it came in, and the number of the
/// `set` of the trace that made it.
struct Kept {
    arm: usize,
    value: Value,
    order: u64,
    from: Option<u64>,
}

/// The queue of one `events` of one call.
pub(in crate::run) struct EventQueue<'p> {
    node: &'p Node,
    kept: VecDeque<Kept>,
    /// By arm: how many events of its source were dropped.
    dropped: Vec<u64>,
    /// By arm of a notifier: the notifier it last read and how many sends of it it had seen.
    seen: Vec<Option<(usize, u64)>>,
    /// The order of the start of the call: a send that came before it is not an event of this structure.
    since: u64,
    /// The task of the structure that waits, with the number of its wait.
    waiter: Option<(TaskId, u64)>,
}

/// What a run of the structure takes: an event of an element, or of a notifier.
enum Taken {
    Kept,
    Notifier { arm: usize, notifier: usize, sends: u64 },
}

/// The `events` nodes of a function, at any depth of its body, in no particular order.
pub(in crate::run) fn events_nodes(body: &Body) -> Rc<[&Node]> {
    let Body::Region(region) = body else { return Rc::from([]) };
    let mut found = Vec::new();
    let mut pending: Vec<&Region> = vec![region];
    while let Some(region) = pending.pop() {
        for node in &region.nodes {
            match &node.kind {
                NodeKind::Loop { region, .. } | NodeKind::For { region, .. } => pending.push(region),
                NodeKind::Match { arms } | NodeKind::Handle { arms } => pending.extend(arms.iter().map(|arm| &arm.region)),
                NodeKind::Events { arms } => {
                    found.push(node);
                    pending.extend(arms.iter().map(|arm| &arm.region));
                }
                _ => {}
            }
        }
    }
    Rc::from(found)
}

impl<'p> Machine<'p, '_> {
    /// The `events` of the call of a new frame start to keep the events of their sources (spec 6.5): each element with the frame
    /// that owns it, an element parameter being an element of a caller (10.1).
    pub(in crate::run) fn listen(&mut self, frame: FrameId) {
        let Some(function) = self.frame(frame).map(|found| found.function) else { return };
        let Some(nodes) = self.events_nodes.get(function.0 as usize).cloned() else { return };
        self.seq = self.seq.wrapping_add(1);
        for node in nodes.iter().copied() {
            let NodeKind::Events { arms } = &node.kind else { continue };
            for (arm, source) in labcraft_ir::sources(arms).enumerate() {
                if let Some(EventSource::Element { element, .. }) = source {
                    let owner = self.owner(frame, element);
                    self.listeners.entry(owner).or_default().push((frame, node.origin, arm));
                }
            }
            let queue =
                EventQueue { node, kept: VecDeque::new(), dropped: vec![0; arms.len()], seen: vec![None; arms.len()], since: self.seq, waiter: None };
            self.event_queues.insert((frame, node.origin), queue);
        }
    }

    /// The `events` of a frame that ends stop keeping events: what they kept goes, and those that dropped some are kept for the
    /// report (commands.md 7, `events`).
    pub(in crate::run) fn unlisten(&mut self, frame: FrameId) {
        let Some((function, number)) = self.frame(frame).map(|found| (found.function, found.number)) else { return };
        let Some(nodes) = self.events_nodes.get(function.0 as usize).cloned() else { return };
        for node in nodes.iter().copied() {
            let NodeKind::Events { arms } = &node.kind else { continue };
            for source in labcraft_ir::sources(arms) {
                if let Some(EventSource::Element { element, .. }) = source {
                    let owner = self.owner(frame, element);
                    if let Some(listeners) = self.listeners.get_mut(&owner) {
                        listeners.retain(|(listener, _, _)| *listener != frame);
                        if listeners.is_empty() {
                            self.listeners.remove(&owner);
                        }
                    }
                }
            }
            let Some(queue) = self.event_queues.remove(&(frame, node.origin)) else { continue };
            for kept in &queue.kept {
                self.memory.release(&kept.value);
            }
            if queue.dropped.iter().any(|count| *count > 0) {
                let names = self.event_sources_all(function, node);
                let dropped: Vec<(Name, u64)> =
                    queue.dropped.iter().zip(names).filter_map(|(count, name)| Some((name?, *count)).filter(|(_, count)| *count > 0)).collect();
                self.dropped_at.push(DroppedAt { function, node: node.name, origin: node.origin, frame: number, dropped });
            }
        }
    }

    /// A setting from outside changed an element, where it lives (spec 6.5): the event that it is, if any, goes to each `events`
    /// that names it. A `latched` or a `released` button makes one, `true`, when it would read true; a `held` button one at its
    /// press and one at its release; any other element one per value set. `from` is the `set` of the trace.
    pub(in crate::run) fn heard(
        &mut self,
        (frame, element): (FrameId, ElementId),
        press: Option<Press>,
        (written, read): (&Value, Option<&Value>),
        from: Option<u64>,
    ) -> Result<(), Fault> {
        let Some(listeners) = self.listeners.get(&(frame, element)).cloned() else { return Ok(()) };
        let value = match press {
            Some(Press::Latched | Press::Released) if !matches!(read, Some(Value::Bool(true))) => return Ok(()),
            Some(Press::Latched | Press::Released) => Value::Bool(true),
            Some(Press::Held) | None => written.clone(),
        };
        for (listener, origin, arm) in listeners {
            self.keep_event((listener, origin), arm, value.clone(), from)?;
        }
        Ok(())
    }

    /// An event at the end of the queue of a structure, which drops its oldest past [`KEPT`]; the structure, if it waits, wakes.
    fn keep_event(&mut self, key: (FrameId, Id), arm: usize, value: Value, from: Option<u64>) -> Result<(), Fault> {
        if !self.memory.hold(&value) {
            return Err(memory_fault("an event kept by an `events`", crate::value::logical_size(&value)));
        }
        self.seq = self.seq.wrapping_add(1);
        let order = self.seq;
        let Some(queue) = self.event_queues.get_mut(&key) else {
            self.memory.release(&value);
            return Ok(());
        };
        let dropped = if queue.kept.len() >= KEPT { queue.kept.pop_front() } else { None };
        if let Some(old) = &dropped
            && let Some(count) = queue.dropped.get_mut(old.arm)
        {
            *count = count.saturating_add(1);
        }
        queue.kept.push_back(Kept { arm, value, order, from });
        let (node, waiter) = (queue.node, queue.waiter.take());
        if let Some(old) = dropped {
            let number = self.frame(key.0).map_or(0, |found| found.number);
            let event = EventValue { value: &old.value, from: old.from };
            self.observer.dropped(self.now, number, node, &[], old.arm, event, &Described(&self.natives));
            self.memory.release(&old.value);
        }
        if let Some((task, seq)) = waiter
            && self.live(task, seq)
        {
            self.resolve(task, Ok(Vec::new()));
        }
        Ok(())
    }

    /// The task of a structure waits for the events of its queue.
    pub(in crate::run) fn wait_for_events(&mut self, key: (FrameId, Id), task: TaskId, seq: u64) {
        if let Some(queue) = self.event_queues.get_mut(&key) {
            queue.waiter = Some((task, seq));
        }
    }

    /// An `events` starts: it takes the oldest event of its sources, runs its `timeout` arm at once for a duration of 0 or
    /// below, or waits.
    pub(in crate::run) fn events_start(
        &mut self,
        instance: InstanceId,
        index: u32,
        node: &'p Node,
        inputs: Vec<Value>,
        pos: Pos,
    ) -> Result<(), Fault> {
        let frame = self.instance(instance).map(|found| found.frame).ok_or_else(|| Fault::bug("an `events` of a region that has ended"))?;
        self.take_or_wait(instance, index, node, (frame, node.origin), inputs, pos, None)
    }

    /// A structure that waited is woken: by an event, or by the time of its `timeout` arm.
    pub(in crate::run) fn events_resume(&mut self, task: TaskId) -> Result<(), Halt> {
        let Some(Task { instance, node: index, pos, state }) = self.take_task(task) else { return Ok(()) };
        let State::Channel(wait) = state else { return Ok(()) };
        self.channel_waits = self.channel_waits.saturating_sub(1);
        let On::Events { key, notifiers, inputs, until, timed_out } = wait.on else { return Ok(()) };
        self.release_values(&inputs);
        // The entries it leaves with its notifiers count as ended; those of a timeout, `time_out` counted.
        if !timed_out {
            for notifier in notifiers {
                self.notifier_entry_left(notifier);
            }
        }
        let found = self.instance(instance).and_then(|found| found.region.nodes.get(index as usize));
        let Some(node) = found else { return Err(self.halt(instance, index, Fault::bug("an `events` of a region that has ended"))) };
        let result = if timed_out {
            // Its `timeout` arm runs when no event came (spec 6.5): one that came before it resumed is taken first.
            let taken = match &node.kind {
                NodeKind::Events { arms } => self.take_event(key, arms, &inputs),
                _ => None,
            };
            match (taken, timeout_arm(node)) {
                (Some((arm, event)), _) => self.start_event_arm(instance, index, node, pos, arm, Some(event), inputs),
                (None, Some(arm)) => self.start_event_arm(instance, index, node, pos, arm, None, inputs),
                (None, None) => Err(Fault::bug("an `events` woken by the timeout of no arm")),
            }
        } else {
            self.take_or_wait(instance, index, node, key, inputs, pos, until)
        };
        result.map_err(|fault| self.halt(instance, index, fault))
    }

    #[allow(clippy::too_many_arguments)]
    fn take_or_wait(
        &mut self,
        instance: InstanceId,
        index: u32,
        node: &'p Node,
        key: (FrameId, Id),
        inputs: Vec<Value>,
        pos: Pos,
        until: Option<i64>,
    ) -> Result<(), Fault> {
        let NodeKind::Events { arms } = &node.kind else { return Err(Fault::bug("an `events` that is no `events`")) };
        if let Some((arm, event)) = self.take_event(key, arms, &inputs) {
            return self.start_event_arm(instance, index, node, pos, arm, Some(event), inputs);
        }
        // The time of its `timeout` arm, from its first wait.
        let mut timeout = None;
        if let Some(arm) = timeout_arm(node) {
            let at = labcraft_ir::sources(arms).nth(arm).flatten().and_then(EventSource::input);
            let duration = match at.and_then(|at| inputs.get(at as usize)) {
                Some(Value::Duration(ns)) => *ns,
                _ => return Err(Fault::bug("the `timeout` of an `events` that is no duration")),
            };
            let left = until.map_or(duration, |until| until.saturating_sub(self.now));
            if left <= 0 {
                return self.start_event_arm(instance, index, node, pos, arm, None, inputs);
            }
            timeout = Some(left);
        }
        let until = match timeout {
            Some(left) => Some(self.wake_at(left)?),
            None => None,
        };
        let notifiers: Vec<usize> = labcraft_ir::sources(arms).filter_map(|source| notifier_of(source, &inputs)).collect();
        // What it was given counts in the memory of the run while it waits, as what a loop keeps does.
        for (at, value) in inputs.iter().enumerate() {
            if !self.memory.hold(value) {
                for held in inputs.iter().take(at) {
                    self.memory.release(held);
                }
                return Err(memory_fault("what an `events` keeps while it waits", crate::value::logical_size(value)));
            }
        }
        let wait = ChannelWait::events(On::Events { key, notifiers, inputs, until, timed_out: false }, &node.skip);
        self.wait_on(instance, index, pos, wait, timeout)
    }

    /// The oldest event that waits for this structure, taken: the first of its queue, or the last send of one of its notifiers
    /// that it has not seen, whichever came first. The arm of its source and the event.
    fn take_event(&mut self, key: (FrameId, Id), arms: &[Arm], inputs: &[Value]) -> Option<(usize, (Value, Option<u64>))> {
        let queue = self.event_queues.get(&key)?;
        let mut best: Option<(u64, Taken)> = queue.kept.front().map(|kept| (kept.order, Taken::Kept));
        for (arm, source) in labcraft_ir::sources(arms).enumerate() {
            let Some(notifier) = notifier_of(source, inputs) else { continue };
            // Its count and its order only: the value is cloned for the send taken alone.
            let Some((sends, order)) = self.sends_of(notifier) else { continue };
            let unseen = match queue.seen.get(arm).copied().flatten() {
                Some((on, seen)) if on == notifier => sends > seen,
                // A notifier it has not read yet: a send since the start of the call is an event.
                _ => sends > 0 && order > queue.since,
            };
            if unseen && best.as_ref().is_none_or(|(best, _)| order < *best) {
                best = Some((order, Taken::Notifier { arm, notifier, sends }));
            }
        }
        let (_, taken) = best?;
        match taken {
            Taken::Kept => {
                let kept = self.event_queues.get_mut(&key)?.kept.pop_front()?;
                // The arm holds it from now on.
                self.memory.release(&kept.value);
                Some((kept.arm, (kept.value, kept.from)))
            }
            Taken::Notifier { arm, notifier, sends } => {
                let last = self.last_send(notifier)?;
                // The structure has seen it, by every arm that reads that notifier under another name (spec 6.5).
                if let Some(queue) = self.event_queues.get_mut(&key) {
                    for (seen, source) in queue.seen.iter_mut().zip(labcraft_ir::sources(arms)) {
                        if notifier_of(source, inputs) == Some(notifier) {
                            *seen = Some((notifier, sends));
                        }
                    }
                }
                Some((arm, (last.value, last.from)))
            }
        }
    }

    /// The arm of a source runs, given the event it took (none for its `timeout`) and what enters the structure.
    #[allow(clippy::too_many_arguments)]
    fn start_event_arm(
        &mut self,
        instance: InstanceId,
        index: u32,
        node: &'p Node,
        pos: Pos,
        arm: usize,
        event: Option<(Value, Option<u64>)>,
        inputs: Vec<Value>,
    ) -> Result<(), Fault> {
        let NodeKind::Events { arms } = &node.kind else { return Err(Fault::bug("an `events` that is no `events`")) };
        let taken = arms.get(arm).ok_or_else(|| Fault::bug("an arm that its `events` has not"))?;
        let source = labcraft_ir::sources(arms).nth(arm).flatten().ok_or_else(|| Fault::bug("an arm of `events` without its source"))?;
        let own = labcraft_ir::own_inputs(arms);
        let found = self.instance(instance).ok_or_else(|| Fault::bug("an arm of a region that has ended"))?;
        let (frame, iter, loops) = (found.frame, Rc::clone(&found.iter), found.loops.clone());
        let number = self.frame(frame).map_or(0, |frame| frame.number);
        let heard = event.as_ref().map(|(value, from)| EventValue { value, from: *from });
        self.observer.event_arm(self.now, number, node, &iter, arm, heard, &Described(&self.natives));
        let mut args = Vec::with_capacity(taken.region.args.len());
        if let (true, Some((value, _))) = (source.binds(), event) {
            args.push(value);
        }
        args.extend(inputs.into_iter().skip(own));
        let task = self.new_task(Task { instance, node: index, pos: Rc::clone(&pos), state: State::Arm });
        self.new_instance(&taken.region, args, frame, pos, iter, loops, Parent::Task(task))?;
        Ok(())
    }

    /// The names of the sources of an `events` other than its `timeout`, in the order of its arms (commands.md 7, `waits`).
    pub(in crate::run) fn event_sources(&self, function: FunctionId, node: &Node) -> Vec<Name> {
        self.event_sources_all(function, node).into_iter().flatten().collect()
    }

    /// By arm of an `events`: the name of its source, none for its `timeout`.
    fn event_sources_all(&self, function: FunctionId, node: &Node) -> Vec<Option<Name>> {
        let NodeKind::Events { arms } = &node.kind else { return Vec::new() };
        let elements = self.program.functions.get(function.0 as usize).map_or(&[][..], |function| function.elements.as_slice());
        labcraft_ir::sources(arms)
            .map(|source| match source? {
                EventSource::Element { element, .. } => elements.get(element.0 as usize).map(|element| element.name),
                EventSource::Notifier { name, .. } => Some(name),
                EventSource::Timeout { .. } => None,
            })
            .collect()
    }
}

/// The notifier that the source of an arm reads, by its input among what enters the structure.
fn notifier_of(source: Option<EventSource>, inputs: &[Value]) -> Option<usize> {
    match source {
        Some(EventSource::Notifier { input, .. }) => inputs.get(input as usize).and_then(index_of),
        _ => None,
    }
}

/// The index of the `timeout` arm of an `events`, if it has one.
fn timeout_arm(node: &Node) -> Option<usize> {
    let NodeKind::Events { arms } = &node.kind else { return None };
    labcraft_ir::sources(arms).position(|source| matches!(source, Some(EventSource::Timeout { .. })))
}
