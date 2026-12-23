//! The clock port: what time it is now, for any command or query that needs to know.

use std::time::SystemTime;

/// Tells the time.
///
/// A command or query that needs the time asks a `Clock` rather than the operating system, so
/// that a test can give it a fixed time and get the same result on every run. When the core
/// runs, `main.rs` injects the system clock; a test injects a fixed one.
///
/// A clock is shared by every feature, across threads, so it is `Send + Sync`.
///
/// For example, a command that stamps a save with the time:
///
/// ```
/// use std::time::SystemTime;
/// use sorcerer_ide::platform::ports::clock::Clock;
///
/// fn saved_at(clock: &dyn Clock) -> SystemTime {
///     clock.now()
/// }
/// ```
pub trait Clock: Send + Sync {
    /// The time now, as the clock reads it.
    fn now(&self) -> SystemTime;
}
