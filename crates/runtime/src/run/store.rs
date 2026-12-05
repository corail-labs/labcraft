//! The store of the panel (`docs/architecture.md`, 13.3): what the panel of the top-level call shows, kept by the run for whoever
//! watches it while it goes, without the trace. Per element, its last value, as a read of the program would see it, the time it
//! was set on the clock of the run, how, and a number that each change takes from one counter of the run; for a `chart`, the
//! values set that its history keeps, each with its number.
//!
//! The memory is that of one value per element and of the histories, whatever the rate of the program: a `ui.set` at 10 kHz
//! replaces a value and queues nothing. The run counts what the store holds in its memory (`LC8005`): it is given back the
//! values that the store lets go. One lock, which the run takes to write a change and a reader to copy what changed: neither
//! holds it longer than that, and the run never waits for a reader that is slow or gone.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use labcraft_ir::ElementId;

use super::SetBy;
use crate::value::{Value, logical_size};

/// The store of the panel of one run, shared by the run, which writes it, and its readers (`run.panel`, commands.md 9.9). A clone
/// is the same store. The readers keep it after the run ends, until the next run.
#[derive(Clone, Default)]
pub struct PanelStore(Arc<Mutex<Store>>);

impl std::fmt::Debug for PanelStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PanelStore").field(&self.lock().seq).finish()
    }
}

#[derive(Default)]
struct Store {
    /// The number of the last change: what a read gives as the `since` of the next one.
    seq: u64,
    ended: bool,
    /// The number of the top-level call, as the trace names its frame (commands.md 8).
    frame: u64,
    /// By [`ElementId`] of the top-level function; empty until its call starts.
    elements: Vec<Slot>,
}

#[derive(Default)]
struct Slot {
    /// What a read of the program sees; `None` for an element without a type.
    value: Option<Value>,
    /// On the clock of the run, in nanoseconds: `None` while it was never set.
    at: Option<i64>,
    by: Option<SetBy>,
    /// The number of its last change; that of its place in the panel for the value it starts with.
    seq: u64,
    history: Option<History>,
}

/// The values set of a `chart`, the newest last: as many as hold its `history:` points of each curve (spec 10).
struct History {
    /// Its `history:`, at least 1.
    keeps: usize,
    entries: VecDeque<Entry>,
    /// The points of all its entries.
    points: usize,
}

struct Entry {
    seq: u64,
    value: Value,
    /// The points it adds to each curve: one for a number, the items of an array or of each row, the samples of a waveform.
    points: usize,
}

/// What a read gives (commands.md 9.9): each element that changed after `since`, once, in the order of their changes.
#[derive(Clone, Debug, Default)]
pub struct PanelRead {
    /// The number of the last change the read saw: the `since` of the next one.
    pub seq: u64,
    /// The run ended, and the store holds its last values.
    pub ended: bool,
    /// The frame of the top-level call (commands.md 8).
    pub frame: u64,
    /// The read stopped before every change was copied: `elements` are the first ones.
    pub more: bool,
    pub elements: Vec<Changed>,
}

/// What a read counts for an element besides its values, for the bound of its copy.
const ELEMENT_SIZE: u64 = 64;

/// An element in a [`PanelRead`].
#[derive(Clone, Debug)]
pub struct Changed {
    pub element: ElementId,
    /// `None` for an element without a type, and for a `chart`, which gives its points.
    pub value: Option<Value>,
    /// `None` while it was never set.
    pub at: Option<i64>,
    pub by: Option<SetBy>,
    /// The number of its last change: a reader that stops after it goes on from there.
    pub seq: u64,
    /// For a `chart`, what its history added after `since`; `None` for another kind.
    pub points: Option<Points>,
}

/// What the history of a `chart` added after a `since` (commands.md 6.4, `run.panel`).
#[derive(Clone, Debug, Default)]
pub struct Points {
    /// The values set after `since` that the history still keeps, oldest first.
    pub added: Vec<Value>,
    /// They are its whole history, which a reader takes in place of what it held.
    pub from_start: bool,
    /// How many values set the history keeps now: a reader that adds `added` to what it held keeps as many of the last.
    pub kept: usize,
}

/// The points that a value set adds to each curve of a `chart` (spec 10): one for a number, the items of an array, each row of
/// an array of two dimensions, the samples of a waveform (`t0`, `dt`, `samples`).
fn points_of(value: &Value) -> usize {
    match value {
        Value::Array(items) => items.items().len(),
        Value::Grid(grid) => grid.shape().last().copied().unwrap_or(0),
        Value::Struct(fields) => fields.get(2).map_or(1, points_of),
        _ => 1,
    }
}

impl History {
    fn new(keeps: usize) -> History {
        History { keeps: keeps.max(1), entries: VecDeque::new(), points: 0 }
    }

    /// Adds a value set, and lets go of the oldest that its history no longer needs, into `gone`: those whose newer values hold
    /// `keeps` points without them, and past `keeps` values, which only values of no point (an empty array) reach.
    fn add(&mut self, seq: u64, value: Value, gone: &mut Vec<Value>) {
        let points = points_of(&value);
        self.points = self.points.saturating_add(points);
        self.entries.push_back(Entry { seq, value, points });
        while let Some(oldest) = self.entries.front()
            && self.entries.len() > 1
            && (self.points.saturating_sub(oldest.points) >= self.keeps || self.entries.len() > self.keeps)
        {
            self.points = self.points.saturating_sub(oldest.points);
            if let Some(entry) = self.entries.pop_front() {
                gone.push(entry.value);
            }
        }
    }
}

