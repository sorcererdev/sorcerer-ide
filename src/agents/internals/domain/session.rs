//! One connected session, and how it looks now.

use std::time::{Duration, SystemTime};

use crate::workspace::SessionNumber;

use super::client::Client;
use super::grant::Grant;

/// A coding agent's session as the core holds it: when it connected, what its client said it
/// is, once it has said so, and what it may call.
#[derive(Clone, Debug)]
pub struct Session {
    pub connected_at: SystemTime,
    pub client: Option<Client>,
    pub may_call: Grant,
}

/// A session as `sessions` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionNow {
    pub number: SessionNumber,
    pub client: Option<Client>,
    /// How long the session has been connected; zero when the clock has gone back.
    pub connected_for: Duration,
}

impl Session {
    /// A session that connected at `connected_at`, not yet named.
    pub fn connected(connected_at: SystemTime, may_call: Grant) -> Session {
        Session {
            connected_at,
            client: None,
            may_call,
        }
    }

    /// This session as it looks at `now`, as number `number`.
    ///
    /// Connected at second 1,000 and looked at on second 1,185, it has been connected for 185
    /// seconds; looked at on second 500, for none.
    pub fn at(&self, number: SessionNumber, now: SystemTime) -> SessionNow {
        SessionNow {
            number,
            client: self.client.clone(),
            connected_for: now.duration_since(self.connected_at).unwrap_or_default(),
        }
    }
}
