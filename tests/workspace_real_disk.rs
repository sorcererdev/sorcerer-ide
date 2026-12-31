//! `workspace` on the real disk: a file read under the repository's root, and the root found from
//! a folder inside it. Each test works in its own temporary folder.
#![cfg(unix)]

mod support;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::open_lines::open_lines;
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, DiskWatch, Workspace, repository_root};
use sorcerer_ide::workspace::queries::file_mark::file_mark;
use sorcerer_ide::workspace::queries::unsaved_files::{UnsavedFile, unsaved_files};
use sorcerer_ide::workspace::queries::whole_lines::WholeLinesRequest;
use sorcerer_ide::workspace::{
    Author, Event, FilePath, HeldNode, NodeLine, Refusal, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use tempfile::TempDir;

/// A temporary repository: a `.git` folder and `src/a.rs`, holding one function.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    dir
}

/// The workspace of the repository in `dir`, with nobody listening to what it announces.
fn workspace_on(dir: &TempDir) -> Workspace {
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    workspace
}

#[test]
fn the_real_workspace_reads_a_file_under_its_root() {
    let dir = repository();
    let workspace = workspace_on(&dir);
    let functions = NodesRequest {
        file: FilePath::new("src/a.rs").unwrap(),
        kind: Some("function_item".to_string()),
        lines: None,
    };

    let lines = nodes(&workspace, &functions).unwrap();

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].first_line, "fn a() {}");
}

/// Another program writes the file with as many bytes, and then puts another file in its place.
#[test]
fn another_text_on_the_disk_is_another_mark() {
    let dir = repository();
    let workspace = workspace_on(&dir);
    let path = dir.path().join("src/a.rs");
    let mark = || file_mark(&workspace, &FilePath::new("src/a.rs").unwrap()).unwrap();
    let at_first = mark();
    assert_eq!(mark(), at_first);

    written_with_the_old_time(&path, "fn b() {}\n");
    let written = mark();
    assert_ne!(written, at_first);

    fs::write(dir.path().join("other.rs"), "fn c() {}\n").unwrap();
    fs::rename(dir.path().join("other.rs"), &path).unwrap();
    assert_ne!(mark(), written);

    fs::remove_file(&path).unwrap();
    assert_eq!(mark(), None);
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
    let workspace = workspace_on(&dir);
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

/// Types `text` at the start of `src/a.rs`, whose text is `now`, and gives what was announced of it.
fn type_before(workspace: &Workspace, now: &str, text: &str) -> Vec<Event> {
    replace_the_start(workspace, now, 0, text)
}

/// Takes out the first `length` bytes of `src/a.rs`, whose text is `now`.
fn take_out_the_start(workspace: &Workspace, now: &str, length: usize) -> Vec<Event> {
    replace_the_start(workspace, now, length, "")
}

fn replace_the_start(workspace: &Workspace, now: &str, length: usize, text: &str) -> Vec<Event> {
    let edit = TextEdit {
        file: FilePath::new("src/a.rs").unwrap(),
        version: HexStart::parse(&Text::new(now).version().to_string()).unwrap(),
        range: 0..length,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap().events
}

/// When the file at `path` was last changed, as the disk keeps it: no program can put this time back.
fn changed_at(path: &Path) -> (i64, i64) {
    let found = fs::metadata(path).unwrap();
    (found.ctime(), found.ctime_nsec())
}

/// Another program writes `text`, of the length of the text before, to the file at `path`, and puts the
/// time of its last write back. It is written again until the disk's clock has moved on, as two writes
/// inside one tick of it cannot be told apart.
fn written_with_the_old_time(path: &Path, text: &str) {
    let last_written = fs::metadata(path).unwrap().modified().unwrap();
    let before = changed_at(path);
    while changed_at(path) == before {
        fs::write(path, text).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(last_written).unwrap();
    }
}

/// A key asks the disk for the file's stamp and does not read the file when that is as it was. Neither
/// the length nor the time of the last write tells of this change, whether the root is named by its
/// own path or through a link, where the stamp is that of the file the link leads to.
#[test]
fn a_key_takes_in_a_text_of_the_same_length_with_the_old_time() {
    for through_a_link in [false, true] {
        let dir = repository();
        let links = TempDir::new().unwrap();
        let link = links.path().join("linked");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        let root = if through_a_link { &link } else { dir.path() };
        let (workspace, _) = Workspace::real(root.to_path_buf());
        type_before(&workspace, "fn a() {}\n", "x");
        take_out_the_start(&workspace, "xfn a() {}\n", 1);
        written_with_the_old_time(&dir.path().join("src/a.rs"), "fn b() {}\n");

        let events = type_before(&workspace, "fn a() {}\n", "x");

        assert_eq!(events.len(), 2, "through a link: {through_a_link}");
        assert!(is_changed_by_the_disk(
            &events[0],
            "src/a.rs",
            "fn b() {}\n"
        ));
    }
}

/// Another program puts another file of the same length in the place of ours, as many editors save.
#[test]
fn a_key_takes_in_another_file_of_the_same_length_put_in_its_place() {
    let dir = repository();
    let workspace = workspace_on(&dir);
    let new = dir.path().join("src/new");
    fs::write(&new, "fn b() {}\n").unwrap();
    type_before(&workspace, "fn a() {}\n", "x");
    take_out_the_start(&workspace, "xfn a() {}\n", 1);
    fs::rename(&new, dir.path().join("src/a.rs")).unwrap();

    let events = type_before(&workspace, "fn a() {}\n", "x");

    assert_eq!(events.len(), 2);
    assert!(is_changed_by_the_disk(
        &events[0],
        "src/a.rs",
        "fn b() {}\n"
    ));
}

#[test]
fn a_link_to_a_file_is_refused_with_the_file_s_own_name() {
    let dir = repository();
    std::os::unix::fs::symlink("a.rs", dir.path().join("src/link.rs")).unwrap();
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);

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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);

    assert_eq!(
        create(&workspace, "linked/new.rs", "fn n() {}\n"),
        Err(another_spelling("linked/new.rs", "src/new.rs"))
    );
}

