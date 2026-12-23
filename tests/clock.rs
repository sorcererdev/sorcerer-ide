//! The clock port: a fixed clock gives a test the same time on every run, and the system clock
//! gives the real time. Both are used through the port, as commands and queries use them.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::platform::adapters::system_clock::SystemClock;
use sorcerer_ide::platform::ports::clock::Clock;

/// 1 January 2026, 00:00 UTC, as seconds since the start of 1970.
const START_OF_2026: u64 = 1_767_225_600;

#[test]
fn a_fixed_clock_always_gives_the_time_it_was_set_to() {
    let start_of_2026 = SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026);
    let clock: &dyn Clock = &FixedClock::at(start_of_2026);

    assert_eq!(clock.now(), start_of_2026);
    assert_eq!(clock.now(), start_of_2026);
}

#[test]
fn a_clock_can_be_shared_between_threads() {
    let start_of_2026 = SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026);
    let clock: Arc<dyn Clock> = Arc::new(FixedClock::at(start_of_2026));

    let read_on_another_thread = {
        let clock = Arc::clone(&clock);
        thread::spawn(move || clock.now()).join().unwrap()
    };

    assert_eq!(read_on_another_thread, start_of_2026);
}

#[test]
fn the_system_clock_gives_a_time_after_this_code_was_written() {
    let clock: &dyn Clock = &SystemClock;

    assert!(clock.now() > SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026));
}
