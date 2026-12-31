//! `by_the_rules_of_git` in `workspace`: whether Git ignores a path, on the real disk, also where no file is. It decides
//! what may be written down for good, so it never says that an ignored file is kept.

mod support;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use sorcerer_ide::workspace::queries::every_file::every_file;
use sorcerer_ide::workspace::{Author, FilePath, Refusal, ToGit};
use support::git_folder::begin_a_repository;
use tempfile::TempDir;

/// A first line for the ignore rules of a test: it takes back whatever the machine's global ignore file names, as a rule of
/// the repository wins over that. So a test says the same everywhere.
const NOTHING_IGNORED_FROM_OUTSIDE: &str = "![!.]*\n";

/// A repository with these ignore rules and these files, all of them empty.
fn repository(rules: &str, files: &[&str]) -> TempDir {
    let dir = TempDir::new().unwrap();
    begin_a_repository(dir.path());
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
        "other/a.log",
        "other/a.tmp",
        "other/target/a.rs",
    ];
    let dir = repository("*.log\n!keep.log\n/target\ndeep/only/\n", &files);
    write_rules(dir.path(), "deep/", "*.tmp\n!er/a.tmp\nkeep.log\n");
    write_rules(dir.path(), "other/", "*.tmp\n");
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
    begin_a_repository(&dir.path().join("main"));
    write(dir.path(), "main/.git/info/exclude", ".secret\n");
    add_a_worktree(dir.path(), "main", "tree");

    let to_git = |path| asked(&dir.path().join("tree"), path);
    assert_eq!(to_git(".secret/a.rs"), Ok(ToGit::Ignored));
    assert_eq!(to_git("a.rs"), Ok(ToGit::Kept));
}

/// It has a `.git` file of its own and stands in the folder of its repository, and is the repository that is asked about.
#[test]
fn a_further_worktree_as_the_root_is_no_repository_inside_another() {
    let dir = TempDir::new().unwrap();
    begin_a_repository(&dir.path().join("main"));
    add_a_worktree(dir.path(), "main", "main/tree");

    assert_eq!(
        asked(&dir.path().join("main/tree"), "a.rs"),
        Ok(ToGit::Kept)
    );
    assert_eq!(
        asked(&dir.path().join("main"), "tree/a.rs"),
        Ok(ToGit::Ignored)
    );
}

/// Makes a further worktree at `tree` of the repository at `main`, both in `folder`.
fn add_a_worktree(folder: &Path, main: &str, tree: &str) {
    let git_folder = folder.join(main).join(".git/worktrees/tree");
    let its_git_file = folder.join(tree).join(".git");
    write(&git_folder, "HEAD", "ref: refs/heads/tree\n");
    write(&git_folder, "commondir", "../..\n");
    let leads_back = format!("{}\n", its_git_file.display());
    write(&git_folder, "gitdir", &leads_back);
    let leads_there = format!("gitdir: {}\n", git_folder.display());
    write(folder, &format!("{tree}/.git"), &leads_there);
    write_rules(folder, &format!("{tree}/"), "");
}

/// Nobody may take the file for a kept one then.
#[test]
fn rules_that_cannot_be_told_are_no_answer() {
    let no_repository = TempDir::new().unwrap();
    assert!(asked(no_repository.path(), "a.rs").is_err());

    let dir = repository("", &[]);
    fs::remove_dir_all(dir.path().join(".git")).unwrap();
    write(dir.path(), ".git", "gitdir: gone\n");
    assert!(asked(dir.path(), "a.rs").is_err());
}

