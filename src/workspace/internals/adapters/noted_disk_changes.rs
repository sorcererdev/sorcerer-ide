//! The noted disk changes adapter: the disk changes port of the workspace feature, as a note in
//! memory, when the core runs and in tests.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::workspace::internals::domain::hinted::Hinted;
use crate::workspace::internals::ports::disk_changes::DiskChanges;

/// A note that the disk may have changed, until somebody takes it, and a count of the rounds of looks that follow. Ten
/// hints leave one note. Each calls `wake`, so whoever waits looks for the note.
pub struct NotedDiskChanges {
    rounds: Mutex<Rounds>,
    /// Told when a round has ended, and when nobody looks any more.
    changed: Condvar,
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Debug)]
struct Rounds {
    hinted: Hinted,
    /// How many rounds have begun: one for each hint that was taken.
    begun: u64,
    /// How many of those have ended: all, or all but the last.
    ended: u64,
    /// Whether whoever took the hints has gone: no round begins any more.
    nobody_looks: bool,
}

impl NotedDiskChanges {
    /// No hint yet. `wake` is called at each hint.
    pub fn new(wake: Box<dyn Fn() + Send + Sync>) -> NotedDiskChanges {
        NotedDiskChanges {
            rounds: Mutex::new(Rounds {
                hinted: Hinted::No,
                begun: 0,
                ended: 0,
                nobody_looks: false,
            }),
            changed: Condvar::new(),
            wake,
        }
    }

    /// Nobody takes a hint from now on, so whoever waits for a round goes on.
    pub fn nobody_looks_any_more(&self) {
        self.rounds().nobody_looks = true;
        self.changed.notify_all();
    }

    fn rounds(&self) -> MutexGuard<'_, Rounds> {
        // A poisoned lock is taken over: no code that holds it leaves the counts half changed.
        self.rounds.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DiskChanges for NotedDiskChanges {
    fn hint(&self) {
        // Noted before the wake: whoever wakes first and finds no note would wait again, and the hint
        // would be lost.
        self.rounds().hinted = Hinted::Yes;
        (self.wake)();
    }

    fn take_hint(&self) -> Hinted {
        let mut rounds = self.rounds();
        if rounds.hinted == Hinted::Yes {
            rounds.begun += 1;
        }
        std::mem::replace(&mut rounds.hinted, Hinted::No)
    }

    fn round_has_ended(&self) {
        let mut rounds = self.rounds();
        rounds.ended = rounds.begun;
        self.changed.notify_all();
    }

    fn wait_for_a_new_round(&self) {
        let the_next = {
            let mut rounds = self.rounds();
            rounds.hinted = Hinted::Yes;
            rounds.begun + 1
        };
        (self.wake)();
        let goes_on = |rounds: &mut Rounds| rounds.ended < the_next && !rounds.nobody_looks;
        drop(self.changed.wait_while(self.rounds(), goes_on));
    }
}
