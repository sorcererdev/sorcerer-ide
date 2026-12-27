//! The queued disk changes adapter: the disk changes port of the workspace feature, as a queue in
//! memory, when the core runs and in tests.

use std::collections::{HashSet, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::ports::disk_changes::DiskChanges;

/// The paths that changed on disk and were not yet given, oldest first. Telling of a change puts the
/// path in the queue and calls `wake`, so whoever waits looks at the queue.
pub struct QueuedDiskChanges {
    waiting: Mutex<Waiting>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl QueuedDiskChanges {
    /// An empty queue. `wake` is called after each path is queued, with no lock of the queue held,
    /// since what it calls may in turn take a path.
    pub fn new(wake: Box<dyn Fn() + Send + Sync>) -> QueuedDiskChanges {
        QueuedDiskChanges {
            waiting: Mutex::default(),
            wake,
        }
    }

    /// Queues `path`, unless it waits already, and then calls `wake`. After `src/a.rs` is told
    /// twice, it is given once.
    pub fn changed(&self, path: FilePath) {
        self.waiting().add(path);
        (self.wake)();
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        // A poisoned lock is taken over: no code that holds it leaves the queue half changed.
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DiskChanges for QueuedDiskChanges {
    fn next_changed(&self) -> Option<FilePath> {
        self.waiting().take_first()
    }
}

/// The paths that wait, each once, in the order they came. The set holds the same paths as the list, so
/// that whether one waits already is found without going through the list: a checkout tells thousands.
#[derive(Default)]
struct Waiting {
    in_order: VecDeque<FilePath>,
    each_once: HashSet<FilePath>,
}

impl Waiting {
    /// Puts `path` last, unless it waits already: then it keeps its place.
    fn add(&mut self, path: FilePath) {
        if self.each_once.insert(path.clone()) {
            self.in_order.push_back(path);
        }
    }

    fn take_first(&mut self) -> Option<FilePath> {
        let first = self.in_order.pop_front()?;
        self.each_once.remove(&first);
        Some(first)
    }
}
