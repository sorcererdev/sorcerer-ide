//! The `files` query of the workspace feature: the files of the repository, to pick one from.

use std::collections::BTreeSet;

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `files` query: the files of the repository, in path order. They are the files on the disk
/// that Git does not ignore (see the `Files` port's `list`) and the open files that are not on
/// the disk yet. A file that went from the disk is not among them.
///
/// With `src/a.rs` on the disk and `docs/new.rs` made and not saved, the answer is `docs/new.rs`
/// and then `src/a.rs`. A disk that cannot list them is `FilesNotListed`.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn files(workspace: &Workspace) -> Result<Vec<FilePath>, Refusal> {
    let open = workspace.open.now()?;
    let listed = workspace.files.list();
    let listed = listed.map_err(|message| Refusal::FilesNotListed { message })?;
    Ok(with_those_not_there_yet(listed, &open))
}

/// The files `listed` on the disk and those made here and not saved yet, in path order.
pub(in crate::workspace) fn with_those_not_there_yet(
    listed: Vec<FilePath>,
    open: &OpenFiles,
) -> Vec<FilePath> {
    in_path_order(listed.into_iter().chain(files_not_there_yet(open)))
}

/// Each of `files` once, in path order.
pub(in crate::workspace) fn in_path_order(
    files: impl IntoIterator<Item = FilePath>,
) -> Vec<FilePath> {
    let in_order: BTreeSet<FilePath> = files.into_iter().collect();
    in_order.into_iter().collect()
}

/// The open files made here and not saved yet.
pub(in crate::workspace) fn files_not_there_yet(
    open: &OpenFiles,
) -> impl Iterator<Item = FilePath> {
    open.iter()
        .filter(|(_, held)| held.not_there_yet())
        .map(|(path, _)| path.clone())
}
