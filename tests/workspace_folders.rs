//! `folder`, `every_file` and `file_to_git` in `workspace`: what one folder holds, and which files Git ignores.

use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::every_file::{MOST_IN_AN_IGNORED_FOLDER, every_file};
use sorcerer_ide::workspace::queries::file_to_git::file_to_git;
use sorcerer_ide::workspace::queries::files::files;
use sorcerer_ide::workspace::queries::folder::{FolderNow, MOST_ENTRIES, folder};
use sorcerer_ide::workspace::{Author, Entry, EntryIs, FilePath, FolderPath, Refusal, ToGit};

fn workspace_with(files: &[&str]) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    for path in files {
        disk.write(path, "");
    }
    (workspace, disk)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn create(workspace: &Workspace, path: &str) {
    let request = CreateFileRequest {
        file: file(path),
        text: String::new(),
        author: Author::Person,
    };
    create_file(workspace, &request).unwrap();
}

fn inside(workspace: &Workspace, path: &str) -> Option<FolderNow> {
    folder(workspace, &FolderPath::new(path).unwrap()).unwrap()
}

/// `src/` for a folder and `a.rs` for a file, with `-` before what Git ignores.
fn drawn(entry: &Entry) -> String {
    let before = if entry.to_git == ToGit::Ignored {
        "-"
    } else {
        ""
    };
    let behind = match &entry.is {
        EntryIs::Folder => "/".to_string(),
        EntryIs::File => String::new(),
        EntryIs::Link { leads_to } => format!(" -> {leads_to}"),
    };
    format!("{before}{}{behind}", entry.name)
}

fn entries(workspace: &Workspace, path: &str) -> Vec<String> {
    let now = inside(workspace, path).expect("a folder is there");
    now.entries.iter().map(drawn).collect()
}

#[test]
fn a_folder_gives_its_folders_first_and_then_its_files_by_name() {
    let (workspace, _disk) = workspace_with(&[
        "src/b.rs",
        "src/A.rs",
        "src/zoo/deep/a.rs",
        "src/Kernel/a.rs",
        "Cargo.toml",
    ]);

    assert_eq!(entries(&workspace, ""), ["src/", "Cargo.toml"]);
    assert_eq!(
        entries(&workspace, "src"),
        ["Kernel/", "zoo/", "A.rs", "b.rs"]
    );
    assert_eq!(entries(&workspace, "src/zoo"), ["deep/"]);
}

#[test]
fn an_empty_repository_has_an_empty_root() {
    let (workspace, _disk) = workspace_with(&[]);

    assert_eq!(entries(&workspace, ""), [""; 0]);
}

#[test]
fn what_git_ignores_is_marked_and_so_is_all_that_an_ignored_folder_holds() {
    let (workspace, disk) = workspace_with(&["src/a.rs", ".env", "target/debug/a.o"]);
    disk.ignore(".env");
    disk.ignore("target");

    assert_eq!(entries(&workspace, ""), ["src/", "-target/", "-.env"]);
    assert_eq!(entries(&workspace, "target"), ["-debug/"]);
    assert_eq!(entries(&workspace, "target/debug"), ["-a.o"]);
}

#[test]
fn a_name_that_is_no_file_path_is_left_out() {
    let (workspace, _disk) = workspace_with(&["src/a:b.rs", "src/a.rs", ".git/config"]);

    assert_eq!(entries(&workspace, ""), ["src/"]);
    assert_eq!(entries(&workspace, "src"), ["a.rs"]);
}

#[test]
fn a_path_that_leaves_the_root_or_goes_into_git_is_no_folder_to_ask_for() {
    let refusal = |path: &str| FolderPath::new(path).unwrap_err();

    let path = "../other".to_string();
    assert_eq!(refusal("../other"), Refusal::PathOutsideTheRoot { path });
    let path = ".git/refs".to_string();
    assert_eq!(refusal(".git/refs"), Refusal::PathIntoGit { path });
}

