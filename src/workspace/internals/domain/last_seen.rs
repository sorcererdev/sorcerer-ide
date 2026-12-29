//! What the workspace last saw on the disk where a held file lies, as four states: a version, not
//! there yet, gone, or bytes that are not text.

use crate::kernel::hash::Version;

/// What the workspace last saw on the disk at a held file's path. It says what a save may write
/// over: the first only while the disk still holds that version, the second only while the path
/// is still empty, and the others never.
///
/// `src/a.rs` opened at version A is `Version(A)`. If it is edited, and then deleted by another
/// program, it is `Gone(Unsaved)`: somebody took it away, and a save would undo that without a word.
/// Deleted with nothing unsaved it is `Gone(AllSaved)`, and closed to everyone until a text is at its
/// path again. `src/new.rs` made here and not saved is `NotThereYet`: nothing is on the disk either,
/// but a save is meant to put it there, and then it is the `Version` that was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastSeen {
    /// The disk held this version of the file.
    Version(Version),
    /// The file was made here and has never been written to the disk.
    NotThereYet,
    /// Nothing, or a folder, is at the path.
    Gone(Edits),
    /// The bytes there are not UTF-8, and nothing was unsaved.
    NotText,
}

/// Whether a file that went had edits not saved when it was found gone. With them the core holds the
/// only text there is, so the file stays open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edits {
    /// It had, and it stays unsaved also when an undo brings the saved text back.
    Unsaved,
    /// It had none, or somebody dropped them.
    AllSaved,
}
