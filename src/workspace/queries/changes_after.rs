//! The `changes_after` query of the workspace feature: the changes to a file after one that the
//! caller knows of.

use crate::kernel::hash::Version;
use crate::workspace::internals::domain::changes::{ChangeMade, LastChange};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::file_now;

/// What the caller asks `changes_after` for: the changes to `file` with a higher number than
/// `after`, or every one that is kept when that is none yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangesAfterRequest {
    pub file: FilePath,
    pub after: LastChange,
}

/// The changes to a file since the caller last knew it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangesAfter {
    /// The version the file is held at, which the last of `changes` gave.
    pub version: Version,
    /// The last change to the file's path, or none yet when it was never changed here.
    pub last_change: LastChange,
    /// Oldest first. The file keeps its last 10,000, so the first may start from a later version
    /// than the one the caller knows.
    pub changes: Vec<ChangeMade>,
}

/// The `changes_after` query: the changes to a file that the workspace keeps, after one that the
/// caller knows of.
///
/// With `(` and `)` typed into version A as changes 1 and 2, those after 1 are change 2 alone, and
/// the version is C, `f7dc094e`.
///
/// A file that is held is given so, and the disk is not looked at: a change of the disk has no number
/// until a command takes it in. That holds for a file that went from the disk too, there again or not:
/// it is given as it was set aside, and whoever then edits it finds out. A file that is not held has no
/// changes, and the version is the disk's.
///
/// The file is refused as `NoSuchFile` when it is not held and not there either, and in the
/// other ways a file cannot be read.
pub fn changes_after(
    workspace: &Workspace,
    request: &ChangesAfterRequest,
) -> Result<ChangesAfter, Refusal> {
    let open = workspace.open.now_between_commands()?;
    let version = match open.held(&request.file) {
        Some(held) => held.text().version(),
        None => file_now(workspace, &open, &request.file)?
            .file
            .text()
            .version(),
    };
    Ok(ChangesAfter {
        version,
        last_change: open.last_change(&request.file),
        changes: changes_kept(&open, request),
    })
}

/// The changes asked for, as far as the files `open` keep them, oldest first: none for a file that is
/// not held.
pub(in crate::workspace) fn changes_kept(
    open: &OpenFiles,
    request: &ChangesAfterRequest,
) -> Vec<ChangeMade> {
    let held = open.held(&request.file).into_iter();
    held.flat_map(|held| held.changes.after(request.after))
        .map(|change| change.made.clone())
        .collect()
}
