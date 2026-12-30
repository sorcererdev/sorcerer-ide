//! The `to_review` query of the review feature: what agents changed and no person has reviewed.

use crate::agents::queries::sessions::sessions;
use crate::review::internals::domain::agent::{AgentNow, AgentSeen};
use crate::review::internals::domain::file_hunks::FileHunks;
use crate::review::internals::domain::held_review::Reviewed;
use crate::review::internals::domain::hunk::Hunk;
use crate::review::internals::domain::row::{Row, ToReview, rows_of};
use crate::review::main::Review;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::definitions_holding::{
    DefinitionsHoldingRequest, definitions_holding,
};
use crate::workspace::{Definition, FilePath, Refusal};

/// How often the definitions of a file are asked for, when somebody changes it each time.
const TIMES: usize = 3;

/// The `to_review` query: every hunk that is to review, by the agents that made it and the definition that it is in.
///
/// Session 1 put two lines in place of line 36 of version A: that is one group, of session 1, with one row, `fn now`,
/// lines 35-38. Once session 2 has changed one of the two lines, the row is in a group of both.
///
/// A hunk is in the smallest definition that has all its lines. One that only took lines out is where the line below them
/// is. A hunk in no definition is in the row `RestOfFile` of its file, and so is each hunk of a file that does not parse.
///
/// The state is copied, and the review's lock is free again before a file is parsed. The copy goes through the changes that
/// nobody has followed yet, so the rows are of the text there is now.
///
/// A query changes nothing and never calls a command.
pub fn to_review(review: &Review) -> ToReview {
    let mut copy = review.held.locked().clone();
    let files = copy.files().into_iter();
    let rows = files.flat_map(|file| rows_in(review, &mut copy, &file, TIMES));
    let rows: Vec<Row> = rows.collect();
    let named = |agent: &AgentSeen| copy.named(agent);
    ToReview::of(copy.run(), rows, named, |file| copy.followed(file))
}

/// Takes the hunks of `file` through the changes to it that they did not go through yet.
pub(in crate::review) fn catch_up(
    review: &Review,
    reviewed: &mut Reviewed,
    file: &FilePath,
) -> Result<(), Refusal> {
    let request = ChangesAfterRequest {
        file: file.clone(),
        after: reviewed.followed(file),
    };
    let since = changes_after(&review.workspace, &request)?;
    reviewed.follow(file, &since.changes, |agent| about(review, agent));
    Ok(())
}

/// What is known now of `agent`, which is of this run. The time is that of its first change when it is asked then.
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

/// The rows of `file`. When it changes while its definitions are looked for, they are looked for again in the new text,
/// `times` times in all. After that, and in a file that cannot be read, every hunk is in no definition.
fn rows_in(review: &Review, copy: &mut Reviewed, file: &FilePath, times: usize) -> Vec<Row> {
    // In a file that cannot be read the hunks are what they were.
    let _ = catch_up(review, copy, file);
    let of_the_whole = copy.rows_of_the_whole(file);
    if copy.is_new(file) {
        return of_the_whole;
    }
    let hunks = copy.to_review_in(file);
    let Some(held) = copy.hunks_of(file).filter(|_| !hunks.is_empty()) else {
        return of_the_whole;
    };
    let of_its_lines = match definitions_around(review, file, held, &hunks) {
        Err(Refusal::TextChanged { .. }) if times > 1 => {
            return rows_in(review, copy, file, times - 1);
        }
        Err(_) => rows_of(file, hunks.into_iter().map(|hunk| (hunk, None)).collect()),
        Ok(found) => rows_of(file, hunks.into_iter().zip(found).collect()),
    };
    of_the_whole.into_iter().chain(of_its_lines).collect()
}

/// The definition around each of `hunks`, which are all that are to review in `held`.
fn definitions_around(
    review: &Review,
    file: &FilePath,
    held: &FileHunks,
    hunks: &[Hunk],
) -> Result<Vec<Option<Definition>>, Refusal> {
    let places: Vec<Option<(usize, usize)>> = hunks
        .iter()
        .map(|hunk| lines_of_its_place(hunk, held.count_of_lines()))
        .collect();
    let request = DefinitionsHoldingRequest {
        file: file.clone(),
        version: held.text().version(),
        lines: places.iter().flatten().copied().collect(),
    };
    let mut found = definitions_holding(&review.workspace, &request)?.into_iter();
    let of_each = places.iter().map(|place| place.and_then(|_| found.next()?));
    Ok(of_each.collect())
}

/// The first and the last new line of `hunk`, or twice the line that its old lines stood above. `None` where they stood
/// at the end of the file, which has `count` lines: no definition goes on there.
fn lines_of_its_place(hunk: &Hunk, count: usize) -> Option<(usize, usize)> {
    let last = hunk.first_line + hunk.new.len().saturating_sub(1);
    (last <= count).then_some((hunk.first_line, last))
}
