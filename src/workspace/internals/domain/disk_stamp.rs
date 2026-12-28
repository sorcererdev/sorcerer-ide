//! What tells one state of a file on the disk from the next without reading it, and what a read found
//! in the state so named.

use crate::kernel::hash::Version;

/// What tells one state of a file on the disk from the next without reading it. With the stamp
/// it had at the last read, a file holds the bytes it held then.
///
/// `src/a.rs` written anew with as many bytes has another time of change. Another file put in its
/// place by a rename has another identity.
///
/// Known limit: two writes inside one tick of the disk's clock that keep the length leave one stamp,
/// so a key typed after them does not see the second. Some disks have ticks of a few milliseconds,
/// and a few of two seconds. A write can also go unseen where the disk tells of it late: through a memory
/// map, on a network disk that answers from a cache, or on Windows until the writer closes the file. A
/// save, and every look that is not a key's, reads the file all the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskStamp {
    /// The file's length in bytes.
    pub length: u64,
    /// When the file was last changed, in nanoseconds since the start of 1970, as finely as the disk
    /// keeps it.
    pub changed_at_nanos: u128,
    /// What tells the file from another one put at its path, such as its number on the disk.
    pub identity: u64,
}

/// What a read of a file found, and the stamp the file had just before that read. The stamp is never
/// taken after it: a write between the two then gives the file another stamp than this one, and the
/// next look reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastRead {
    pub stamp: DiskStamp,
    pub found: BytesFound,
}

/// The bytes of a file on the disk, as far as they are remembered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BytesFound {
    /// A text, of this version.
    Text(Version),
    /// Bytes that are not UTF-8.
    NotText,
}
