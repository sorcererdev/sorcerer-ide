//! The disk changes port of the workspace feature: tells that the disk may have changed behind the
//! core's back.

use crate::workspace::internals::domain::hinted::Hinted;

/// The disk changes port: whether something said that the disk may have changed, such as when an editor
/// saves or `git checkout` runs. That is only a hint. It names no file, and what is true is what a look
/// at the disk finds.
///
/// The feature's commands depend on this trait, never on what implements it. Its methods speak only
/// in domain types.
pub trait DiskChanges: Send + Sync {
    /// Says that the disk may have changed. It returns at once.
    fn hint(&self);

    /// Whether a hint came since this was last asked. Asking takes it: after three hints the first call
    /// gives `Yes` and the second `No`.
    fn take_hint(&self) -> Hinted;
}
