//! What the documents tell of some events, for a test that watches no connection.

use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::tell::tell;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{DocumentEvent, ListNumber};
use sorcerer_ide::workspace::Event;

/// Has the documents follow `events`, and gives what they tell of those, in order. What waited to be told
/// before, such as a block that was added, is dropped.
pub fn told_after(documents: &Documents, events: &[Event]) -> Vec<DocumentEvent> {
    told(documents);
    follow_changes(documents, events);
    told(documents)
}

/// All that waits to be told, in order. It waits no more.
pub fn told(documents: &Documents) -> Vec<DocumentEvent> {
    let mut told = Vec::new();
    tell(documents, |events| told = events);
    told
}

/// `events` with 0 for the number of each list, for a test of what is told and not of how it is counted.
pub fn with_no_list_numbers(mut events: Vec<DocumentEvent>) -> Vec<DocumentEvent> {
    for event in &mut events {
        if let DocumentEvent::BlockLost { list, .. } | DocumentEvent::BlocksChanged { list, .. } =
            event
        {
            *list = ListNumber(0);
        }
    }
    events
}
