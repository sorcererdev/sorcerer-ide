//! The `still_as_read` query of the workspace feature: whether a file is open and is as it was when the caller read its
//! text.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// What the caller asks `still_as_read` for: whether `file` is as it was when its text was `read`.
#[derive(Debug, Clone, Copy)]
pub struct StillAsReadRequest<'a> {
    pub file: &'a FilePath,
    pub read: &'a FileText,
}

/// The `still_as_read` query: whether a file is open and is as it was when the caller read its text.
///
/// Version A read, and `now` renamed since, is `false`: the text is another. So it is where the file was renamed, deleted
/// or saved, though the text is the same: then the caller would tell of a file that is gone, or of edits that are not
/// saved any more.
///
/// It reads what is held and nothing else: the disk is not looked at and nothing is parsed. It is asked once no command is
/// running, as `held_unsaved` is, and so it is never called from inside one. A query changes nothing and never calls a
/// command.
pub fn still_as_read(
    workspace: &Workspace,
    request: &StillAsReadRequest<'_>,
) -> Result<bool, Refusal> {
    let open = workspace.open.now_between_commands()?;
    let read = request.read;
    Ok(open.get(request.file).is_some_and(|now| {
        now.text().version() == read.version
            && now.changes.last_change() == read.last_change
            && now.unsaved() == read.unsaved
    }))
}
