//! The queues and the notifiers of a run (spec 8.3, A.5; `docs/architecture.md` 14.2). Each is an entry of a table of the
//! run, by the number its handle carries. A call that cannot go on waits in the table, as a call waits for a lock
//! (`locks.rs`): a task that is neither ready nor asleep, which what frees it makes ready at the time of the run, in the
//! global order. A timeout is a sleeper of its own heap: the first of the two that comes takes the task out of the other, so
//! that it never runs twice. An `events` that waits for an event waits here too (`events.rs`): on its queue, on the notifiers it
//! names, and among the timeouts for its `timeout` arm. Nothing here depends on a thread (D-22).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use labcraft_graph::Id;
use labcraft_ir::{FunctionId, Skip, Static};
use labcraft_types::{Name, TyId};

use super::locks::LockWaiter;
use super::{FrameId, Halt, Machine, Ready, State, Task, TaskId, memory_fault};
use crate::fault::{Fault, FaultCode};
use crate::primitives::{Call, outputs_on_error};
use crate::run::position::{Pos, compare};
use crate::run::{MadeAt, OpenQueue, WaitAt, WaitFor};
use crate::value::{Channel, Value};

/// What a queue or a notifier counts in the memory of the run, besides what it holds (spec 8.3, *proposed*): the capacity
/// of a queue reserves nothing.
pub(in crate::run) const CHANNEL_COST: u64 = 256;

/// The most waits that the message of `LC8010` names (cli.md, *proposed*); `waits` of the report names them all.
const NAMED_WAITS: usize = 16;

const TIMEOUT: &str = "queue.timeout";
const CLOSED: &str = "queue.closed";
const FULL: &str = "this queue stayed full until the timeout of this call";
const EMPTY: &str = "this queue stayed empty until the timeout of this call";
const DRAINED: &str = "this queue is closed, and every value it held was taken";

pub(in crate::run) struct QueueEntry {
    capacity: usize,
    values: VecDeque<Value>,
    closed: bool,
    /// The calls of `queue.dequeue` that wait for a value: never while it holds one.
    readers: BinaryHeap<LockWaiter>,
    /// The calls of `queue.enqueue` that wait for room: never while it has some.
    writers: BinaryHeap<LockWaiter>,
    /// How many of `readers` and `writers` a timeout ended, which are dropped when they are half of them, so that the
    /// timeouts of a busy queue cost no more than its waits.
    stale: usize,
    made: MadeAt,
    /// How many values it holds, for whoever watches the run (`QueueStore`).
    depth: Option<Arc<AtomicU64>>,
}

impl QueueEntry {
    fn items(&self) -> u64 {
        u64::try_from(self.values.len()).unwrap_or(u64::MAX)
    }

    /// Says how many values it holds now, after each change of them.
    fn tell(&self) {
        if let Some(depth) = &self.depth {
            depth.store(self.items(), Ordering::Relaxed);
        }
    }
}

pub(in crate::run) struct NotifierEntry {
    value: Value,
    /// How many `notifier.send` it received.
    sends: u64,
    /// When its last send came, and in what order among the events of an `events` (spec 6.5); the number of the `ran` of that
    /// `notifier.send` in the trace, once known.
    sent_at: i64,
    sent_order: u64,
    from: Option<u64>,
    /// The calls of `notifier.wait` that wait for its next send, with the number of their wait.
    waiters: Vec<(TaskId, u64)>,
    /// How many of `waiters` a timeout ended, as for a queue.
    stale: usize,
    made: MadeAt,
}

/// What a `notifier.wait` node remembers in the frame of its call (spec 8.3): by its node and the iterations of the
/// `for parallel` around it, the notifier it last read and how many sends of it it had seen.
pub(in crate::run) type SeenKey = (Name, Rc<[u64]>);

/// What a waiting call waits on.
pub(in crate::run) enum On {
    /// `queue.enqueue`, with the value it puts once there is room.
    Enqueue {
        queue: usize,
        value: Value,
    },
    Dequeue {
        queue: usize,
    },
    /// `notifier.wait`, with what its node remembers, in that frame.
    Wait {
        notifier: usize,
        frame: FrameId,
        key: SeenKey,
    },
    /// An `events` (spec 6.5), by its frame and its node: the notifiers it names, its inputs, held while it waits, when its
    /// `timeout` arm runs, and whether that time came.
    Events {
        key: (FrameId, Id),
        notifiers: Vec<usize>,
        inputs: Vec<Value>,
        until: Option<i64>,
        timed_out: bool,
    },
}

/// The last send of a notifier that an `events` takes (spec 6.5): its value and the `ran` of its `notifier.send`.
pub(in crate::run) struct LastSend {
    pub(in crate::run) value: Value,
    pub(in crate::run) from: Option<u64>,
}

impl On {
    fn queue(&self) -> Option<usize> {
        match self {
            On::Enqueue { queue, .. } | On::Dequeue { queue } => Some(*queue),
            On::Wait { .. } | On::Events { .. } => None,
        }
    }

