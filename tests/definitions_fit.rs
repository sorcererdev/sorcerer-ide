//! `find` in `definitions`: which names have what was typed, which of them comes first, and which of their letters are
//! marked.

mod support;

use std::sync::Arc;

use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::definitions::queries::find::{FindRequest, find};
use sorcerer_ide::definitions::{FoundRow, IgnoredFiles, What};
use sorcerer_ide::workspace::main::Workspace;
use support::VERSION_A;

const FIXED_CLOCK_PATH: &str = "src/platform/adapters/fixed_clock.rs";
const SYSTEM_CLOCK_PATH: &str = "src/platform/adapters/system_clock.rs";
const CLOCK_PATH: &str = "src/platform/ports/clock.rs";

fn repository_of(files: &[(&str, &str)]) -> Definitions {
    let (workspace, disk) = Workspace::in_memory();
    for (path, text) in files {
        disk.write(path, text);
    }
    let definitions = Definitions::in_memory(Arc::new(workspace));
    read_the_repository(&definitions, |_| ()).unwrap();
    definitions
}

fn the_three_clocks() -> Definitions {
    let system_clock = "impl Clock for SystemClock {}\nimpl SystemClock {\n    fn now() {}\n}\n";
    let clock = "pub trait Clock {\n    fn now(&self);\n}\n";
    repository_of(&[
        (FIXED_CLOCK_PATH, VERSION_A),
        (CLOCK_PATH, clock),
        (SYSTEM_CLOCK_PATH, system_clock),
    ])
}

/// One file with a function of each name, in this order.
fn functions(names: &[&str]) -> Definitions {
    let each = names.iter().map(|name| format!("fn {name}() {{}}\n"));
    repository_of(&[("src/a.rs", &each.collect::<String>())])
}

fn found(definitions: &Definitions, what: What, typed: &str) -> Vec<FoundRow> {
    let request = FindRequest {
        what,
        typed: typed.to_string(),
        ignored: IgnoredFiles::Found,
    };
    find(definitions, &request).unwrap().rows
}

fn names(definitions: &Definitions, typed: &str) -> Vec<String> {
    let rows = found(definitions, What::Definitions, typed);
    rows.into_iter().map(|row| row.name).collect()
}

fn paths(definitions: &Definitions, typed: &str) -> Vec<String> {
    let rows = found(definitions, What::Files, typed);
    rows.iter().map(|row| row.file.to_string()).collect()
}

/// The name of each row with what was typed in brackets.
fn marked(definitions: &Definitions, typed: &str) -> Vec<String> {
    let rows = found(definitions, What::Definitions, typed);
    rows.iter()
        .map(|row| in_brackets(&row.name, &row.in_name))
        .collect()
}

fn in_brackets(text: &str, marks: &[std::ops::Range<usize>]) -> String {
    let mut shown = text.to_string();
    for mark in marks.iter().rev() {
        shown.insert(mark.end, ']');
        shown.insert(mark.start, '[');
    }
    shown
}

#[test]
fn the_five_ways_come_in_their_order() {
    let definitions = functions(&["narrow", "unknown", "run_now", "now_or_never", "now", "won"]);

    assert_eq!(
        marked(&definitions, "now"),
        [
            "[now]",
            "[now]_or_never",
            "run_[now]",
            "unk[now]n",
            "[n]arr[ow]"
        ]
    );
}

#[test]
fn letters_are_the_starts_of_words() {
    let definitions = functions(&["ifcfg", "FixedClock", "fixed_clock", "efface"]);

    assert_eq!(
        marked(&definitions, "fc"),
        ["[F]ixed[C]lock", "[f]ixed_[c]lock", "i[fc]fg", "e[f]fa[c]e"]
    );
}

#[test]
fn several_letters_may_be_the_start_of_one_word() {
    let definitions = functions(&["fire_fixed_clock"]);

    assert_eq!(marked(&definitions, "ficl"), ["fire_[fi]xed_[cl]ock"]);
}

#[test]
fn capitals_side_by_side_are_one_word() {
    let definitions = functions(&["HTTPServer", "athttps"]);

    assert_eq!(
        marked(&definitions, "hs"),
        ["[H]TTP[S]erver", "at[h]ttp[s]"]
    );
    assert_eq!(marked(&definitions, "server"), ["HTTP[Server]"]);
}

