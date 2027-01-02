//! When news of the tasks is told, so that an agent that writes a word at a time does not keep every window busy.

use std::time::{Duration, SystemTime};

/// When the next news is to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewsDue {
    /// There is none.
    Nothing,
    Now,
    /// Once this time has passed.
    In(Duration),
}

impl NewsDue {
    /// When news can be told at `now` that is to come `apart` from the one that was told at `told_at`.
    ///
    /// With 100 ms between them, and 40 ms after the last, it is in 60 ms. A clock that was set back says nothing of how long
    /// ago the last one was, so it is in 100 ms, and never later.
    pub fn after(told_at: Option<SystemTime>, now: SystemTime, apart: Duration) -> NewsDue {
        let Some(told_at) = told_at else {
            return NewsDue::Now;
        };
        let since_then = now.duration_since(told_at).unwrap_or_default();
        match apart.checked_sub(since_then) {
            None | Some(Duration::ZERO) => NewsDue::Now,
            Some(left) => NewsDue::In(left),
        }
    }
}
