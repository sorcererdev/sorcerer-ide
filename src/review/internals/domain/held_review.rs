//! What is to review in every file, behind one lock.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::kernel::text::Text;
use crate::workspace::{Author, ChangeMade, FilePath, LastChange};

use super::agent::{AgentNow, AgentSeen};
use super::file_hunks::FileHunks;
use super::file_mark::{DeletedFile, FileMarks, ItsPath};
use super::hunk::{Hunk, HunkNumber};
use super::kept_review::KeptPath;
use super::row::{Row, RowIs, RowSeen};

/// The state of the feature. Its lock is taken before that of `documents` and of `workspace`, never after, and no file is
/// parsed while it is held.
#[derive(Debug)]
pub struct HeldReview(Mutex<Reviewed>);

/// Every file that was changed, with its hunks and marks, those that agents deleted, and every agent that changed one.
#[derive(Clone, Debug)]
pub struct Reviewed {
    /// Which run of the core this is.
    pub(super) run: u64,
    pub(super) agents: BTreeMap<AgentSeen, AgentNow>,
    pub(super) files: BTreeMap<FilePath, FileHunks>,
    pub(super) marks: BTreeMap<FilePath, FileMarks>,
    /// In the order they were deleted. A path may be here twice: another file was renamed to it and deleted too.
    pub(super) deleted: Vec<DeletedFile>,
    /// What was to review at each path when it last had no unsaved edits. The next core gets this, and so does a file
    /// whose edits are discarded. The paths where nothing was are left out.
    pub(super) kept: BTreeMap<FilePath, KeptPath>,
}

/// What turns a row of a whole file back.
#[derive(Clone, Debug)]
pub enum TurnedBackBy {
    /// Deleting the file, as long as it has the text that was read.
    Deleting { file: FilePath, text: Text },
    /// Making it again with its text.
    Making { file: FilePath, text: Text },
    /// Giving it its path back.
    Renaming { file: FilePath, to: FilePath },
}

impl HeldReview {
    /// Nothing to review, in the run `run` of the core.
    pub fn of_the_run(run: u64) -> HeldReview {
        HeldReview(Mutex::new(Reviewed::of_the_run(run)))
    }

    /// The state, for as long as the guard is held. A poisoned lock is taken over: each change puts one whole
    /// `FileHunks` in place of another, so a panic leaves the state whole.
    pub fn locked(&self) -> MutexGuard<'_, Reviewed> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Reviewed {
    pub fn of_the_run(run: u64) -> Reviewed {
        Reviewed {
            run,
            agents: BTreeMap::new(),
            files: BTreeMap::new(),
            marks: BTreeMap::new(),
            deleted: Vec::new(),
            kept: BTreeMap::new(),
        }
    }

    /// Which run of the core this is.
    pub fn run(&self) -> u64 {
        self.run
    }

    /// The last change to `file` that its hunks went through.
    pub fn followed(&self, file: &FilePath) -> LastChange {
        let deleted = || self.last_deleted_at(file).map(|at| &self.deleted[at].hunks);
        let hunks = self.files.get(file).or_else(deleted);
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

    /// The first line of each of these hunks and how many new lines it has.
    pub fn places_to_review_in(&self, file: &FilePath) -> Vec<(usize, usize)> {
        let hunks = self.files.get(file);
        hunks.map(FileHunks::places_to_review).unwrap_or_default()
    }

    /// Whether the list has a row for `file`: of its hunks, or of what an agent did to it as a whole.
    pub fn has_a_row_for(&self, file: &FilePath) -> bool {
        let is_renamed = || {
            let marks = self.marks.get(file);
            marks.is_some_and(|marks| marks.renamed.is_some())
        };
        let is_deleted = || self.deleted.iter().any(|deleted| deleted.file == *file);
        !self.places_to_review_in(file).is_empty()
            || self.is_new(file)
            || is_renamed()
            || is_deleted()
    }

    /// Every file of which something may be to review, by its path.
    pub fn files(&self) -> BTreeSet<FilePath> {
        let deleted = self.deleted.iter().map(|deleted| &deleted.file);
        let there = self.files.keys().chain(self.marks.keys());
        there.chain(deleted).cloned().collect()
    }

    /// Whether an agent made `file` and no line of it is reviewed yet. It is one row then.
    pub fn is_new(&self, file: &FilePath) -> bool {
        let is_made = self.marks.get(file).is_some_and(|it| it.made.is_some());
        let hunks = self.files.get(file);
        is_made && hunks.is_some_and(FileHunks::is_all_to_review)
    }

    /// The rows of what agents did to `file` as a whole: one if it is new, or was renamed, and one for each time that a
    /// file was deleted there.
    pub fn rows_of_the_whole(&self, file: &FilePath) -> Vec<Row> {
        let deleted = self.deleted.iter().filter(|deleted| deleted.file == *file);
        let marks = self.marks.get(file);
        let made = marks.and_then(|marks| marks.made);
        let hunks = self.files.get(file);
        let there = match (hunks, made) {
            (Some(hunks), Some(agent)) if self.is_new(file) => {
                Some(Row::of_a_new_file(file, agent, hunks))
            }
            _ => marks
                .and_then(|marks| marks.renamed.as_ref())
                .map(|renamed| Row::of_a_renamed_file(file, renamed, hunks)),
        };
        deleted.map(Row::of_a_deleted_file).chain(there).collect()
    }

    /// What is known of `agent`, or `None` when it changed nothing.
    pub fn named(&self, agent: &AgentSeen) -> Option<AgentNow> {
        self.agents.get(agent).cloned()
    }

    /// Takes the hunks of `file` through `changes`, one after another, those left out that they went through before.
    /// `about` says what is known of an agent. It is asked at the agent's first change, and at each one after it until
    /// the agent's client has said what it is.
    ///
    /// A deleted file that changes is there again, as after `git checkout`.
    pub fn follow<'a>(
        &mut self,
        file: &FilePath,
        changes: impl IntoIterator<Item = &'a ChangeMade>,
        about: impl Fn(AgentSeen) -> AgentNow,
    ) {
        for change in changes {
            if self.followed(file).holds(change.number) {
                continue;
            }
            self.note_the_agent(change.author, &about);
            self.have_it_again(file, None);
            let nothing_yet;
            let hunks = match self.files.get(file) {
                Some(hunks) => hunks,
                None => {
                    nothing_yet = FileHunks::of_a_reviewed_text(change.before.clone());
                    &nothing_yet
                }
            };
            let kept = self.kept.get(file).and_then(|kept| kept.hunks.as_ref());
            let after = hunks.after(change, self.run, kept);
            self.files.insert(file.clone(), after);
        }
    }

