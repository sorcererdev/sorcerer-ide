//! What is to review in every file, behind one lock.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::workspace::{Author, ChangeMade, FilePath, LastChange};

use super::agent::{AgentNow, AgentSeen};
use super::file_hunks::FileHunks;
use super::hunk::{Hunk, HunkNumber};
use super::row::RowSeen;

/// The state of the feature. Its lock is taken before that of `documents` and of `workspace`, never after, and no file is
/// parsed while it is held.
#[derive(Debug)]
pub struct HeldReview(Mutex<Reviewed>);

/// Every file that was changed, with its hunks, and every agent that changed one.
#[derive(Clone, Debug)]
pub struct Reviewed {
    /// Which run of the core this is.
    run: u64,
    agents: BTreeMap<AgentSeen, AgentNow>,
    files: BTreeMap<FilePath, FileHunks>,
}

impl HeldReview {
    /// Nothing to review, in the run `run` of the core.
    pub fn of_the_run(run: u64) -> HeldReview {
        HeldReview(Mutex::new(Reviewed {
            run,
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

    /// The hunks of `file` that are to review, down the file.
    pub fn to_review_in(&self, file: &FilePath) -> Vec<Hunk> {
        let hunks = self.files.get(file);
        hunks.map(FileHunks::to_review).unwrap_or_default()
    }

    /// Every file that was changed, by its path.
    pub fn files(&self) -> Vec<FilePath> {
        self.files.keys().cloned().collect()
    }

    /// What is known of `agent`, or `None` when it changed nothing.
    pub fn named(&self, agent: &AgentSeen) -> Option<AgentNow> {
        self.agents.get(agent).cloned()
    }

    /// Takes the hunks of `file` through `changes`, one after another, those left out that they went through before.
    /// `about` says what is known of an agent. It is asked at the agent's first change, and at each one after it until
    /// the agent's client has said what it is.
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
            let after = hunks.after(change, self.run);
            self.files.insert(file.clone(), after);
        }
    }

    /// Takes the hunks of `row`, which a person accepted, out of their file.
    pub fn accept(&mut self, row: &RowSeen) {
        if let Some(hunks) = self.files.get_mut(&row.file) {
            *hunks = hunks.accepted(&row.hunks);
        }
    }

    /// Takes the hunks `chosen` out of `file`, which `change` has just turned back.
    pub fn reject(&mut self, file: &FilePath, chosen: &BTreeSet<HunkNumber>, change: &ChangeMade) {
        if let Some(hunks) = self.files.get_mut(file) {
            *hunks = hunks.rejected(chosen, change);
        }
    }

    fn note_the_agent(&mut self, change: &ChangeMade, about: impl Fn(AgentSeen) -> AgentNow) {
        if let Author::Session(session) = change.author {
            let agent = AgentSeen {
                run: self.run,
                session,
            };
            let noted = self.agents.entry(agent).or_insert_with(|| about(agent));
            if noted.client.is_none() {
                noted.client = about(agent).client;
            }
        }
    }
}
