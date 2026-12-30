//! `read_the_repository` in `definitions`: what a reading reads, what it tells, and when one is due.

mod support;

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, thread};

use sorcerer_ide::definitions::commands::ask_for_a_reading::ask_for_a_reading;
use sorcerer_ide::definitions::commands::end_readings::end_readings;
use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::commands::wait_for_a_new_reading::wait_for_a_new_reading;
use sorcerer_ide::definitions::commands::wait_for_a_reading::wait_for_a_reading;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::definitions::queries::find::{FindRequest, find};
use sorcerer_ide::definitions::{IgnoredFiles, ReadingDue, What};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, FilePath, Refusal, TextEdit, TimeOfTheVersion};
use tempfile::TempDir;

struct Repository {
    workspace: Arc<Workspace>,
    disk: TestDisk,
    definitions: Definitions,
}

impl Repository {
    fn of(files: &[(&str, &str)]) -> Repository {
        let (workspace, disk) = Workspace::in_memory();
        for (path, text) in files {
            disk.write(path, text);
        }
        let workspace = Arc::new(workspace);
        Repository {
            definitions: Definitions::in_memory(Arc::clone(&workspace)),
            workspace,
            disk,
        }
    }

    fn read(files: &[(&str, &str)]) -> Repository {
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

    fn definitions(&self) -> Vec<String> {
        let rows = found(&self.definitions, What::Definitions).unwrap();
        rows.into_iter().map(|(name, _)| name).collect()
    }

    fn files(&self) -> Vec<String> {
        let rows = found(&self.definitions, What::Files).unwrap();
        rows.into_iter().map(|(_, file)| file).collect()
    }

    /// Types `text` in the place of `old`, which the file has once.
    fn types(&self, path: &str, old: &str, text: &str) {
        let now = file_text(&self.workspace, &file(path)).unwrap();
        let start = now.text.find(old).unwrap();
        let edit = TextEdit {
            file: file(path),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            time: TimeOfTheVersion::Latest,
            range: start..start + old.len(),
            text: text.to_string(),
        };
        let request = EditTextRequest {
            edits: vec![edit],
            author: Author::Person,
        };
        edit_text(&self.workspace, &request).unwrap();
    }
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The name and the file of each row there is.
fn found(definitions: &Definitions, what: What) -> Result<Vec<(String, String)>, Refusal> {
    let request = FindRequest {
        what,
        typed: String::new(),
        ignored: IgnoredFiles::Found,
    };
    let rows = find(definitions, &request)?.rows;
    Ok(rows
        .into_iter()
        .map(|row| (row.name, row.file.to_string()))
        .collect())
}

fn is_complete(definitions: &Definitions, what: What) -> bool {
    let request = FindRequest {
        what,
        typed: String::new(),
        ignored: IgnoredFiles::Found,
    };
    find(definitions, &request).unwrap().complete
}

#[test]
fn before_the_first_reading_nothing_is_known() {
    let repository = Repository::of(&[("src/a.rs", "fn a() {}\n")]);

    assert_eq!(repository.files(), [""; 0]);
    assert!(!is_complete(&repository.definitions, What::Files));
    assert!(!is_complete(&repository.definitions, What::Definitions));
}

#[test]
fn the_first_reading_tells_of_the_files_and_then_of_the_definitions() {
    let repository = Repository::of(&[("src/a.rs", "fn a() {}\n")]);
    let definitions = &repository.definitions;

    let told = RefCell::new(Vec::new());
    read_the_repository(definitions, |what| {
        let complete = [What::Files, What::Definitions].map(|what| is_complete(definitions, what));
        told.borrow_mut().push((what, complete));
    })
    .unwrap();

    assert_eq!(
        told.into_inner(),
        [
            (What::Files, [true, false]),
            (What::Definitions, [true, true])
        ]
    );
}

#[test]
fn the_first_reading_of_an_empty_repository_tells_of_both() {
    let repository = Repository::of(&[]);

    assert_eq!(repository.reading(), [What::Files, What::Definitions]);
    assert_eq!(repository.reading(), []);
}

#[test]
fn only_what_changed_is_read() {
    let repository = Repository::read(&[
        ("src/changed.rs", "fn old() {}\n"),
        ("src/gone.rs", "fn gone() {}\n"),
        ("src/moved.rs", "fn moved() {}\n"),
        ("src/same.rs", "fn same() {}\n"),
    ]);
    let disk = &repository.disk;

    disk.write("src/changed.rs", "fn new() {}\n");
    disk.write("src/made.rs", "fn made() {}\n");
    disk.delete("src/gone.rs");
    disk.delete("src/moved.rs");
    disk.write("src/other.rs", "fn moved() {}\n");
    let told = repository.reading();

    assert_eq!(told, [What::Files, What::Definitions]);
    assert_eq!(repository.definitions(), ["new", "made", "moved", "same"]);
    assert_eq!(
        repository.files(),
        [
            "src/changed.rs",
            "src/made.rs",
            "src/other.rs",
            "src/same.rs"
        ]
    );
    assert_eq!(disk.reads_of("src/same.rs"), 1);
}

#[test]
fn a_reading_with_nothing_new_tells_nothing() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {}\n")]);

    assert_eq!(repository.reading(), []);
    assert_eq!(repository.disk.reads_of("src/a.rs"), 1);
}

#[test]
fn a_file_that_goes_is_told_of_as_a_file_and_by_its_definitions() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {}\n"), ("src/b.rs", "")]);

