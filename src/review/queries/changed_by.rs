//! The `changed_by` query of the review feature: what one agent changed and no person has reviewed.

use crate::review::internals::domain::agent::AgentSeen;
use crate::review::internals::domain::changed_by::ChangedBy;
use crate::review::internals::domain::row::Row;
use crate::review::main::Review;
use crate::review::queries::to_review::to_review;
use crate::workspace::SessionNumber;

/// The `changed_by` query: how many definitions and files `session` of this run changed, and the code that shows them.
///
/// What a person kept or took back since is not in it, nor what another agent wrote. A definition that two agents changed
/// counts for both.
///
/// A query changes nothing and never calls a command.
pub fn changed_by(review: &Review, session: SessionNumber) -> ChangedBy {
    let to_review = to_review(review);
    let agent = AgentSeen {
        run: to_review.run,
        session,
    };
    let rows = to_review.groups.into_iter().flat_map(|group| group.rows);
    let its_own: Vec<Row> = rows.filter(|row| row.by.contains(&agent)).collect();
    ChangedBy::of(&its_own)
}