    /// `author` made `file` with `text`, which holds the changes to its path up to `followed`.
    ///
    /// Where an agent had deleted a file it is that file again, with its hunks, and what differs in its text is a change
    /// by `author`. Any other file that an agent makes is new, and one that somebody else makes has nothing to review.
    pub fn made(
        &mut self,
        file: &FilePath,
        text: &Text,
        followed: LastChange,
        author: Author,
        about: impl Fn(AgentSeen) -> AgentNow,
    ) {
        self.note_the_agent(author, about);
        if self.have_it_again(file, Some(text)) {
            let again = &self.files[file];
            let hunks = again.found_with(text, followed, author, self.run);
            self.files.insert(file.clone(), hunks);
            return;
        }
        let of_nothing = FileHunks::of_a_reviewed_text(Text::new(""));
        let before = self.files.get(file).unwrap_or(&of_nothing).all_reviewed();
        let agent = self.agent_of(author);
        let hunks = match agent {
            Some(agent) => before.made_anew(text.clone(), followed, agent),
            None => before.found_with(text, followed, author, self.run),
        };
        let marks = FileMarks {
            made: agent,
            renamed: None,
        };
        self.files.insert(file.clone(), hunks);
        self.marks.insert(file.clone(), marks);
    }

    /// `author` deleted `file`, which had `text`.
    ///
    /// Of a file that an agent made and nobody looked at nothing is left. When the disk took the file, its hunks wait:
    /// it may be there again, as after `git stash pop`. A delete is on the disk at once, so this is kept.
    pub fn deleted(
        &mut self,
        file: &FilePath,
        text: &Text,
        author: Author,
        about: impl Fn(AgentSeen) -> AgentNow,
    ) {
        self.note_the_agent(author, about);
        let run = self.run;
        match (author, self.agent_of(author)) {
            (Author::Disk, _) => {}
            (_, Some(agent)) if !self.is_new(file) => {
                let hunks = self.files.remove(file);
                let hunks = hunks.unwrap_or_else(|| FileHunks::of_a_reviewed_text(text.clone()));
                self.deleted.push(DeletedFile {
                    file: file.clone(),
                    by: agent,
                    hunks: hunks.found_with(text, hunks.followed(), Author::Disk, run),
                    marks: self.marks.remove(file).unwrap_or_default(),
                    path: ItsPath::Free,
                });
            }
            _ => {
                self.marks.remove(file);
                if let Some(hunks) = self.files.get_mut(file) {
                    *hunks = hunks.all_reviewed();
                }
            }
        }
        self.keep([file.clone()]);
    }

    /// `author` gave the file at `from` the path `to`, where no file was.
    pub fn renamed(
        &mut self,
        from: &FilePath,
        to: &FilePath,
        author: Author,
        about: impl Fn(AgentSeen) -> AgentNow,
    ) {
        self.note_the_agent(author, about);
        self.rename_what_is_kept(from, to, author);
        self.rename(from, to, author);
    }

