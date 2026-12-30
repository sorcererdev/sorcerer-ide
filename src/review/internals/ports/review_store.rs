//! The review store port of the review feature: keeps what is to review between two runs of the core.

use crate::review::internals::domain::kept_review::KeptReview;

/// The review store port: keeps what is to review between two runs of the core.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. When the core runs, `main.rs` fills it with
/// the real adapter; in tests, with the in-memory double.
///
/// Neither method gives a fault: there is nothing that a command could do about it. The store says itself
/// what went wrong, to the person who runs the core.
///
/// `kept` comes first, and once. A store that was not read writes nothing.
pub trait ReviewStore: Send + Sync {
    /// What was last kept, or `None` when nothing was. What cannot be read is set aside. If that fails too, while
    /// another core has the store, and with a store that a newer core wrote, there is `None` and this one writes nothing
    /// from then on: the store stays as it is.
    fn kept(&self) -> Option<KeptReview>;

    /// Keeps `review` in place of what was kept before, whole or not at all. Nothing is written when it says the same as
    /// what was last written. A write that fails leaves what was there, and the next call tries again.
    fn keep(&self, review: &KeptReview);
}
