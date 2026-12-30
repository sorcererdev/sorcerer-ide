//! Files that Git ignores in the list of the repository: they are found as files, below every other, and never read.

use std::cell::RefCell;
use std::sync::Arc;

use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::definitions::queries::find::{FindRequest, FoundRows, find};
use sorcerer_ide::definitions::{FoundRow, IgnoredFiles, Rest, What};
use sorcerer_ide::workspace::ToGit;
use sorcerer_ide::workspace::main::{ParsesCounted, TestDisk, Workspace};

struct Repository {
    disk: TestDisk,
    parses: ParsesCounted,
    definitions: Definitions,
}

impl Repository {
    /// A repository that is not read yet, with `target` and `.env` for Git to ignore.
    fn of(files: &[&str]) -> Repository {
        let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
        disk.ignore("target");
        disk.ignore(".env");
        for path in files {
            disk.write(path, "fn sought() {}\n");
        }
        Repository {
            disk,
            parses,
            definitions: Definitions::in_memory(Arc::new(workspace)),
        }
    }

    fn read(files: &[&str]) -> Repository {
        let repository = Repository::of(files);
        repository.reading();
        repository
    }

    /// Reads the repository, and gives what was told.
    fn reading(&self) -> Vec<What> {
        let told = RefCell::new(Vec::new());
        read_the_repository(&self.definitions, |what| told.borrow_mut().push(what)).unwrap();
        told.into_inner()
    }

    fn found(&self, what: What, typed: &str, ignored: IgnoredFiles) -> FoundRows {
        let typed = typed.to_string();
        let request = FindRequest {
            what,
            typed,
            ignored,
        };
        find(&self.definitions, &request).unwrap()
    }

    /// The files found for a person, with `-` before one that Git ignores.
    fn files(&self, typed: &str) -> Vec<String> {
        let found = self.found(What::Files, typed, IgnoredFiles::Found);
        found.rows.iter().map(drawn).collect()
    }
}

fn drawn(row: &FoundRow) -> String {
    match row.to_git {
        ToGit::Kept => row.file.to_string(),
        ToGit::Ignored => format!("-{}", row.file),
    }
}

/// So many files in `folder`, more than are listed of an ignored one.
fn many_in(folder: &str) -> Vec<String> {
    let numbers = 0..=1_000;
    numbers
        .map(|number| format!("{folder}/{number}.o"))
        .collect()
}

#[test]
fn an_ignored_file_is_found_as_a_file() {
    let repository = Repository::read(&["src/a.rs", "target/build.log", ".env"]);

    assert_eq!(repository.files("env"), ["-.env"]);
    assert_eq!(repository.files("log"), ["-target/build.log"]);
    let all = ["src/a.rs", "-.env", "-target/build.log"];
    assert_eq!(repository.files(""), all);
}

#[test]
fn no_ignored_file_is_read_so_none_has_a_definition_or_a_line() {
    let repository = Repository::of(&["src/a.rs", "target/a.rs"]);
    repository.disk.panic_when_read("target/a.rs");
    repository.reading();

    for what in [What::Definitions, What::Lines] {
        let found = repository.found(what, "sought", IgnoredFiles::Found);
        let files: Vec<String> = found.rows.iter().map(drawn).collect();
        assert_eq!(files, ["src/a.rs"], "{what:?}");
        assert_eq!(found.not_read, []);
    }
    assert_eq!(repository.disk.reads_of("target/a.rs"), 0);
    assert_eq!(repository.parses.so_far(), 1);
}

/// `note` is the whole name of the ignored one, and in the middle of the other.
#[test]
fn a_kept_file_stands_above_every_ignored_one() {
    let repository = Repository::read(&["src/a_note_b.rs", "target/note"]);

    assert_eq!(
        repository.files("note"),
        ["src/a_note_b.rs", "-target/note"]
    );
}

#[test]
fn the_typed_path_of_a_file_in_a_large_folder_finds_it_first() {
    let mut files = many_in("target");
    files.push("src/a.rs".to_string());
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let repository = Repository::read(&files);

    assert_eq!(repository.files("999.o"), [""; 0]);
    assert_eq!(repository.files("target/999.o"), ["-target/999.o"]);
    assert_eq!(repository.files("target/999.o "), ["-target/999.o"]);
    let found = repository.found(What::Files, "target/999.o", IgnoredFiles::Found);
    assert_eq!(found.rows[0].in_file.first(), Some(&(0..12)));
}

#[test]
fn a_file_with_a_blank_in_its_path_is_found_by_that() {
    let mut files = many_in("target");
    files.push("target/build log.txt".to_string());
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let repository = Repository::read(&files);

    assert_eq!(
        repository.files("target/build log.txt"),
        ["-target/build log.txt"]
    );
}

/// `a.rs` is the whole name of each, and the first of them in path order is another.
#[test]
fn the_file_whose_whole_path_is_typed_is_first_and_there_once() {
    let repository = Repository::read(&["a.rs", "0/a.rs", "lib/.env", ".env"]);

    assert_eq!(repository.files("a.rs"), ["a.rs", "0/a.rs"]);
    assert_eq!(repository.files(".env"), ["-.env", "lib/.env"]);
}

#[test]
fn the_file_by_its_path_is_one_of_the_50() {
    let files: Vec<String> = (0..50).map(|number| format!("src/{number}/a.o")).collect();
    let mut files: Vec<&str> = files.iter().map(String::as_str).collect();
    let repository = Repository::read(&files);
    let rest = |repository: &Repository| {
        let found = repository.found(What::Files, "a.o", IgnoredFiles::Found);
        (found.rows.len(), found.rest)
    };
    assert_eq!(rest(&repository), (50, Rest::Nothing));

    files.push("a.o");
    let repository = Repository::read(&files);

    assert_eq!(rest(&repository), (50, Rest::LeftOut));
    assert_eq!(repository.files("a.o")[0], "a.o");
}

#[test]
fn a_typed_path_of_nothing_finds_nothing_more() {
    let repository = Repository::read(&["src/a.rs", "target/b.rs"]);

    assert_eq!(repository.files("src/gone.rs"), [""; 0]);
    assert_eq!(repository.files("target"), ["-target/b.rs"]);
    assert_eq!(repository.files("../a.rs"), [""; 0]);
}

/// Not even one whose whole path is given.
#[test]
fn an_ignored_file_is_left_out_where_it_is_asked_for() {
    let repository = Repository::read(&["src/a.rs", ".env"]);

    for typed in ["", "env", ".env"] {
        let found = repository.found(What::Files, typed, IgnoredFiles::LeftOut);
        assert!(found.rows.iter().all(|row| row.to_git == ToGit::Kept));
    }
}

#[test]
fn a_reading_tells_of_files_when_only_an_ignored_one_came() {
    let repository = Repository::read(&["src/a.rs"]);
    repository.disk.write("target/a.o", "");

    assert_eq!(repository.reading(), [What::Files]);
    assert_eq!(repository.reading(), []);
}

#[test]
fn a_file_that_a_new_rule_ignores_has_no_definitions_any_more() {
    let repository = Repository::read(&["src/a.rs", "src/made.rs"]);
    repository.disk.ignore("src/made.rs");

    assert_eq!(repository.reading(), [What::Files, What::Definitions]);

    let found = repository.found(What::Definitions, "sought", IgnoredFiles::Found);
    assert_eq!(found.rows.len(), 1);
    assert_eq!(repository.files("made"), ["-src/made.rs"]);
}
