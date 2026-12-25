//! `workspace` on the real disk: a file read under the repository's root, and the root found from
//! a folder inside it. Each test works in its own temporary folder.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{Workspace, repository_root};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::{Author, Event, FilePath, HeldNode, NodeLine, Refusal};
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

/// Makes the file at `path`, open and not yet on the disk, holding `text`.
fn create(workspace: &Workspace, path: &str, text: &str) -> Result<Created, Refusal> {
    let request = CreateFileRequest {
        file: FilePath::new(path).unwrap(),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request)
}

/// Drops the unsaved edits of the file at `path`.
fn discard(workspace: &Workspace, path: &str) -> Result<Vec<Event>, Refusal> {
    let request = DiscardEditsRequest {
        file: FilePath::new(path).unwrap(),
        author: Author::Person,
    };
    discard_edits(workspace, &request)
}

/// Closes the workspace, refused while anything is unsaved.
fn close(workspace: &Workspace) -> Result<(), Refusal> {
    let request = CloseWorkspaceRequest {
        unsaved: Unsaved::Refuse,
    };
    close_workspace(workspace, &request)
}

fn unsaved(path: &str, disk_moved: bool) -> UnsavedFile {
    UnsavedFile {
        file: FilePath::new(path).unwrap(),
        disk_moved,
    }
}

fn changed_on_disk(path: &str) -> Refusal {
    Refusal::ChangedOnDisk {
        file: FilePath::new(path).unwrap(),
    }
}

/// The names in `folder`, in order.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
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
    assert_eq!(names_in(&folder), ["a.rs"], "no temporary file is left");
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

#[test]
fn a_path_beneath_a_file_is_refused() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "src/a.rs/new.rs"),
        Err(Refusal::Disk {
            file: FilePath::new("src/a.rs/new.rs").unwrap(),
            message: "src/a.rs is not a folder".to_string()
        })
    );
}

#[test]
fn a_new_file_s_folders_are_made() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/deep/er/new.rs", "fn n() {}\n").unwrap();
    assert!(!dir.path().join("src/deep").exists());

    save(&workspace, Some("src/deep/er/new.rs")).unwrap();

    let folder = dir.path().join("src/deep/er");
    assert_eq!(
        fs::read_to_string(folder.join("new.rs")).unwrap(),
        "fn n() {}\n"
    );
    assert_eq!(names_in(&folder), ["new.rs"], "no temporary file is left");
}

#[test]
fn a_new_file_through_a_link_is_refused() {
    let dir = repository();
    std::os::unix::fs::symlink("src", dir.path().join("linked")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        create(&workspace, "linked/new.rs", "fn n() {}\n"),
        Err(another_spelling("linked/new.rs", "src/new.rs"))
    );
}

#[test]
fn a_link_that_leads_nowhere_is_not_written_through() {
    let dir = repository();
    std::os::unix::fs::symlink("missing.rs", dir.path().join("src/new.rs")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/new.rs", "fn n() {}\n").unwrap();

    let refused = save(&workspace, Some("src/new.rs"));

    assert_eq!(refused, Err(changed_on_disk("src/new.rs")));
    // The link itself is still there; the file it names was not made, and nothing else was left.
    assert_eq!(names_in(&dir.path().join("src")), ["a.rs", "new.rs"]);
}

/// A write cut off after the new file was linked into place leaves its temporary file as a second
/// name of that file. The next write must not go through that name.
#[test]
fn a_temporary_file_left_by_a_crash_is_not_written_through() {
    let dir = repository();
    let folder = dir.path().join("src");
    fs::hard_link(folder.join("a.rs"), folder.join(".new.rs.sorcerer-ide.tmp")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/new.rs", "fn n() {}\n").unwrap();

    save(&workspace, Some("src/new.rs")).unwrap();

    assert_eq!(
        fs::read_to_string(folder.join("a.rs")).unwrap(),
        "fn a() {}\n"
    );
    assert_eq!(
        fs::read_to_string(folder.join("new.rs")).unwrap(),
        "fn n() {}\n"
    );
    assert_eq!(names_in(&folder), ["a.rs", "new.rs"]);
}

#[test]
fn two_new_files_that_are_one_file_on_the_disk() {
    let dir = repository();
    if fs::metadata(dir.path().join("src/A.rs")).is_err() {
        eprintln!("skipped: the temporary folder's disk is case-sensitive");
        return;
    }
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/new.rs", "fn n() {}\n").unwrap();
    create(&workspace, "src/New.rs", "fn m() {}\n").unwrap();

    save(&workspace, Some("src/new.rs")).unwrap();

    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/New.rs", true)])
    );
    let refused = Err(changed_on_disk("src/New.rs"));
    assert_eq!(save(&workspace, None), refused);
    assert_eq!(save(&workspace, Some("src/New.rs")), refused);
    assert_eq!(
        fs::read_to_string(dir.path().join("src/new.rs")).unwrap(),
        "fn n() {}\n"
    );
    assert_eq!(discard(&workspace, "src/New.rs").unwrap().len(), 1);
    assert_eq!(close(&workspace), Ok(()));
}

/// Two new files, `src/x` and `src/x/new.rs`: saving the first leaves no place for the second.
#[test]
fn a_new_file_beneath_another_new_file_stops_nothing_else() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/x", "x\n").unwrap();
    create(&workspace, "src/x/new.rs", "fn n() {}\n").unwrap();

    let refused = save(&workspace, None);

    assert_eq!(
        refused,
        Err(Refusal::SavedInPart {
            saved: vec![FilePath::new("src/x").unwrap()],
            file: FilePath::new("src/x/new.rs").unwrap(),
            message: "part of its path is not a folder".to_string(),
        })
    );
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/x/new.rs", true)])
    );
    assert_eq!(save(&workspace, None), Err(changed_on_disk("src/x/new.rs")));
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn b() {}").unwrap();
    assert_eq!(save(&workspace, Some("src/a.rs")).unwrap().len(), 1);
    assert_eq!(
        close(&workspace),
        Err(Refusal::Unsaved {
            files: vec![FilePath::new("src/x/new.rs").unwrap()]
        })
    );
    assert_eq!(discard(&workspace, "src/x/new.rs").unwrap().len(), 1);
    assert_eq!(close(&workspace), Ok(()));
    assert_eq!(fs::read_to_string(dir.path().join("src/x")).unwrap(), "x\n");
}

