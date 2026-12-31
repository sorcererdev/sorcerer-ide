//! What is never handed in, over a real folder with real ignore rules: a file that Git ignores, whether it is there or not.

mod support;

use std::fs;
use std::sync::Arc;

use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::history::commands::follow_changes::follow_changes;
use sorcerer_ide::history::commands::record_the_next::{Recorded, record_the_next};
use sorcerer_ide::history::main::{History, TestVersions};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::main::{Announced, Workspace};
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::MovedClock;
use support::git_folder::begin_a_repository;
use support::history_core::{file, said};
use tempfile::TempDir;

const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// A repository in which `.env`, `/build` and nothing else of what the tests name is ignored. The first rule takes back
/// what the machine's global ignore file names.
struct Repository {
    dir: TempDir,
    workspace: Arc<Workspace>,
    announced: Announced,
    history: History,
    versions: TestVersions,
}

impl Repository {
    fn new() -> Repository {
        let dir = TempDir::new().unwrap();
        begin_a_repository(dir.path());
        fs::write(dir.path().join(".gitignore"), "![!.]*\n.env\n/build\n").unwrap();
        let (workspace, announced) = Workspace::real(dir.path().to_path_buf());
        let workspace = Arc::new(workspace);
        let clock = Arc::new(MovedClock::at_seconds(1_000));
        let agents = Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<_>));
        let may_call = sorcerer_ide::agents::Grant::default();
        open_session(&agents, &OpenSessionRequest { may_call });
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let (history, versions, _) =
            History::in_memory(Arc::clone(&workspace), agents, documents, clock);
        Repository {
            dir,
            workspace,
            announced,
            history,
            versions,
        }
    }

    /// The agent makes a file and does not save it.
    fn makes(&self, path: &str) {
        let request = CreateFileRequest {
            file: file(path),
            text: "new".to_string(),
            author: AGENT,
        };
        create_file(&self.workspace, &request).unwrap();
    }

    fn renames(&self, from: &str, to: &str) {
        let request = RenameFileRequest {
            file: file(from),
            to: file(to),
            author: AGENT,
        };
        rename_file(&self.workspace, &request).unwrap();
    }

    /// Only now is anything of it followed and recorded, when the files are as they were left.
    fn kept(&self) -> Vec<String> {
        follow_changes(&self.history, &self.announced.take());
        while record_the_next(&self.history) != Recorded::NothingInLine {}
        self.versions.kept().iter().map(said).collect()
    }
}

#[test]
fn a_new_file_that_nobody_saved_is_judged_by_gits_rules() {
    let repository = Repository::new();
    repository.makes(".env");
    repository.makes("build/new.txt");
    repository.makes("src/new.txt");

    let expected = [r#"agent for Ann changed: src/new.txt none -> "new""#];
    assert_eq!(repository.kept(), expected);
}

#[test]
fn a_file_that_was_renamed_since_is_judged_by_the_path_of_each_change() {
    let repository = Repository::new();
    repository.makes(".env");
    repository.renames(".env", "a.txt");
    repository.makes("b.txt");
    repository.renames("b.txt", "build/b.txt");

    let expected = [
        r#"agent for Ann changed: a.txt ? -> "new""#,
        r#"agent for Ann changed: b.txt none -> "new""#,
        r#"agent for Ann changed: b.txt "new" -> none"#,
    ];
    assert_eq!(repository.kept(), expected);
}

#[test]
fn no_file_of_a_repository_inside_this_one_is_handed_in() {
    let repository = Repository::new();
    begin_a_repository(&repository.dir.path().join("inner"));
    repository.makes("inner/new.txt");
    repository.makes("beside.txt");

    let expected = [r#"agent for Ann changed: beside.txt none -> "new""#];
    assert_eq!(repository.kept(), expected);
}

#[test]
fn nothing_is_handed_in_where_git_has_no_answer() {
    let repository = Repository::new();
    repository.makes("src/new.txt");
    fs::remove_dir_all(repository.dir.path().join(".git")).unwrap();

    assert!(repository.kept().is_empty());
    assert!(repository.versions.tried().is_empty());
}
