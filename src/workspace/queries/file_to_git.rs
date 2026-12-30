//! The `file_to_git` query of the workspace feature: whether Git ignores one file.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::folder::{Entry, EntryIs, FolderPath, ToGit};
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_mark::file_mark;
use crate::workspace::queries::folder::every_entry;

/// The `file_to_git` query: whether Git ignores the file at `file`, wherever it is, or `None` when no plain file is there.
/// `target/debug/build.log` is ignored where `target` is.
///
/// It looks at the one folder that the file is in, and only once a file is there: a path that is half typed costs one
/// question to the disk.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn file_to_git(workspace: &Workspace, file: &FilePath) -> Result<Option<ToGit>, Refusal> {
    if file_mark(workspace, file)?.is_none() {
        return Ok(None);
    }
    let in_its_folder = every_entry(workspace, &FolderPath::of(file))?.unwrap_or_default();
    let is_it = |entry: &Entry| entry.is == EntryIs::File && entry.name == file.name();
    Ok(in_its_folder
        .into_iter()
        .find(is_it)
        .map(|entry| entry.to_git))
}
