//! The list of the repository behind one lock, and whether it is to be read again.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use crate::workspace::Refusal;

use super::repository::{Repository, What};

/// The list of the repository, shared by the thread that reads it and those that search.
///
/// Its lock is held to take a value or to swap one in, and for nothing else: no file is read, nothing is searched and no
/// other feature is called under it.
#[derive(Debug)]
pub struct SharedList {
    state: Mutex<Shared>,
    /// Told when a reading is due, when one has ended, and when there are no more.
    changed: Condvar,
}

#[derive(Debug)]
struct Shared {
    /// The refusal is there when the files could not be listed and never were before.
    repository: Result<Arc<Repository>, Refusal>,
    reading: Reading,
    /// How many readings have begun since the core did.
    begun: u64,
    /// How many of those have ended: all, or all but the last.
    ended: u64,
}

/// Whether the repository is to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// It is, for the first time or because somebody asked. Two that ask before it begins are one reading.
    Due,
    NotDue,
    /// Nobody reads it any more.
    Ended,
}

/// A reading of the repository is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingDue;

impl Shared {
    /// A reading is due, unless they have ended.
    fn ask_for_a_reading(&mut self) {
        if self.reading == Reading::NotDue {
            self.reading = Reading::Due;
        }
    }
}

impl Default for SharedList {
    /// The list of a core that has just begun: nothing is known, and a reading is due.
    fn default() -> SharedList {
        SharedList {
            state: Mutex::new(Shared {
                repository: Ok(Arc::default()),
                reading: Reading::Due,
                begun: 0,
                ended: 0,
            }),
            changed: Condvar::new(),
        }
    }
}

impl SharedList {
    /// The repository as it was read last, or why its files could not be listed.
    pub fn now(&self) -> Result<Arc<Repository>, Refusal> {
        self.locked().repository.clone()
    }

    /// Puts `repository` in the place of the one that is there.
    pub fn swap_in(&self, repository: Arc<Repository>) {
        self.locked().repository = Ok(repository);
    }

    /// The files could not be listed, for the reason that `refusal` has. A list that is there stays. With none a search is
    /// refused with it from now on; whether that is new to those who search is what this gives.
    pub fn is_refused_from_now_on(&self, refusal: &Refusal) -> bool {
        let mut shared = self.locked();
        let none_yet = |repository: &Arc<Repository>| !repository.is_complete(What::Files);
        let is_new = shared.repository.as_ref().is_ok_and(none_yet);
        if is_new {
            shared.repository = Err(refusal.clone());
        }
        is_new
    }

    /// A reading is due, unless they have ended.
    pub fn ask_for_a_reading(&self) {
        self.locked().ask_for_a_reading();
        self.changed.notify_all();
    }

    /// Blocks until a reading is due, and takes that on. `None` once they have ended.
    ///
    /// The one thread that reads comes back to this after each reading. So that says that the one before has ended,
    /// whether it was done, was refused or panicked.
    pub fn wait_for_a_reading(&self) -> Option<ReadingDue> {
        let not_due = |shared: &mut Shared| shared.reading == Reading::NotDue;
        let mut shared = self.locked();
        shared.ended = shared.begun;
        self.changed.notify_all();
        let mut shared = self
            .changed
            .wait_while(shared, not_due)
            .unwrap_or_else(PoisonError::into_inner);
        if shared.reading == Reading::Ended {
            return None;
        }
        shared.reading = Reading::NotDue;
        shared.begun += 1;
        Some(ReadingDue)
    }

    /// A reading is due, and this blocks until it has ended. One that goes on now may have passed by the file that
    /// matters, so it is the next that counts. It returns at once when readings have ended.
    pub fn wait_for_a_new_reading(&self) {
        let mut shared = self.locked();
        shared.ask_for_a_reading();
        self.changed.notify_all();
        let the_next = shared.begun + 1;
        let goes_on =
            |shared: &mut Shared| shared.ended < the_next && shared.reading != Reading::Ended;
        drop(self.changed.wait_while(shared, goes_on));
    }

    /// Has everybody who waits for a reading go on, and a reading that goes on end.
    pub fn end_readings(&self) {
        self.locked().reading = Reading::Ended;
        self.changed.notify_all();
    }

    pub fn have_ended(&self) -> bool {
        self.locked().reading == Reading::Ended
    }

    /// A poisoned lock is taken over: each value is swapped in whole.
    fn locked(&self) -> MutexGuard<'_, Shared> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
