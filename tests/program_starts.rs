//! No test and no benchmark writes in the person's own folder of histories: each start of the program goes through the one
//! helper that gives it another folder, and none builds the feature that writes there.

use std::path::{Path, PathBuf};

/// What names the built program. It is put together here, or this file would be found too.
const NAMES_THE_PROGRAM: &str = concat!("CARGO_BIN_", "EXE_sorcerer-ide");

/// What builds the history over the person's own folder, unless the environment names another.
const KEEPS_FOR_THE_PERSON: &str = concat!("History::", "real(");

/// Each folder with code that may start the program or build a feature.
const FOLDERS: [&str; 5] = ["src", "tests", "benches", "view", "window"];

#[test]
fn only_the_helper_names_the_built_program() {
    assert_eq!(
        files_with(NAMES_THE_PROGRAM),
        ["tests/support/the_program.rs"]
    );
}

#[test]
fn only_the_program_keeps_histories_for_the_person() {
    assert_eq!(files_with(KEEPS_FOR_THE_PERSON), ["src/main.rs"]);
}

/// The Rust files that have `text`, by their path in the repository.
fn files_with(text: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = FOLDERS
        .iter()
        .flat_map(|folder| rust_files_in(&root.join(folder)));
    let mut found: Vec<String> = files
        .filter(|file| std::fs::read_to_string(file).unwrap().contains(text))
        .map(|file| {
            let path = file.strip_prefix(root).unwrap();
            path.display().to_string().replace('\\', "/")
        })
        .collect();
    found.sort();
    found
}

fn rust_files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let files = paths.flat_map(|path| match path {
        folder if folder.is_dir() => rust_files_in(&folder),
        file if file.extension().is_some_and(|end| end == "rs") => vec![file],
        _ => Vec::new(),
    });
    files.collect()
}
