//! Builds the agents feature: with its real adapters when the core runs, or with
//! in-memory doubles for tests.
//!
//! [`Agents`] is the feature as its commands and queries take it, as their first
//! argument: the sessions connected now, and the clock that says when each connected. The two
//! ways of building it say which clock is used: the program's `main.rs` calls [`Agents::real`],
//! a test calls [`Agents::in_memory`]. This is the only file of the feature that names an
//! adapter.

use std::sync::Arc;

use crate::agents::internals::domain::connected_sessions::ConnectedSessions;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::ports::clock::Clock;

pub struct Agents {
    /// The sessions connected now.
    pub(super) connected: ConnectedSessions,
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) clock: Arc<dyn Clock>,
}

impl Agents {
    /// The feature as the running core uses it, with its real adapters: no session is connected,
    /// and the system clock says when one connects.
    pub fn real() -> Self {
        Self {
            connected: ConnectedSessions::default(),
            // Each port's real adapter.
            clock: Arc::new(SystemClock),
        }
    }

    /// The feature with an in-memory double for every adapter, for tests: nothing touches the
    /// disk, the network or the real clock, so a test is fast, deterministic and isolated. The
    /// clock is the test's, so it says how long each session has been connected.
    pub fn in_memory(clock: Arc<dyn Clock>) -> Self {
        Self {
            connected: ConnectedSessions::default(),
            // Each port's in-memory double.
            clock,
        }
    }
}