    fn writes(&self) -> bool {
        matches!(self, On::Enqueue { .. })
    }
}

pub(in crate::run) struct ChannelWait<'p> {
    pub(in crate::run) on: On,
    /// The number of its timeout among the timeouts, when it has one.
    sleeper: Option<u64>,
    /// The number of its entry in the waiters of its queue or notifier: an entry of another number is not this wait.
    waiter: u64,
    skip: &'p Skip,
    output_types: Vec<TyId>,
    /// Its outputs, once a send, a value, room, a close or its timeout gave them; a fault when the memory of the run
    /// refused what freed it, which it raises as it resumes.
    given: Option<Result<Vec<Value>, Fault>>,
}

impl<'p> ChannelWait<'p> {
    /// The wait of an `events`, which gives no outputs: what frees it is looked at as it resumes.
    pub(in crate::run) fn events(on: On, skip: &'p Skip) -> Self {
        ChannelWait { on, sleeper: None, waiter: 0, skip, output_types: Vec::new(), given: None }
    }
}

/// How a call ends at once, or whether it waits.
enum Now {
    Done(Vec<Value>),
    /// It fails with an error of this category; `notifier.wait` gives the value its notifier holds.
    Fail(&'static str, String, Option<Value>),
    Wait(On, Option<i64>),
}

/// A task that waits, where it is in the global order.
struct Waiting {
    pos: Pos,
    instance: usize,
    node: u32,
    at: WaitAt,
}

impl<'p> Machine<'p, '_> {
    /// A primitive of `queue` or `notifier` (spec A.5), which can change another task: an operation of the scheduler, as
    /// taking a lock is. `Ok(Some)` is a fault already located.
    pub(in crate::run) fn channel_call(
        &mut self,
        (instance, node, pos): (usize, u32, Pos),
        queue: bool,
        name: &str,
        call: &Call<'p>,
        skip: &'p Skip,
    ) -> Result<Option<Halt>, Fault> {
        let inputs = &call.inputs;
        let now = if queue { self.queue_call(instance, node, name, inputs)? } else { self.notifier_call(instance, node, name, call)? };
        let outputs = match now {
            Now::Done(outputs) => outputs,
            Now::Fail(category, message, value) => {
                let error = self.error_at(instance, node, category, 0, message);
                self.failed(skip, inputs, &call.output_types, error, value)?
            }
            Now::Wait(on, timeout) => {
                let wait = ChannelWait { on, sleeper: None, waiter: 0, skip, output_types: call.output_types.clone(), given: None };
                self.wait_on(instance, node, pos, wait, timeout)?;
                return Ok(None);
            }
        };
        Ok(self.finish(instance, node, outputs, false).err())
    }

    fn queue_call(&mut self, instance: usize, node: u32, name: &str, inputs: &[Value]) -> Result<Now, Fault> {
        if name == "new" {
            let Some(Value::I32(capacity)) = inputs.first() else { return Err(Fault::bug("`queue.new` without its capacity")) };
            if *capacity < 1 {
                let message = format!("the capacity of a queue is from 1 to 2147483647, and this one is {capacity}");
                return Ok(Now::Fail("queue.invalid_capacity", message, None));
            }
            if !self.memory.charge(CHANNEL_COST) {
                return Err(memory_fault("this queue", CHANNEL_COST));
            }
            let made = self.made_at(instance, node);
            let capacity = usize::try_from(*capacity).unwrap_or(usize::MAX);
            let depth = self.settings.queues.as_ref().map(|store| store.open(self.queues.len(), made.clone(), capacity));
            let entry = QueueEntry {
                capacity,
                values: VecDeque::new(),
                closed: false,
                readers: BinaryHeap::new(),
                writers: BinaryHeap::new(),
                stale: 0,
                made,
                depth,
            };
            self.queues.push(entry);
            return Ok(Now::Done(vec![Value::Channel(Channel::of_index(self.queues.len().saturating_sub(1))), Value::NONE]));
        }
        let index = inputs.first().and_then(index_of).filter(|index| *index < self.queues.len());
        let Some(index) = index else {
            // `queue.close` is `always`: an error it received goes on in preference to its own (spec 7.2).
            if let Some(received) = received_error(inputs).filter(|_| name == "close") {
                return Ok(Now::Done(vec![received]));
            }
            return Ok(Now::Fail("core.invalid_queue", "this queue is the default of a queue, which no `queue.new` made".to_owned(), None));
        };
        match name {
            "enqueue" => {
                let (Some(value), Some(timeout)) = (inputs.get(1), inputs.get(2)) else {
                    return Err(Fault::bug("`queue.enqueue` without its inputs"));
                };
                let timeout = timeout_of(timeout)?;
                let (closed, room) = self.queues.get(index).map_or((true, false), |entry| (entry.closed, entry.values.len() < entry.capacity));
                if closed {
                    return Ok(Now::Fail(CLOSED, "this queue is closed: nothing more goes into it".to_owned(), None));
                }
                // A reader that waited takes the value at this time.
                if self.give_value(index, value) {
                    return Ok(Now::Done(vec![Value::NONE]));
                }
                if room {
                    self.put(index, value.clone())?;
                    return Ok(Now::Done(vec![Value::NONE]));
                }
                if timeout.is_some_and(|ns| ns <= 0) {
                    return Ok(Now::Fail(TIMEOUT, FULL.to_owned(), None));
                }
                Ok(Now::Wait(On::Enqueue { queue: index, value: value.clone() }, timeout))
            }
            "dequeue" => {
                let timeout = timeout_of(inputs.get(1).ok_or_else(|| Fault::bug("`queue.dequeue` without its timeout"))?)?;
                if let Some(value) = self.take_value(index) {
                    return Ok(Now::Done(vec![value, Value::NONE]));
                }
                if self.queues.get(index).is_some_and(|entry| entry.closed) {
                    return Ok(Now::Fail(CLOSED, DRAINED.to_owned(), None));
                }
                if timeout.is_some_and(|ns| ns <= 0) {
                    return Ok(Now::Fail(TIMEOUT, EMPTY.to_owned(), None));
                }
                Ok(Now::Wait(On::Dequeue { queue: index }, timeout))
            }
            "close" => {
                self.close(index);
                Ok(Now::Done(vec![received_error(inputs).unwrap_or(Value::NONE)]))
            }
            _ => Err(Fault::bug(format!("`queue.{name}`, which the runtime does not know"))),
        }
    }

