//! The `events_announced` query of the workspace feature: how many events were announced until now.

use crate::workspace::internals::domain::events_announced::EventsAnnounced;
use crate::workspace::main::Workspace;

/// The `events_announced` query: how many events were announced until now. Whoever listens has followed all that has
/// happened by now once they have taken as many (see `Announced::taken_up_to`).
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn events_announced(workspace: &Workspace) -> EventsAnnounced {
    workspace.announcements.announced()
}
