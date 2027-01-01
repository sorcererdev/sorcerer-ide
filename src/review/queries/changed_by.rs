//! The `changed_by` query of the review feature: what one agent changed and no person has reviewed.

use crate::review::internals::domain::agent::AgentSeen;
use crate::review::internals::domain::changed_by::{ChangedBy, lines_to_look_for, outermost};
use crate::review::internals::domain::file_hunks::FileHunks;
use crate::review::internals::domain::hunk::Hunk;
use crate::review::internals::domain::row::Row;
use crate::review::main::Review;
use crate::review::queries::to_review::{HunksInDefinitions, TIMES, lines_of_its_place, rows_in};
use crate::workspace::queries::definitions_holding::{
    DefinitionsHoldingRequest, definitions_holding,
};
use crate::workspace::{Definition, FilePath, Refusal, SessionNumber};

/// The `changed_by` query: how many definitions and files `session` of this run changed, and the code that shows them.
///
/// What a person kept or took back since is not in it, nor what another agent wrote. A definition that two agents changed
/// counts for both. Of two new functions side by side, which are one hunk, each counts and each is shown.
///
/// Only the files with a hunk of the agent are parsed. A query changes nothing and never calls a command.
pub fn changed_by(review: &Review, session: SessionNumber) -> ChangedBy {
    let mut copy = review.held.locked().clone();
    let agent = AgentSeen {
        run: copy.run(),
        session,
    };
    let its_definitions = |review: &Review, file: &FilePath, held: &FileHunks, hunks: &[Hunk]| {
        let its_own = hunks.iter().filter(|hunk| hunk.by.contains(&agent));
        definitions_touched(review, file, held, its_own.cloned().collect())
    };
    let files = copy.files().into_iter();
    let rows = files.flat_map(|file| rows_in(review, &mut copy, &file, TIMES, &its_definitions));
    let its_own: Vec<Row> = rows.filter(|row| row.by.contains(&agent)).collect();
    ChangedBy::of(&its_own)
}

/// Each of `hunks`, which are of the text that `held` has of `file`, once with every definition that it is about.
fn definitions_touched(
    review: &Review,
    file: &FilePath,
    held: &FileHunks,
    hunks: Vec<Hunk>,
) -> Result<HunksInDefinitions, Refusal> {
    if hunks.is_empty() {
        return Ok(Vec::new());
    }
    let lines_of = |hunk: &Hunk| {
        let place = lines_of_its_place(hunk, held.count_of_lines());
        place.map_or_else(Vec::new, |place| lines_to_look_for(hunk, place))
    };
    let lines: Vec<Vec<(usize, usize)>> = hunks.iter().map(lines_of).collect();
    let request = DefinitionsHoldingRequest {
        file: file.clone(),
        version: held.text().version(),
        lines: lines.concat(),
    };
    let mut found = definitions_holding(&review.workspace, &request)?.into_iter();
    let with_its_own = hunks.into_iter().zip(lines).flat_map(|(hunk, lines)| {
        let of_its_lines = found.by_ref().take(lines.len()).collect();
        let about = at_least_one(outermost(of_its_lines));
        about.into_iter().map(move |one| (hunk.clone(), one))
    });
    Ok(with_its_own.collect())
}

/// What stood at the end of the file and was taken out is in no definition.
fn at_least_one(about: Vec<Option<Definition>>) -> Vec<Option<Definition>> {
    if about.is_empty() { vec![None] } else { about }
}
