//! A clock a test moves by hand: it says the same time until the test moves it forward or back.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use sorcerer_ide::platform::ports::clock::Clock;

/// Tells a time held as seconds since the start of 1970, which `forward` and `back` change.
///
/// `MovedClock::at_seconds(1_000)` says 1,000 seconds; after `forward(185)` it says 1,185.
#[derive(Debug)]
pub struct MovedClock {
    seconds: AtomicU64,
}

impl MovedClock {
    /// A clock that says `seconds` after the start of 1970.
    pub fn at_seconds(seconds: u64) -> Self {
        Self {
            seconds: AtomicU64::new(seconds),
        }
    }

    /// Moves the clock on by `seconds`.
    pub fn forward(&self, seconds: u64) {
        self.seconds.fetch_add(seconds, Ordering::SeqCst);
    }

    /// Moves the clock back by `seconds`, as when the operating system corrects it.
    pub fn back(&self, seconds: u64) {
        self.seconds.fetch_sub(seconds, Ordering::SeqCst);
    }
}

impl Clock for MovedClock {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(self.seconds.load(Ordering::SeqCst))
    }
}
