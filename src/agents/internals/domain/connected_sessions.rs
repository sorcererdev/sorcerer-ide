//! The sessions connected now and those that are expected, behind one lock, and the names of all there were.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use crate::workspace::SessionNumber;

use super::client::Client;
use super::expected_sessions::{ExpectedSessions, SessionIs};
use super::grant::{Grant, Permission};
use super::session::{NamedBy, Session, SessionNow};
use super::ticket::Ticket;
use super::who_it_is::WhoItIs;

/// The sessions connected, by number, and the number the next session gets. A number is never
/// given twice in one run, so closing the last session does not free its number.
#[derive(Debug)]
pub struct ConnectedSessions {
    held: Mutex<Held>,
}

#[derive(Debug)]
struct Held {
    sessions: BTreeMap<SessionNumber, Session>,
    expected: ExpectedSessions,
    /// What each session is called, also of those that are closed: what an agent changed is listed under its name
    /// later too.
    clients: BTreeMap<SessionNumber, Client>,
    /// Who each session is, whatever it is called, also of those that are closed.
    who: BTreeMap<SessionNumber, WhoItIs>,
    /// Those that showed the ticket of a program that the core started, closed ones too.
    started_here: BTreeSet<SessionNumber>,
    next_number: SessionNumber,
}

/// What became of a session that showed a ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claimed {
    /// It is the session that the ticket was given out for.
    Yes,
    /// The ticket is not one that is given out now, or another session showed it before.
    No,
}

impl Default for ConnectedSessions {
    fn default() -> ConnectedSessions {
        ConnectedSessions {
            held: Mutex::new(Held {
                sessions: BTreeMap::new(),
                expected: ExpectedSessions::default(),
                clients: BTreeMap::new(),
                who: BTreeMap::new(),
                started_here: BTreeSet::new(),
                next_number: SessionNumber::FIRST,
            }),
        }
    }
}

impl ConnectedSessions {
    /// Connects a session at `at` and gives its number: 1 for the first, then 2, and so on. `drawn` are random bytes.
    pub fn open(&self, at: SystemTime, may_call: Grant, drawn: [u8; 16]) -> SessionNumber {
        let mut held = self.locked();
        let number = held.next_number;
        held.next_number = number.next();
        held.sessions
            .insert(number, Session::connected(at, may_call));
        held.who.insert(number, WhoItIs::just_opened(drawn));
        number
    }

    /// Records what the client of session `number` says it is. Does nothing when that session
    /// is not connected. One that has its name from the core keeps it, and `who_is` gives the program all the same.
    pub fn name(&self, number: SessionNumber, client: Client) {
        let mut held = self.locked();
        let Some(session) = held.sessions.get(&number) else {
            return;
        };
        let named_by = session.named_by;
        if let Some(who) = held.who.get_mut(&number) {
            *who = who.whose_client_is(&client);
        }
        if named_by == NamedBy::ItsClient {
            held.clients.insert(number, client);
        }
    }

    /// Who session `number` is, connected or not. `None` for a number never given.
    pub fn who_is(&self, number: SessionNumber) -> Option<WhoItIs> {
        self.locked().who.get(&number).cloned()
    }

    /// What session `number` is called, connected or not. `None` when nobody ever said.
    pub fn client_of(&self, number: SessionNumber) -> Option<Client> {
        self.locked().clients.get(&number).cloned()
    }

    /// Takes session `number` away, and keeps its name. Does nothing when it is not connected.
    pub fn close(&self, number: SessionNumber) {
        self.locked().sessions.remove(&number);
    }

    /// The sessions connected, in order of number, as they look at `now`.
    pub fn at(&self, now: SystemTime) -> Vec<SessionNow> {
        let held = self.locked();
        held.sessions
            .iter()
            .map(|(number, session)| {
                let client = held.clients.get(number).cloned();
                session.at(*number, client, now)
            })
            .collect()
    }

    /// Whether session `number` may call `tool`: refused for a session that is not connected.
    pub fn permission_for(&self, number: SessionNumber, tool: &str) -> Permission {
        match self.locked().sessions.get(&number) {
            Some(session) => session.may_call.permission_for(tool),
            None => Permission::Refused,
        }
    }

    /// From now on one session may show `ticket`, and is what `is` says then.
    pub fn expect(&self, ticket: Ticket, is: SessionIs) {
        self.locked().expected.expect(ticket, is);
    }

    /// Session `number` shows `ticket`. Its name is that of the ticket from then on, whatever its client says, and it may
    /// call no tool that the ticket is not good for.
    pub fn claim(&self, number: SessionNumber, ticket: &Ticket) -> Claimed {
        let mut held = self.locked();
        let held = &mut *held;
        let Some(session) = held.sessions.get_mut(&number) else {
            return Claimed::No;
        };
        let Some(is) = held.expected.claim(ticket, number) else {
            return Claimed::No;
        };
        session.named_by = NamedBy::TheCore;
        if let Some(at_most) = &is.at_most {
            session.may_call = session.may_call.at_most(at_most);
        }
        held.clients.insert(number, is.name);
        held.started_here.insert(number);
        Claimed::Yes
    }

    /// Whether session `number`, connected or not, showed the ticket of a program that the core started.
    pub fn was_started_here(&self, number: SessionNumber) -> bool {
        self.locked().started_here.contains(&number)
    }

    /// The session that showed `ticket`, for as long as the ticket is given out.
    pub fn session_of(&self, ticket: &Ticket) -> Option<SessionNumber> {
        self.locked().expected.session_of(ticket)
    }

    /// No session may show `ticket` any more. One that did stays connected, and keeps its name.
    pub fn expect_no_more(&self, ticket: &Ticket) {
        self.locked().expected.expect_no_more(ticket);
    }

    /// A poisoned lock is taken over: nothing that is done while holding it can panic halfway.
    fn locked(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
