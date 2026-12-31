//! Builds the history feature, so far with in-memory doubles for tests alone: the store that keeps the history for good
//! comes with its adapter, and `History::real` with it.
//!
//! [`History`] is the feature as its commands and queries take it, as their first argument: the workspace whose events it
//! follows, the agents that know who a session is, what goes in line next, and the line. This is the only file of the
//! feature that names an adapter.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::agents::main::Agents;
use crate::history::internals::adapters::in_memory_versions::{InMemoryVersions, Trouble};
use crate::history::internals::adapters::person_of_a_test::PersonOfATest;
use crate::history::internals::domain::change_to_keep::{PersonNamed, ReadyChange};
use crate::history::internals::domain::draft::Draft;
use crate::history::internals::domain::shared_line::SharedLine;
use crate::history::internals::ports::committing_person::CommittingPerson;
use crate::history::internals::ports::version_store::VersionStore;
use crate::platform::adapters::counted_random_bytes::CountedRandomBytes;
use crate::platform::ports::clock::Clock;
use crate::platform::ports::random_bytes::RandomBytes;
use crate::workspace::main::Workspace;

pub struct History {
    /// The workspace, which knows the held files and what Git ignores.
    pub(super) workspace: Arc<Workspace>,
    /// The agents, which know who a session is.
    pub(super) agents: Arc<Agents>,
    draft: Mutex<Draft>,
    pub(super) line: SharedLine,
    // The ports, each filled by `in_memory` below.
    pub(super) versions: Arc<dyn VersionStore>,
    pub(super) person: Arc<dyn CommittingPerson>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) random: Arc<dyn RandomBytes>,
}

impl History {
    /// The feature as a test uses it: over the given workspace and agents, which are themselves in memory, with a store and
    /// a person that the test has in its hand. The first change gets the id 1, the next one 2, and so on.
    pub fn in_memory(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        clock: Arc<dyn Clock>,
    ) -> (History, TestVersions, TestPerson) {
        let versions = TestVersions::default();
        let person = TestPerson::default();
        let history = History {
            workspace,
            agents,
            draft: Mutex::default(),
            line: SharedLine::default(),
            // Each port's in-memory double.
            versions: Arc::clone(&versions.0) as Arc<_>,
            person: Arc::clone(&person.0) as Arc<_>,
            clock,
            random: Arc::new(CountedRandomBytes::default()),
        };
        (history, versions, person)
    }

    /// The draft, locked. Whoever has a change of it puts that in line before letting go, so the line has the order of the
    /// events. The lock is taken before those of `documents` and `workspace`, never after. A poisoned one is taken over: a
    /// draft that missed a part of an event hands in a text that the store then finds nobody the author of.
    pub(super) fn draft(&self) -> MutexGuard<'_, Draft> {
        self.draft.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The store of a test, which can have trouble.
#[derive(Clone, Debug, Default)]
pub struct TestVersions(Arc<InMemoryVersions>);

impl TestVersions {
    /// The changes that are kept, in the order they came.
    pub fn kept(&self) -> Vec<ReadyChange> {
        self.0.kept()
    }

    /// The changes that were handed in, also those that were not kept, and each try of one.
    pub fn tried(&self) -> Vec<ReadyChange> {
        self.0.tried()
    }

    pub fn is_in_use(&self) {
        self.0.has(Trouble::IsInUse);
    }

    pub fn is_full(&self) {
        self.0.has(Trouble::IsFull);
    }

    pub fn is_of_a_newer_format(&self) {
        self.0.has(Trouble::IsOfANewerFormat);
    }

    pub fn works_again(&self) {
        self.0.has(Trouble::None);
    }

    /// From now on a change of `file` is refused for good.
    pub fn refuse(&self, file: &str) {
        self.0.refuse(file);
    }

    /// From now on a change of `file` ends in a panic.
    pub fn panic_at(&self, file: &str) {
        self.0.panic_at(file);
    }
}

/// The person that Git knows in a test. It is Ann until the test says another.
#[derive(Clone, Debug, Default)]
pub struct TestPerson(Arc<PersonOfATest>);

impl TestPerson {
    pub fn is(&self, name: &str, email: &str) {
        self.0.is(Some(PersonNamed {
            name: name.to_string(),
            email: email.to_string(),
        }));
    }

    pub fn has_no_name(&self) {
        self.0.is(None);
    }
}
