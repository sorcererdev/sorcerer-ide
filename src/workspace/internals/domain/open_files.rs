//! The open files, and the cell that holds them and the lock commands take.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use super::author::Event;
use super::changes::LastChange;
use super::file_path::FilePath;
use super::last_seen::{Edits, LastSeen};
use super::open_file::OpenFile;
use super::outcome::Outcome;
use super::refusal::Refusal;

/// Every file held, by path, in path order. A value: a command makes a new one and swaps it in
/// whole.
#[derive(Clone, Debug, Default)]
pub struct OpenFiles {
    /// Each file that is held. One that went from its path, or whose bytes there are no longer text, stays
    /// here as it was held then: its text, its steps and its changes. It is closed to everyone (see
    /// `OpenFile::is_closed_to_everyone`). When a text is at the path again, that is the next change from
    /// the text here, so a path has one history and a file that went is a gap in it, not its end.
    files: BTreeMap<FilePath, Arc<OpenFile>>,
    /// The last change of each path that a file was renamed to while nobody had it open. The file
    /// goes on from it when it is opened, so a number never names two changes of one path.
    last_changes_of_the_closed: BTreeMap<FilePath, LastChange>,
    /// What is left of the round that is on: the files still to be looked at since the disk was last said
    /// to have changed.
    still_to_look_at: BTreeSet<FilePath>,
}

impl OpenFiles {
    /// The open file at `path`, or `None` when it is not open. One that is closed to everyone is not.
    pub fn get(&self, path: &FilePath) -> Option<&Arc<OpenFile>> {
        self.held(path).filter(|file| !file.is_closed_to_everyone())
    }

    /// The file held at `path`, open or closed to everyone: the text that the next change there starts
    /// from.
    pub fn held(&self, path: &FilePath) -> Option<&Arc<OpenFile>> {
        self.files.get(path)
    }

    /// The open files with their paths, in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&FilePath, &Arc<OpenFile>)> {
        self.files
            .iter()
            .filter(|(_, file)| !file.is_closed_to_everyone())
    }

    /// These open files with `file` at `path`, in place of what was held there. The other files are
    /// shared, not copied.
    pub fn with(&self, path: &FilePath, file: impl Into<OpenFile>) -> OpenFiles {
        let mut after = self.clone();
        after.files.insert(path.clone(), Arc::new(file.into()));
        after
    }

    /// These open files once the one at `path` went from there, with its unsaved edits if it had any:
    /// it is held as it was, and closed to everyone. The others are shared. Where nothing is held there
    /// is nothing to close.
    pub fn gone(&self, path: &FilePath) -> OpenFiles {
        match self.held(path) {
            Some(held) => self.with(path, held.last_seen_as(LastSeen::Gone(Edits::AllSaved))),
            None => self.clone(),
        }
    }

    /// Whether the file at `path` is open here and is the very one that is open in `other`. Every change
    /// makes a new file, also a save, or a look that found another stamp on the disk, so a file that is the
    /// same was not touched since.
    pub fn has_the_same_file_open(&self, path: &FilePath, other: &OpenFiles) -> bool {
        match (self.get(path), other.get(path)) {
            (Some(here), Some(there)) => Arc::ptr_eq(here, there),
            _ => false,
        }
    }

    /// These open files with the file at `path` as `other` holds it, if it does. The others stay as they
    /// are here.
    pub fn with_the_file_of(&self, path: &FilePath, other: &OpenFiles) -> OpenFiles {
        let mut after = self.clone();
        after.files.remove(path);
        let file = other.held(path).cloned();
        after.files.extend(file.map(|file| (path.clone(), file)));
        after
    }

    /// The last change to the file at `path`, held or not: none yet when it was never changed here. A
    /// file just opened or made goes on from it.
    pub fn last_change(&self, path: &FilePath) -> LastChange {
        match self.held(path) {
            Some(file) => file.changes.last_change(),
            None => {
                let closed = self.last_changes_of_the_closed.get(path).copied();
                closed.unwrap_or_default()
            }
        }
    }

    /// These open files once a file that nobody has open was renamed to `path`, where nothing is held:
    /// the last change there was `last`. For a path never changed there is no number to remember.
    pub fn with_a_closed_file_at(&self, path: &FilePath, last: LastChange) -> OpenFiles {
        let mut after = self.clone();
        if last != LastChange::NoneYet {
            after.last_changes_of_the_closed.insert(path.clone(), last);
        }
        after
    }

    /// Whether a round is on: a file is still to be looked at.
    pub fn is_looking(&self) -> bool {
        !self.still_to_look_at.is_empty()
    }

    /// These open files at the start of a round: every file held, open or not, is to be looked at.
    pub fn with_every_file_to_look_at(&self) -> OpenFiles {
        OpenFiles {
            still_to_look_at: self.files.keys().cloned().collect(),
            ..self.clone()
        }
    }

    /// The next file to look at, the first in path order, and these open files with that one out of the
    /// round. With `src/a.rs` and `src/b.rs` still to be looked at it is `src/a.rs`, and `src/b.rs` is left.
    /// `None` when no round is on.
    pub fn without_the_next_to_look_at(&self) -> (Option<FilePath>, OpenFiles) {
        let mut after = self.clone();
        let next = after.still_to_look_at.pop_first();
        (next, after)
    }
}

