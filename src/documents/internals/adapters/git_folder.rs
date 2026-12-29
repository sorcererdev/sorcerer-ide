//! The Git folder adapter: finds the folder where Git keeps the records of a working tree.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The Git folder of the working tree at `root`, `None` when there is no `.git` in it, or why the `.git`
/// there leads to no folder. No process is started.
///
/// It is `root/.git`. In a Git worktree or a submodule `.git` is a file with one line, such as
/// `gitdir: /work/ide/.git/worktrees/tree`, and the folder is the one named there, taken from the root when
/// the path is relative. So each working tree has a folder of its own. With `gitdir: gone`, and no folder
/// `gone` in the root, the reason is "`gone` is not a folder".
pub fn git_folder(root: &Path) -> Result<Option<PathBuf>, String> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Ok(Some(dot_git));
    }
    match std::fs::read_to_string(dot_git) {
        Ok(line) => folder_named_in(&line, root).map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// The folder that `line`, the text of a `.git` file in `root`, names.
fn folder_named_in(line: &str, root: &Path) -> Result<PathBuf, String> {
    let path = line
        .strip_prefix("gitdir: ")
        .ok_or("it does not begin with `gitdir: `")?
        .trim_end_matches(['\r', '\n']);
    let folder = root.join(path);
    if folder.is_dir() {
        Ok(folder)
    } else {
        Err(format!("`{path}` is not a folder"))
    }
}
