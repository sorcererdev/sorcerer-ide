//! The line behind its lock, for the thread that puts changes in it and the one that has them kept.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use super::change_to_keep::ChangeInLine;
use super::line::Line;

/// How long the changes in line are still tried once nothing more comes.
pub const TRIED_AFTER_THE_END: Duration = Duration::from_secs(5);

/// The line, shared by two threads. Its lock is the last one taken: nothing that is done while holding it calls another
/// feature or a port.
#[derive(Debug, Default)]
pub struct SharedLine {
    state: Mutex<Shared>,
    /// Told when a change comes and when the end does.
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Shared {
    line: Line,
    comes: MoreComes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MoreComes {
    #[default]
    Yes,
    /// Nothing more comes, and what is there is tried until this time.
    NoAndTriedUntil(SystemTime),
}

impl SharedLine {
    pub fn put(&self, changes: Vec<ChangeInLine>) {
        if !changes.is_empty() {
            self.change(|line| line.put(changes));
            self.changed.notify_all();
        }
    }

    /// Changes the line or reads it, and gives what `change` does. It must call no other feature and no port.
    pub fn change<T>(&self, change: impl FnOnce(&mut Line) -> T) -> T {
        change(&mut self.locked().line)
    }

    /// Nothing more comes from `now` on: whoever waits for a change goes on at once.
    pub fn end(&self, now: SystemTime) {
        self.locked().comes = MoreComes::NoAndTriedUntil(now + TRIED_AFTER_THE_END);
        self.changed.notify_all();
    }

    /// Blocks until there is a change and the wait after a failed try is over, or until there is nothing more to wait for.
    pub fn wait_until_one_is_due(&self, now: SystemTime) {
        let after_the_pause = self.wait_for_the_pause(now);
        let nothing_to_do = |shared: &mut Shared| {
            shared.comes == MoreComes::Yes && shared.line.is_empty() && !shared.line.has_no_store()
        };
        let waited = self.changed.wait_while(after_the_pause, nothing_to_do);
        drop(waited.unwrap_or_else(PoisonError::into_inner));
    }

    /// Whether a change is to be tried at `now`. None is once the time after the end is over.
    pub fn has_one_to_try(&self, now: SystemTime) -> bool {
        let shared = self.locked();
        !shared.line.is_empty() && !shared.comes.is_over(now)
    }

    /// Waits as long as the last failed try asks, but not beyond the end. An end that comes meanwhile cuts it short: then
    /// one more try is made at once.
    fn wait_for_the_pause(&self, now: SystemTime) -> MutexGuard<'_, Shared> {
        let mut shared = self.locked();
        let Some(pause) = shared.line.take_pause() else {
            return shared;
        };
        let began_with = shared.comes;
        let pause = began_with
            .time_left(now)
            .map_or(pause, |left| pause.min(left));
        let nothing_new = |shared: &mut Shared| shared.comes == began_with;
        let waited = self.changed.wait_timeout_while(shared, pause, nothing_new);
        waited.unwrap_or_else(PoisonError::into_inner).0
    }

    /// A poisoned lock is taken over: each change of the line is made in whole or not at all.
    fn locked(&self) -> MutexGuard<'_, Shared> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl MoreComes {
    /// How long is left of the time after the end, `None` before the end. It is none too when the clock was set back since:
    /// a core that is to end must not wait for an hour.
    fn time_left(self, now: SystemTime) -> Option<Duration> {
        let MoreComes::NoAndTriedUntil(until) = self else {
            return None;
        };
        let left = until.duration_since(now).unwrap_or_default();
        Some(if left > TRIED_AFTER_THE_END {
            Duration::ZERO
        } else {
            left
        })
    }

    fn is_over(self, now: SystemTime) -> bool {
        self.time_left(now) == Some(Duration::ZERO)
    }
}
