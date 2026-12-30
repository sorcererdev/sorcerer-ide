//! `folder`, `every_file` and `file_to_git` in `workspace` on the real disk, where Git's own rules say what is ignored.

use std::fs;
use std::path::Path;

use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::every_file::{MOST_IN_AN_IGNORED_FOLDER, every_file};
use sorcerer_ide::workspace::queries::file_to_git::file_to_git;
use sorcerer_ide::workspace::queries::folder::{FolderNow, folder};
use sorcerer_ide::workspace::{EntryIs, FilePath, FolderPath, Refusal, ToGit};
use tempfile::TempDir;

/// A first line for the ignore rules of a test: it takes back whatever the machine's global ignore file names, as a rule of
/// the repository wins over that. So a test says the same everywhere.
const NOTHING_IGNORED_FROM_OUTSIDE: &str = "![!.]*\n";

/// A repository with these ignore rules and these files, all of them empty.
fn repository(rules: &str, files: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".git/config", "");
    write_rules(dir.path(), "", rules);
    for path in files {
        write(dir.path(), path, "");
    }
    dir
}

/// Writes the `.gitignore` of `folder`, which ends with a slash where it is not the root.
fn write_rules(root: &Path, folder: &str, rules: &str) {
    let rules = format!("{NOTHING_IGNORED_FROM_OUTSIDE}{rules}");
    write(root, &format!("{folder}.gitignore"), &rules);
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn workspace_on(dir: &TempDir) -> Workspace {
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    workspace
}

fn inside(dir: &TempDir, path: &str) -> Result<Option<FolderNow>, Refusal> {
    folder(&workspace_on(dir), &FolderPath::new(path).unwrap())
}

/// The entries of a folder with `-` before what Git ignores, and `/` behind a folder.
fn entries(dir: &TempDir, path: &str) -> Vec<String> {
    let now = inside(dir, path).unwrap().expect("a folder is there");
    let drawn = now.entries.iter().map(|entry| {
        let before = match entry.to_git {
            ToGit::Kept => "",
            ToGit::Ignored => "-",
        };
        let behind = match &entry.is {
            EntryIs::Folder => "/".to_string(),
            EntryIs::File => String::new(),
            EntryIs::Link { leads_to } => format!(" -> {leads_to}"),
        };
        format!("{before}{}{behind}", entry.name)
    });
    drawn.collect()
}

fn ignored(dir: &TempDir) -> Vec<String> {
    let every = every_file(&workspace_on(dir)).unwrap();
    every.ignored.iter().map(ToString::to_string).collect()
}

fn kept(dir: &TempDir) -> Vec<String> {
    let every = every_file(&workspace_on(dir)).unwrap();
    every.kept.iter().map(ToString::to_string).collect()
}

fn to_git(dir: &TempDir, path: &str) -> Option<ToGit> {
    file_to_git(&workspace_on(dir), &FilePath::new(path).unwrap()).unwrap()
}

#[test]
fn what_git_ignores_is_marked_and_nothing_named_git_is_given() {
    let files = [
        "src/a.rs",
        ".github/ci.yml",
        ".env",
        "target/debug/a.o",
        "target/clone/.git/config",
    ];
    let dir = repository("/target\n.env\n", &files);

    let root = [".github/", "src/", "-target/", "-.env", ".gitignore"];
    assert_eq!(entries(&dir, ""), root);
    assert_eq!(entries(&dir, "src"), ["a.rs"]);
    assert_eq!(entries(&dir, "target"), ["-clone/", "-debug/"]);
    assert_eq!(entries(&dir, "target/debug"), ["-a.o"]);
    assert_eq!(entries(&dir, "target/clone"), [""; 0]);
    assert_eq!(ignored(&dir), [".env", "target/debug/a.o"]);
    assert_eq!(to_git(&dir, "target/debug/a.o"), Some(ToGit::Ignored));
    assert_eq!(to_git(&dir, "src/a.rs"), Some(ToGit::Kept));
}

#[test]
fn a_rule_of_a_folder_below_counts() {
    let dir = repository("", &["src/deep/a.log", "src/deep/a.rs", "a.log"]);
    write_rules(dir.path(), "src/", "*.log\n");

    assert_eq!(entries(&dir, "src/deep"), ["-a.log", "a.rs"]);
    assert_eq!(entries(&dir, ""), ["src/", ".gitignore", "a.log"]);
    assert_eq!(ignored(&dir), ["src/deep/a.log"]);
}

#[test]
fn a_rule_that_takes_a_file_back_counts() {
    let dir = repository("*.log\n!keep.log\n", &["src/a.log", "src/keep.log"]);

    assert_eq!(entries(&dir, "src"), ["-a.log", "keep.log"]);
    assert_eq!(ignored(&dir), ["src/a.log"]);
    assert_eq!(kept(&dir), [".gitignore", "src/keep.log"]);
}

#[test]
fn the_rules_of_a_repository_inside_end_there() {
    let files = [
        "inner/.git/config",
        "inner/a.log",
        "inner/b.tmp",
        "a.log",
        "b.tmp",
    ];
    let dir = repository("*.log\n", &files);
    write_rules(dir.path(), "inner/", "*.tmp\n");

    let root = ["inner/", ".gitignore", "-a.log", "b.tmp"];
    assert_eq!(entries(&dir, ""), root);
    assert_eq!(
        entries(&dir, "inner"),
        [".gitignore", "a.log", "-b.tmp"],
        "the outer rule ends at the inner repository"
    );
    assert_eq!(ignored(&dir), ["a.log", "inner/b.tmp"]);
}

#[test]
fn an_ignored_folder_of_1001_entries_is_not_listed_and_one_of_1000_is() {
    let dir = repository("/dist\n/target\n", &[]);
    let folders = 3;
    for number in 0..MOST_IN_AN_IGNORED_FOLDER - folders {
        let folder = number % folders;
        write(dir.path(), &format!("dist/{folder}/{number}.js"), "");
        write(dir.path(), &format!("target/{folder}/{number}.o"), "");
    }
    write(dir.path(), "target/one_more.o", "");

    let ignored = ignored(&dir);

    assert_eq!(ignored.len(), 997);
    assert!(ignored.iter().all(|path| path.starts_with("dist/")));
    assert_eq!(to_git(&dir, "target/1/1.o"), Some(ToGit::Ignored));
}

/// A walk to the end of 200,000 empty folders would take each reading seconds.
#[test]
fn folders_with_nothing_in_them_count_too() {
    let dir = repository("/cache\n", &["cache/a.txt"]);
    for number in 0..MOST_IN_AN_IGNORED_FOLDER {
        fs::create_dir(dir.path().join(format!("cache/{number}"))).unwrap();
    }

    assert_eq!(ignored(&dir), [""; 0]);
}

/// As with `data/*` and `!data/.gitkeep`, which keep the folder itself.
#[test]
fn the_ignored_files_straight_in_a_kept_folder_are_listed_up_to_1000() {
    let dir = repository(
        "/data/*\n!/data/.gitkeep\n",
        &["data/.gitkeep", "data/in/a"],
    );
    let numbers = 0..MOST_IN_AN_IGNORED_FOLDER;
    for number in numbers {
        write(dir.path(), &format!("data/{number}"), "");
    }
    assert_eq!(ignored(&dir).len(), 1_001);

    write(dir.path(), "data/one_more", "");

    assert_eq!(ignored(&dir), ["data/in/a"]);
    assert_eq!(kept(&dir), [".gitignore", "data/.gitkeep"]);
}

#[test]
fn a_file_and_a_free_path_are_no_folder() {
    let dir = repository("", &["src/a.rs"]);

    for path in ["src/a.rs", "src/a.rs/deep", "gone", "gone/deep"] {
        assert_eq!(inside(&dir, path), Ok(None), "{path}");
    }
}

#[test]
fn a_root_that_cannot_be_read_is_refused() {
    let dir = repository("", &[]);
    let (workspace, _) = Workspace::real(dir.path().join("a_file"));
    write(dir.path(), "a_file", "");

    let refusal = every_file(&workspace).unwrap_err();

    assert!(matches!(refusal, Refusal::FilesNotListed { .. }));
}

/// On a disk that ignores case the folder is found by its own name alone, as a file is.
#[test]
fn a_folder_in_another_case_is_refused_or_is_not_there() {
    let dir = repository("", &["src/a.rs"]);

    let found = inside(&dir, "SRC");

    let ignores_case = dir.path().join("SRC").exists();
    let spelling = FilePath::new("src").unwrap();
    let path = FilePath::new("SRC").unwrap();
    let refused = Err(Refusal::AnotherSpelling { path, spelling });
    assert_eq!(found, if ignores_case { refused } else { Ok(None) });
}

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use sorcerer_ide::workspace::queries::definitions_in::definitions_in;

    use super::*;

    #[test]
    fn a_link_is_named_with_where_it_leads_and_is_not_followed() {
        let dir = repository("/hidden\n", &["src/a.rs"]);
        symlink("src", dir.path().join("linked")).unwrap();
        symlink("src/a.rs", dir.path().join("a.rs")).unwrap();
        symlink("nowhere", dir.path().join("hidden")).unwrap();

        let links = ["a.rs -> src/a.rs", "-hidden -> nowhere", "linked -> src"];
        let root = [&["src/", ".gitignore"], &links[..]].concat();
        assert_eq!(entries(&dir, ""), root);
        let refusal = inside(&dir, "linked").unwrap_err();
        assert!(matches!(refusal, Refusal::AnotherSpelling { .. }));
        assert_eq!(to_git(&dir, "a.rs"), None);
    }

    #[test]
    fn a_link_to_a_folder_is_not_walked() {
        let outside = TempDir::new().unwrap();
        write(outside.path(), "secret.txt", "");
        let dir = repository("/target\n/linked\n", &["target/a.o"]);
        symlink(outside.path(), dir.path().join("linked")).unwrap();
        symlink(outside.path(), dir.path().join("target/linked")).unwrap();

        assert_eq!(ignored(&dir), ["target/a.o"]);
        assert_eq!(kept(&dir), [".gitignore"]);
    }

    /// Not even whether a file is there is said, also of one whose text would not be read.
    #[test]
    fn what_is_defined_behind_a_link_to_outside_is_refused() {
        let outside = TempDir::new().unwrap();
        write(outside.path(), "a.json", "{}");
        let dir = repository("", &[]);
        symlink(outside.path(), dir.path().join("linked")).unwrap();
        symlink(outside.path().join("a.json"), dir.path().join("a.json")).unwrap();
        let workspace = workspace_on(&dir);

        for path in [
            "linked/a.json",
            "linked/gone.json",
            "linked/gone.rs",
            "a.json",
        ] {
            let found = definitions_in(&workspace, &FilePath::new(path).unwrap(), 1_000);
            let is_refused = matches!(found, Err(Refusal::PathOutsideTheRoot { .. }));
            assert!(is_refused, "{path}: {found:?}");
        }
    }

    /// Git tells them apart by their bytes, and the core has no path for them.
    #[test]
    fn a_name_that_is_no_file_path_is_left_out() {
        let dir = repository("", &["src/a:b.rs", "src/a\\b.rs", "src/a.rs"]);

        assert_eq!(entries(&dir, "src"), ["a.rs"]);
    }

    #[test]
    fn a_root_named_through_a_link_has_its_ignored_files() {
        let dir = repository("/target\n", &["target/a.o"]);
        let elsewhere = TempDir::new().unwrap();
        let root = elsewhere.path().join("root");
        symlink(dir.path(), &root).unwrap();
        let (workspace, _) = Workspace::real(root);

        let every = every_file(&workspace).unwrap();

        assert_eq!(every.ignored, [FilePath::new("target/a.o").unwrap()]);
        let now = folder(&workspace, &FolderPath::root()).unwrap().unwrap();
        let names: Vec<&str> = now.entries.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["target", ".gitignore"]);
    }
}
