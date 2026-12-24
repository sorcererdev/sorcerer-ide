//! `workspace` on the real disk: a file read under the repository's root, and the root found from
//! a folder inside it. Each test works in its own temporary folder.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{Workspace, repository_root};
use sorcerer_ide::workspace::queries::nodes::{NodeLine, NodesRequest, nodes};
use sorcerer_ide::workspace::{Author, Event, FilePath, HeldNode, Refusal};
use tempfile::TempDir;

/// A temporary repository: a `.git` folder and `src/a.rs`, holding one function.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    dir
}

#[test]
fn the_real_workspace_reads_a_file_under_its_root() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let functions = NodesRequest {
        file: FilePath::new("src/a.rs").unwrap(),
        kind: Some("function_item".to_string()),
        lines: None,
    };

    let lines = nodes(&workspace, &functions).unwrap();

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].first_line, "fn a() {}");
}

#[test]
fn the_root_is_found_from_a_subfolder() {
    let dir = repository();
    // Under the system's temporary folder, not under a checkout, whose `.git` would be found.
    let no_repository = TempDir::new_in(std::env::temp_dir()).unwrap();

    assert_eq!(
        repository_root(&dir.path().join("src")),
        Some(dir.path().to_path_buf())
    );
    assert_eq!(repository_root(no_repository.path()), None);
}

/// The nodes of the functions of the file at `path`.
fn functions(workspace: &Workspace, path: &str) -> Result<Vec<NodeLine>, Refusal> {
    let listing = NodesRequest {
        file: FilePath::new(path).unwrap(),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    nodes(workspace, &listing)
}

/// The first function of the file at `path`, as an author holds it.
fn first_function(workspace: &Workspace, path: &str) -> HeldNode {
    let function = functions(workspace, path).unwrap()[0].id;
    HeldNode {
        position: function.position,
        version: HexStart::parse(&function.version.to_string()[..8]).unwrap(),
        hash: HexStart::parse(&function.hash.to_string()[..8]).unwrap(),
    }
}

/// Replaces `node` of the file at `path` with `text`.
fn replace(
    workspace: &Workspace,
    path: &str,
    node: HeldNode,
    text: &str,
) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: FilePath::new(path).unwrap(),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request)
}

/// Saves the file at `path`, or every unsaved file when it is `None`.
fn save(workspace: &Workspace, path: Option<&str>) -> Result<Vec<Event>, Refusal> {
    let request = SaveFileRequest {
        file: path.map(|path| FilePath::new(path).unwrap()),
        author: Author::Person,
    };
    save_file(workspace, &request)
}

fn another_spelling(path: &str, spelling: &str) -> Refusal {
    Refusal::AnotherSpelling {
        path: FilePath::new(path).unwrap(),
        spelling: FilePath::new(spelling).unwrap(),
    }
}

#[test]
fn save_writes_the_file_whole() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn a() { 1; }").unwrap();

    save(&workspace, Some("src/a.rs")).unwrap();

    let folder = dir.path().join("src");
    assert_eq!(
        fs::read_to_string(folder.join("a.rs")).unwrap(),
        "fn a() { 1; }\n"
    );
    let names: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.rs"], "no temporary file is left");
}

#[test]
fn a_link_to_a_file_is_refused_with_the_file_s_own_name() {
    let dir = repository();
    std::os::unix::fs::symlink("a.rs", dir.path().join("src/link.rs")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function.clone(), "fn b() {}").unwrap();

    let through_the_link = replace(&workspace, "src/link.rs", function, "fn c() {}");

    let refused = another_spelling("src/link.rs", "src/a.rs");
    assert_eq!(through_the_link.unwrap_err(), refused);
    assert_eq!(functions(&workspace, "src/link.rs"), Err(refused.clone()));
    assert_eq!(
        refused.text(),
        "`src/link.rs` is another name for `src/a.rs`: use `src/a.rs`."
    );
    save(&workspace, None).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("src/a.rs")).unwrap(),
        "fn b() {}\n"
    );
}

#[test]
fn a_path_in_another_case_is_refused_on_a_disk_that_ignores_case() {
    let dir = repository();
    if fs::metadata(dir.path().join("src/A.rs")).is_err() {
        // This disk tells `A.rs` from `a.rs`: they are two files, and there is nothing to refuse.
        eprintln!("skipped: the temporary folder's disk is case-sensitive");
        return;
    }
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function.clone(), "fn b() {}").unwrap();

    let in_another_case = replace(&workspace, "src/A.rs", function, "fn c() {}");

    assert_eq!(
        in_another_case.unwrap_err(),
        another_spelling("src/A.rs", "src/a.rs")
    );
    assert_eq!(
        save(&workspace, Some("src/A.rs")),
        Err(another_spelling("src/A.rs", "src/a.rs"))
    );
    let events = save(&workspace, None).unwrap();
    assert_eq!(events.len(), 1, "one file saved: {events:?}");
    assert_eq!(
        fs::read_to_string(dir.path().join("src/a.rs")).unwrap(),
        "fn b() {}\n"
    );
}

