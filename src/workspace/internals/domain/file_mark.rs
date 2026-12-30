//! What tells one state of a file from the next, whether the core holds it or only the disk has it.

use crate::kernel::hash::Version;

use super::disk_stamp::DiskStamp;

/// What tells one state of a file from the next without reading it. Where a file has the mark that it had when it was read,
/// the reading is still right.
///
/// A key typed in a held file gives it another mark, and so does another program that writes one that is not held.
/// Opening a file gives it another too, though its text is the same: that costs one more reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileMark {
    /// The core holds the file, with a text of this version.
    Held(Version),
    /// It is on the disk alone.
    OnDisk(DiskStamp),
}
