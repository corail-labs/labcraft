//! The store of the queues (`docs/architecture.md`, 14.2): how many values each queue of a run holds, for whoever watches the run while
//! it goes. The run writes each depth in an atomic of its queue, with no lock: it takes the lock of the store as it makes or closes
//! a queue alone, and a reader takes it to copy, so that the run never waits for a reader that is slow or gone.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{MadeAt, OpenQueue};

/// The store of the queues of one run, shared by the run, which writes it, and its readers (`run.queues`, commands.md 6.4). A clone is
/// the same store. The readers keep it after the run ends, until the next run.
#[derive(Clone, Default)]
pub struct QueueStore(Arc<Mutex<Queues>>);

impl std::fmt::Debug for QueueStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("QueueStore").field(&self.lock().made).finish()
    }
}

#[derive(Default)]
struct Queues {
    made: u64,
    /// Those never closed, by their number in the table of the run: the order they were made.
    open: BTreeMap<usize, Open>,
}

struct Open {
    made: MadeAt,
    capacity: u64,
    items: Arc<AtomicU64>,
}

/// What a read gives (commands.md 6.4, `run.queues`).
#[derive(Clone, Debug, Default)]
pub struct QueuesRead {
    /// How many queues the run made so far.
    pub made: u64,
    /// The first of those that are open, in the order they were made.
    pub open: Vec<OpenQueue>,
    /// How many others are open.
    pub more: usize,
}

impl QueueStore {
    fn lock(&self) -> MutexGuard<'_, Queues> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The queue `index` of the table of the run was made. Its depth, which the run writes, is what this gives.
    pub(super) fn open(&self, index: usize, made: MadeAt, capacity: usize) -> Arc<AtomicU64> {
        let items = Arc::new(AtomicU64::new(0));
        let mut queues = self.lock();
        queues.made = queues.made.saturating_add(1);
        queues.open.insert(index, Open { made, capacity: u64::try_from(capacity).unwrap_or(u64::MAX), items: Arc::clone(&items) });
        items
    }

    /// The queue `index` was closed: it is listed no more, as in the report of the run.
    pub(super) fn close(&self, index: usize) {
        self.lock().open.remove(&index);
    }

    /// The queues made so far and the first `most` of those open, each with how many values it holds now.
    pub fn read(&self, most: usize) -> QueuesRead {
        let queues = self.lock();
        let open: Vec<OpenQueue> = queues
            .open
            .values()
            .take(most)
            .map(|queue| OpenQueue { made: queue.made.clone(), items: queue.items.load(Ordering::Relaxed), capacity: queue.capacity })
            .collect();
        let (made, more) = (queues.made, queues.open.len().saturating_sub(open.len()));
        drop(queues);
        QueuesRead { made, open, more }
    }
}
