//! The files of this repository that are of the four languages beside Rust.

use std::fs;
use std::path::{Path, PathBuf};

/// Every `.md`, `.toml`, `.json`, `.yml` and `.yaml` file under `folder`, but for those in Git's
/// folder and the build's, and what tools and agents write as they work: none is committed.
pub fn files_of_the_four_languages(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries
        .flat_map(|entry| match entry.file_type().unwrap() {
            kind if kind.is_dir() && is_of_the_repository(&entry.path()) => {
                files_of_the_four_languages(&entry.path())
            }
            kind if kind.is_file() && is_of_the_four_languages(&entry.path()) => vec![entry.path()],
            _ => Vec::new(),
        })
        .collect()
}

fn is_of_the_repository(folder: &Path) -> bool {
    let left_out = [
        ".git",
        "target",
        ".sorcerer/state",
        ".sorcerer-ide",
        ".superpowers",
        ".claude",
    ];
    !left_out.iter().any(|name| folder.ends_with(name))
}

fn is_of_the_four_languages(file: &Path) -> bool {
    let endings = ["md", "toml", "json", "yml", "yaml"];
    file.extension()
        .is_some_and(|ending| endings.iter().any(|known| ending == *known))
}

/// The path of `file`, which is under `root`, from the root and with `/` between its parts on every
/// system, as a path in the core is written: `.github/workflows/ci.yml`.
pub fn path_in_the_repository(root: &Path, file: &Path) -> String {
    let parts: Vec<_> = file
        .strip_prefix(root)
        .unwrap()
        .components()
        .map(|part| part.as_os_str().to_str().unwrap())
        .collect();
    parts.join("/")
}
