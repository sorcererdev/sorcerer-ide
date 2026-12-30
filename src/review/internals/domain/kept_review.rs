//! What is kept of the review between two runs of the core.

use std::collections::{BTreeMap, BTreeSet};

use crate::kernel::text::Text;
use crate::workspace::{Author, FilePath, LastChange};

use super::agent::{AgentNow, AgentSeen};
use super::file_hunks::FileHunks;
use super::file_mark::{DeletedFile, FileMarks};
use super::held_review::Reviewed;
use super::row::RowSeen;

/// What is to review in the files as the disk has them. What is in unsaved edits alone goes with the core, as those do.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptReview {
    /// The run of the core that kept it. The next run has the next number.
    pub run: u64,
    /// The agents that did any of it.
    pub agents: Vec<AgentNow>,
    /// By the path, those left out where nothing is to review.
    pub paths: BTreeMap<FilePath, KeptPath>,
}

/// What is to review at one path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeptPath {
    /// The hunks of the file and the text that they are in. `None` when there are none, unless an agent made the file: an
    /// empty new file is to review too.
    pub hunks: Option<FileHunks>,
    pub marks: FileMarks,
    /// The files that agents deleted there, the last at the end.
    pub deleted: Vec<DeletedFile>,
}

impl KeptReview {
    /// Whether this says something that `last`, which was last written, does not. Where nothing is to review nothing has to
    /// be written, so a repository in which no agent works gets no file.
    pub fn is_worth_a_write_after(&self, last: Option<&KeptReview>) -> bool {
        let had_something = last.is_some_and(|last| !last.paths.is_empty());
        (had_something || !self.paths.is_empty()) && last != Some(self)
    }
}

impl KeptPath {
    pub fn has_nothing(&self) -> bool {
        *self == KeptPath::default()
    }

    /// Every agent that is named in it.
    fn agents(&self) -> BTreeSet<AgentSeen> {
        let deleted = self.deleted.iter().flat_map(|deleted| {
            let of_the_file = agents_of(Some(&deleted.hunks), &deleted.marks);
            of_the_file.into_iter().chain([deleted.by])
        });
        let there = agents_of(self.hunks.as_ref(), &self.marks);
        there.into_iter().chain(deleted).collect()
    }
}

fn agents_of(hunks: Option<&FileHunks>, marks: &FileMarks) -> BTreeSet<AgentSeen> {
    let of_the_hunks = hunks.map(FileHunks::agents).unwrap_or_default();
    let renamed = marks.renamed.iter().flat_map(|renamed| &renamed.by);
    let of_the_marks = renamed.chain(&marks.made).copied();
    of_the_hunks.into_iter().chain(of_the_marks).collect()
}

/// What is kept of the state, and the state that a new core makes of it.
impl Reviewed {
    /// The state of the run after the one that kept `kept`, before any of its files is looked at.
    pub fn after_the_run_of(kept: KeptReview) -> Reviewed {
        let nothing = Reviewed::of_the_run(kept.run + 1);
        let agents = kept.agents.into_iter();
        let start = Reviewed {
            agents: agents.map(|agent| (agent.agent, agent)).collect(),
            kept: kept.paths.clone(),
            ..nothing
        };
        kept.paths
            .into_iter()
            .fold(start, |reviewed, (file, path)| reviewed.with(file, path))
    }

    /// `file` was found with `text`, which holds the changes up to `followed`. What it has other than when it was kept,
    /// the disk did in between. One that an agent had deleted is there again.
    pub fn found(&mut self, file: &FilePath, text: &Text, followed: LastChange) {
        if !self.files.contains_key(file) {
            self.have_it_again(file, None);
        }
        if let Some(hunks) = self.files.get_mut(file) {
            *hunks = hunks.found_with(text, followed, Author::Disk, self.run);
        }
    }

    /// Every path where something is to review, or was when it was last kept.
    pub fn paths_to_keep(&self) -> BTreeSet<FilePath> {
        let has_something = |file: &FilePath| !self.now_at(file).has_nothing();
        let now = self.files().into_iter().filter(has_something);
        now.chain(self.kept.keys().cloned()).collect()
    }

    /// What is to review now at each of `saved`, which has no unsaved edits, is what is kept of it from now on.
    pub fn keep(&mut self, saved: impl IntoIterator<Item = FilePath>) {
        for file in saved {
            let now = self.now_at(&file);
            self.keep_at(file, now);
        }
    }

    pub fn to_be_kept(&self) -> KeptReview {
        let named: BTreeSet<AgentSeen> = self.kept.values().flat_map(KeptPath::agents).collect();
        let agents = named.iter().filter_map(|agent| self.agents.get(agent));
        KeptReview {
            run: self.run,
            agents: agents.cloned().collect(),
            paths: self.kept.clone(),
        }
    }

    /// Takes `row`, which a person accepted, out of what is kept, where it is the same there. If it is not, the saved text
    /// has something in that place which they have not read, and that is listed once the file has the saved text again.
    pub(super) fn accept_in_what_is_kept(&mut self, row: &RowSeen) {
        let mut then = self.only_what_is_kept_at(&[&row.file]);
        then.accept_as(row, then.what_is(row));
        self.keep_at(row.file.clone(), then.now_at(&row.file));
    }

    /// Follows that `author` renamed `from` to `to` in what is kept, as the disk has it at once. A file that an agent
    /// made and nobody saved was never on the disk, so nothing is kept of it.
    pub(super) fn rename_what_is_kept(&mut self, from: &FilePath, to: &FilePath, author: Author) {
        let was_made = self.marks.get(from).is_some_and(|it| it.made.is_some());
        if was_made && !self.kept.contains_key(from) {
            return;
        }
        let mut then = self.only_what_is_kept_at(&[from, to]);
        then.rename(from, to, author);
        for file in [from, to] {
            self.keep_at(file.clone(), then.now_at(file));
        }
    }

    /// The state as it is when each of `files` has its saved text again.
    fn only_what_is_kept_at(&self, files: &[&FilePath]) -> Reviewed {
        let kept = files.iter().filter_map(|file| {
            let path = self.kept.get(file)?;
            Some(((*file).clone(), path.clone()))
        });
        let nothing = Reviewed::of_the_run(self.run);
        kept.fold(nothing, |reviewed, (file, path)| reviewed.with(file, path))
    }

    fn with(mut self, file: FilePath, path: KeptPath) -> Reviewed {
        self.files
            .extend(path.hunks.map(|hunks| (file.clone(), hunks)));
        self.marks.insert(file, path.marks);
        self.deleted.extend(path.deleted);
        self
    }

    fn keep_at(&mut self, file: FilePath, path: KeptPath) {
        if path.has_nothing() {
            self.kept.remove(&file);
        } else {
            self.kept.insert(file, path);
        }
    }

    fn now_at(&self, file: &FilePath) -> KeptPath {
        let marks = self.marks.get(file).cloned().unwrap_or_default();
        let is_to_be_kept = |hunks: &&FileHunks| marks.made.is_some() || !hunks.held().is_empty();
        let hunks = self.files.get(file).filter(is_to_be_kept);
        let deleted = self.deleted.iter().filter(|deleted| deleted.file == *file);
        KeptPath {
            hunks: hunks.map(FileHunks::to_be_kept),
            marks,
            deleted: deleted.cloned().collect(),
        }
    }
}
