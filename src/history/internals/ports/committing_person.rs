//! The committing person port: who a change by the person is by.

use crate::history::internals::domain::change_to_keep::PersonNamed;

/// Says whose commits the repository's folder would make now.
pub trait CommittingPerson: Send + Sync {
    /// The name and the address that Git would write, `None` where either is missing. It is asked for each change, as a
    /// person may set them while the core runs.
    fn who_commits(&self) -> Option<PersonNamed>;
}
