//! Builds the history feature: with its real adapters for the running core, whose store keeps the history for good, and
//! with in-memory doubles for tests.
//!
//! [`History`] is the feature as its commands and queries take it, as their first argument: the workspace whose events it
//! follows, the agents that know who a session is, what goes in line next, and the line. This is the only file of the
//! feature that names an adapter.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::agents::main::Agents;
use crate::documents::main::Documents;
use crate::history::internals::adapters::git_person::GitPerson;
use crate::history::internals::adapters::histories_folder::HistoriesFolder;
use crate::history::internals::adapters::in_memory_reading::InMemoryReading;
use crate::history::internals::adapters::in_memory_versions::{InMemoryVersions, Trouble};
use crate::history::internals::adapters::leyline_names::LeylineNames;
use crate::history::internals::adapters::leyline_reading::LeylineReading;
use crate::history::internals::adapters::leyline_versions::LeylineVersions;
use crate::history::internals::adapters::person_of_a_test::PersonOfATest;
use crate::history::internals::domain::change_to_keep::{PersonNamed, ReadyChange};
use crate::history::internals::domain::draft::Draft;
use crate::history::internals::domain::left_out::LeftOut;
use crate::history::internals::domain::shared_line::SharedLine;
use crate::history::internals::ports::committing_person::CommittingPerson;
use crate::history::internals::ports::definition_names::DefinitionNames;
use crate::history::internals::ports::kept_versions::KeptVersions;
use crate::history::internals::ports::version_store::VersionStore;
use crate::platform::adapters::counted_random_bytes::CountedRandomBytes;
use crate::platform::adapters::system_clock::SystemClock;
use crate::platform::adapters::system_random_bytes::SystemRandomBytes;
use crate::platform::ports::clock::Clock;
use crate::platform::ports::random_bytes::RandomBytes;
use crate::workspace::main::Workspace;

pub struct History {
    /// The workspace, which knows the held files and what Git ignores.
    pub(super) workspace: Arc<Workspace>,
    /// The agents, which know who a session is.
    pub(super) agents: Arc<Agents>,
    /// The documents, which know where in its file a place in a block is.
    pub(super) documents: Arc<Documents>,
    draft: Mutex<Draft>,
    pub(super) line: SharedLine,
    left_out: Mutex<LeftOut>,
    // The ports, each filled below.
    pub(super) versions: Arc<dyn VersionStore>,
    pub(super) kept: Arc<dyn KeptVersions>,
    pub(super) names: Arc<dyn DefinitionNames>,
    pub(super) person: Arc<dyn CommittingPerson>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) random: Arc<dyn RandomBytes>,
}

impl History {
    /// The feature as the running core uses it, for the repository at `root`. Its record is in the folder that the variable
    /// `SORCERER_HISTORIES` names, or in the person's own folder where that is not set. Nothing is read or made on the disk
    /// before the first change is recorded, so a client that never records leaves nothing behind.
    ///
    /// No test calls it: it would write in the person's own folder. `keeping_in` is for them.
    pub fn real(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        root: &Path,
    ) -> History {
        let histories = HistoriesFolder::OfTheEnvironment;
        let reading = LeylineReading::of_the_repository_at(root, histories.clone());
        History {
            workspace,
            agents,
            documents,
            draft: Mutex::default(),
            line: SharedLine::default(),
            left_out: Mutex::default(),
            // Each port's real adapter.
            versions: Arc::new(LeylineVersions::of_the_repository_at(root, histories)),
            kept: Arc::new(reading),
            names: Arc::new(LeylineNames),
            person: Arc::new(GitPerson::of_the_repository_at(root)),
            clock: Arc::new(SystemClock),
            random: Arc::new(SystemRandomBytes),
        }
    }

    /// The feature as a test uses it: over the given workspace and agents, which are themselves in memory, with a store and
    /// a person that the test has in its hand. The first change gets the id 1, the next one 2, and so on.
    pub fn in_memory(
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
    ) -> (History, TestVersions, TestPerson) {
        let versions = TestVersions::default();
        let person = TestPerson::default();
        let reading = InMemoryReading {
            versions: Arc::clone(&versions.0),
        };
        let history = History {
            workspace,
            agents,
            documents,
            draft: Mutex::default(),
            line: SharedLine::default(),
            left_out: Mutex::default(),
            // Each port's in-memory double. The names need none: they are worked out from the text alone.
            versions: Arc::clone(&versions.0) as Arc<_>,
            kept: Arc::new(reading),
            names: Arc::new(LeylineNames),
            person: Arc::clone(&person.0) as Arc<_>,
            clock,
            random: Arc::new(CountedRandomBytes::default()),
        };
        (history, versions, person)
    }

    /// The same with the real store, whose records are in `histories`, for a test over a temporary folder: `root` is the
    /// repository's.
    pub fn keeping_in(
        histories: &Path,
        root: &Path,
        workspace: Arc<Workspace>,
        agents: Arc<Agents>,
        documents: Arc<Documents>,
        clock: Arc<dyn Clock>,
    ) -> (History, TestPerson) {
        let person = TestPerson::default();
        let histories = HistoriesFolder::At(histories.to_path_buf());
        let reading = LeylineReading::of_the_repository_at(root, histories.clone());
        let history = History {
            workspace,
            agents,
            documents,
            draft: Mutex::default(),
            line: SharedLine::default(),
            left_out: Mutex::default(),
            versions: Arc::new(LeylineVersions::of_the_repository_at(root, histories)),
            kept: Arc::new(reading),
            names: Arc::new(LeylineNames),
            person: Arc::clone(&person.0) as Arc<_>,
            clock,
            // Two of them can keep in one record, so no two changes may have one id.
            random: Arc::new(SystemRandomBytes),
        };
        (history, person)
    }

    /// The draft, locked. Whoever has a change of it puts that in line before letting go, so the line has the order of the
    /// events. The lock is taken before those of `documents` and `workspace`, never after. A poisoned one is taken over: a
    /// draft that missed a part of an event hands in a text that the store then finds nobody the author of.
    pub(super) fn draft(&self) -> MutexGuard<'_, Draft> {
        self.draft.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The paths that were left out last. Only the thread that records reads them and changes them, so the lock is held for
    /// no longer than that.
    pub(super) fn left_out(&self) -> LeftOut {
        self.locked_left_out().clone()
    }

    pub(super) fn is_left_out_now(&self, left_out: LeftOut) {
        *self.locked_left_out() = left_out;
    }

    fn locked_left_out(&self) -> MutexGuard<'_, LeftOut> {
        self.left_out.lock().unwrap_or_else(PoisonError::into_inner)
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

    /// Whoever reads back what is kept finds it in use after `times` more reads.
    pub fn is_in_use_after_reads(&self, times: usize) {
        self.0.is_in_use_after_reads(times);
    }

    /// How often somebody tried to read back what is kept.
    pub fn reads_tried(&self) -> usize {
        self.0.reads_tried()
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