    repository.disk.delete("src/a.rs");

    assert_eq!(repository.reading(), [What::Files, What::Definitions]);
    assert_eq!(repository.definitions(), [""; 0]);
}

#[test]
fn unsaved_edits_are_found() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {}\n")]);

    repository.types("src/a.rs", "fn a", "fn typed");

    assert_eq!(repository.reading(), [What::Definitions]);
    assert_eq!(repository.definitions(), ["typed"]);
}

#[test]
fn a_file_made_here_and_not_saved_is_found() {
    let repository = Repository::read(&[]);
    let request = CreateFileRequest {
        file: file("src/made.rs"),
        text: "fn made() {}\n".to_string(),
        author: Author::Person,
    };
    create_file(&repository.workspace, &request).unwrap();

    repository.reading();

    assert_eq!(repository.files(), ["src/made.rs"]);
    assert_eq!(repository.definitions(), ["made"]);
}

#[test]
fn a_file_typed_broken_keeps_the_definitions_that_it_was_read_with() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {}\n")]);

    repository.types("src/a.rs", "{}", "{");
    repository.reading();
    assert_eq!(repository.definitions(), ["a"]);
    assert_eq!(repository.files(), ["src/a.rs"]);
    assert_eq!(repository.reading(), []);

    repository.types("src/a.rs", "fn a() {", "fn b() {{");
    repository.reading();
    assert_eq!(repository.definitions(), ["a"], "it is broken still");

    repository.types("src/a.rs", "{{", "{}");
    repository.reading();
    assert_eq!(repository.definitions(), ["b"]);
}

#[test]
fn a_file_that_never_parsed_is_found_as_a_file() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {\n")]);

    assert_eq!(repository.definitions(), [""; 0]);
    assert_eq!(repository.files(), ["src/a.rs"]);
}

#[test]
fn a_file_that_changes_while_it_is_read_is_right_after_the_next_reading() {
    let repository = Repository::of(&[("src/a.rs", "fn before() {}\n")]);
    let disk = &repository.disk;
    disk.is_written_after_the_next_read("src/a.rs", "fn after() {}\n");

    repository.reading();
    assert_eq!(repository.definitions(), ["before"]);

    repository.reading();
    assert_eq!(repository.definitions(), ["after"]);
}

#[test]
fn a_file_that_goes_while_the_repository_is_read_is_gone_after_the_next_reading() {
    let repository = Repository::of(&[("src/a.rs", "fn a() {}\n"), ("src/b.rs", "fn b() {}\n")]);

    // The files are listed by now, and none is read.
    let delete_it = |what| {
        if what == What::Files {
            repository.disk.delete("src/a.rs");
        }
    };
    read_the_repository(&repository.definitions, delete_it).unwrap();
    assert_eq!(repository.definitions(), ["b"]);

    repository.reading();
    assert_eq!(repository.files(), ["src/b.rs"]);
}

#[test]
fn a_file_that_is_no_text_is_read_again_only_for_another_mark() {
    let repository = Repository::of(&[]);
    let disk = &repository.disk;
    disk.write_bytes("src/a.rs", b"fn a() {}\xff\n");

    repository.reading();
    repository.reading();
    assert_eq!(repository.definitions(), [""; 0]);
    assert_eq!(repository.files(), ["src/a.rs"]);
    assert_eq!(disk.reads_of("src/a.rs"), 1);

    disk.write("src/a.rs", "fn a() {}\n");
    repository.reading();
    assert_eq!(repository.definitions(), ["a"]);
}

