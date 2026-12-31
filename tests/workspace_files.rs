//! `files` in `workspace` (§5.3): the files of the repository, without what Git ignores and the
//! Git folder, with the new files that are not saved yet.

mod support;

use std::fs;
use std::path::Path;

use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::files::files;
use sorcerer_ide::workspace::queries::held_files::held_files;
use sorcerer_ide::workspace::{Author, FilePath, HeldNode, Refusal};
use support::held;
use support::lines_of_nodes::{NodesRequest, nodes};
use tempfile::TempDir;

/// A first line for a `.gitignore` of these tests: it takes back whatever the machine's global
/// ignore file names, as a `.gitignore` wins over that, so a test says the same everywhere.
/// A first line for the ignore rules of these tests: it takes back whatever the machine's global
/// ignore file names, as a rule of the repository wins over that, so a test says the same
/// everywhere. It leaves out names that start with a dot, as a rule that takes a name back would
/// also have a hidden file listed by a walk that passes hidden files over.
const NOTHING_IGNORED_FROM_OUTSIDE: &str = "![!.]*\n";

/// Writes each file, making its folders.
fn write_all(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn gitignore_of(rules: &str) -> String {
    format!("{NOTHING_IGNORED_FROM_OUTSIDE}{rules}")
}

/// The paths that the real workspace at `root` lists.
fn listed(root: &Path) -> Vec<String> {
    let (workspace, _) = Workspace::real(root.to_path_buf());
    paths(&workspace)
}

fn paths(workspace: &Workspace) -> Vec<String> {
    let files = files(workspace).unwrap();
    files.iter().map(ToString::to_string).collect()
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The id of the file's own node, its node 0.
fn own_node(workspace: &Workspace, path: &str) -> HeldNode {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    held(nodes(workspace, &request).unwrap()[0].id)
}

fn create(workspace: &Workspace, path: &str) {
    let request = CreateFileRequest {
        file: file(path),
        text: "fn a() {}\n".to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request).unwrap();
}

/// Changes the file at `path` and saves it, so that the workspace holds it, with nothing unsaved.
fn open_and_save(workspace: &Workspace, path: &str) {
    let request = ReplaceNodeRequest {
        file: file(path),
        node: own_node(workspace, path),
        text: "fn changed() {}\n".to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request).unwrap();
    let request = SaveFileRequest {
        file: Some(file(path)),
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

/// A workspace whose disk holds `src/a.rs` and `src/b.rs`.
fn workspace_with_two_files() -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("src/b.rs", "fn b() {}\n");
    disk.write("src/a.rs", "fn a() {}\n");
    (workspace, disk)
}

#[test]
fn files_leaves_out_what_git_ignores() {
    let dir = TempDir::new().unwrap();
    let ignored = gitignore_of("/built\n");
    write_all(
        dir.path(),
        &[
            (".git/config", "[core]\n"),
            (".gitignore", &ignored),
            (".github/ci.yml", "on: push\n"),
            ("built/a.rs", ""),
            ("src/a.rs", ""),
        ],
    );

    assert_eq!(
        listed(dir.path()),
        [".github/ci.yml", ".gitignore", "src/a.rs"]
    );
}

#[test]
fn a_worktree_whose_git_is_a_file_heeds_its_ignore_rules() {
    let dir = TempDir::new().unwrap();
    let ignored = gitignore_of("/built\n");
    write_all(
        dir.path(),
        &[
            (".git", "gitdir: elsewhere\n"),
            (".gitignore", &ignored),
            ("built/a.rs", ""),
            ("src/a.rs", ""),
        ],
    );

    assert_eq!(listed(dir.path()), [".gitignore", "src/a.rs"]);
}

#[test]
fn the_exclude_file_of_git_is_heeded_and_a_dot_ignore_file_is_not() {
    let dir = TempDir::new().unwrap();
    let excluded = format!("{NOTHING_IGNORED_FROM_OUTSIDE}/excluded.rs\n");
    write_all(
        dir.path(),
        &[
            (".git/info/exclude", &excluded),
            (".ignore", "/kept.rs\n"),
            ("excluded.rs", ""),
            ("kept.rs", ""),
        ],
    );

    assert_eq!(listed(dir.path()), [".ignore", "kept.rs"]);
}

#[cfg(unix)]
#[test]
fn a_link_is_neither_listed_nor_followed() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new().unwrap();
    let rules = (".git/info/exclude", NOTHING_IGNORED_FROM_OUTSIDE);
    write_all(dir.path(), &[rules, ("src/a.rs", "")]);
    symlink("src/a.rs", dir.path().join("linked.rs")).unwrap();
    symlink("src", dir.path().join("linked")).unwrap();

    assert_eq!(listed(dir.path()), ["src/a.rs"]);
}

#[test]
fn a_root_that_cannot_be_read_is_refused() {
    let dir = TempDir::new().unwrap();
    let (workspace, _) = Workspace::real(dir.path().join("gone"));

    let refusal = files(&workspace).unwrap_err();

    assert!(matches!(refusal, Refusal::FilesNotListed { .. }));
    let text = refusal.text();
    assert!(text.starts_with("cannot list the files of this repository: "));
}

#[test]
fn a_file_not_saved_yet_is_listed() {
    let (workspace, _disk) = workspace_with_two_files();
    create(&workspace, "docs/new.rs");

    assert_eq!(paths(&workspace), ["docs/new.rs", "src/a.rs", "src/b.rs"]);
}

#[test]
fn a_file_that_went_is_not_listed() {
    let (workspace, disk) = workspace_with_two_files();
    let delete = DeleteFileRequest {
        file: file("src/a.rs"),
        node: own_node(&workspace, "src/a.rs"),
        author: Author::Person,
    };
    delete_file(&workspace, &delete).unwrap();
    open_and_save(&workspace, "src/b.rs");
    disk.delete("src/b.rs");
    create(&workspace, "src/c.rs");

    assert_eq!(paths(&workspace), ["src/c.rs"]);
}

#[test]
fn the_held_files_are_given_with_their_texts_and_not_those_that_went() {
    let (workspace, disk) = Workspace::in_memory();
    for path in ["src/a.rs", "src/bytes.rs", "src/gone.rs", "src/never.rs"] {
        disk.write(path, "fn b() {}\n");
    }
    create(&workspace, "src/new.rs");
    for path in [
        "src/a.rs",
        "src/bytes.rs",
        "src/gone.rs",
        "src/never_was.rs",
    ] {
        hold_file(&workspace, &file(path)).unwrap();
    }
    disk.write("src/a.rs", "fn c() {}\n");
    disk.write_bytes("src/bytes.rs", &[0xff]);
    disk.delete("src/gone.rs");
    disk.tell_something_changed();
    while take_in_from_disk(&workspace) == Ok(MoreWaits::Yes) {}

    let held = held_files(&workspace).unwrap();

    let expected = [("src/a.rs", "fn c() {}\n"), ("src/new.rs", "fn a() {}\n")];
    let expected = expected.map(|(path, text)| (file(path), Text::new(text)));
    assert_eq!(held, expected);
}
