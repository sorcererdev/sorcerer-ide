//! The sessions that the core expects, as it started a program for each.

use std::collections::BTreeMap;

use crate::workspace::SessionNumber;

use super::client::Client;
use super::grant::Grant;
use super::ticket::Ticket;

/// The tickets that are given out now, each with what the session that will show it is, and that session once it has.
#[derive(Debug, Default)]
pub struct ExpectedSessions(BTreeMap<Ticket, Expected>);

#[derive(Debug)]
struct Expected {
    is: SessionIs,
    claimed_by: Option<SessionNumber>,
}

/// What a session is from the moment that it shows its ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionIs {
    /// What it is called.
    pub name: Client,
    /// The most that it may call from then on, of what it may call already. `None` takes nothing away.
    pub at_most: Option<Grant>,
}

impl ExpectedSessions {
    /// From now on one session may show `ticket`, and is what `is` says then.
    pub fn expect(&mut self, ticket: Ticket, is: SessionIs) {
        let claimed_by = None;
        self.0.insert(ticket, Expected { is, claimed_by });
    }

    /// `session` shows `ticket`: what it is from now on, or `None` when the ticket is not one given out now or another
    /// session has shown it before.
    pub fn claim(&mut self, ticket: &Ticket, session: SessionNumber) -> Option<SessionIs> {
        let expected = self.0.get_mut(ticket)?;
        if expected.claimed_by.is_some() {
            return None;
        }
        expected.claimed_by = Some(session);
        Some(expected.is.clone())
    }

    pub fn session_of(&self, ticket: &Ticket) -> Option<SessionNumber> {
        self.0.get(ticket)?.claimed_by
    }

    pub fn expect_no_more(&mut self, ticket: &Ticket) {
        self.0.remove(ticket);
    }
}