/// A file of exactly the greatest length is parsed, and one of a byte more is not.
#[test]
fn a_very_long_file_is_read_and_not_parsed() {
    let repository = Repository::read(&[("src/a.rs", &a_function_in(2_000_001))]);
    let disk = &repository.disk;
    assert_eq!(repository.files(), ["src/a.rs"]);
    assert_eq!(repository.definitions(), [""; 0]);
    assert_eq!(repository.reading(), []);
    assert_eq!(disk.reads_of("src/a.rs"), 1);

    disk.write("src/a.rs", &a_function_in(2_000_000));
    assert_eq!(repository.reading(), [What::Definitions]);
    assert_eq!(repository.definitions(), ["a"]);

    disk.write("src/a.rs", &a_function_in(2_000_001));
    assert_eq!(repository.reading(), [What::Definitions]);
    assert_eq!(repository.definitions(), [""; 0]);
}

/// A file of exactly the greatest length is read, and one of a byte more is not.
#[test]
fn a_file_over_16_mb_is_found_as_a_file_and_never_read() {
    let repository = Repository::read(&[("src/a.rs", &a_function_in(16_000_001))]);
    let disk = &repository.disk;
    assert_eq!(repository.files(), ["src/a.rs"]);
    assert_eq!(repository.definitions(), [""; 0]);
    assert_eq!(repository.reading(), []);
    assert_eq!(disk.reads_of("src/a.rs"), 0);

    disk.write("src/a.rs", &a_function_in(16_000_000));
    assert_eq!(repository.reading(), [What::Definitions]);
    assert_eq!(disk.reads_of("src/a.rs"), 1);
}

/// A function `a` with blanks behind it, so that the text has `length` bytes.
fn a_function_in(length: usize) -> String {
    format!("fn a() {{}}\n{}", " ".repeat(length - 10))
}

/// The core holds it, and its length goes by its unsaved edits.
#[test]
fn a_file_typed_too_long_has_no_definitions() {
    let text = format!("fn a() {{}}\n{}", " ".repeat(1_999_990));
    let repository = Repository::read(&[("src/a.rs", &text)]);

    repository.types("src/a.rs", "{}", "{ }");
    repository.reading();
    assert_eq!(repository.definitions(), [""; 0]);

    repository.types("src/a.rs", "{ }", "{}");
    repository.reading();
    assert_eq!(repository.definitions(), ["a"]);
}

#[test]
fn a_job_that_panics_ends_alone() {
    let repository = Repository::read(&[("src/a.rs", "fn a() {}\n"), ("src/b.rs", "fn b() {}\n")]);
    let disk = &repository.disk;
    disk.write("src/a.rs", "fn new_a() {}\n");
    disk.write("src/b.rs", "fn new_b() {}\n");
    disk.panic_when_read("src/a.rs");

    repository.reading();
    assert_eq!(repository.definitions(), ["a", "new_b"]);

    let reads = disk.reads_of("src/a.rs");
    repository.reading();
    assert_eq!(disk.reads_of("src/a.rs"), reads + 1);
}

#[test]
fn a_reading_is_due_from_the_start_and_two_asks_are_one_more() {
    let repository = Repository::of(&[]);
    let definitions = &repository.definitions;

    assert_eq!(wait_for_a_reading(definitions), Some(ReadingDue));
    ask_for_a_reading(definitions);
    ask_for_a_reading(definitions);
    assert_eq!(wait_for_a_reading(definitions), Some(ReadingDue));

    thread::scope(|scope| {
        let waits = scope.spawn(|| wait_for_a_reading(definitions));
        end_readings(definitions);
        assert_eq!(waits.join().unwrap(), None);
    });
    ask_for_a_reading(definitions);
    assert_eq!(wait_for_a_reading(definitions), None);
}

