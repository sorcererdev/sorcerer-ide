//! Authors and events: who changed a file, and what each command did.

use std::fmt;

use crate::kernel::edit::Edit;
use crate::kernel::hash::Version;
use crate::kernel::text::Text;

use super::changes::{ChangeNumber, LastChange};
use super::file_path::FilePath;

/// The number of a coding agent's session: the first to connect is 1, the next 2, and so on.
///
/// `SessionNumber::FIRST.next().get()` is 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionNumber(u64);

impl SessionNumber {
    /// The number of the first session.
    pub const FIRST: SessionNumber = SessionNumber(1);

    /// The session of this number, or `None` for 0, which no session has. It is for one that was written down.
    pub fn of(number: u64) -> Option<SessionNumber> {
        (number > 0).then_some(SessionNumber(number))
    }

    /// The number of the session after this one.
    pub fn next(self) -> SessionNumber {
        SessionNumber(self.0 + 1)
    }

    /// The number as a plain integer.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Who made a change: a person at the command line, the disk, when a file changed outside the
/// core (an editor, `git pull`), or a coding agent's numbered session.
///
/// As text they read `person`, `disk` and `session 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Person,
    Disk,
    Session(SessionNumber),
}

impl fmt::Display for Author {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Author::Person => write!(formatter, "person"),
            Author::Disk => write!(formatter, "disk"),
            Author::Session(number) => write!(formatter, "session {}", number.get()),
        }
    }
}

/// What a command did, as it returns it. A replace of one node of version A that gives version B
/// is `FileChanged { old: A, new: B, author: Person, .. }`; writing B to the disk is
/// `FileSaved { version: B, author }`. A new file is `FileCreated`, then `FileSaved` when it is
/// written, or `FileDeleted` when it is discarded instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The text of an open file changed from version `old` to version `new`.
    FileChanged {
        file: FilePath,
        old: Version,
        new: Version,
        author: Author,
        /// Which change to the file's path this is, counted since the core started.
        number: ChangeNumber,
        /// The typed edit that the change took back, if it did, as an undo and a redo do.
        takes_back: Option<ChangeNumber>,
        /// The text before the change, of version `old`.
        before: Text,
        /// The edits that lead from the text of `old` to `text`, in order.
        edits: Vec<Edit>,
        /// The text after the change, of version `new`.
        text: Text,
    },
    /// A new file was made, open and not yet on the disk, with the text of `version`. Where a file had
    /// gone from the path, a `FileChanged` from the text that went comes right after it.
    FileCreated {
        file: FilePath,
        version: Version,
        /// The text it was made with, of `version`.
        text: Text,
        /// The last change to its path that is in the text: none yet for a path never changed, and the number of the
        /// `FileChanged` that comes right after this where one does.
        last_change: LastChange,
        author: Author,
    },
    /// A file was taken away; `version` is the text it held. Both a delete and the discard of a
    /// file that was never saved give this. So does a file found gone from the disk and closed, by
    /// `Author::Disk`.
    FileDeleted {
        file: FilePath,
        version: Version,
        /// The text it held, of `version`, with its unsaved edits.
        text: Text,
        author: Author,
    },
    /// The bytes at the file's path are not UTF-8 any more, found with nothing unsaved, and the file is
    /// closed until they are; `version` is the text it held. It is always by `Author::Disk`.
    FileUnreadable {
        file: FilePath,
        version: Version,
        author: Author,
    },
    /// The file at `from` is at `to` now, with the text it had. Nothing else changed: unsaved
    /// edits are still unsaved.
    FileRenamed {
        from: FilePath,
        to: FilePath,
        /// The text it has, with its unsaved edits. So nobody has to read the file later, when it may be another text.
        text: Text,
        author: Author,
    },
    /// The text of an open file, at `version`, was written to the disk, as `author` asked.
    FileSaved {
        file: FilePath,
        version: Version,
        author: Author,
    },
    /// The nodes of a file are those of its text at `version` again, after typed edits, which are not
    /// parsed: `settle` recorded them, or a command that settled on its way and then did not change the
    /// file. No text changed, so there is no number and no author. It does not say that the text parses: a file
    /// that was broken before the typing and still is has its one node, and a command that was then refused
    /// tells of that too.
    FileSettled { file: FilePath, version: Version },
}

impl Event {
    /// The file that is to be settled after this event, if there is one: the file that changed, or
    /// the new path of the one that was renamed. A file typed in and then renamed is held under its
    /// new path only, so it is settled there. A file made, deleted or saved asks for nothing. Neither does
    /// one whose nodes were just recorded: to settle after that would go round for ever.
    pub fn file_to_settle(&self) -> Option<&FilePath> {
        match self {
            Event::FileChanged { file, .. } | Event::FileRenamed { to: file, .. } => Some(file),
            Event::FileCreated { .. }
            | Event::FileDeleted { .. }
            | Event::FileUnreadable { .. }
            | Event::FileSaved { .. }
            | Event::FileSettled { .. } => None,
        }
    }
}
