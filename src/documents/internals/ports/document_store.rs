//! The document store port of the documents feature: keeps the documents between two runs of the core.

use std::collections::BTreeSet;

use crate::documents::internals::domain::kept_document::KeptDocument;
use crate::workspace::FilePath;

/// The document store port: keeps the documents between two runs of the core.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. When the core runs, `main.rs` fills it with
/// the real adapter; in tests, with the in-memory double.
///
/// Neither method gives a fault: there is nothing that a command could do about it. The store says itself
/// what went wrong, to the person who runs the core.
///
/// `kept` comes first, and once. A store that was not read writes nothing.
pub trait DocumentStore: Send + Sync {
    /// The documents as they were last kept, or none when none were. What cannot be read is set aside and
    /// none are given. If it cannot be set aside either, this store writes nothing from then on, so that
    /// it is still there. While another core has the store, none are given, and this one writes nothing. So it
    /// is with a store that a newer core wrote in a way this one does not know: it stays as it is.
    fn kept(&self) -> Vec<KeptDocument>;

    /// Keeps `documents` in place of those kept before, whole or not at all. They are written when they say
    /// something else than what was last written (see `is_worth_a_write`). A write that fails leaves what
    /// was there, and the next call tries again. `unsaved` are the files of theirs with edits that are not
    /// saved.
    fn keep(&self, documents: &[KeptDocument], unsaved: &BTreeSet<FilePath>);
}