#[test]
fn a_link_that_leads_nowhere_is_not_written_through() {
    let dir = repository();
    std::os::unix::fs::symlink("missing.rs", dir.path().join("src/new.rs")).unwrap();
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);

    assert_eq!(
        functions(&workspace, "src"),
        Err(Refusal::Disk {
            file: FilePath::new("src").unwrap(),
            message: "it is a folder".to_string()
        })
    );
}

/// A read of a pipe waits until a program writes to it, and a save would hold up every other command meanwhile. The save is
/// on a thread of its own, so that one that waits fails this test and does not stop the others.
#[test]
fn save_of_a_pipe_is_refused_and_waits_for_nothing() {
    let dir = repository();
    let pipe = dir.path().join("src/pipe");
    let made = Command::new("mkfifo").arg(&pipe).status().unwrap();
    assert!(made.success());
    let workspace = workspace_on(&dir);

    let (says, said) = channel();
    std::thread::spawn(move || says.send(save(&workspace, Some("src/pipe"))));

    let file = FilePath::new("src/pipe").unwrap();
    assert_eq!(
        said.recv_timeout(LONGEST_WAIT),
        Ok(Err(Refusal::NoSuchFile { file }))
    );
}

/// A disk that refuses the write is not a file in the way: the refusal is the disk's, and the
/// file can be saved once the disk allows it.
#[test]
fn a_new_file_the_disk_refuses_is_still_unsaved() {
    let dir = repository();
    let folder = dir.path().join("src");
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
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
    let workspace = workspace_on(&dir);
    let node = file_node(&workspace, "src/a.rs");

    let refused = delete(&workspace, "linked/a.rs", node);

    assert_eq!(refused, Err(another_spelling("linked/a.rs", "src/a.rs")));
    assert!(dir.path().join("src/a.rs").exists());
}

