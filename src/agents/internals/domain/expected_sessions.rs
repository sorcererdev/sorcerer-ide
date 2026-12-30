//! The sessions that the core expects, as it started a program for each.

use std::collections::BTreeMap;

use crate::workspace::SessionNumber;

use super::client::Client;
use super::ticket::Ticket;

/// The tickets that are given out now, each with the name of the session that will show it, and that session once it has.
#[derive(Debug, Default)]
pub struct ExpectedSessions(BTreeMap<Ticket, Expected>);

#[derive(Debug)]
struct Expected {
    name: Client,
    claimed_by: Option<SessionNumber>,
}

impl ExpectedSessions {
    /// From now on one session may show `ticket`, and is called `name` then.
    pub fn expect(&mut self, ticket: Ticket, name: Client) {
        let claimed_by = None;
        self.0.insert(ticket, Expected { name, claimed_by });
    }

    /// `session` shows `ticket`: its name, or `None` when the ticket is not one given out now or another session has shown
    /// it before.
    pub fn claim(&mut self, ticket: &Ticket, session: SessionNumber) -> Option<Client> {
        let expected = self.0.get_mut(ticket)?;
        if expected.claimed_by.is_some() {
            return None;
        }
        expected.claimed_by = Some(session);
        Some(expected.name.clone())
    }

    pub fn session_of(&self, ticket: &Ticket) -> Option<SessionNumber> {
        self.0.get(ticket)?.claimed_by
    }

    pub fn expect_no_more(&mut self, ticket: &Ticket) {
        self.0.remove(ticket);
    }
}
