//! The `text_and_changes` query of the workspace feature: the text of a file as it is now, together
//! with the changes to it after one that the caller knows of.

use crate::workspace::internals::domain::changes::ChangeMade;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_kept};
use crate::workspace::queries::file_now::file_now;

/// The text of a file, and how a caller that follows the file gets there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAndChanges {
    pub text: FileText,
    /// Oldest first. The last of them gave `text`, unless the look at the disk found a newer one.
    pub changes: Vec<ChangeMade>,
}

/// The `text_and_changes` query: what `file_text` gives and the changes that `changes_after` gives,
/// both of one moment. Asked for one after the other, a command could come between them, and the
/// changes would lead to another text.
///
/// With `(` and `)` typed into version A as changes 1 and 2, the text is version C, `f7dc094e`, and
/// the changes after 1 are change 2 alone.
///
/// The disk is looked at, as by `file_text`. A change found there that no command has taken in is in the
/// text and not among the changes. It is refused where `file_text` is.
///
/// A query changes nothing and never calls a command.
pub fn text_and_changes(
    workspace: &Workspace,
    request: &ChangesAfterRequest,
) -> Result<TextAndChanges, Refusal> {
    let open = workspace.open.now()?;
    let now = file_now(workspace, &open, &request.file)?;
    Ok(TextAndChanges {
        text: FileText::of(&now.file),
        changes: changes_kept(&open, request),
    })
}