/// Gives the file at `from` the path `to`.
fn rename(workspace: &Workspace, from: &str, to: &str) -> Result<Vec<Event>, Refusal> {
    let request = RenameFileRequest {
        file: FilePath::new(from).unwrap(),
        to: FilePath::new(to).unwrap(),
        author: Author::Person,
    };
    rename_file(workspace, &request)
}

fn already_there(path: &str) -> Refusal {
    Refusal::AlreadyThere {
        file: FilePath::new(path).unwrap(),
    }
}

/// Whether the temporary folder's disk takes `src/A.rs` for `src/a.rs`, in a fresh `repository`.
fn ignores_case(dir: &TempDir) -> bool {
    fs::metadata(dir.path().join("src/A.rs")).is_ok()
}

#[test]
fn a_rename_makes_the_missing_folders() {
    let dir = repository();
    let old = dir.path().join("src/a.rs");
    fs::set_permissions(&old, fs::Permissions::from_mode(0o755)).unwrap();
    let workspace = workspace_on(&dir);

    rename(&workspace, "src/a.rs", "src/deep/er/b.rs").unwrap();

    let folder = dir.path().join("src/deep/er");
    assert!(!old.exists());
    assert_eq!(names_in(&folder), ["b.rs"]);
    let new = folder.join("b.rs");
    assert_eq!(fs::read_to_string(&new).unwrap(), "fn a() {}\n");
    let mode = fs::metadata(&new).unwrap().permissions().mode() & 0o777;
    assert_eq!(format!("{mode:o}"), "755");
}

#[test]
fn a_rename_never_replaces_a_file() {
    let dir = repository();
    let folder = dir.path().join("src");
    fs::write(folder.join("b.rs"), "fn b() {}\n").unwrap();
    fs::create_dir(folder.join("deep")).unwrap();
    std::os::unix::fs::symlink("missing.rs", folder.join("broken.rs")).unwrap();
    let workspace = workspace_on(&dir);

    assert_eq!(
        rename(&workspace, "src/a.rs", "src/b.rs"),
        Err(already_there("src/b.rs"))
    );
    assert_eq!(
        rename(&workspace, "src/a.rs", "src/deep"),
        Err(Refusal::Disk {
            file: FilePath::new("src/deep").unwrap(),
            message: "it is a folder".to_string()
        })
    );
    assert_eq!(
        rename(&workspace, "src/a.rs", "src/broken.rs"),
        Err(already_there("src/broken.rs"))
    );

    assert_eq!(names_in(&folder), ["a.rs", "b.rs", "broken.rs", "deep"]);
    let text_of = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!(text_of("a.rs"), "fn a() {}\n");
    assert_eq!(text_of("b.rs"), "fn b() {}\n");
    assert!(folder.join("deep").is_dir());
    assert_eq!(
        fs::read_link(folder.join("broken.rs")).unwrap(),
        Path::new("missing.rs")
    );
}

#[test]
fn a_rename_of_case_alone() {
    let dir = repository();
    let folder = dir.path().join("src");
    let workspace = workspace_on(&dir);
    let function = first_function(&workspace, "src/a.rs");
    replace(&workspace, "src/a.rs", function, "fn b() {}").unwrap();

    let events = rename(&workspace, "src/a.rs", "src/A.rs").unwrap();

    assert_eq!(events.len(), 1);
    assert_eq!(names_in(&folder), ["A.rs"]);
    assert_eq!(
        unsaved_files(&workspace),
        Ok(vec![unsaved("src/A.rs", false)])
    );
    save(&workspace, Some("src/A.rs")).unwrap();
    assert_eq!(names_in(&folder), ["A.rs"]);
    assert_eq!(
        fs::read_to_string(folder.join("A.rs")).unwrap(),
        "fn b() {}\n"
    );
}