#[test]
fn a_link_out_of_the_root_or_into_git_is_refused_as_that_path_would_be() {
    let dir = repository();
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("x.rs"), "fn x() {}\n").unwrap();
    fs::write(dir.path().join(".git/config"), "[core]\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("x.rs"), dir.path().join("src/out.rs")).unwrap();
    std::os::unix::fs::symlink("../.git/config", dir.path().join("src/config")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "src/out.rs"),
        Err(Refusal::PathOutsideTheRoot {
            path: "src/out.rs".to_string()
        })
    );
    assert_eq!(
        functions(&workspace, "src/config"),
        Err(Refusal::PathIntoGit {
            path: "src/config".to_string()
        })
    );
}

#[test]
fn a_file_not_made_yet_is_no_such_file() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "src/new.rs"),
        Err(Refusal::NoSuchFile {
            file: FilePath::new("src/new.rs").unwrap()
        })
    );
}

#[test]
fn a_new_path_through_a_link_is_refused_with_its_own_name() {
    let dir = repository();
    std::os::unix::fs::symlink("src", dir.path().join("linked")).unwrap();
    fs::create_dir(dir.path().join("src/deep")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "linked/new.rs"),
        Err(another_spelling("linked/new.rs", "src/new.rs"))
    );
    assert_eq!(
        functions(&workspace, "linked/deep/new.rs"),
        Err(another_spelling("linked/deep/new.rs", "src/deep/new.rs"))
    );
}

#[test]
fn a_new_path_through_a_link_out_of_the_root_is_refused() {
    let dir = repository();
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "out/new.rs"),
        Err(Refusal::PathOutsideTheRoot {
            path: "out/new.rs".to_string()
        })
    );
}

#[test]
fn a_new_path_through_a_link_into_git_is_refused() {
    let dir = repository();
    std::os::unix::fs::symlink(".git", dir.path().join("hooks")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "hooks/new"),
        Err(Refusal::PathIntoGit {
            path: "hooks/new".to_string()
        })
    );
}

#[test]
fn a_new_path_in_folders_not_made_yet_is_no_such_file() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "src/deep/er/new.rs"),
        Err(Refusal::NoSuchFile {
            file: FilePath::new("src/deep/er/new.rs").unwrap()
        })
    );
}

#[test]
fn a_save_the_disk_stops_part_way_says_which_files_were_saved() {
    let dir = repository();
    let folder = dir.path().join("src/sub");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("b.rs"), "fn b() {}\n").unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    for path in ["src/a.rs", "src/sub/b.rs"] {
        let function = first_function(&workspace, path);
        replace(&workspace, path, function, "fn c() {}").unwrap();
    }
    // A folder that cannot be written to: the second file's write is refused.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let saved = save(&workspace, None);

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let Err(Refusal::SavedInPart { saved, file, .. }) = saved else {
        panic!("not a save stopped part-way: {saved:?}");
    };
    assert_eq!(saved, [FilePath::new("src/a.rs").unwrap()]);
    assert_eq!(file.as_str(), "src/sub/b.rs");
    assert_eq!(
        fs::read_to_string(dir.path().join("src/a.rs")).unwrap(),
        "fn c() {}\n"
    );
    assert_eq!(
        save(&workspace, None).unwrap().len(),
        1,
        "b.rs is still unsaved"
    );
}

#[test]
fn save_keeps_the_file_s_mode() {
    let dir = repository();
    let script = dir.path().join("src/a.rs");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn b() {}").unwrap();

    save(&workspace, Some("src/a.rs")).unwrap();

    let mode = fs::metadata(&script).unwrap().permissions().mode() & 0o777;
    assert_eq!(format!("{mode:o}"), "755");
}

#[test]
fn save_does_not_write_through_a_link_swapped_in_under_an_open_file() {
    let dir = repository();
    fs::write(dir.path().join("src/b.rs"), "fn a() {}\n").unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn c() {}").unwrap();
    // The file becomes a link to another file with the same bytes as the one last seen.
    fs::remove_file(dir.path().join("src/a.rs")).unwrap();
    std::os::unix::fs::symlink("b.rs", dir.path().join("src/a.rs")).unwrap();

    let saved = save(&workspace, None);

    assert_eq!(saved, Err(another_spelling("src/a.rs", "src/b.rs")));
    assert_eq!(
        fs::read_to_string(dir.path().join("src/b.rs")).unwrap(),
        "fn a() {}\n"
    );
}
