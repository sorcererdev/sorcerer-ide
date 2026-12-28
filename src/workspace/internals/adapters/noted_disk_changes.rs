//! The noted disk changes adapter: the disk changes port of the workspace feature, as a note in
//! memory, when the core runs and in tests.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::workspace::internals::domain::hinted::Hinted;
use crate::workspace::internals::ports::disk_changes::DiskChanges;

/// A note that the disk may have changed, until somebody takes it. Ten hints leave one note. Each calls
/// `wake`, so whoever waits looks for the note.
pub struct NotedDiskChanges {
    hinted: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl NotedDiskChanges {
    /// No hint yet. `wake` is called at each hint.
    pub fn new(wake: Box<dyn Fn() + Send + Sync>) -> NotedDiskChanges {
        NotedDiskChanges {
            hinted: AtomicBool::new(false),
            wake,
        }
    }
}

impl DiskChanges for NotedDiskChanges {
    fn hint(&self) {
        // Noted before the wake: whoever wakes first and finds no note would wait again, and the hint
        // would be lost.
        self.hinted.store(true, Ordering::SeqCst);
        (self.wake)();
    }

    fn take_hint(&self) -> Hinted {
        if self.hinted.swap(false, Ordering::SeqCst) {
            Hinted::Yes
        } else {
            Hinted::No
        }
    }
}