/// The system says such a rename succeeded, and leaves the folder's name as it was.
#[test]
fn a_folder_s_case_is_not_changed() {
    let dir = repository();
    if !ignores_case(&dir) {
        eprintln!("skipped: the temporary folder's disk is case-sensitive");
        return;
    }
    fs::create_dir(dir.path().join("src/Deep")).unwrap();
    fs::write(dir.path().join("src/Deep/a.rs"), "fn a() {}\n").unwrap();
    let workspace = workspace_on(&dir);

    assert_eq!(
        rename(&workspace, "src/Deep/a.rs", "src/deep/a.rs"),
        Err(another_spelling("src/deep/a.rs", "src/Deep/a.rs"))
    );
    assert_eq!(names_in(&dir.path().join("src")), ["Deep", "a.rs"]);
}

#[test]
fn a_link_to_the_file_is_taken() {
    let dir = repository();
    let folder = dir.path().join("src");
    std::os::unix::fs::symlink("a.rs", folder.join("b.rs")).unwrap();
    let workspace = workspace_on(&dir);

    assert_eq!(
        rename(&workspace, "src/a.rs", "src/b.rs"),
        Err(another_spelling("src/b.rs", "src/a.rs"))
    );
    assert_eq!(names_in(&folder), ["a.rs", "b.rs"]);

    if ignores_case(&dir) {
        // `src/A.rs` is the file itself here, so no link can have that name.
        return;
    }
    std::os::unix::fs::symlink("a.rs", folder.join("A.rs")).unwrap();
    assert_eq!(
        rename(&workspace, "src/a.rs", "src/A.rs"),
        Err(already_there("src/A.rs"))
    );
    assert_eq!(names_in(&folder), ["A.rs", "a.rs", "b.rs"]);
}

