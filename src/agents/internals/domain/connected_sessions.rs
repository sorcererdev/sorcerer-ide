//! The sessions connected now, behind one lock, and the names of all there were.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use crate::workspace::SessionNumber;

use super::client::Client;
use super::grant::{Grant, Permission};
use super::session::{Session, SessionNow};

/// The sessions connected, by number, and the number the next session gets. A number is never
/// given twice in one run, so closing the last session does not free its number.
#[derive(Debug)]
pub struct ConnectedSessions {
    held: Mutex<Held>,
}

#[derive(Debug)]
struct Held {
    sessions: BTreeMap<SessionNumber, Session>,
    /// What each session said it is, also of those that are closed: what an agent changed is listed under its name
    /// later too.
    clients: BTreeMap<SessionNumber, Client>,
    next_number: SessionNumber,
}

impl Default for ConnectedSessions {
    fn default() -> ConnectedSessions {
        ConnectedSessions {
            held: Mutex::new(Held {
                sessions: BTreeMap::new(),
                clients: BTreeMap::new(),
                next_number: SessionNumber::FIRST,
            }),
        }
    }
}

impl ConnectedSessions {
    /// Connects a session at `at` and gives its number: 1 for the first, then 2, and so on.
    pub fn open(&self, at: SystemTime, may_call: Grant) -> SessionNumber {
        let mut held = self.locked();
        let number = held.next_number;
        held.next_number = number.next();
        held.sessions
            .insert(number, Session::connected(at, may_call));
        number
    }

    /// Records what the client of session `number` says it is. Does nothing when that session
    /// is not connected.
    pub fn name(&self, number: SessionNumber, client: Client) {
        let mut held = self.locked();
        if held.sessions.contains_key(&number) {
            held.clients.insert(number, client);
        }
    }

    /// What the client of session `number` said it is, connected or not. `None` when it never did.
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

    /// A poisoned lock is taken over: a panic while holding it leaves the sessions whole, as
    /// each change is one map operation.
    fn locked(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
