//! Authors and events: who changed a file, and what each command did.

use crate::kernel::hash::Version;

use super::file_path::FilePath;

/// Who made a change: a person at the command line, or the disk, when a file changed outside the
/// core (an editor, `git pull`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Person,
    Disk,
}

/// What a command did, as it returns it. A replace of one node of version A that gives version B
/// is `FileChanged { old: A, new: B, author: Person }`; writing B to the disk is
/// `FileSaved { version: B }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The text of an open file changed from version `old` to version `new`.
    FileChanged {
        file: FilePath,
        old: Version,
        new: Version,
        author: Author,
    },
    /// The text of an open file, at `version`, was written to the disk.
    FileSaved { file: FilePath, version: Version },
}