#[test]
fn a_rename_through_a_link_is_refused() {
    let dir = repository();
    let outside = TempDir::new().unwrap();
    std::os::unix::fs::symlink("src", dir.path().join("linked")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
    std::os::unix::fs::symlink(".git", dir.path().join("hooks")).unwrap();
    let workspace = workspace_on(&dir);

    assert_eq!(
        rename(&workspace, "src/a.rs", "linked/b.rs"),
        Err(another_spelling("linked/b.rs", "src/b.rs"))
    );
    assert_eq!(
        rename(&workspace, "src/a.rs", "out/b.rs"),
        Err(Refusal::PathOutsideTheRoot {
            path: "out/b.rs".to_string()
        })
    );
    assert_eq!(
        rename(&workspace, "src/a.rs", "hooks/b"),
        Err(Refusal::PathIntoGit {
            path: "hooks/b".to_string()
        })
    );
    assert_eq!(names_in(&dir.path().join("src")), ["a.rs"]);
}

/// Either folder may be the one that refuses. When it is the old one, the new name is already held
/// by a hard link to the file, which must go again.
#[test]
fn a_rename_the_disk_refuses_changes_nothing() {
    for refusing in ["new", "src"] {
        let dir = repository();
        fs::create_dir(dir.path().join("new")).unwrap();
        let workspace = workspace_on(&dir);
        let function = first_function(&workspace, "src/a.rs");
        replace(&workspace, "src/a.rs", function, "fn b() {}").unwrap();
        let folder = dir.path().join(refusing);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

        let refused = rename(&workspace, "src/a.rs", "new/b.rs");

        // Given back before anything can fail, so that the temporary folder can be removed.
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        let Err(Refusal::Disk { file, .. }) = refused else {
            panic!("not refused by the disk: {refused:?}");
        };
        assert_eq!(file.as_str(), "new/b.rs");
        assert!(names_in(&dir.path().join("new")).is_empty());
        assert_eq!(names_in(&dir.path().join("src")), ["a.rs"]);
        assert_eq!(
            fs::read_to_string(dir.path().join("src/a.rs")).unwrap(),
            "fn a() {}\n"
        );
        assert_eq!(
            unsaved_files(&workspace),
            Ok(vec![unsaved("src/a.rs", false)])
        );
        assert_eq!(
            functions(&workspace, "src/a.rs").unwrap()[0].first_line,
            "fn b() {}"
        );
    }
}

/// The longest a test waits to be told of a change on the disk, while the change is made again and
/// again. After much work on the disk macOS has been seen to tell nothing for 15 seconds.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How long a change is left before it is made again. No outcome rests on it: a longer one only makes a
/// test slower where the first change is not told.
const BETWEEN_TWO_CHANGES: Duration = Duration::from_millis(100);

/// A workspace whose folder is watched, for as long as this is held.
struct Watching {
    workspace: Workspace,
    announced: Announced,
    _watch: DiskWatch,
}

impl Watching {
    /// Watches the repository at `root`, once each of `files` is open.
    fn with_open(root: &Path, files: &[&str]) -> Watching {
        Watching::with_open_and_changed(root, files, || ())
    }

    /// The same, with `change` made by another program after the files are opened and before the watch.
    fn with_open_and_changed(root: &Path, files: &[&str], change: impl FnOnce()) -> Watching {
        let (workspace, disk, announced) = Workspace::real_watchable(root.to_path_buf());
        for file in files {
            let request = WholeLinesRequest {
                file: FilePath::new(file).unwrap(),
                node: first_function(&workspace, file),
            };
            open_lines(&workspace, &request).unwrap();
        }
        change();
        let watch = disk.watch().unwrap();
        Watching {
            workspace,
            announced,
            _watch: watch,
        }
    }

    /// Looks at every file for the hints that came until now, that of the start of the watch included.
    fn take_in(&self) -> Vec<Event> {
        while take_in_from_disk(&self.workspace) == Ok(MoreWaits::Yes) {}
        self.announced.take()
    }

    /// What is taken in from the disk while another program makes `change` again and again, until an
    /// event is the one `awaited`, that event included. A system may first tell of other things: of a
    /// folder, or of files made just before the watch.
    fn taken_in_while_repeating(
        &self,
        change: impl Fn() + Send,
        awaited: impl Fn(&Event) -> bool,
    ) -> Vec<Event> {
        self.while_repeating(change, || {
            let mut taken_in = Vec::new();
            while !taken_in.iter().any(&awaited) {
                self.wait_to_be_told();
                taken_in.extend(self.take_in());
            }
            taken_in
        })
    }

    fn wait_to_be_told(&self) {
        let heard = self.announced.wait();
        assert!(heard.is_some(), "nothing more was told of the disk");
    }

    /// Does `work` while another thread makes `change`, and makes it again until the work is done: macOS
    /// may never tell of a change when the disk is busy, or was just before the watch. Nothing is awaited
    /// once the changes end, so that work which takes too long fails and does not wait for ever.
    fn while_repeating<T>(&self, change: impl Fn() + Send, work: impl FnOnce() -> T) -> T {
        let (working, done) = channel::<()>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let _nothing_is_awaited = EndedAtTheEnd(&self.announced);
                let latest = Instant::now() + LONGEST_WAIT;
                change();
                while done.recv_timeout(BETWEEN_TWO_CHANGES) == Err(RecvTimeoutError::Timeout)
                    && Instant::now() < latest
                {
                    change();
                }
            });
            let outcome = work();
            drop(working);
            outcome
        })
    }
}

/// Ends the announcements when it is dropped, also by a change that panics.
struct EndedAtTheEnd<'a>(&'a Announced);

impl Drop for EndedAtTheEnd<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Whether `event` says that the disk gave the file at `path` the text `now`.
fn is_changed_by_the_disk(event: &Event, path: &str, now: &str) -> bool {
    matches!(event, Event::FileChanged { file, author: Author::Disk, text, .. }
        if file.as_str() == path && text.to_string() == now)
}

#[test]
fn a_file_written_by_another_program_is_taken_in() {
    let dir = repository();
    let watching = Watching::with_open(dir.path(), &["src/a.rs"]);

    watching.taken_in_while_repeating(
        || fs::write(dir.path().join("src/a.rs"), "fn b() {}\n").unwrap(),
        |event| is_changed_by_the_disk(event, "src/a.rs", "fn b() {}\n"),
    );
}

