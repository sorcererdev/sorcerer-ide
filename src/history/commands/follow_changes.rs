//! The `follow_changes` command of the history feature: puts in line what the announced changes make worth keeping.

use crate::agents::queries::who_is_session::who_is_session;
use crate::history::main::History;
use crate::workspace::Event;

/// The `follow_changes` command: takes the draft through `events`, in order, as `workspace` announced them, and puts in
/// line what is to be kept.
///
/// Ten keys of a person and a save are one change, put in line at the save. An agent's change is one at once, whether or
/// not anybody saves it, and what the person had typed in that file before goes in line ahead of it. What was found on the
/// disk is kept back until `end_the_round`, or until any other change goes in line.
///
/// It is done in memory alone: nothing is read, written or parsed.
pub fn follow_changes(history: &History, events: &[Event]) {
    let mut draft = history.draft();
    for event in events {
        let who = |session| who_is_session(&history.agents, session);
        let changes = draft.after(event, history.clock.now(), who);
        history.line.put(changes);
    }
}
