//! The `by_the_rules_of_git` query of the workspace feature: whether Git ignores a path, also where no file is.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::folder::ToGit;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;

/// The `by_the_rules_of_git` query: what Git's rules say of a plain file at `file`, whether one is there or not. It is for a
/// caller that must never take up a file that Git ignores.
///
/// `file_to_git` is for one who shows files: it knows only what is there, and shows a new file that nobody saved as kept.
/// With the rule `.env` and a new `.env` that is not saved, this gives `Ignored`. So it does once the file is saved, and
/// after it was deleted. And each file in a repository inside this one, such as a submodule, is `Ignored` here: Git takes
/// none of them into this repository, though a person sees and edits them.
///
/// Where the rules cannot be told it is refused as `Disk`, and the caller has no right to take the file for a kept one.
/// The rules are read each time, and nothing is stored.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn by_the_rules_of_git(workspace: &Workspace, file: &FilePath) -> Result<ToGit, Refusal> {
    let said = workspace.files.by_the_rules_of_git(file);
    said.map_err(|message| Refusal::Disk {
        file: file.clone(),
        message,
    })
}