#[test]
fn a_file_another_program_renames_into_place_is_taken_in() {
    let dir = repository();
    let watching = Watching::with_open(dir.path(), &["src/a.rs"]);

    watching.taken_in_while_repeating(
        || {
            fs::write(dir.path().join("src/new"), "fn b() {}\n").unwrap();
            fs::rename(dir.path().join("src/new"), dir.path().join("src/a.rs")).unwrap();
        },
        |event| is_changed_by_the_disk(event, "src/a.rs", "fn b() {}\n"),
    );
}

#[test]
fn a_file_another_program_deletes_is_told_as_deleted() {
    let dir = repository();
    let watching = Watching::with_open(dir.path(), &["src/a.rs"]);

    // Put back each time, or there is nothing to delete the next.
    let put_back_and_delete = || {
        fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
        fs::remove_file(dir.path().join("src/a.rs")).unwrap();
    };

    watching.taken_in_while_repeating(put_back_and_delete, |event| {
        matches!(event, Event::FileDeleted { file, author: Author::Disk, .. }
            if file.as_str() == "src/a.rs")
    });
}

/// A file under `target/` is held, and a write there is no hint. So it is found changed only once something
/// else has all that is held looked at: a write to `path`, which nobody has open.
fn a_file_changed_in_silence_is_taken_in_after_a_write_to(path: &str) {
    let dir = repository();
    fs::create_dir(dir.path().join("target")).unwrap();
    fs::write(dir.path().join("target/made.rs"), "fn a() {}\n").unwrap();
    let watching = Watching::with_open(dir.path(), &["target/made.rs"]);
    watching.take_in();

    watching.taken_in_while_repeating(
        || {
            fs::write(dir.path().join("target/made.rs"), "fn b() {}\n").unwrap();
            fs::write(dir.path().join(path), "changed").unwrap();
        },
        |event| is_changed_by_the_disk(event, "target/made.rs", "fn b() {}\n"),
    );
}

#[test]
fn a_change_to_another_file_has_the_held_ones_looked_at() {
    a_file_changed_in_silence_is_taken_in_after_a_write_to("src/new.rs");
}

/// macOS tells of a file by its own path, `/private/var/…` for one in a folder named `/var/…`.
#[test]
fn a_root_named_through_a_link_is_watched() {
    let dir = repository();
    let links = TempDir::new().unwrap();
    let root = links.path().join("linked");
    std::os::unix::fs::symlink(dir.path(), &root).unwrap();
    let watching = Watching::with_open(&root, &["src/a.rs"]);

    watching.taken_in_while_repeating(
        || fs::write(dir.path().join("src/a.rs"), "fn b() {}\n").unwrap(),
        |event| is_changed_by_the_disk(event, "src/a.rs", "fn b() {}\n"),
    );
}

/// Git writes its index after the last file of a checkout.
#[test]
fn a_change_under_the_git_folder_is_a_hint() {
    a_file_changed_in_silence_is_taken_in_after_a_write_to(".git/index");
}

/// What changed before the watch is told by nobody.
#[test]
fn the_start_of_a_watch_is_a_hint() {
    let dir = repository();
    let write = || fs::write(dir.path().join("src/a.rs"), "fn b() {}\n").unwrap();
    let watching = Watching::with_open_and_changed(dir.path(), &["src/a.rs"], write);

    let events = watching.take_in();

    assert_eq!(events.len(), 1, "{events:?}");
    assert!(is_changed_by_the_disk(
        &events[0],
        "src/a.rs",
        "fn b() {}\n"
    ));
}

/// A system may tell of the folder alone, and not of the files in it.
#[test]
fn a_folder_renamed_away_is_found_through_the_folder_s_event() {
    let dir = repository();
    let (here, away) = (dir.path().join("src/deep"), dir.path().join("away"));
    fs::create_dir(&here).unwrap();
    fs::write(here.join("b.rs"), "fn b() {}\n").unwrap();
    let watching = Watching::with_open(dir.path(), &["src/deep/b.rs"]);
    watching.take_in();

    // Back again every second time, or there is nothing to rename the next.
    let away_or_back = || match here.exists() {
        true => fs::rename(&here, &away).unwrap(),
        false => fs::rename(&away, &here).unwrap(),
    };

    watching.taken_in_while_repeating(away_or_back, |event| {
        matches!(event, Event::FileDeleted { file, author: Author::Disk, .. }
            if file.as_str() == "src/deep/b.rs")
    });
}

