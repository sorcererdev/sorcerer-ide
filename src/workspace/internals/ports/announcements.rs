//! The announcements port of the workspace feature: tells whoever listens what each command did.

use crate::workspace::internals::domain::author::Event;

use crate::workspace::internals::domain::events_announced::EventsAnnounced;

/// The announcements port: tells whoever listens what each command did.
///
/// The feature's commands depend on this trait, never on what implements it. Its method speaks
/// only in domain and kernel types. `main.rs` fills it with the same adapter when the core runs
/// and in tests: a queue in memory.
pub trait Announcements: Send + Sync {
    /// Tells of `events`, in this order, after all that was announced before. It returns at once
    /// and calls nobody.
    ///
    /// A command announces while it holds the command lock, so events are announced in the order
    /// the changes were made: of two replaces in one file, number 1 is announced before number 2.
    /// The open files with the change in them are swapped in just after, so whoever hears of a
    /// change may, for a moment, still read the text before it.
    fn announce(&self, events: &[Event]);
    /// How many events were told of until now. Those that nobody is left to hear are not counted.
    fn announced(&self) -> EventsAnnounced;
}