    fn notifier_call(&mut self, instance: usize, node: u32, name: &str, call: &Call<'p>) -> Result<Now, Fault> {
        let inputs = &call.inputs;
        if name == "new" {
            let value = inputs.first().cloned().ok_or_else(|| Fault::bug("`notifier.new` without its value"))?;
            if !self.memory.charge(CHANNEL_COST) {
                return Err(memory_fault("this notifier", CHANNEL_COST));
            }
            if !self.memory.hold(&value) {
                self.memory.refund(CHANNEL_COST);
                return Err(memory_fault("this notifier", crate::value::logical_size(&value)));
            }
            let made = self.made_at(instance, node);
            self.notifiers.push(NotifierEntry { value, sends: 0, sent_at: 0, sent_order: 0, from: None, waiters: Vec::new(), stale: 0, made });
            return Ok(Now::Done(vec![Value::Channel(Channel::of_index(self.notifiers.len().saturating_sub(1)))]));
        }
        let found = inputs.first().and_then(index_of).and_then(|index| Some((index, self.notifiers.get(index)?)));
        let Some((index, entry)) = found else {
            if name == "latest" {
                // It never fails: the default of its value (spec A.5).
                let Some(Static::Default(id)) = call.statics.first() else { return Err(Fault::bug("`notifier.latest` without its default")) };
                return Ok(Now::Done(vec![crate::convert::constant(self.env(), *id)?]));
            }
            return Ok(Now::Fail(
                "core.invalid_notifier",
                "this notifier is the default of a notifier, which no `notifier.new` made".to_owned(),
                None,
            ));
        };
        let (value, sends) = (entry.value.clone(), entry.sends);
        match name {
            "send" => {
                let sent = inputs.get(1).cloned().ok_or_else(|| Fault::bug("`notifier.send` without its value"))?;
                self.send(index, sent)?;
                // The `ran` of this node, which `finish` writes next, is what an event of it comes from (commands.md 8).
                self.sent = Some(index);
                Ok(Now::Done(vec![Value::NONE]))
            }
            "latest" => Ok(Now::Done(vec![value])),
            "wait" => {
                let timeout = timeout_of(inputs.get(1).ok_or_else(|| Fault::bug("`notifier.wait` without its timeout"))?)?;
                let (frame, key) = self.seen_key(instance, node)?;
                let seen = self.frame(frame).and_then(|found| found.seen.get(&key)).filter(|(on, _)| *on == index).map_or(0, |(_, count)| *count);
                // From now on, what it has seen is what the notifier holds.
                self.remember(frame, key.clone(), index, sends);
                if sends > seen {
                    return Ok(Now::Done(vec![value, Value::NONE]));
                }
                if timeout.is_some_and(|ns| ns <= 0) {
                    let message = "no value was sent to this notifier that this node had not seen".to_owned();
                    return Ok(Now::Fail("notifier.timeout", message, Some(value)));
                }
                Ok(Now::Wait(On::Wait { notifier: index, frame, key }, timeout))
            }
            _ => Err(Fault::bug(format!("`notifier.{name}`, which the runtime does not know"))),
        }
    }