/// Has another program make `change` until a second watcher, of `target/` alone, was told ten times, and
/// checks that the watcher of all of `root` gave no hint but the one of its start. So `change` is to write
/// under `target/`.
fn assert_gives_no_hint(root: &Path, change: impl Fn() + Send) {
    assert!(!gives_a_hint(root, change));
}

fn gives_a_hint(root: &Path, change: impl Fn() + Send) -> bool {
    let target = root.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("held.rs"), "fn a() {}\n").unwrap();
    // With no file held there is no round, and nothing would tell of a hint.
    let watching = Watching::with_open(root, &["target/held.rs"]);
    watching.take_in();
    let of_target = Watching::with_open(&target, &[]);

    of_target.while_repeating(change, || {
        for _ in 0..10 {
            of_target.wait_to_be_told();
        }
    });

    take_in_from_disk(&watching.workspace) == Ok(MoreWaits::Yes)
}

/// Here the root is not made anew: macOS may still tell of what was made just before a watch.
#[test]
fn a_change_under_target_alone_gives_no_hint() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let made = root.join("target/made.rs");

    assert_gives_no_hint(root, || fs::write(&made, "fn a() {}\n").unwrap());
}

/// The core writes the documents there itself, after a command. The folder is under `target/` of the test
/// above, so that this one gives that one no hint. macOS may still tell of `.git` being made just before the
/// watch, and does so once: hence three tries.
#[test]
fn a_change_to_the_kept_documents_alone_gives_no_hint() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("target/with_kept_documents");
    let folder = root.join(".git/sorcerer-ide");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    let write_the_store = || {
        fs::write(folder.join("documents.json.tmp"), "{}").unwrap();
        fs::rename(
            folder.join("documents.json.tmp"),
            folder.join("documents.json"),
        )
        .unwrap();
        // What the second watcher is told of, after the store was written.
        fs::write(root.join("target/made.rs"), "fn a() {}\n").unwrap();
    };

    assert!((0..3).any(|_| !gives_a_hint(&root, write_the_store)));
}

/// Linux alone tells that a file was opened. A look opens the file it looks at, so a core that took
/// that for a change would look for ever.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_only_read_gives_no_hint() {
    let dir = repository();

    assert_gives_no_hint(dir.path(), || {
        fs::read(dir.path().join("src/a.rs")).unwrap();
        fs::write(dir.path().join("target/made.rs"), "fn a() {}\n").unwrap();
    });
}

/// A program that writes through a memory map has Linux tell of the close alone. Here nothing is written, so
/// that the close is all there is to tell.
#[cfg(target_os = "linux")]
#[test]
fn a_file_closed_after_it_was_open_for_writing_is_a_hint() {
    let dir = repository();
    let watching = Watching::with_open(dir.path(), &["src/a.rs"]);
    // The hint of the start is taken, so that the next one is of the close.
    watching.wait_to_be_told();
    watching.take_in();

    let open_and_close = || {
        let path = dir.path().join("src/a.rs");
        drop(fs::OpenOptions::new().write(true).open(path).unwrap());
    };
    watching.while_repeating(open_and_close, || watching.wait_to_be_told());

    assert_eq!(take_in_from_disk(&watching.workspace), Ok(MoreWaits::Yes));
}

#[test]
fn a_folder_that_is_gone_cannot_be_watched() {
    let dir = repository();
    let (_workspace, disk, _announced) = Workspace::real_watchable(dir.path().join("gone"));

    let refused = disk.watch().map(|_| ());

    assert!(refused.is_err(), "{refused:?}");
}
