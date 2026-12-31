//! The `held_files` query of the workspace feature: the files that are held now, each with its text.

use crate::kernel::text::Text;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `held_files` query: each file that is held with a text now, in path order, with that text, unsaved edits too. A
/// file that went from its path, or whose bytes there are not text, is not among them. No file is read: a text is as the
/// last look at the disk left it.
///
/// With `src/a.rs` open and typed in, `src/b.rs` open and since deleted by another program, and `src/c.rs` never opened,
/// it gives `src/a.rs` alone, with what was typed.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn held_files(workspace: &Workspace) -> Result<Vec<(FilePath, Text)>, Refusal> {
    let open = workspace.open.now()?;
    let held = open.iter();
    Ok(held
        .map(|(path, file)| (path.clone(), file.text().clone()))
        .collect())
}