/// The reading that goes on may have passed by a file that is written now, so its end is not enough. What became of a
/// reading does not matter: nothing was read here at all.
#[test]
fn who_waits_goes_on_after_a_reading_that_began_later() {
    let repository = Repository::of(&[]);
    let definitions = &repository.definitions;
    let ended = AtomicUsize::new(0);

    assert_eq!(wait_for_a_reading(definitions), Some(ReadingDue));
    thread::scope(|scope| {
        let waits = scope.spawn(|| {
            wait_for_a_new_reading(definitions);
            ended.load(Ordering::SeqCst)
        });
        ended.store(1, Ordering::SeqCst);
        assert_eq!(wait_for_a_reading(definitions), Some(ReadingDue));
        ended.store(2, Ordering::SeqCst);
        let reads_on = scope.spawn(|| wait_for_a_reading(definitions));

        assert_eq!(waits.join().unwrap(), 2);
        end_readings(definitions);
        assert_eq!(reads_on.join().unwrap(), None);
    });
}

#[test]
fn nobody_waits_once_readings_have_ended() {
    let repository = Repository::of(&[]);
    let definitions = &repository.definitions;

    thread::scope(|scope| {
        let waits = scope.spawn(|| wait_for_a_new_reading(definitions));
        end_readings(definitions);
        waits.join().unwrap();
    });
    wait_for_a_new_reading(definitions);
}

#[test]
fn an_end_is_heard_at_the_next_part() {
    let paths: Vec<_> = (100..700).map(|n| format!("src/{n}.rs")).collect();
    let files: Vec<_> = paths.iter().map(|path| (path.as_str(), "")).collect();
    let repository = Repository::read(&files);
    for path in &paths {
        repository.disk.write(path, "fn a() {}\n");
    }

    let told = Cell::new(false);
    end_readings(&repository.definitions);
    read_the_repository(&repository.definitions, |_| told.set(true)).unwrap();

    let read_twice = paths
        .iter()
        .filter(|path| repository.disk.reads_of(path) > 1);
    assert_eq!(read_twice.count(), 0);
    assert!(!told.get());
}

#[test]
fn an_ignored_file_is_not_listed() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join(".gitignore"), "built.rs\n").unwrap();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.path().join("built.rs"), "fn built() {}\n").unwrap();
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    let definitions = Definitions::real(Arc::new(workspace));

    read_the_repository(&definitions, |_| ()).unwrap();

    let rows = found(&definitions, What::Definitions).unwrap();
    assert_eq!(rows, [("a".to_string(), "a.rs".to_string())]);
}

#[test]
fn a_listing_that_is_refused_leaves_the_list() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("repository");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/a.rs"), "fn a() {}\n").unwrap();
    let (workspace, _) = Workspace::real(root.clone());
    let definitions = Definitions::real(Arc::new(workspace));
    read_the_repository(&definitions, |_| ()).unwrap();

    fs::remove_dir_all(&root).unwrap();
    let refused = read_the_repository(&definitions, |_| panic!("nothing is new"));

    assert!(matches!(refused, Err(Refusal::FilesNotListed { .. })));
    let still_there = found(&definitions, What::Definitions).unwrap();
    assert_eq!(still_there, [("a".to_string(), "src/a.rs".to_string())]);
}

#[test]
fn a_repository_that_was_never_listed_says_so_until_it_is() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().join("repository");
    let (workspace, _) = Workspace::real(root.clone());
    let definitions = Definitions::real(Arc::new(workspace));
    let told = RefCell::new(Vec::new());

    // Whoever waits for the end of the first reading hears of it once.
    for _ in 0..2 {
        read_the_repository(&definitions, |what| told.borrow_mut().push(what)).unwrap_err();
    }
    assert_eq!(told.into_inner(), [What::Files, What::Definitions]);
    let refused = found(&definitions, What::Files);
    assert!(matches!(refused, Err(Refusal::FilesNotListed { .. })));

    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.rs"), "").unwrap();
    read_the_repository(&definitions, |_| ()).unwrap();
    assert_eq!(found(&definitions, What::Files).unwrap().len(), 1);
}

#[test]
fn several_threads_read_every_file() {
    let dir = TempDir::new().unwrap();
    for number in 100..400 {
        let path = dir.path().join(format!("{number}.rs"));
        fs::write(path, format!("fn number_{number}() {{}}\n")).unwrap();
    }
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    let definitions = Definitions::real(Arc::new(workspace));

    read_the_repository(&definitions, |_| ()).unwrap();

    for number in 100..400 {
        let typed = format!("number_{number}");
        let request = FindRequest {
            what: What::Definitions,
            typed,
            ignored: IgnoredFiles::Found,
        };
        assert_eq!(find(&definitions, &request).unwrap().rows.len(), 1);
    }
}
