//! The `close_workspace` command of the workspace feature: closes the open files, refusing while
//! any has unsaved edits unless told to drop them.

use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::unsaved_files::unsaved_in;

/// What to do with unsaved edits when closing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsaved {
    /// Refuse to close while any file has unsaved edits.
    Refuse,
    /// Close all the same, and lose the edits.
    Discard,
}

/// What the caller asks `close_workspace` to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseWorkspaceRequest {
    pub unsaved: Unsaved,
}

/// The `close_workspace` command: the open files become none and the workspace is closed for
/// good, once nothing is unsaved or the request says to discard it. Every command and query
/// after it is refused as `Closed`, so nothing done after the close can be lost without a word.
///
/// With `now` of version A commented and not saved, `Unsaved::Refuse` is refused as
/// `Unsaved { files: [that file] }` and nothing changes; `Unsaved::Discard` closes all the same.
/// A file whose disk copy holds exactly the text held is not unsaved (see `unsaved_files`).
pub fn close_workspace(
    workspace: &Workspace,
    request: &CloseWorkspaceRequest,
) -> Result<(), Refusal> {
    workspace
        .open
        .close(|open| refuse_while_unsaved(workspace, open, request))
}

/// Refuses while any of `open`, the files the command lock holds, has unsaved edits.
fn refuse_while_unsaved(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &CloseWorkspaceRequest,
) -> Result<(), Refusal> {
    if request.unsaved == Unsaved::Discard {
        return Ok(());
    }
    let unsaved: Vec<_> = unsaved_in(workspace, open)?
        .into_iter()
        .map(|unsaved| unsaved.file)
        .collect();
    if unsaved.is_empty() {
        Ok(())
    } else {
        Err(Refusal::Unsaved { files: unsaved })
    }
}
