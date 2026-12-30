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
    /// gives `Yes` and the second `No`. With `Yes` a round of looks begins.
    fn take_hint(&self) -> Hinted;

    /// Every file of the round that began last has had its look. With no round on it says nothing new.
    fn round_has_ended(&self);

    /// Gives a hint, and blocks until a round that began after it has ended. The one that is on now may have passed by the
    /// file that matters. It returns at once when nobody looks any more.
    fn wait_for_a_new_round(&self);
}
