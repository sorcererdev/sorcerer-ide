//! The `every_file` query of the workspace feature: the files of the repository, and apart from them those that Git
//! ignores.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::files::{in_path_order, with_those_not_there_yet};

/// The most files that an ignored folder may have, with those of the folders in it, for them to be listed. `dist/` with 12
/// files is listed, and `target/` and `node_modules/` are not.
pub const MOST_IN_AN_IGNORED_FOLDER: usize = 1_000;

/// The files of the repository, all from one look at the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EveryFile {
    /// Those that the query `files` gives, in path order.
    pub kept: Vec<FilePath>,
    /// Those that Git ignores, in path order, but for all those of an ignored folder with more than 1,000.
    pub ignored: Vec<FilePath>,
}

/// The `every_file` query: the files that Git does not ignore, as `files` gives them, and those that it ignores.
///
/// With `src/a.rs`, `.env` and `target/`, which has 200,000 files, where Git ignores the last two, `kept` is `src/a.rs` and
/// `ignored` is `.env`. No more than 1,001 files of `target/` are looked at.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn every_file(workspace: &Workspace) -> Result<EveryFile, Refusal> {
    let open = workspace.open.now()?;
    let listed = workspace.files.list_with_ignored(MOST_IN_AN_IGNORED_FOLDER);
    let listed = listed.map_err(|message| Refusal::FilesNotListed { message })?;
    Ok(EveryFile {
        kept: with_those_not_there_yet(listed.kept, &open),
        ignored: in_path_order(listed.ignored),
    })
}
