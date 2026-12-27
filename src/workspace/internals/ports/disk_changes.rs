//! The disk changes port of the workspace feature: tells which files changed on the disk behind the
//! core's back.

use crate::workspace::internals::domain::file_path::FilePath;

/// The disk changes port: the paths of files that changed on the disk, such as when an editor saves
/// or `git checkout` runs, and that the core has not yet been given.
///
/// The feature's commands depend on this trait, never on what implements it. Its method speaks only
/// in domain types.
pub trait DiskChanges: Send + Sync {
    /// One path that changed on disk and was not yet given, oldest first, or `None`.
    ///
    /// After `src/a.rs` and then `src/b.rs` changed, the first call gives `src/a.rs`, the second
    /// `src/b.rs`, and the third `None`.
    #[expect(
        dead_code,
        reason = "the command that takes in a change on disk, in the next task, calls it"
    )]
    fn next_changed(&self) -> Option<FilePath>;
}
