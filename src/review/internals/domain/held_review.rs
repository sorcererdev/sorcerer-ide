//! What is to review in every file, behind one lock.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::workspace::{Author, ChangeMade, FilePath, LastChange};

use super::agent::{AgentNow, AgentSeen};
use super::file_hunks::FileHunks;
use super::hunk::HunkNumbers;

/// The state of the feature. Its lock is taken before that of `documents` and of `workspace`, never after, and no file is
/// parsed while it is held.
#[derive(Debug)]
pub struct HeldReview(Mutex<Reviewed>);

/// Every file that was changed, with its hunks, and every agent that changed one.
#[derive(Clone, Debug)]
pub struct Reviewed {
    /// Which run of the core this is.
    run: u64,
    numbers: HunkNumbers,
    agents: BTreeMap<AgentSeen, AgentNow>,
    files: BTreeMap<FilePath, FileHunks>,
}

impl HeldReview {
    /// Nothing to review, in the run `run` of the core.
    pub fn of_the_run(run: u64) -> HeldReview {
        HeldReview(Mutex::new(Reviewed {
            run,
            numbers: HunkNumbers::default(),
            agents: BTreeMap::new(),
            files: BTreeMap::new(),
        }))
    }

    /// The state, for as long as the guard is held. A poisoned lock is taken over: each change puts one whole
    /// `FileHunks` in place of another, so a panic leaves the state whole.
    pub fn locked(&self) -> MutexGuard<'_, Reviewed> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Reviewed {
    /// The last change to `file` that its hunks went through.
    pub fn followed(&self, file: &FilePath) -> LastChange {
        let hunks = self.files.get(file);
        hunks.map_or(LastChange::NoneYet, FileHunks::followed)
    }

    pub fn hunks_of(&self, file: &FilePath) -> Option<&FileHunks> {
        self.files.get(file)
    }

    /// Takes the hunks of `file` through `changes`, one after another, those left out that they went through before.
    /// `about` says what is known of an agent, and is asked at the agent's first change.
    pub fn follow<'a>(
        &mut self,
        file: &FilePath,
        changes: impl IntoIterator<Item = &'a ChangeMade>,
        about: impl Fn(AgentSeen) -> AgentNow,
    ) {
        for change in changes {
            self.note_the_agent(change, &about);
            let nothing_yet;
            let hunks = match self.files.get(file) {
                Some(hunks) => hunks,
                None => {
                    nothing_yet = FileHunks::of_a_reviewed_text(change.before.clone());
                    &nothing_yet
                }
            };
            let after = hunks.after(change, self.run, &mut self.numbers);
            self.files.insert(file.clone(), after);
        }
    }

    fn note_the_agent(&mut self, change: &ChangeMade, about: impl Fn(AgentSeen) -> AgentNow) {
        if let Author::Session(session) = change.author {
            let agent = AgentSeen {
                run: self.run,
                session,
            };
            self.agents.entry(agent).or_insert_with(|| about(agent));
        }
    }
}
