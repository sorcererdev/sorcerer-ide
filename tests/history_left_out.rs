//! No text goes in the history unless its own path may be kept, also not as what was there before a change. Each test has a
//! file with a key in it, takes the rule of Git away that ignored the file, and reads what is kept then.

mod support;

use std::time::Duration;

use sorcerer_ide::history::commands::note_the_held_files::note_the_held_files;
use sorcerer_ide::history::commands::record_the_next::Recorded;
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use support::history_core::{HistoryCore, PERSON, file};

const SECRET: &str = "config/secret.toml";
const B: &str = "src/b.txt";

/// The file with the key is ignored and held, and the history was told so at the start.
fn with_a_secret_held() -> HistoryCore {
    let core = HistoryCore::over(&[(SECRET, "KEY=1"), (B, "uno")]);
    core.disk.ignore(SECRET);
    hold_file(&core.workspace, &file(SECRET)).unwrap();
    note_the_held_files(&core.history);
    assert!(core.kept().is_empty());
    core
}

fn saved(core: &HistoryCore, path: &str, text: &str) {
    core.writes(PERSON, path, text);
    core.saves(path);
}

#[test]
fn the_text_from_before_the_rule_went_does_not_go_in_with_the_next_change() {
    let core = with_a_secret_held();
    core.writes(PERSON, SECRET, "clean");
    core.disk.ignore_no_longer(SECRET);
    core.saves(SECRET);
    saved(&core, SECRET, "clean and longer");

    let expected = [
        r#"Ann saved: config/secret.toml ? -> "clean""#,
        r#"Ann saved: config/secret.toml "clean" -> "clean and longer""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_file_that_was_kept_and_then_ignored_for_a_while_goes_on_from_nothing_known() {
    let core = HistoryCore::over(&[(SECRET, "clean")]);
    saved(&core, SECRET, "still clean");
    core.kept();
    core.disk.ignore(SECRET);
    saved(&core, SECRET, "KEY=1");
    core.kept();
    core.disk.ignore_no_longer(SECRET);
    saved(&core, SECRET, "clean again");

    let expected = [
        r#"Ann saved: config/secret.toml "clean" -> "still clean""#,
        r#"Ann saved: config/secret.toml ? -> "clean again""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_file_that_goes_after_its_rule_went_leaves_nothing_behind() {
    let core = with_a_secret_held();
    core.disk.ignore_no_longer(SECRET);
    core.deletes(PERSON, SECRET);

    assert!(core.kept().is_empty());
    assert!(core.versions.tried().is_empty());
}

/// As when a person deletes a whole folder with its own `.gitignore`. The file was opened after the start, so its deletion is
/// the first that the history hears of it.
#[test]
fn a_file_that_goes_with_its_rule_leaves_nothing_behind_though_nobody_told_of_it() {
    let core = HistoryCore::over(&[(SECRET, "KEY=1")]);
    core.disk.ignore(SECRET);
    hold_file(&core.workspace, &file(SECRET)).unwrap();
    core.disk.delete(SECRET);
    core.disk.ignore_no_longer(SECRET);
    core.looks_and_ends_the_round();

    assert!(core.kept().is_empty());
    assert!(core.versions.tried().is_empty());
}

/// The new path may be kept, so its text is. It is no longer said that it was in the old file.
#[test]
fn a_file_renamed_after_its_rule_went_is_nobodys_from_the_new_path_on() {
    let core = with_a_secret_held();
    core.disk.ignore_no_longer(SECRET);
    core.renames(PERSON, SECRET, "src/new.txt");

    assert_eq!(core.kept(), [r#"Ann saved: src/new.txt ? -> "KEY=1""#]);
}

/// The path has no file in between, so there is no text that anybody could give away.
#[test]
fn a_file_made_where_an_ignored_one_went_is_a_new_one() {
    let core = with_a_secret_held();
    core.deletes(PERSON, SECRET);
    core.kept();
    core.disk.ignore_no_longer(SECRET);
    core.makes(PERSON, SECRET, "a = 1");
    core.saves(SECRET);

    let expected = [r#"Ann saved: config/secret.toml none -> "a = 1""#];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_file_of_over_2_mb_that_is_made_short_and_goes_leaves_only_the_short_text() {
    let core = HistoryCore::over(&[(B, "uno")]);
    saved(&core, B, &"x".repeat(2_000_001));
    saved(&core, B, "short");
    core.deletes(PERSON, B);

    let expected = [
        r#"Ann saved: src/b.txt ? -> "short""#,
        r#"Ann saved: src/b.txt "short" -> none"#,
    ];
    assert_eq!(core.kept(), expected);
}

/// Which files the store has is asked before anything is settled, so a store that cannot say it has the change wait.
#[test]
fn a_file_that_goes_waits_until_the_store_can_say_whether_it_has_it() {
    let core = HistoryCore::over(&[(B, "uno")]);
    saved(&core, B, "due");
    core.kept();
    core.versions.is_in_use();
    core.deletes(PERSON, B);
    let waits = Recorded::Waits(Duration::from_secs(1));
    assert_eq!(core.records(1), [waits]);
    assert_eq!(
        core.versions.tried().len(),
        1,
        "only the save was handed in"
    );

    core.versions.works_again();

    assert_eq!(core.kept()[1], r#"Ann saved: src/b.txt "due" -> none"#);
}