    fn made_at(&self, instance: usize, node: u32) -> MadeAt {
        let found = self.instance(instance);
        let function = found.and_then(|found| self.frame(found.frame)).map_or(FunctionId(0), |frame| frame.function);
        let node = found.and_then(|found| found.region.nodes.get(node as usize));
        MadeAt { function, node: node.map(|node| node.name), origin: node.map(|node| node.origin) }
    }

    /// What a `notifier.wait` node remembers its reads by: its frame, its node and the iterations of the `for parallel`
    /// around it, in its function.
    fn seen_key(&self, instance: usize, node: u32) -> Result<(FrameId, SeenKey), Fault> {
        let found = self.instance(instance).ok_or_else(|| Fault::bug("a node of a region that has ended"))?;
        let name = found.region.nodes.get(node as usize).map(|node| node.name).ok_or_else(|| Fault::bug("no such node"))?;
        let function = self.frame(found.frame).map(|frame| frame.function);
        let mut parallel = Vec::new();
        let mut at = found.loops.as_ref();
        while let Some(link) = at.filter(|link| Some(link.function) == function) {
            if link.parallel {
                parallel.push(link.iteration);
            }
            at = link.parent.as_ref();
        }
        parallel.reverse();
        Ok((found.frame, (name, Rc::from(parallel))))
    }

    fn remember(&mut self, frame: FrameId, key: SeenKey, notifier: usize, sends: u64) {
        if let Some(found) = self.frames.get_mut(frame).and_then(Option::as_mut) {
            found.seen.insert(key, (notifier, sends));
        }
    }

    /// A value that goes into a queue counts in the memory of the run until it leaves it.
    fn put(&mut self, index: usize, value: Value) -> Result<(), Fault> {
        if !self.memory.hold(&value) {
            return Err(memory_fault("this queue", crate::value::logical_size(&value)));
        }
        if let Some(entry) = self.queues.get_mut(index) {
            entry.values.push_back(value);
            entry.tell();
        }
        Ok(())
    }

    /// The first value of a queue, if it holds one; the writer that has waited the longest then puts its own.
    fn take_value(&mut self, index: usize) -> Option<Value> {
        let value = self.queues.get_mut(index)?.values.pop_front()?;
        self.memory.release(&value);
        while let Some(writer) = self.queues.get_mut(index).and_then(|entry| entry.writers.pop()) {
            if !self.live(writer.task, writer.seq) {
                self.forget_stale(index);
                continue;
            }
            // The room is there: the value it held while it waited goes in, still counted.
            let moved = match self.wait_mut(writer.task).map(|wait| &mut wait.on) {
                Some(On::Enqueue { value, .. }) => std::mem::replace(value, Value::NONE),
                _ => continue,
            };
            if let Some(entry) = self.queues.get_mut(index) {
                entry.values.push_back(moved);
            }
            self.resolve(writer.task, Ok(vec![Value::NONE]));
            break;
        }
        // Once, after the value of a writer took the room, so that a full queue is not seen with room it does not have.
        if let Some(entry) = self.queues.get(index) {
            entry.tell();
        }
        Some(value)
    }

    /// A value for the reader of a queue that has waited the longest, if one waits.
    fn give_value(&mut self, index: usize, value: &Value) -> bool {
        while let Some(reader) = self.queues.get_mut(index).and_then(|entry| entry.readers.pop()) {
            if self.live(reader.task, reader.seq) {
                self.resolve(reader.task, Ok(vec![value.clone(), Value::NONE]));
                return true;
            }
            self.forget_stale(index);
        }
        false
    }

    /// Nothing more comes (spec 8.3): every writer that waits fails with `queue.closed`, and so does every reader, since a
    /// reader waits only on an empty queue. Closing a closed queue does nothing.
    fn close(&mut self, index: usize) {
        let Some(entry) = self.queues.get_mut(index).filter(|entry| !entry.closed) else { return };
        entry.closed = true;
        if let Some(store) = &self.settings.queues {
            store.close(index);
        }
        let mut waiting: Vec<LockWaiter> = std::mem::take(&mut entry.writers).into_vec();
        waiting.extend(std::mem::take(&mut entry.readers).into_vec());
        waiting.sort_by(|a, b| b.cmp(a));
        waiting.retain(|waiter| self.live(waiter.task, waiter.seq));
        for waiter in waiting {
            let writes = self.wait_of(waiter.task).is_some_and(|wait| wait.on.writes());
            let message = if writes { "this queue was closed while this call waited for room" } else { DRAINED };
            self.fail_waiter(waiter.task, CLOSED, message.to_owned(), None);
        }
    }