/// To Git the folder is one thing, and none of its files is in this repository. A person can still see and edit them.
#[test]
fn no_file_of_a_repository_inside_this_one_is_kept() {
    let dir = repository("", &["sub/a.rs", "tree/a.rs", "other/a.rs", "a.rs"]);
    begin_a_repository(&dir.path().join("cloned/deep"));
    write(
        dir.path(),
        ".git/modules/sub/HEAD",
        "ref: refs/heads/main\n",
    );
    write(dir.path(), "sub/.git", "gitdir: ../.git/modules/sub\n");
    write(dir.path(), "tree/.git", "gitdir: gone\n");

    let paths = [
        "cloned/deep/a.rs",
        "cloned/deep/er/a.rs",
        "sub/a.rs",
        "sub/new.rs",
        "tree/a.rs",
        "cloned/a.rs",
        "other/a.rs",
        "sub.rs",
        "a.rs",
    ];
    assert_eq!(ignored(&dir, &paths), paths[..5]);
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

/// The repository's own configuration names the file here, in each way that Git has for it. Git itself is asked too.
#[test]
fn the_ignore_file_that_the_configuration_names_is_read_as_git_does() {
    let ways = [
        "[core]\n\texcludesFile = my-rules\n",
        "[core]\n\texcludesFile = \"rules with a blank\"\n",
        "[core]\n\texcludesFile = my-rules # mine\n",
        "[core] excludesFile = my-rules\n",
        "[CORE]\n\tEXCLUDESFILE = my-rules\n",
        "[core]\n\texcludesFile = nowhere\n[core]\n\texcludesFile = my-rules\n",
        "[include]\n\tpath = ../more\n",
        "[includeIf \"onbranch:main\"]\n\tpath = ../more\n",
    ];
    for configuration in ways {
        let dir = repository("", &[]);
        write(dir.path(), ".git/config", configuration);
        for rules in ["my-rules", "rules with a blank"] {
            write(dir.path(), rules, "*.secret\n");
        }
        write(dir.path(), "more", "[core]\n\texcludesFile = my-rules\n");
        fs::remove_file(dir.path().join(".gitignore")).unwrap();

        assert_eq!(by_git_itself(dir.path(), "deep/a.secret"), ToGit::Ignored);
        assert_git_agrees(&dir, "deep/a.secret", configuration);
        assert_git_agrees(&dir, "deep/a.rs", configuration);
    }
}

/// With `nowhere` last, no file is read. With an empty name none is either, and not the one that Git reads by default.
#[test]
fn a_configuration_that_names_no_file_adds_no_rules() {
    let ways = [
        "",
        "[core]\n\texcludesFile = my-rules\n\texcludesFile = nowhere\n",
        "[core]\n\texcludesFile =\n",
        "[includeIf \"onbranch:other\"]\n\tpath = ../more\n",
    ];
    for configuration in ways {
        let dir = repository("", &[]);
        write(dir.path(), ".git/config", configuration);
        write(dir.path(), "my-rules", "*.secret\n");
        write(dir.path(), "more", "[core]\n\texcludesFile = my-rules\n");

        assert_eq!(by_git_itself(dir.path(), "a.secret"), ToGit::Kept);
        assert_git_agrees(&dir, "a.secret", configuration);
    }
}

/// The rules of a `.gitignore` go before those of that file.
#[test]
fn a_rule_of_the_repository_wins_over_the_file_that_the_configuration_names() {
    let dir = repository("!keep.secret\n", &[]);
    write(
        dir.path(),
        ".git/config",
        "[core]\n\texcludesFile = my-rules\n",
    );
    write(dir.path(), "my-rules", "*.secret\n");

    assert_git_agrees(&dir, "keep.secret", "");
    assert_eq!(asked(dir.path(), "keep.secret"), Ok(ToGit::Kept));
}

/// A line of it may name the file with the rules, so nobody may take the file for a kept one.
#[test]
fn a_configuration_that_cannot_be_read_is_no_answer() {
    let dir = repository("", &[]);
    write(dir.path(), ".git/config", "[core\n");

    assert!(asked(dir.path(), "a.rs").is_err());
}

/// The person's own files are found by the environment, which a test may not change for the others beside it. So this
/// test runs itself again, as a program with a home of its own.
#[test]
fn the_persons_own_configuration_and_ignore_file_are_read_as_git_does() {
    const IS_THE_SECOND_RUN: &str = "SORCERER_TEST_HAS_A_HOME";
    const ITS_NAME: &str = "the_persons_own_configuration_and_ignore_file_are_read_as_git_does";
    if std::env::var_os(IS_THE_SECOND_RUN).is_some() {
        return check_the_persons_own_files();
    }
    let home = TempDir::new().unwrap();
    let mut itself = Command::new(std::env::current_exe().unwrap());
    itself.args(["--exact", ITS_NAME, "--nocapture"]);
    itself
        .env(IS_THE_SECOND_RUN, "yes")
        .env("HOME", home.path());
    itself.env("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["XDG_CONFIG_HOME", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"] {
        itself.env_remove(variable);
    }
    let run = itself.output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

/// `HOME` is an empty temporary folder here.
fn check_the_persons_own_files() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let dir = repository("", &[]);
    fs::remove_file(dir.path().join(".gitignore")).unwrap();
    assert_git_agrees(&dir, "a.secret", "nothing in the home");

    write(&home, "my rules", "*.secret\n");
    let ways = [
        "[core]\n\texcludesFile = ~/my rules\n",
        "[core]\n\texcludesFile = \"~/my rules\" ; mine\n",
        "[include]\n\tpath = more\n",
        "[includeIf \"gitdir:**\"]\n\tpath = ~/more\n",
    ];
    write(&home, "more", ways[0]);
    for configuration in ways {
        write(&home, ".gitconfig", configuration);
        assert_eq!(by_git_itself(dir.path(), "a.secret"), ToGit::Ignored);
        assert_git_agrees(&dir, "a.secret", configuration);
    }

    fs::remove_file(home.join(".gitconfig")).unwrap();
    write(&home, ".config/git/ignore", "*.key\n");
    assert_eq!(by_git_itself(dir.path(), "a.key"), ToGit::Ignored);
    assert_git_agrees(&dir, "a.key", "the file that Git reads by default");
    write(&home, ".gitconfig", "[core]\n\texcludesFile =\n");
    assert_git_agrees(&dir, "a.key", "no file at all");
}

/// That we say of `path` what Git says. `why` is told where we do not.
fn assert_git_agrees(dir: &TempDir, path: &str, why: &str) {
    let ours = asked(dir.path(), path);
    assert_eq!(ours, Ok(by_git_itself(dir.path(), path)), "{path}: {why}");
}

/// What `git check-ignore` says of `path`. It ends with 0 for an ignored path and with 1 for a kept one.
fn by_git_itself(root: &Path, path: &str) -> ToGit {
    let mut git = Command::new("git");
    git.current_dir(root)
        .args(["check-ignore", "--no-index", "-q", path]);
    match git.status().unwrap().code() {
        Some(0) => ToGit::Ignored,
        Some(1) => ToGit::Kept,
        ended => panic!("git ended with {ended:?}"),
    }
}
