//! One connected session, and how it looks now.

use std::time::{Duration, SystemTime};

use crate::workspace::SessionNumber;

use super::client::Client;
use super::grant::Grant;

/// A coding agent's session as the core holds it: when it connected, what it may call and who says its name. The name is
/// kept beside it, as that outlives the session.
#[derive(Clone, Debug)]
pub struct Session {
    pub connected_at: SystemTime,
    pub may_call: Grant,
    pub named_by: NamedBy,
}

/// Who says what a session is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedBy {
    ItsClient,
    /// It showed a ticket, and the core had a name for whoever would.
    TheCore,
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
    /// A session that connected at `connected_at`.
    pub fn connected(connected_at: SystemTime, may_call: Grant) -> Session {
        Session {
            connected_at,
            may_call,
            named_by: NamedBy::ItsClient,
        }
    }

    /// This session as it looks at `now`, as number `number`, whose client is `client` once it has said so.
    ///
    /// Connected at second 1,000 and looked at on second 1,185, it has been connected for 185
    /// seconds; looked at on second 500, for none.
    pub fn at(&self, number: SessionNumber, client: Option<Client>, now: SystemTime) -> SessionNow {
        SessionNow {
            number,
            client,
            connected_for: now.duration_since(self.connected_at).unwrap_or_default(),
        }
    }
}
