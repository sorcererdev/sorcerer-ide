//! How many events were announced.

/// How many events a workspace had announced at some moment since it was built. Whoever has followed as many has followed
/// all that had happened to the files by then.
///
/// After one save in a new workspace it is 1, as that is one `FileSaved`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventsAnnounced(pub u64);
