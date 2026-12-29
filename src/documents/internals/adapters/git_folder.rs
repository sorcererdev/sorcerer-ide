//! The Git folder adapter: finds the folder where Git keeps the records of a working tree.

use std::path::{Path, PathBuf};

/// The Git folder of the working tree at `root`, or `None` when it has none. No process is started.
///
/// It is `root/.git`. In a Git worktree or a submodule `.git` is a file with one line, such as
/// `gitdir: /work/ide/.git/worktrees/tree`, and the folder is the one named there, taken from the root when
/// the path is relative. So each working tree has a folder of its own.
pub fn git_folder(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    let folder = if dot_git.is_dir() {
        dot_git
    } else {
        root.join(named_in(&dot_git)?)
    };
    folder.is_dir().then_some(folder)
}

/// The path that the file `dot_git` names.
fn named_in(dot_git: &Path) -> Option<String> {
    let line = std::fs::read_to_string(dot_git).ok()?;
    let path = line.strip_prefix("gitdir: ")?;
    Some(path.trim_end_matches(['\r', '\n']).to_string())
}
