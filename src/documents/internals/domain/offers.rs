//! The places in the code that agents offer to the person, until what an agent was asked is over.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::workspace::{FilePath, NodeMark, SessionNumber};

use super::brought::Why;

/// The most places that one agent offers.
pub const MOST_OFFERED: usize = 20;

/// A definition or a whole file that an agent offers to show. Nothing follows it through the changes of its file: it is
/// looked for once the person wants to see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub file: FilePath,
    /// What its node is found again by, as that of a block is. `None` is the whole file.
    pub mark: Option<NodeMark>,
    /// The first and the last line, as the file was when it was offered.
    pub lines: (usize, usize),
    /// What the agent is called, such as `task 1  show the clock`.
    pub by: String,
    pub why: Why,
}

impl Offered {
    fn is_the_place_of(&self, other: &Offered) -> bool {
        self.file == other.file && self.mark == other.mark
    }
}

/// What became of a place that an agent names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsOffered {
    New,
    /// The agent had named it before.
    Already,
    /// It has offered [`MOST_OFFERED`] others.
    OneTooMany,
}

/// What each session offers and nobody has taken yet, behind a lock of its own. Nothing is called under it. It is in memory
/// alone: no program of an agent outlives the core.
#[derive(Debug, Default)]
pub struct Offers(Mutex<BTreeMap<SessionNumber, Vec<Offered>>>);

impl Offers {
    /// `session` offers this too, behind what it has offered.
    pub fn add(&self, session: SessionNumber, offered: &Offered) -> IsOffered {
        let mut held = self.locked();
        let its_own = held.entry(session).or_default();
        if its_own.iter().any(|other| other.is_the_place_of(offered)) {
            IsOffered::Already
        } else if its_own.len() >= MOST_OFFERED {
            IsOffered::OneTooMany
        } else {
            its_own.push(offered.clone());
            IsOffered::New
        }
    }

    /// All that `session` has offered, in that order. It is gone from here then.
    pub fn take(&self, session: SessionNumber) -> Vec<Offered> {
        self.locked().remove(&session).unwrap_or_default()
    }

    /// A poisoned lock is taken over: nothing that is done while holding it can panic halfway.
    fn locked(&self) -> MutexGuard<'_, BTreeMap<SessionNumber, Vec<Offered>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
