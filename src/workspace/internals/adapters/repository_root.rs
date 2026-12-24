//! The repository root adapter: finds the root of the repository a folder is in.

use std::path::{Path, PathBuf};

/// The nearest of `folder` and the folders above it that holds `.git`, a folder or a file (a Git
/// worktree has a `.git` file). `None` when no folder up to the top of the disk holds one.
///
/// For `/work/ide/src/kernel` in a repository at `/work/ide`, the root is `/work/ide`. Nothing in
/// `.git` is read.
pub fn repository_root(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|ancestor| ancestor.join(".git").exists())
        .map(Path::to_path_buf)
}
