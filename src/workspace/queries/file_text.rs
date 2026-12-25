//! The `file_text` query of the workspace feature: the text of a file as the workspace holds it
//! now, with its version and whether it is saved.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::file_now;

/// The `file_text` query: the whole text of `file` as the workspace holds it now, the version of
/// that text and whether it is unsaved.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` gives its 1,046 bytes, the version
/// `5613ed51`, and `unsaved` false. After `at` is renamed through the editor it gives the new
/// text and version, and `unsaved` true. A file that is not there is refused as `NoSuchFile`.
///
/// A query changes nothing and never calls a command: a file that is not open is read from the
/// disk and stays closed.
pub fn file_text(workspace: &Workspace, file: &FilePath) -> Result<FileText, Refusal> {
    let open = workspace.open.now()?;
    let now = file_now(workspace, &open, file)?;
    Ok(FileText::of(&now.file))
}