    /// A new value, which every `notifier.wait` that waits on it receives (spec 8.3).
    fn send(&mut self, index: usize, value: Value) -> Result<(), Fault> {
        if !self.memory.hold(&value) {
            return Err(memory_fault("this notifier", crate::value::logical_size(&value)));
        }
        let Some(entry) = self.notifiers.get_mut(index) else { return Err(Fault::bug("a notifier that its table does not hold")) };
        let old = std::mem::replace(&mut entry.value, value.clone());
        entry.sends = entry.sends.saturating_add(1);
        entry.sent_at = self.now;
        self.seq = self.seq.wrapping_add(1);
        entry.sent_order = self.seq;
        entry.from = None;
        let sends = entry.sends;
        let waiters = std::mem::take(&mut entry.waiters);
        entry.stale = 0;
        self.memory.release(&old);
        let waiters: Vec<TaskId> = waiters.into_iter().filter(|(task, seq)| self.live(*task, *seq)).map(|(task, _)| task).collect();
        for task in waiters {
            match self.wait_of(task).map(|wait| &wait.on) {
                Some(On::Wait { frame, key, .. }) => {
                    let (frame, key) = (*frame, key.clone());
                    self.remember(frame, key, index, sends);
                }
                // It takes what came as it resumes: the oldest event, which this send may not be.
                Some(On::Events { .. }) => {
                    self.resolve(task, Ok(Vec::new()));
                    continue;
                }
                _ => {}
            }
            self.resolve(task, Ok(vec![value.clone(), Value::NONE]));
        }
        Ok(())
    }

    /// The last send of a notifier, none for one that no `notifier.new` made.
    pub(in crate::run) fn last_send(&self, index: usize) -> Option<LastSend> {
        let entry = self.notifiers.get(index)?;
        Some(LastSend { value: entry.value.clone(), from: entry.from })
    }

    /// How many sends a notifier had, and the order of its last one, without its value.
    pub(in crate::run) fn sends_of(&self, index: usize) -> Option<(u64, u64)> {
        self.notifiers.get(index).map(|entry| (entry.sends, entry.sent_order))
    }

    /// The number of the `ran` of the `notifier.send` that gave this notifier its last value, in the trace.
    pub(in crate::run) fn sent_from(&mut self, index: usize, from: Option<u64>) {
        if let Some(entry) = self.notifiers.get_mut(index) {
            entry.from = from;
        }
    }

    /// A call that waits in its table, and among the timeouts until its own when it has one: a timeout past the end of the
    /// clock is `LC8007`, as for `time.wait`.
    pub(in crate::run) fn wait_on(
        &mut self,
        instance: usize,
        node: u32,
        pos: Pos,
        mut wait: ChannelWait<'p>,
        timeout: Option<i64>,
    ) -> Result<(), Fault> {
        let wake = timeout.map(|ns| self.wake_at(ns)).transpose()?;
        // The value a writer waits to put counts while it waits, as it will in the queue (spec 8.3).
        if let On::Enqueue { value, .. } = &wait.on
            && !self.memory.hold(value)
        {
            return Err(memory_fault("this queue", crate::value::logical_size(value)));
        }
        if wake.is_some() {
            self.seq = self.seq.wrapping_add(1);
            wait.sleeper = Some(self.seq);
        }
        let (on_queue, writes, notifier) =
            (wait.on.queue(), wait.on.writes(), if let On::Wait { notifier, .. } = wait.on { Some(notifier) } else { None });
        let events = match &wait.on {
            On::Events { key, notifiers, .. } => Some((*key, notifiers.clone())),
            _ => None,
        };
        let sleeper = wait.sleeper;
        let task = self.new_task(Task { instance, node, pos: Rc::clone(&pos), state: State::Channel(Box::new(wait)) });
        self.channel_waits += 1;
        if let (Some(wake), Some(seq)) = (wake, sleeper) {
            self.timeouts.push(Reverse((wake, seq, task)));
        }
        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        if let Some(wait) = self.wait_mut(task) {
            wait.waiter = seq;
        }
        let waiter = LockWaiter { since: self.now, pos, seq, task };
        if let Some(entry) = on_queue.and_then(|queue| self.queues.get_mut(queue)) {
            if writes { entry.writers.push(waiter) } else { entry.readers.push(waiter) }
        } else if let Some(entry) = notifier.and_then(|notifier| self.notifiers.get_mut(notifier)) {
            entry.waiters.push((task, seq));
        } else if let Some((key, notifiers)) = events {
            for notifier in notifiers {
                if let Some(entry) = self.notifiers.get_mut(notifier) {
                    entry.waiters.push((task, seq));
                }
            }
            self.wait_for_events(key, task, seq);
        }
        Ok(())
    }

    /// Whether the entry `seq` of a table is the wait of `task`, which nothing freed yet.
    pub(in crate::run) fn live(&self, task: TaskId, seq: u64) -> bool {
        self.wait_of(task).is_some_and(|wait| wait.waiter == seq && wait.given.is_none())
    }

