//! The `find` query of the definitions feature: the definitions or files that have what was typed.

use crate::definitions::internals::domain::repository::{FoundRow, What};
use crate::definitions::main::Definitions;
use crate::workspace::Refusal;

/// What a person looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindRequest {
    pub what: What,
    /// Words with spaces between them, such as `now clock`. Empty for the first ones there are.
    pub typed: String,
}

/// What was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRows {
    /// The best 50 at most, the best first.
    pub rows: Vec<FoundRow>,
    /// Whether the repository was read to its end at least once. Until then there may be more.
    pub complete: bool,
}

/// The `find` query: the definitions or files of the repository that have what was typed, the best first and at most 50.
///
/// `now` finds the definition `now`, then `now_or_never`, `run_now`, `unknown` and `narrow`. `now clock` finds only those
/// that also have `clock` in their long name or their path. A small letter is found in any case, a capital only as itself.
///
/// It searches the list as it was read last, and reads no file. Refused when the files could never be listed.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn find(definitions: &Definitions, request: &FindRequest) -> Result<FoundRows, Refusal> {
    let repository = definitions.list.now()?;
    Ok(FoundRows {
        rows: repository.found(request.what, &request.typed),
        complete: repository.is_complete(request.what),
    })
}
