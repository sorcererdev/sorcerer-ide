//! The fixed clock: the test double of the clock port.

use std::time::SystemTime;

use crate::platform::ports::clock::Clock;

/// A clock that always gives the time it was set to, so a test that reads the time gets the same
/// answer on every run and on every machine.
///
/// For example, a clock set to one hour after the start of 1970:
///
/// ```
/// use std::time::{Duration, SystemTime};
/// use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
/// use sorcerer_ide::platform::ports::clock::Clock;
///
/// let one_hour_in = SystemTime::UNIX_EPOCH + Duration::from_secs(3600);
/// let clock = FixedClock::at(one_hour_in);
/// assert_eq!(clock.now(), one_hour_in);
/// assert_eq!(clock.now(), one_hour_in);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedClock {
    time: SystemTime,
}

impl FixedClock {
    /// A clock that always says `time`.
    pub fn at(time: SystemTime) -> Self {
        Self { time }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.time
    }
}