#[test]
fn a_folder_at_the_path_of_a_new_file_is_a_move() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/new.rs", "fn n() {}\n").unwrap();
    fs::create_dir(dir.path().join("src/new.rs")).unwrap();

    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/new.rs", true)])
    );
    assert_eq!(save(&workspace, None), Err(changed_on_disk("src/new.rs")));
    assert_eq!(
        close(&workspace),
        Err(Refusal::Unsaved {
            files: vec![FilePath::new("src/new.rs").unwrap()]
        })
    );
    assert_eq!(discard(&workspace, "src/new.rs").unwrap().len(), 1);
    assert_eq!(close(&workspace), Ok(()));
}

#[test]
fn a_new_file_beneath_a_link_that_leads_nowhere_is_not_written() {
    let dir = repository();
    std::os::unix::fs::symlink("missing", dir.path().join("broken")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "broken/new.rs", "fn n() {}\n").unwrap();

    assert_eq!(
        save(&workspace, None),
        Err(changed_on_disk("broken/new.rs"))
    );
    assert!(!dir.path().join("missing").exists());
}

#[test]
fn a_folder_is_refused_in_words() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());

    assert_eq!(
        functions(&workspace, "src"),
        Err(Refusal::Disk {
            file: FilePath::new("src").unwrap(),
            message: "it is a folder".to_string()
        })
    );
}

/// A disk that refuses the write is not a file in the way: the refusal is the disk's, and the
/// file can be saved once the disk allows it.
#[test]
fn a_new_file_the_disk_refuses_is_still_unsaved() {
    let dir = repository();
    let folder = dir.path().join("src");
    let workspace = Workspace::real(dir.path().to_path_buf());
    create(&workspace, "src/new.rs", "fn n() {}\n").unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let refused = save(&workspace, None);

    // Given back before anything can fail, so that the temporary folder can be removed.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let Err(Refusal::Disk { file, .. }) = refused else {
        panic!("not refused by the disk: {refused:?}");
    };
    assert_eq!(file.as_str(), "src/new.rs");
    assert_eq!(names_in(&folder), ["a.rs"], "no temporary file is left");
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/new.rs", false)])
    );
    assert_eq!(save(&workspace, None).unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(folder.join("new.rs")).unwrap(),
        "fn n() {}\n"
    );
}

/// Deletes the file at `path`, giving the id of its own node as an author holds it.
fn delete(workspace: &Workspace, path: &str, node: HeldNode) -> Result<Vec<Event>, Refusal> {
    let request = DeleteFileRequest {
        file: FilePath::new(path).unwrap(),
        node,
        author: Author::Person,
    };
    delete_file(workspace, &request)
}

/// The own node of the file at `path`, node 0, as an author holds it.
fn file_node(workspace: &Workspace, path: &str) -> HeldNode {
    let listing = NodesRequest {
        file: FilePath::new(path).unwrap(),
        kind: None,
        lines: None,
    };
    let id = nodes(workspace, &listing).unwrap()[0].id;
    HeldNode {
        position: id.position,
        version: HexStart::parse(&id.version.to_string()[..8]).unwrap(),
        hash: HexStart::parse(&id.hash.to_string()[..8]).unwrap(),
    }
}

#[test]
fn a_deleted_file_leaves_its_folder() {
    let dir = repository();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let node = file_node(&workspace, "src/a.rs");

    let events = delete(&workspace, "src/a.rs", node).unwrap();

    assert_eq!(events.len(), 1);
    assert!(!dir.path().join("src/a.rs").exists());
    assert!(dir.path().join("src").is_dir());
}

/// A disk that refuses the delete is not a file gone: the file stays on the disk, and open with
/// its unsaved edit.
#[test]
fn a_file_in_a_folder_that_may_not_be_written_stays() {
    let dir = repository();
    let folder = dir.path().join("src");
    let workspace = Workspace::real(dir.path().to_path_buf());
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn b() {}").unwrap();
    let node = file_node(&workspace, "src/a.rs");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let refused = delete(&workspace, "src/a.rs", node);

    // Given back before anything can fail, so that the temporary folder can be removed.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let Err(Refusal::Disk { file, .. }) = refused else {
        panic!("not refused by the disk: {refused:?}");
    };
    assert_eq!(file.as_str(), "src/a.rs");
    assert_eq!(names_in(&folder), ["a.rs"]);
    assert_eq!(
        fs::read_to_string(folder.join("a.rs")).unwrap(),
        "fn a() {}\n"
    );
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/a.rs", false)])
    );
}

#[test]
fn a_file_deleted_through_a_link_is_refused() {
    let dir = repository();
    std::os::unix::fs::symlink("src", dir.path().join("linked")).unwrap();
    let workspace = Workspace::real(dir.path().to_path_buf());
    let node = file_node(&workspace, "src/a.rs");

    let refused = delete(&workspace, "linked/a.rs", node);

    assert_eq!(refused, Err(another_spelling("linked/a.rs", "src/a.rs")));
    assert!(dir.path().join("src/a.rs").exists());
}
