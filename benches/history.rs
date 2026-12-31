//! The benchmark of the history: times what the thread that joins the features spends on one key, and a save until its
//! version is in the record, and what a person waits for who asks for the versions, and holds each to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench history`. The files are in memory. The record is a real one, in a
//! temporary folder. It exits with status 1 when a row is over its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI
//! sets it).

#[path = "support/harness.rs"]
mod harness;
#[path = "../tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::time::Duration;

use sorcerer_ide::history::commands::follow_changes::follow_changes;
use sorcerer_ide::history::queries::place_now::HistoryPlace;
use sorcerer_ide::history::queries::version_lines::version_lines;
use sorcerer_ide::history::queries::versions_at::{VersionsAtRequest, VersionsFound, versions_at};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Event, TextEdit, TimeOfTheVersion};
use tempfile::TempDir;

use harness::{Result, measure};
use support::git_folder::begin_a_repository;
use support::history_core::{HistoryCore, PERSON, file};

/// A file of 6,000 lines: 750 functions of eight lines.
const LONG: &str = "src/long.rs";
const FUNCTIONS: usize = 750;

const KEYS: usize = 1_000;
const SAVES: usize = 200;
const VERSIONS: usize = 100;
const QUESTIONS: usize = 200;

fn main() {
    let followed = [one_key_followed(), one_save_until_it_is_kept()];
    let results: Vec<Result> = followed.into_iter().chain(what_a_person_asks()).collect();
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}

fn one_key_followed() -> Result {
    let core = HistoryCore::over(&[(LONG, &long_file())]);
    let key = || events_of_a_key(&core);
    let budget = Duration::from_micros(50);
    measure("`follow_changes` for a key", budget, KEYS, key, |events| {
        follow_changes(&core.history, &events);
        events
    })
}

/// From the request to save until the record has the version. One line is another each time.
fn one_save_until_it_is_kept() -> Result {
    let folder = TempDir::new().expect("a temporary folder");
    let (histories, root) = (folder.path().join("histories"), folder.path().join("root"));
    begin_a_repository(&root);
    let core = core_with_a_record(&histories, &root);
    let key = || follow_changes(&core.history, &events_of_a_key(&core));
    let budget = Duration::from_millis(100);
    let name = "a save of 6,000 lines until it is kept";
    measure(name, budget, SAVES, key, |()| {
        core.saves(LONG);
        core.has_the_line_kept();
    })
}

/// What `space h` asks for, in a file of 6,000 lines that was saved 100 times: the versions of the function that was changed
/// each time, those of the file itself, and the text of one version of the file.
fn what_a_person_asks() -> [Result; 3] {
    let folder = TempDir::new().expect("a temporary folder");
    let (histories, root) = (folder.path().join("histories"), folder.path().join("root"));
    begin_a_repository(&root);
    let core = core_with_a_record(&histories, &root);
    for _ in 0..VERSIONS {
        follow_changes(&core.history, &events_of_a_key(&core));
        core.saves(LONG);
        core.has_the_line_kept();
    }
    // The slowest case: the text of now is not the one that is kept, so both are cut into definitions.
    events_of_a_key(&core);
    let changed = line_with(&core, "// x");
    let between_two = line_with(&core, "    total }") + 1;
    let of_the_file = versions_on(&core, between_two).versions[0].version.id;
    assert!(versions_on(&core, changed).versions.len() >= VERSIONS);
    [
        one_question("the 100 versions of a function", || {
            versions_on(&core, changed).versions.len()
        }),
        one_question("the 100 versions of a file of 6,000 lines", || {
            versions_on(&core, between_two).versions.len()
        }),
        one_question("the text of a version of 6,000 lines", || {
            let shown = version_lines(&core.history, of_the_file);
            shown.expect("the version is there").lines.len()
        }),
    ]
}

fn one_question(name: &'static str, ask: impl Fn() -> usize) -> Result {
    measure(
        name,
        Duration::from_millis(50),
        QUESTIONS,
        || (),
        |()| ask(),
    )
}

/// The first line of the file with `mark` in it, counted from 1.
fn line_with(core: &HistoryCore, mark: &str) -> usize {
    let text = core.text(LONG);
    let found = text.lines().position(|line| line.contains(mark));
    found.expect("the file has such a line") + 1
}

fn versions_on(core: &HistoryCore, line: usize) -> VersionsFound {
    let place = HistoryPlace::OnALine {
        file: file(LONG),
        line,
    };
    let request = VersionsAtRequest { place, most: 100 };
    versions_at(&core.history, &request).expect("the line is there")
}

fn core_with_a_record(histories: &Path, root: &Path) -> HistoryCore {
    HistoryCore::over_a_record(&[(LONG, &long_file())], histories, root)
}

/// Types one letter in a comment in the middle of the file.
fn events_of_a_key(core: &HistoryCore) -> Vec<Event> {
    let now = file_text(&core.workspace, &file(LONG)).expect("the file is held");
    let middle = now.text.len() / 2;
    let comment = middle
        + now.text[middle..]
            .find("//")
            .expect("each function has one");
    let at = comment + "// ".len();
    let edit = TextEdit {
        file: file(LONG),
        version: HexStart::parse(&now.version.to_string()).expect("a version"),
        time: TimeOfTheVersion::Latest,
        range: at..at,
        text: "x".to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: PERSON,
    };
    edit_text(&core.workspace, &request).expect("the letter is typed");
    core.announced.take()
}

fn long_file() -> String {
    (0..FUNCTIONS).map(function_text).collect()
}

fn function_text(number: usize) -> String {
    format!(
        "pub fn step_{number}(input: u64) -> u64 {{\n\
         \x20   // what step {number} adds\n\
         \x20   let mut total = input.wrapping_mul({number});\n\
         \x20   for round in 0..{number} {{\n\
         \x20       total ^= round;\n\
         \x20   }}\n\
         \x20   total }}\n\n"
    )
}
