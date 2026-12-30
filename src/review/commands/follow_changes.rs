//! The `follow_changes` command of the review feature: takes the hunks of each file through the changes that were announced.

use crate::agents::queries::sessions::sessions;
use crate::review::internals::domain::agent::{AgentNow, AgentSeen};
use crate::review::internals::domain::held_review::Reviewed;
use crate::review::main::Review;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::{ChangeMade, Event, FilePath};

/// The `follow_changes` command: takes the hunks of each file through `events`, in order, as `workspace` announced
/// them.
///
/// A change that a file's hunks went through before is passed over, as a command may have caught them up. Where one
/// before it is missing, the workspace is asked for all that came since. An event that changes no text does nothing.
pub fn follow_changes(review: &Review, events: &[Event]) {
    let mut reviewed = review.held.locked();
    for (file, change) in events.iter().filter_map(ChangeMade::told_by) {
        let changes = with_those_missing(review, &reviewed, file, change);
        reviewed.follow(file, &changes, |agent| about(review, agent));
    }
}

/// `change`, or it and every other change to `file` that the hunks did not go through, when one before it is missing.
fn with_those_missing(
    review: &Review,
    reviewed: &Reviewed,
    file: &FilePath,
    change: ChangeMade,
) -> Vec<ChangeMade> {
    let followed = reviewed.followed(file);
    if change.number <= followed.next() {
        return vec![change];
    }
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: followed,
    };
    match changes_after(&review.workspace, &request) {
        Ok(since) if since.last_change.holds(change.number) && !since.changes.is_empty() => {
            since.changes
        }
        _ => vec![change],
    }
}

/// What is known of `agent`, which is of this run, as it makes its first change.
pub(in crate::review) fn about(review: &Review, agent: AgentSeen) -> AgentNow {
    let connected = sessions(&review.agents);
    let session = connected
        .into_iter()
        .find(|session| session.number == agent.session);
    AgentNow {
        agent,
        client: session
            .and_then(|session| session.client)
            .and_then(|client| client.in_one_line()),
        first_change: review.clock.now(),
    }
}
