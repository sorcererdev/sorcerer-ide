//! The version store port: where changes are kept for good.

use crate::history::internals::domain::change_to_keep::ReadyChange;
use crate::history::internals::domain::not_kept::NotKept;

/// Keeps changes for good.
///
/// Only the thread that records calls it, one change after the other, and none of the feature's locks is held then: a write
/// may take long. It is shared across threads all the same, so it is `Send + Sync`.
pub trait VersionStore: Send + Sync {
    /// Keeps `change`. It is whole and on the disk when this returns `Ok`, or nothing of it is there. The very same change
    /// may come again, as after a write whose end nobody saw. Then it is kept once.
    fn keep(&self, change: &ReadyChange) -> Result<(), NotKept>;
}
