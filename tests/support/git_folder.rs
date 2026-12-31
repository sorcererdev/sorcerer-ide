//! The least that Git takes for a repository, made without starting Git.

use std::fs;
use std::path::Path;

/// Makes the `.git` of a new repository in `root`: a branch with no commit, and no configuration of its own.
pub fn begin_a_repository(root: &Path) {
    let git = root.join(".git");
    for folder in ["objects", "refs"] {
        fs::create_dir_all(git.join(folder)).unwrap();
    }
    fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
}
