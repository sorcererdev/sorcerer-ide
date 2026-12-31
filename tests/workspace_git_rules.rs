//! `by_the_rules_of_git` in `workspace`: whether Git ignores a path, on the real disk, also where no file is. It decides
//! what may be written down for good, so it never says that an ignored file is kept.

use std::fs;
use std::path::Path;

use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use sorcerer_ide::workspace::queries::every_file::every_file;
use sorcerer_ide::workspace::{Author, FilePath, Refusal, ToGit};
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

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn asked(root: &Path, path: &str) -> Result<ToGit, Refusal> {
    let (workspace, _) = Workspace::real(root.to_path_buf());
    by_the_rules_of_git(&workspace, &file(path))
}

/// Those of `paths` that are ignored.
fn ignored(dir: &TempDir, paths: &[&'static str]) -> Vec<&'static str> {
    let is_ignored = |path: &&&str| asked(dir.path(), path) == Ok(ToGit::Ignored);
    paths.iter().filter(is_ignored).copied().collect()
}

#[test]
fn a_path_with_no_file_is_judged_with_the_folders_it_is_in() {
    let dir = repository(".env\n/target\n*.log\n!keep.log\n", &["src/a.rs"]);

    let paths = [
        ".env",
        "deep/er/.env",
        "target/new/a.rs",
        "src/target/a.rs",
        "src/a.log",
        "src/keep.log",
        "src/a.rs",
        "src/new.rs",
        "new/new.rs",
    ];
    let expected = [".env", "deep/er/.env", "target/new/a.rs", "src/a.log"];
    assert_eq!(ignored(&dir, &paths), expected);
}

/// What the tree shows of it is another matter: there it is new, and kept.
#[test]
fn a_new_file_that_nobody_saved_is_judged_by_the_rules() {
    let dir = repository(".env\n", &[]);
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    let request = CreateFileRequest {
        file: file(".env"),
        text: "KEY=1\n".to_string(),
        author: Author::Person,
    };
    create_file(&workspace, &request).unwrap();

    let to_git = by_the_rules_of_git(&workspace, &file(".env"));
    assert_eq!(to_git, Ok(ToGit::Ignored));
}

/// It says of each file that is there what the walk over the whole repository says.
#[test]
fn it_agrees_with_the_list_of_files() {
    let files = [
        "a.rs",
        "a.log",
        "keep.log",
        "deep/a.log",
        "deep/keep.log",
        "deep/a.tmp",
        "deep/er/a.tmp",
        "deep/only/here.rs",
        "target/a.rs",
        "target/keep.log",
        ".secret/a.rs",
        "inner/.git/config",
        "inner/a.log",
        "inner/a.tmp",
        "inner/target/a.rs",
    ];
    let dir = repository("*.log\n!keep.log\n/target\ndeep/only/\n", &files);
    write_rules(dir.path(), "deep/", "*.tmp\n!er/a.tmp\nkeep.log\n");
    write_rules(dir.path(), "inner/", "*.tmp\n");
    write(dir.path(), ".git/info/exclude", ".secret\n");

    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    let every = every_file(&workspace).unwrap();
    assert!(every.kept.len() > 5 && every.ignored.len() > 5);
    let lists = [(ToGit::Kept, every.kept), (ToGit::Ignored, every.ignored)];
    for (to_git, files) in lists {
        for file in files {
            assert_eq!(by_the_rules_of_git(&workspace, &file), Ok(to_git), "{file}");
        }
    }
}

#[test]
fn the_exclude_file_of_a_further_worktree_is_that_of_its_repository() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "main/.git/info/exclude", ".secret\n");
    write(dir.path(), "main/.git/worktrees/tree/commondir", "../..\n");
    let git_folder = dir.path().join("main/.git/worktrees/tree");
    let names_it = format!("gitdir: {}\n", git_folder.display());
    write(dir.path(), "tree/.git", &names_it);
    write_rules(dir.path(), "tree/", "");

    let to_git = |path| asked(&dir.path().join("tree"), path);
    assert_eq!(to_git(".secret/a.rs"), Ok(ToGit::Ignored));
    assert_eq!(to_git("a.rs"), Ok(ToGit::Kept));
}

/// Nobody may take the file for a kept one then.
#[test]
fn rules_that_cannot_be_told_are_no_answer() {
    let no_repository = TempDir::new().unwrap();
    assert!(asked(no_repository.path(), "a.rs").is_err());

    let dir = repository("", &[]);
    write(dir.path(), "tree/.git", "gitdir: gone\n");
    assert!(asked(dir.path(), "tree/a.rs").is_err());
    assert_eq!(asked(dir.path(), "a.rs"), Ok(ToGit::Kept));
}

#[cfg(unix)]
#[test]
fn rules_that_may_not_be_read_are_no_answer() {
    use std::os::unix::fs::PermissionsExt;

    let dir = repository("", &["deep/a.rs"]);
    write_rules(dir.path(), "deep/", "*.log\n");
    let rules = dir.path().join("deep/.gitignore");
    fs::set_permissions(&rules, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&rules).is_ok() {
        // The system's own user may read everything.
        return;
    }

    assert!(asked(dir.path(), "deep/a.rs").is_err());
    assert_eq!(asked(dir.path(), "a.rs"), Ok(ToGit::Kept));
}

/// Where the disk takes `.env` and `.ENV` for one name, Git does too.
#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn a_rule_holds_in_any_case_where_the_disk_ignores_it() {
    let dir = repository(".env\n", &[]);
    assert_eq!(asked(dir.path(), ".ENV"), Ok(ToGit::Ignored));
}
