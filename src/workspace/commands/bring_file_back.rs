//! The `bring_file_back` command of the workspace feature: makes a file again with the text that it had.

use crate::workspace::commands::create_file::{BrokenText, CreateFileRequest, Created, file_made};
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `bring_file_back` command: makes a file again with the text that it had, open and not yet on the disk.
///
/// It is `create_file` for a text that was in the file before, so one that does not parse is taken too: a person deletes
/// `src/a.rs` with half a line typed in it, and gets that half line back. The file is one node then, until it parses.
pub fn bring_file_back(
    workspace: &Workspace,
    request: &CreateFileRequest,
) -> Result<Created, Refusal> {
    file_made(workspace, request, BrokenText::IsTaken)
}