    pub(super) fn rename(&mut self, from: &FilePath, to: &FilePath, author: Author) {
        let went = self.files.remove(to);
        if let Some(hunks) = self.files.remove(from) {
            let hunks = match &went {
                Some(went) => hunks.numbered_after(went),
                None => hunks,
            };
            self.files.insert(to.clone(), hunks);
        }
        let marks = self.marks.remove(from).unwrap_or_default();
        let marks = match self.agent_of(author) {
            Some(agent) => marks.renamed_by(agent, from, to),
            None => marks.renamed_by_a_person(),
        };
        self.marks.insert(to.clone(), marks);
        let deleted = self.deleted.iter_mut();
        for deleted in deleted.filter(|deleted| deleted.file == *to) {
            deleted.path = ItsPath::Taken;
        }
    }

    /// What `row` is now, or `None` when it is not what the person has read any more.
    pub fn what_is(&self, row: &RowSeen) -> Option<RowIs> {
        let rows = self.rows_of_the_whole(&row.file).into_iter();
        let of_the_whole = rows.filter(|whole| whole.as_seen() == *row);
        let of_lines = || {
            let is_there =
                !self.is_new(&row.file) && row.is_still_in(&self.to_review_in(&row.file));
            is_there.then_some(RowIs::RestOfFile)
        };
        of_the_whole.map(|row| row.what).next().or_else(of_lines)
    }

    /// What turns `row` back, if it is of a whole file.
    pub fn turned_back_by(&self, row: &RowSeen) -> Option<TurnedBackBy> {
        let file = row.file.clone();
        match self.what_is(row)? {
            RowIs::NewFile => Some(TurnedBackBy::Deleting {
                text: self.files.get(&file)?.text().clone(),
                file,
            }),
            RowIs::DeletedFile => Some(TurnedBackBy::Making {
                text: self.deleted[self.deleted_as(row)?].hunks.text().clone(),
                file,
            }),
            RowIs::Renamed { from } => Some(TurnedBackBy::Renaming { file, to: from }),
            RowIs::Definition { .. } | RowIs::RestOfFile => None,
        }
    }

    /// Takes what a person accepted in `row` out of what is to review.
    pub fn accept(&mut self, row: &RowSeen) {
        self.accept_as(row, self.what_is(row));
        self.accept_in_what_is_kept(row);
    }

    pub(super) fn accept_as(&mut self, row: &RowSeen, what: Option<RowIs>) {
        match what {
            Some(RowIs::DeletedFile) => {
                if let Some(at) = self.deleted_as(row) {
                    let deleted = self.deleted.remove(at);
                    let hunks = deleted.hunks.all_reviewed();
                    self.files.entry(deleted.file).or_insert(hunks);
                }
            }
            Some(RowIs::NewFile) => {
                self.marks.remove(&row.file);
                self.accept_hunks(row);
            }
            Some(RowIs::Renamed { .. }) => {
                if let Some(marks) = self.marks.get_mut(&row.file) {
                    marks.renamed = None;
                }
            }
            Some(RowIs::Definition { .. } | RowIs::RestOfFile) => self.accept_hunks(row),
            None => {}
        }
    }

    fn accept_hunks(&mut self, row: &RowSeen) {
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

    /// Whether `file`, which nobody has now, was deleted by an agent and is there again from now on, with what was to
    /// review in it. With a `text` it is the last one deleted there that had that very text, if there is one: a person
    /// who takes the row of an older one back gets that one.
    pub(super) fn have_it_again(&mut self, file: &FilePath, text: Option<&Text>) -> bool {
        let had_the_text = |deleted: &DeletedFile| {
            deleted.file == *file && text.is_some_and(|text| deleted.hunks.text() == text)
        };
        let the_same = self.deleted.iter().rposition(had_the_text);
        let Some(at) = the_same.or_else(|| self.last_deleted_at(file)) else {
            return false;
        };
        let again = self.deleted.remove(at);
        self.files.insert(file.clone(), again.hunks);
        self.marks.insert(file.clone(), again.marks);
        true
    }

    /// Where in `deleted` the last file is that was at `file` and whose path is still its own.
    fn last_deleted_at(&self, file: &FilePath) -> Option<usize> {
        let is_it = |deleted: &DeletedFile| deleted.file == *file && deleted.path == ItsPath::Free;
        self.deleted.iter().rposition(is_it)
    }

    /// Where in `deleted` the file is that a person has read as `row`.
    fn deleted_as(&self, row: &RowSeen) -> Option<usize> {
        let mut deleted = self.deleted.iter();
        deleted.position(|deleted| Row::of_a_deleted_file(deleted).as_seen() == *row)
    }

    fn agent_of(&self, author: Author) -> Option<AgentSeen> {
        match author {
            Author::Session(session) => Some(AgentSeen {
                run: self.run,
                session,
            }),
            Author::Person | Author::Disk => None,
        }
    }

    fn note_the_agent(&mut self, author: Author, about: impl Fn(AgentSeen) -> AgentNow) {
        if let Some(agent) = self.agent_of(author) {
            let noted = self.agents.entry(agent).or_insert_with(|| about(agent));
            if noted.client.is_none() {
                noted.client = about(agent).client;
            }
        }
    }
}
