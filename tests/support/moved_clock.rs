//! A clock a test moves by hand: it says the same time until the test moves it forward or back.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use sorcerer_ide::platform::ports::clock::Clock;

/// Tells a time held as milliseconds since the start of 1970, which `forward`, `forward_by` and `back` change.
///
/// `MovedClock::at_seconds(1_000)` says 1,000 seconds; after `forward(185)` it says 1,185.
#[derive(Debug)]
pub struct MovedClock {
    milliseconds: AtomicU64,
}

impl MovedClock {
    /// A clock that says `seconds` after the start of 1970.
    pub fn at_seconds(seconds: u64) -> Self {
        Self {
            milliseconds: AtomicU64::new(seconds * 1_000),
        }
    }

    /// Moves the clock on by `seconds`.
    pub fn forward(&self, seconds: u64) {
        self.forward_by(Duration::from_secs(seconds));
    }

    /// Moves the clock on by `time`, in whole milliseconds.
    pub fn forward_by(&self, time: Duration) {
        let milliseconds = u64::try_from(time.as_millis()).unwrap();
        self.milliseconds.fetch_add(milliseconds, Ordering::SeqCst);
    }

    /// Moves the clock back by `seconds`, as when the operating system corrects it.
    pub fn back(&self, seconds: u64) {
        self.milliseconds
            .fetch_sub(seconds * 1_000, Ordering::SeqCst);
    }
}

impl Clock for MovedClock {
    fn now(&self) -> SystemTime {
        let milliseconds = self.milliseconds.load(Ordering::SeqCst);
        SystemTime::UNIX_EPOCH + Duration::from_millis(milliseconds)
    }
}