    fn wait_of(&self, task: TaskId) -> Option<&ChannelWait<'p>> {
        match self.task(task).map(|task| &task.state) {
            Some(State::Channel(wait)) => Some(wait),
            _ => None,
        }
    }

    fn wait_mut(&mut self, task: TaskId) -> Option<&mut ChannelWait<'p>> {
        match self.task_mut(task).map(|task| &mut task.state) {
            Some(State::Channel(wait)) => Some(wait),
            _ => None,
        }
    }

    /// A waiting call that something freed: its outputs are given, and it is ready at this time, in the global order. Its
    /// timeout no longer wakes it.
    pub(in crate::run) fn resolve(&mut self, task: TaskId, given: Result<Vec<Value>, Fault>) {
        let Some(wait) = self.wait_mut(task).filter(|wait| wait.given.is_none()) else { return };
        wait.given = Some(given);
        if wait.sleeper.take().is_some() {
            self.stale_timeouts += 1;
            // Half of the timeouts ended first: they go, so that a busy loop does not pile them up behind a live one.
            if self.stale_timeouts > 64 && self.stale_timeouts * 2 > self.timeouts.len() {
                let kept: Vec<_> = std::mem::take(&mut self.timeouts)
                    .into_iter()
                    .filter(|Reverse((_, seq, task))| self.wait_of(*task).is_some_and(|wait| wait.sleeper == Some(*seq)))
                    .collect();
                self.timeouts = kept.into_iter().collect();
                self.stale_timeouts = 0;
            }
        }
        if let Some(pos) = self.task(task).map(|task| Rc::clone(&task.pos)) {
            self.push_ready(pos, Ready::Resume(task));
        }
    }

    /// A waiting call that fails with an error of `category`.
    fn fail_waiter(&mut self, task: TaskId, category: &'static str, message: String, value: Option<Value>) {
        let Some((instance, node)) = self.task(task).map(|task| (task.instance, task.node)) else { return };
        let Some((skip, types)) = self.wait_of(task).map(|wait| (wait.skip, wait.output_types.clone())) else { return };
        // A writer that fails gives back the value it held.
        if let Some(On::Enqueue { value, .. }) = self.wait_mut(task).map(|wait| &mut wait.on) {
            let value = std::mem::replace(value, Value::NONE);
            self.memory.release(&value);
        }
        let error = self.error_at(instance, node, category, 0, message);
        let given = self.failed(skip, &[], &types, error, value);
        self.resolve(task, given);
    }

    /// The outputs of a call of `queue` or `notifier` that fails: the defaults of its outputs and the error (spec 7.2), or
    /// for `notifier.wait` the value its notifier holds.
    fn failed(&self, skip: &Skip, inputs: &[Value], types: &[TyId], error: Value, value: Option<Value>) -> Result<Vec<Value>, Fault> {
        let host = crate::run::nodes::Quiet { room: self.memory.room() };
        let mut outputs = outputs_on_error(self.env(), skip, inputs, types, Some(error), &host)?;
        if let (Some(value), Some(first)) = (value, outputs.first_mut())
            && types.len() == 2
        {
            *first = value;
        }
        Ok(outputs)
    }

    /// The time of the next timeout of a call that still waits: those that something freed first are dropped.
    pub(in crate::run) fn next_timeout(&mut self) -> Option<i64> {
        while let Some(Reverse((wake, seq, task))) = self.timeouts.peek().copied() {
            if self.wait_of(task).is_some_and(|wait| wait.sleeper == Some(seq)) {
                return Some(wake);
            }
            self.timeouts.pop();
            self.stale_timeouts = self.stale_timeouts.saturating_sub(1);
        }
        None
    }

    /// The timeouts due now, once every node ready at this time has run: each call whose timeout came first leaves its
    /// table and fails (spec 8.3), and is ready at this time. Whether one was.
    pub(in crate::run) fn time_out(&mut self) -> bool {
        let mut any = false;
        while self.next_timeout().is_some_and(|wake| wake <= self.now) {
            let Some(Reverse((_, _, task))) = self.timeouts.pop() else { break };
            let Some(on) = self.wait_mut(task).map(|wait| {
                // Its timeout is spent: it is no longer among the timeouts.
                wait.sleeper = None;
                (wait.on.queue(), wait.on.writes())
            }) else {
                continue;
            };
            // An `events` runs its `timeout` arm (spec 6.5); the entries it leaves with its notifiers count as ended.
            if let Some(On::Events { timed_out, notifiers, .. }) = self.wait_mut(task).map(|wait| &mut wait.on) {
                *timed_out = true;
                let notifiers = notifiers.clone();
                self.resolve(task, Ok(Vec::new()));
                for notifier in notifiers {
                    self.notifier_entry_left(notifier);
                }
                any = true;
                continue;
            }
            // It fails first, so that the entry it leaves in its table counts as ended.
            match on {
                (Some(queue), writes) => {
                    self.fail_waiter(task, TIMEOUT, (if writes { FULL } else { EMPTY }).to_owned(), None);
                    self.queue_entry_left(queue);
                }
                (None, _) => {
                    let Some(On::Wait { notifier, .. }) = self.wait_of(task).map(|wait| &wait.on) else { continue };
                    let notifier = *notifier;
                    let value = self.notifiers.get(notifier).map(|entry| entry.value.clone());
                    let message = "no value was sent to this notifier before the timeout of this wait".to_owned();
                    self.fail_waiter(task, "notifier.timeout", message, value);
                    self.notifier_entry_left(notifier);
                }
            }
            any = true;
        }
        any
    }

    /// An entry that a timeout ended has left the table of a queue.
    fn forget_stale(&mut self, queue: usize) {
        if let Some(entry) = self.queues.get_mut(queue) {
            entry.stale = entry.stale.saturating_sub(1);
        }
    }

    /// A wait of a queue that its timeout ended: its entry stays until the entries ended so are half of them.
    fn queue_entry_left(&mut self, queue: usize) {
        let Some(entry) = self.queues.get_mut(queue) else { return };
        entry.stale += 1;
        if entry.stale * 2 <= entry.readers.len() + entry.writers.len() {
            return;
        }
        let (readers, writers) = (std::mem::take(&mut entry.readers), std::mem::take(&mut entry.writers));
        let readers: BinaryHeap<LockWaiter> = readers.into_iter().filter(|waiter| self.live(waiter.task, waiter.seq)).collect();
        let writers: BinaryHeap<LockWaiter> = writers.into_iter().filter(|waiter| self.live(waiter.task, waiter.seq)).collect();
        if let Some(entry) = self.queues.get_mut(queue) {
            (entry.readers, entry.writers, entry.stale) = (readers, writers, 0);
        }
    }

    /// A wait of a notifier that its timeout ended, as for a queue.
    pub(in crate::run) fn notifier_entry_left(&mut self, notifier: usize) {
        let Some(entry) = self.notifiers.get_mut(notifier) else { return };
        entry.stale += 1;
        if entry.stale * 2 <= entry.waiters.len() {
            return;
        }
        let waiters = std::mem::take(&mut entry.waiters);
        let waiters: Vec<(TaskId, u64)> = waiters.into_iter().filter(|(task, seq)| self.live(*task, *seq)).collect();
        if let Some(entry) = self.notifiers.get_mut(notifier) {
            (entry.waiters, entry.stale) = (waiters, 0);
        }
    }

    /// A waiting call that something freed goes on with its outputs.
    pub(in crate::run) fn channel_resume(&mut self, task: TaskId) -> Result<(), Halt> {
        if let Some(On::Events { .. }) = self.wait_of(task).map(|wait| &wait.on) {
            return self.events_resume(task);
        }
        let Some(Task { instance, node, state, .. }) = self.take_task(task) else { return Ok(()) };
        let State::Channel(wait) = state else { return Ok(()) };
        self.channel_waits = self.channel_waits.saturating_sub(1);
        match wait.given {
            Some(Ok(outputs)) => self.finish(instance, node, outputs, false),
            Some(Err(fault)) => Err(self.halt(instance, node, fault)),
            None => Err(self.halt(instance, node, Fault::bug("a wait resumed with nothing to give"))),
        }
    }

    /// `LC8010`: no task is ready or asleep, no setting is still to come, and tasks wait on a queue or a notifier (spec
    /// 8.3), at the first wait in the global order. `waits` of the report names them all.
    pub(in crate::run) fn deadlock(&mut self) -> Halt {
        let waiting = self.waiting();
        let named: Vec<String> = waiting.iter().take(NAMED_WAITS).map(|wait| self.wait_text(&wait.at)).collect();
        let mut message = format!("a deadlock: every task waits, and nothing can wake them (spec 8.3): {}", named.join("; "));
        if waiting.len() > NAMED_WAITS {
            message.push_str(&format!("; and {} others", waiting.len() - NAMED_WAITS));
        }
        let fault = Fault::new(FaultCode::Deadlock, message);
        let halt = match waiting.first() {
            Some(first) => self.halt(first.instance, first.node, fault),
            None => self.halt_at(None, fault),
        };
        self.waits = waiting.into_iter().map(|wait| wait.at).collect();
        halt
    }

    fn wait_text(&self, wait: &WaitAt) -> String {
        let function = |id: FunctionId| self.program.functions.get(id.0 as usize).map_or("?", |function| &*function.shown);
        let node = |name: Option<Name>| name.map_or("?", |name| self.names.resolve(name));
        let at = |made: &MadeAt| format!("`{}` of `{}`", node(made.node), function(made.function));
        let what = match &wait.what {
            WaitFor::Queue { made, full: true } => format!("waits for room in the queue {}, full", at(made)),
            WaitFor::Queue { made, full: false } => format!("waits for a value of the queue {}, empty", at(made)),
            WaitFor::Notifier { made } => format!("waits for a send of the notifier {}", at(made)),
            WaitFor::Lock { made } => format!("waits for the lock of the resource opened by {}", at(made)),
            WaitFor::Timeout { ns } => format!("sleeps {} ms more", ns / 1_000_000),
            WaitFor::Events { sources } => {
                let named: Vec<String> = sources.iter().map(|source| format!("`{}`", self.names.resolve(*source))).collect();
                format!("waits for an event of {}", named.join(", "))
            }
        };
        format!("`{}` of `{}` {what}", node(wait.node), function(wait.function))
    }

    /// Each task that waits now, in the global order (commands.md 7, `waits`).
    pub(in crate::run) fn waits_now(&self) -> Vec<WaitAt> {
        self.waiting().into_iter().map(|wait| wait.at).collect()
    }

    /// Each task that waits on a queue, a notifier or a lock, or sleeps in a `time.wait`, in the global order.
    fn waiting(&self) -> Vec<Waiting> {
        let mut found = Vec::new();
        let asleep: std::collections::HashMap<TaskId, i64> = self.sleepers.iter().map(|Reverse((wake, _, task))| (*task, *wake)).collect();
        for (id, task) in self.tasks.iter().enumerate() {
            let Some(task) = task else { continue };
            let what = match &task.state {
                State::Channel(wait) if wait.given.is_none() => match &wait.on {
                    On::Enqueue { queue, .. } | On::Dequeue { queue } => {
                        let Some(entry) = self.queues.get(*queue) else { continue };
                        WaitFor::Queue { made: entry.made.clone(), full: wait.on.writes() }
                    }
                    On::Wait { notifier, .. } => {
                        let Some(entry) = self.notifiers.get(*notifier) else { continue };
                        WaitFor::Notifier { made: entry.made.clone() }
                    }
                    On::Events { .. } => {
                        let Some(node) = self.instance(task.instance).and_then(|found| found.region.nodes.get(task.node as usize)) else {
                            continue;
                        };
                        let Some(function) = self.instance(task.instance).and_then(|found| self.frame(found.frame)).map(|frame| frame.function)
                        else {
                            continue;
                        };
                        WaitFor::Events { sources: self.event_sources(function, node) }
                    }
                },
                State::Locking(_) => match self.lock_waited(id) {
                    Some(made) => WaitFor::Lock { made },
                    None => continue,
                },
                State::Wait => match asleep.get(&id) {
                    Some(wake) => WaitFor::Timeout { ns: wake.saturating_sub(self.now) },
                    None => continue,
                },
                _ => continue,
            };
            let Some(instance) = self.instance(task.instance) else { continue };
            let function = self.frame(instance.frame).map_or(FunctionId(0), |frame| frame.function);
            let node = instance.region.nodes.get(task.node as usize).map(|node| node.name);
            let at = WaitAt { function, node, loops: super::loops_of(instance.loops.as_ref()), what };
            found.push(Waiting { pos: Rc::clone(&task.pos), instance: task.instance, node: task.node, at });
        }
        found.sort_by(|a, b| compare(&a.pos, &b.pos));
        found
    }

    /// The queues never closed, in the order they were made, with how many values each still holds.
    pub(in crate::run) fn open_queues(&self) -> Vec<OpenQueue> {
        self.queues
            .iter()
            .filter(|entry| !entry.closed)
            .map(|entry| OpenQueue { made: entry.made.clone(), items: entry.items(), capacity: u64::try_from(entry.capacity).unwrap_or(u64::MAX) })
            .collect()
    }

    /// The value a writer still waits to put, which counts in the memory of the run (`release_open`).
    pub(in crate::run) fn release_wait(&mut self, wait: &ChannelWait<'_>) {
        match &wait.on {
            On::Enqueue { value, .. } => self.memory.release(value),
            On::Events { inputs, .. } => self.release_values(inputs),
            On::Dequeue { .. } | On::Wait { .. } => {}
        }
    }

    /// The tables go with the run: what they held is given back to its memory.
    pub(in crate::run) fn release_channels(&mut self) {
        for entry in std::mem::take(&mut self.queues) {
            for value in &entry.values {
                self.memory.release(value);
            }
            self.memory.refund(CHANNEL_COST);
        }
        for entry in std::mem::take(&mut self.notifiers) {
            self.memory.release(&entry.value);
            self.memory.refund(CHANNEL_COST);
        }
    }
}

/// The index in its table of what a handle designates; none for an invalid handle.
pub(in crate::run) fn index_of(handle: &Value) -> Option<usize> {
    match handle {
        Value::Channel(channel) => channel.index(),
        _ => None,
    }
}

/// The error a call of an `always` primitive received on its `err`, its last input.
fn received_error(inputs: &[Value]) -> Option<Value> {
    inputs.last().filter(|value| value.as_error().is_some()).cloned()
}

/// A `timeout:` in nanoseconds; none when it was left unwired, which waits without bound (spec A.5).
fn timeout_of(value: &Value) -> Result<Option<i64>, Fault> {
    match value {
        Value::Duration(ns) => Ok(Some(*ns)),
        Value::ToTheEnd => Ok(None),
        _ => Err(Fault::bug("a timeout that is no duration")),
    }
}
