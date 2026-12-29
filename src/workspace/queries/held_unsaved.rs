//! The `held_unsaved` query of the workspace feature: whether the file held at a path has unsaved
//! edits, without a look at the disk.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `held_unsaved` query: whether the file held at `file` has edits that are not saved, as
/// `OpenFile::unsaved` judges it. Typed edits that wait to be settled count. A file that is not held
/// has none, and neither has one set aside with nothing unsaved.
///
/// It reads what is held and nothing else: the disk is not looked at and nothing is parsed. So with
/// `(` typed into version A it is `true`, also when the disk holds that very text by now.
///
/// It is asked once no command is running, as a change is announced a moment before it is kept, and so
/// it is never called from inside one. A query changes nothing and never calls a command.
pub fn held_unsaved(workspace: &Workspace, file: &FilePath) -> Result<bool, Refusal> {
    let open = workspace.open.now_between_commands()?;
    Ok(open.held(file).is_some_and(|held| held.unsaved()))
}
