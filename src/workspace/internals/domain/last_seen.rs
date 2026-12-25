//! What the workspace last saw on the disk where an open file lies, as three states: a version,
//! not there yet, or gone.

use crate::kernel::hash::Version;

/// What the workspace last saw on the disk at an open file's path. It says what a save may write
/// over: the first only while the disk still holds that version, the second only while the path
/// is still empty, and the third never.
///
/// `src/a.rs` opened at version A is `Version(A)`. If it is edited, and then deleted by another
/// program, it is `Gone`: somebody took it away, and a save would undo that without a word.
/// `src/new.rs` made here and not saved is `NotThereYet`: nothing is on the disk either, but a
/// save is meant to put it there, and then it is the `Version` that was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastSeen {
    /// The disk held this version of the file.
    Version(Version),
    /// The file was made here and has never been written to the disk.
    NotThereYet,
    /// The file was on the disk, and went missing under unsaved edits.
    Gone,
}
