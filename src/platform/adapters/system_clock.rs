//! The system clock: the clock port read from the operating system.

use std::time::SystemTime;

use crate::platform::ports::clock::Clock;

/// The computer's own clock, which the running core uses.
///
/// Its time can jump back as well as forward when the operating system corrects it, so nothing
/// should rely on two readings being in order.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