#[test]
fn a_type_comes_before_its_methods() {
    let rows = found(&the_three_clocks(), What::Definitions, "fixedclock");

    let first: Vec<_> = rows[..3]
        .iter()
        .map(|row| format!("{} {}", row.word, row.name))
        .collect();
    assert_eq!(
        first,
        ["struct FixedClock", "impl FixedClock", "fn FixedClock::at"]
    );
}

#[test]
fn a_second_word_narrows_the_first() {
    let rows = found(&the_three_clocks(), What::Definitions, "now clock");

    let rows: Vec<_> = rows
        .iter()
        .map(|row| (row.name.as_str(), row.word.as_str(), row.file.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("FixedClock::now", "fn", FIXED_CLOCK_PATH),
            ("SystemClock::now", "fn", SYSTEM_CLOCK_PATH),
            ("Clock::now", "fn", CLOCK_PATH),
        ]
    );
}

#[test]
fn a_word_that_is_only_in_the_path_is_marked_there() {
    let rows = found(&the_three_clocks(), What::Definitions, "now ports");

    let row = rows.iter().find(|row| row.name == "Clock::now").unwrap();
    assert_eq!(in_brackets(&row.name, &row.in_name), "Clock::[now]");
    assert_eq!(
        in_brackets(row.file.as_str(), &row.in_file),
        "src/platform/[ports]/clock.rs"
    );
}

#[test]
fn a_capital_is_found_only_as_itself() {
    let definitions = functions(&["now", "Now"]);

    assert_eq!(names(&definitions, "Now"), ["Now"]);
    assert_eq!(names(&definitions, "now"), ["now", "Now"]);
}

#[test]
fn a_file_is_found_by_its_own_name_first() {
    let definitions = repository_of(&[("clones/a.rs", ""), ("ports/clock.rs", "")]);

    assert_eq!(
        paths(&definitions, "clo"),
        ["ports/clock.rs", "clones/a.rs"]
    );
}

#[test]
fn the_row_of_a_file_has_its_path_alone() {
    let definitions = repository_of(&[("ports/clock.rs", "fn a() {}\n")]);

    let rows = found(&definitions, What::Files, "clo");

    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].name.as_str(), rows[0].word.as_str()), ("", ""));
    assert_eq!(rows[0].node, None);
    assert_eq!(
        in_brackets(rows[0].file.as_str(), &rows[0].in_file),
        "ports/[clo]ck.rs"
    );
}

#[test]
fn a_letter_that_is_longer_in_small_is_marked_whole() {
    let definitions = functions(&["aİb", "ｆixed"]);

    // The small form of `İ` is `i` and a dot above it.
    assert_eq!(marked(&definitions, "ib"), ["a[İb]"]);
    assert_eq!(marked(&definitions, "ｆi"), ["[ｆi]xed"]);
}

#[test]
fn nothing_typed_gives_the_first_fifty() {
    let files: Vec<_> = (100..160).map(|n| format!("src/{n}.rs")).collect();
    let texts: Vec<_> = files.iter().map(|path| (path.as_str(), "")).collect();
    let definitions = repository_of(&texts);

    assert_eq!(paths(&definitions, ""), files[..50]);
    assert_eq!(paths(&definitions, " "), files[..50]);
}

#[test]
fn of_many_the_best_fifty_are_given_in_order() {
    let mut called: Vec<_> = (100..200).map(|n| format!("a{n}_now")).collect();
    called.push("now".to_string());
    let called: Vec<_> = called.iter().map(String::as_str).collect();

    let found = names(&functions(&called), "now");

    let best = ["now"].iter().chain(&called[..49]);
    assert_eq!(found, best.copied().collect::<Vec<_>>());
}

#[test]
fn a_word_of_more_letters_than_any_name_finds_nothing() {
    let name = "a".repeat(200);

    let definitions = functions(&[&name]);

    assert_eq!(names(&definitions, &"a".repeat(127)).len(), 1);
    assert_eq!(names(&definitions, &"a".repeat(201)).len(), 0);
}