/// Holds the current open files, or that the workspace is closed. A query takes the current
/// value and works from it, so it never waits for a command and never sees one half done.
/// Commands change the files one at a time.
///
/// Once `close` has succeeded the workspace stays closed: every later command, and every later
/// query, is refused as `Closed`. The order is kept by the command lock alone, so a replace that
/// arrives while the core stops is either done before the close (and so counted as unsaved by
/// it) or refused after it; it is never done and then lost.
#[derive(Debug, Default)]
pub struct OpenFilesCell {
    current: RwLock<Held>,
    /// Held by a command while it changes the files, so two commands never change the same ones. What a
    /// command worked out before it took the lock counts only if its file is still the same.
    commands: Mutex<()>,
}

/// What the cell holds: the open files, or nothing more, ever, once closed.
#[derive(Clone, Debug)]
enum Held {
    Open(Arc<OpenFiles>),
    Closed,
}

impl Default for Held {
    fn default() -> Held {
        Held::Open(Arc::default())
    }
}

impl OpenFilesCell {
    /// The open files as they are now: a query's snapshot, which later commands do not change.
    /// Refused as `Closed` once the workspace is closed.
    pub fn now(&self) -> Result<Arc<OpenFiles>, Refusal> {
        // A poisoned lock is taken over: the value inside is whole, since it is only ever swapped.
        let current = self.current.read().unwrap_or_else(PoisonError::into_inner);
        match &*current {
            Held::Open(files) => Ok(Arc::clone(files)),
            Held::Closed => Err(Refusal::Closed),
        }
    }

    /// The open files as they are once no command is running, for a query that is asked because of an
    /// event. An event is announced a moment before the files are swapped in, so [`OpenFilesCell::now`]
    /// may still give those from before the change it tells of.
    ///
    /// The lock is held only to read, so nothing waits for what the query then does. A command that
    /// called this would wait for itself.
    pub fn now_between_commands(&self) -> Result<Arc<OpenFiles>, Refusal> {
        // A poisoned lock is taken over: it guards nothing but the order of commands.
        let _no_command_runs = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        self.now()
    }

    /// Runs `command` on the open files, once no other command is running, and swaps in the
    /// files it makes. Two authors who replace the same node at once are run one after the
    /// other: the second finds the node already changed.
    ///
    /// The command gives back the files to keep and its reply, which may be a refusal. That is
    /// how a command keeps what it learned from the disk even when it then refuses: a replace
    /// refused because the disk changed keeps the disk's change, so the next command does not
    /// take it in again. A command refused with `Err` before it has files to keep changes
    /// nothing. After `close` the command is not run: it is refused as `Closed`.
    ///
    /// `announce` is given the events of the outcome, refused or not, before the files are swapped
    /// in and before the next command can run. So events are announced in the order the changes
    /// were made.
    pub fn change<T>(
        &self,
        announce: impl FnOnce(&[Event]),
        command: impl FnOnce(&OpenFiles) -> Result<Outcome<T>, Refusal>,
    ) -> Result<T, Refusal> {
        // A poisoned lock is taken over: it guards nothing but the order of commands.
        let _one_at_a_time = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        let open = self.now()?;
        let outcome = command(&open)?;
        announce(&outcome.events);
        self.hold(Held::Open(Arc::new(outcome.open)));
        outcome.reply
    }

    /// Runs `command` on the open files like `change`, and when it gives `Ok` the workspace is
    /// closed for good: the open files are dropped, and every later command or query is refused.
    /// A refusal leaves everything as it was.
    pub fn close(
        &self,
        command: impl FnOnce(&OpenFiles) -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        let _one_at_a_time = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        let open = self.now()?;
        command(&open)?;
        self.hold(Held::Closed);
        Ok(())
    }

    fn hold(&self, held: Held) {
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = held;
    }
}