impl PanelStore {
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// As the top-level call starts, `frame` in the trace: each element with the value it starts with, and for a `chart` its
    /// history from that value. `elements` gives, by [`ElementId`], that value and the `history:` of a `chart`. What it held before is let go, into `gone`.
    pub(super) fn start(&self, frame: u64, elements: Vec<(Option<Value>, Option<usize>)>, gone: &mut Vec<Value>) {
        let mut store = self.lock();
        for slot in std::mem::take(&mut store.elements) {
            gone.extend(slot.value);
            gone.extend(slot.history.into_iter().flat_map(|history| history.entries.into_iter().map(|entry| entry.value)));
        }
        store.ended = false;
        store.frame = frame;
        // Each starts as a change of its own, in the order of the panel, so that a read from 0 gives them all.
        store.elements = (1_u64..)
            .zip(elements)
            .map(|(seq, (value, keeps))| {
                let history = keeps.map(|keeps| {
                    let mut history = History::new(keeps);
                    if let Some(value) = &value {
                        history.add(seq, value.clone(), gone);
                    }
                    history
                });
                Slot { value, at: None, by: None, seq, history }
            })
            .collect();
        store.seq = u64::try_from(store.elements.len()).unwrap_or(u64::MAX);
    }

    /// A value set at `at`, by `by`, which a read now sees; a `chart` adds it to its history. The values it lets go are given back
    /// in `gone`.
    pub(super) fn set(&self, element: ElementId, value: Value, at: i64, by: SetBy, gone: &mut Vec<Value>) {
        self.change(element, value, at, by, true, gone);
    }

    /// A press of a `button` taken by a read of the program at `at`: it shows `false` (decision of the owner, 2026-12-04).
    pub(super) fn take_press(&self, element: ElementId, at: i64, gone: &mut Vec<Value>) {
        self.change(element, Value::Bool(false), at, SetBy::Program, false, gone);
    }

    fn change(&self, element: ElementId, value: Value, at: i64, by: SetBy, added: bool, gone: &mut Vec<Value>) {
        let mut store = self.lock();
        let seq = store.seq.saturating_add(1);
        let Some(slot) = store.elements.get_mut(element.0 as usize) else {
            gone.push(value);
            return;
        };
        if let Some(history) = slot.history.as_mut().filter(|_| added) {
            history.add(seq, value.clone(), gone);
        }
        gone.extend(slot.value.replace(value));
        slot.at = Some(at);
        slot.by = Some(by);
        slot.seq = seq;
        store.seq = seq;
    }

    /// The run ended: the store holds its last values, which a reader still gets until the next run.
    pub fn end(&self) {
        self.lock().ended = true;
    }

    /// As the run ends: [`PanelStore::end`], and what the store holds is given in `gone`, since it no longer counts in the memory of
    /// the run, while the store keeps it for its readers.
    pub(super) fn close(&self, gone: &mut Vec<Value>) {
        let mut store = self.lock();
        store.ended = true;
        for slot in &store.elements {
            gone.extend(slot.value.clone());
            gone.extend(slot.history.iter().flat_map(|history| history.entries.iter().map(|entry| entry.value.clone())));
        }
    }

    /// What changed after `since`, each element once, in the order of their changes; with `since` 0, every element, those never
    /// set first, in the order of the panel. A copy, taken under the lock: the run is not held longer than that, and the copy
    /// stops past about `room` bytes of values, what an answer holds, after its first element (`more`).
    pub fn read(&self, since: u64, room: usize) -> PanelRead {
        let store = self.lock();
        // In the order of their changes: each change has its own number.
        let mut changed: Vec<(u64, usize)> =
            store.elements.iter().enumerate().filter(|(_, slot)| slot.seq > since).map(|(index, slot)| (slot.seq, index)).collect();
        changed.sort_unstable();
        let mut size = 0u64;
        let mut more = false;
        let mut elements = Vec::with_capacity(changed.len().min(1024));
        for (at, &(_, index)) in changed.iter().enumerate() {
            if at > 0 && size > u64::try_from(room).unwrap_or(u64::MAX) {
                more = true;
                break;
            }
            let Some(slot) = store.elements.get(index) else { continue };
            let element = Changed {
                element: ElementId(u32::try_from(index).unwrap_or(u32::MAX)),
                // A `chart` gives its points instead.
                value: if slot.history.is_some() { None } else { slot.value.clone() },
                at: slot.at,
                by: slot.by,
                seq: slot.seq,
                points: slot.history.as_ref().map(|history| {
                    let from_start = history.entries.front().is_none_or(|oldest| oldest.seq > since);
                    // In the order of their numbers: those after `since` are the last ones.
                    let first = history.entries.partition_point(|entry| entry.seq <= since);
                    let added = history.entries.range(first..).map(|entry| entry.value.clone()).collect();
                    Points { added, from_start, kept: history.entries.len() }
                }),
            };
            size = size.saturating_add(ELEMENT_SIZE).saturating_add(element.value.as_ref().map_or(0, logical_size));
            size = element.points.iter().flat_map(|points| &points.added).fold(size, |size, point| size.saturating_add(logical_size(point)));
            elements.push(element);
        }
        let (seq, ended, frame) = (store.seq, store.ended, store.frame);
        drop(store);
        PanelRead { seq, ended, frame, more, elements }
    }
}

#[cfg(test)]
mod tests;
