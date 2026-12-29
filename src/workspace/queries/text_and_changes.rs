//! The `text_and_changes` query of the workspace feature: the text of a file as it is held, together
//! with the changes to it after one that the caller knows of.

use crate::workspace::internals::domain::changes::ChangeMade;
use crate::workspace::internals::domain::file_text::FileText;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_kept};
use crate::workspace::queries::file_now::file_now;
use crate::workspace::queries::marked_file::open_file;

/// The text of a file, and how a caller that follows the file gets there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAndChanges {
    pub text: FileText,
    /// Oldest first. The last of them gave `text`.
    pub changes: Vec<ChangeMade>,
}

/// The `text_and_changes` query: the text of a file and the changes that `changes_after` gives, both of
/// one moment. Asked for one after the other, a command could come between them, and the changes would
/// lead to another text.
///
/// With `(` and `)` typed into version A as changes 1 and 2, the text is version C, `f7dc094e`, and
/// the changes after 1 are change 2 alone.
///
/// A file that is held is given as it is held, and the disk is not looked at: a change of the disk has
/// no number until a command takes it in, and its text would come with no change that leads to it. One
/// that such a command found gone or no UTF-8 text any more is refused as `NoSuchFile` or `NotUtf8`.
/// Only a file that is not held is read from the disk, and refused where `file_text` is.
///
/// The open files are read once no command is running, as by `marked_file`, so it is never called from
/// inside one. A caller that was told of a change then never gets the text before it.
///
/// A query changes nothing and never calls a command.
pub fn text_and_changes(
    workspace: &Workspace,
    request: &ChangesAfterRequest,
) -> Result<TextAndChanges, Refusal> {
    let open = workspace.open.now_between_commands()?;
    let text = if open.held(&request.file).is_some() {
        FileText::of(open_file(&open, &request.file)?)
    } else {
        FileText::of(&file_now(workspace, &open, &request.file)?.file)
    };
    Ok(TextAndChanges {
        text,
        changes: changes_kept(&open, request),
    })
}