#[test]
fn a_file_made_and_not_saved_is_in_its_folder_and_so_is_a_folder_that_only_it_has() {
    let (workspace, _disk) = workspace_with(&["src/a.rs"]);
    create(&workspace, "src/new.rs");
    create(&workspace, "docs/deep/new.md");

    assert_eq!(entries(&workspace, ""), ["docs/", "src/"]);
    assert_eq!(entries(&workspace, "src"), ["a.rs", "new.rs"]);
    assert_eq!(entries(&workspace, "docs"), ["deep/"]);
    assert_eq!(entries(&workspace, "docs/deep"), ["new.md"]);
}

#[test]
fn a_folder_of_1001_gives_1000_and_counts_one_more() {
    let (workspace, disk) = workspace_with(&[]);
    for number in 0..=MOST_ENTRIES {
        disk.write(&format!("many/{number:04}.rs"), "");
    }

    let now = inside(&workspace, "many").unwrap();

    assert_eq!((now.entries.len(), now.more), (1_000, 1));
    assert_eq!(now.entries[999].name, "0999.rs");
}

#[test]
fn a_file_and_a_free_path_are_no_folder() {
    let (workspace, _disk) = workspace_with(&["src/a.rs"]);

    for path in ["src/a.rs", "src/a.rs/deep", "gone", "sr"] {
        assert_eq!(inside(&workspace, path), None, "{path}");
    }
}

#[test]
fn every_file_has_the_ignored_ones_apart() {
    let (workspace, disk) = workspace_with(&["src/a.rs", "dist/b.js", "dist/a.js", ".env"]);
    disk.ignore(".env");
    disk.ignore("dist");
    create(&workspace, "src/new.rs");

    let every = every_file(&workspace).unwrap();

    assert_eq!(every.kept, ["src/a.rs", "src/new.rs"].map(file));
    assert_eq!(every.ignored, [".env", "dist/a.js", "dist/b.js"].map(file));
    assert_eq!(files(&workspace).unwrap(), every.kept);
}

/// Another program wrote it after it was made here. Before that nobody can say what Git would do with it.
#[test]
fn a_file_made_here_that_is_there_and_ignored_is_listed_once() {
    let (workspace, disk) = workspace_with(&["src/a.rs"]);
    disk.ignore("k.sec");
    create(&workspace, "k.sec");
    assert_eq!(every_file(&workspace).unwrap().kept.len(), 2);

    disk.write("k.sec", "theirs");

    let every = every_file(&workspace).unwrap();
    assert_eq!(every.kept, [file("src/a.rs")]);
    assert_eq!(every.ignored, [file("k.sec")]);
}

#[test]
fn an_ignored_folder_with_too_many_files_is_left_out_whole() {
    let (workspace, disk) = workspace_with(&["target/debug/a.o"]);
    disk.ignore("target");
    disk.ignore("dist");
    for number in 0..MOST_IN_AN_IGNORED_FOLDER {
        disk.write(&format!("target/{number}.o"), "");
        disk.write(&format!("dist/{number}.js"), "");
    }

    let ignored = every_file(&workspace).unwrap().ignored;

    assert_eq!(ignored.len(), 1_000);
    assert!(ignored.iter().all(|path| path.as_str().starts_with("dist")));
}

/// Also one that is behind the entries that a folder gives.
#[test]
fn a_file_is_kept_or_ignored_wherever_it_is() {
    let (workspace, disk) = workspace_with(&["src/a.rs"]);
    disk.ignore("target");
    for number in 0..=MOST_ENTRIES {
        disk.write(&format!("target/{number:04}.o"), "");
    }
    let to_git = |path: &str| file_to_git(&workspace, &file(path)).unwrap();

    assert_eq!(to_git("src/a.rs"), Some(ToGit::Kept));
    assert_eq!(to_git("target/1000.o"), Some(ToGit::Ignored));
    assert_eq!(to_git("target"), None);
    assert_eq!(to_git("target/gone.o"), None);
}
