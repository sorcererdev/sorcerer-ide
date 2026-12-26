//! The open files, and the cell that holds them and the lock commands take.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use super::author::Event;
use super::changes::LastChange;
use super::file_path::FilePath;
use super::open_file::OpenFile;
use super::outcome::Outcome;
use super::refusal::Refusal;

/// Every open file, by path, in path order. A value: a command makes a new one and swaps it in
/// whole.
#[derive(Clone, Debug, Default)]
pub struct OpenFiles {
    open: BTreeMap<FilePath, Arc<OpenFile>>,
    /// The last change of each file that was changed and then closed. The file goes
    /// on from it when it is opened or made again, so a number never names two changes of one path.
    last_changes_of_the_closed: BTreeMap<FilePath, LastChange>,
}

impl OpenFiles {
    /// The open file at `path`, or `None` when it is not open.
    pub fn get(&self, path: &FilePath) -> Option<&Arc<OpenFile>> {
        self.open.get(path)
    }

    /// The open files with their paths, in path order.
    pub fn iter(&self) -> impl Iterator<Item = (&FilePath, &Arc<OpenFile>)> {
        self.open.iter()
    }

    /// These open files with `file` at `path`, in place of what was there. The other files are
    /// shared, not copied.
    pub fn with(&self, path: &FilePath, file: impl Into<OpenFile>) -> OpenFiles {
        let mut after = self.clone();
        after.open.insert(path.clone(), Arc::new(file.into()));
        after
    }

    /// These open files without the one at `path`, which is closed: its changes are dropped, and
    /// the number of its last one is remembered. The others are shared.
    pub fn without(&self, path: &FilePath) -> OpenFiles {
        let mut after = self.remembering(path, self.last_change(path));
        after.open.remove(path);
        after
    }

    /// The last change to the file at `path`, open or closed: none yet when it was
    /// never changed here. A file just opened or made goes on from it.
    pub fn last_change(&self, path: &FilePath) -> LastChange {
        match self.get(path) {
            Some(file) => file.changes.last_change(),
            None => {
                let closed = self.last_changes_of_the_closed.get(path);
                closed.copied().unwrap_or_default()
            }
        }
    }

    /// These open files, remembering that the last change at `path`, which is closed or about to
    /// be, was `last`. For a file never changed there is nothing to remember.
    pub fn remembering(&self, path: &FilePath, last: LastChange) -> OpenFiles {
        let mut after = self.clone();
        if last != LastChange::NoneYet {
            after.last_changes_of_the_closed.insert(path.clone(), last);
        }
        after
    }
}

/// Holds the current open files, or that the workspace is closed. A query takes the current
/// value and works from it, so it never waits for a command and never sees one half done.
/// Commands run one at a time.
///
/// Once `close` has succeeded the workspace stays closed: every later command, and every later
/// query, is refused as `Closed`. The order is kept by the command lock alone, so a replace that
/// arrives while the core stops is either done before the close (and so counted as unsaved by
/// it) or refused after it; it is never done and then lost.
#[derive(Debug, Default)]
pub struct OpenFilesCell {
    current: RwLock<Held>,
    /// Held by a command from start to end, so two commands never work from the same files.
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

    /// Runs `command` on the open files, once no other command is running, and swaps in the
    /// files it makes. Two authors who replace the same node at once are run one after the
    /// other: the second finds the node already changed.
    ///
    /// The command gives back the files to keep and its reply, which may be a refusal. That is
    /// how a command keeps what it learnt from the disk even when it then refuses: a replace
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
