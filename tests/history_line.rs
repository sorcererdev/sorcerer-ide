//! How the changes that wait are kept: in order, each until it is kept or given up, always as the same change, and never with
//! a file that Git ignores.

mod support;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Duration;

use sorcerer_ide::history::commands::end_recording::end_recording;
use sorcerer_ide::history::commands::record_the_next::{Recorded, record_the_next};
use sorcerer_ide::history::commands::wait_for_a_change::{ChangeWaits, wait_for_a_change};
use sorcerer_ide::history::queries::is_it_kept::is_it_kept;
use sorcerer_ide::history::{IsKept, MOST_IN_LINE};
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use support::history_core::{HistoryCore, PERSON, file};

const A: &str = "src/a.txt";
const B: &str = "src/b.txt";

fn with_a_and_b() -> HistoryCore {
    HistoryCore::over(&[(A, "one"), (B, "uno")])
}

/// The person writes `text` in the file and saves it.
fn saved(core: &HistoryCore, path: &str, text: &str) {
    core.writes(PERSON, path, text);
    core.saves(path);
}

fn waits(seconds: u64) -> Recorded {
    Recorded::Waits(Duration::from_secs(seconds))
}

fn is_not_kept(why: &str) -> IsKept {
    IsKept::NotKept {
        why: why.to_string(),
    }
}

#[test]
fn a_change_that_could_not_be_kept_is_tried_again_with_the_same_id_and_person() {
    let core = with_a_and_b();
    saved(&core, A, "two");
    core.versions.is_full();
    assert_eq!(core.records(1), [waits(1)]);

    core.person.is("Bea", "bea@example.com");
    core.disk.ignore(A);
    core.versions.works_again();
    assert_eq!(core.records(1), [Recorded::Done]);
    saved(&core, B, "due");

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"Bea saved: src/b.txt "uno" -> "due""#,
    ];
    assert_eq!(core.kept(), expected);
    let tried = core.versions.tried();
    assert_eq!(tried[0], tried[1]);
    assert_ne!(tried[1].id, tried[2].id);
}

#[test]
fn the_order_is_kept_while_one_waits() {
    let core = with_a_and_b();
    core.versions.is_in_use();
    saved(&core, A, "two");
    core.records(1);
    saved(&core, B, "due");
    core.records(2);
    core.versions.works_again();

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"Ann saved: src/b.txt "uno" -> "due""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_refused_change_is_dropped_and_the_next_is_kept() {
    let core = with_a_and_b();
    core.versions.refuse(A);
    saved(&core, A, "two");
    saved(&core, B, "due");

    let why = "the test has it refused";
    let given_up = Recorded::GivenUp {
        why: why.to_string(),
    };
    assert_eq!(core.records(1), [given_up]);
    assert_eq!(is_it_kept(&core.history), is_not_kept(why));
    assert_eq!(core.kept(), [r#"Ann saved: src/b.txt "uno" -> "due""#]);
    assert_eq!(is_it_kept(&core.history), IsKept::Kept);
}

#[test]
fn a_change_that_panics_three_times_is_dropped_and_the_next_is_kept() {
    let core = with_a_and_b();
    core.versions.panic_at(A);
    saved(&core, A, "two");
    saved(&core, B, "due");

    for _ in 0..3 {
        let tried = catch_unwind(AssertUnwindSafe(|| record_the_next(&core.history)));
        assert!(tried.is_err());
    }

    assert!(matches!(core.records(1)[..], [Recorded::GivenUp { .. }]));
    assert_eq!(core.kept(), [r#"Ann saved: src/b.txt "uno" -> "due""#]);
}

#[test]
fn the_wait_doubles_to_a_minute() {
    let core = with_a_and_b();
    saved(&core, A, "two");
    core.versions.is_full();

    let expected = [1, 2, 4, 8, 16, 32, 60, 60].map(waits);
    assert_eq!(core.records(8), expected);

    core.versions.works_again();
    core.records(1);
    core.versions.is_full();
    saved(&core, B, "due");
    assert_eq!(core.records(1), [waits(1)]);
}

#[test]
fn a_store_of_a_newer_format_ends_the_trying() {
    let core = with_a_and_b();
    core.versions.is_of_a_newer_format();
    saved(&core, A, "two");
    saved(&core, B, "due");

    assert!(matches!(core.records(1)[..], [Recorded::GivenUp { .. }]));
    core.versions.works_again();
    saved(&core, A, "three");

    assert_eq!(wait_for_a_change(&core.history), None);
    assert_eq!(core.records(1), [Recorded::NothingInLine]);
    assert_eq!(core.versions.tried().len(), 1);
    let why = "a newer version of the editor wrote it";
    assert_eq!(is_it_kept(&core.history), is_not_kept(why));
}

#[test]
fn over_2000_the_oldest_goes_and_that_is_said_once() {
    let core = with_a_and_b();
    let agent = core.agent();
    core.versions.is_full();
    let write_one_more = |number: usize| {
        core.writes(agent, A, &format!("{number}"));
    };
    (0..MOST_IN_LINE).for_each(write_one_more);
    core.records(1);
    assert_eq!(is_it_kept(&core.history), is_not_kept("the disk is full"));

    write_one_more(MOST_IN_LINE);
    core.records(1);
    let said = is_it_kept(&core.history);
    let why = "the disk is full; over 2,000 changes waited, and the oldest are lost";
    assert_eq!(said, is_not_kept(why));
    write_one_more(MOST_IN_LINE + 1);
    core.records(1);
    assert_eq!(is_it_kept(&core.history), said);

    core.versions.works_again();
    let kept = core.kept();
    assert_eq!(kept.len(), MOST_IN_LINE);
    assert!(kept[0].ends_with(r#""1" -> "2""#), "{}", kept[0]);
    assert_eq!(is_it_kept(&core.history), IsKept::Kept);
}

#[test]
fn an_ignored_file_is_never_handed_in() {
    let core = HistoryCore::over(&[(A, "one"), (".env", "KEY=1")]);
    core.disk.ignore(".env");
    core.disk.ignore("target");
    core.makes(core.agent(), "target/new.txt", "never saved");
    saved(&core, ".env", "KEY=2");
    core.deletes(PERSON, ".env");

    assert!(core.kept().is_empty());
    assert!(core.versions.tried().is_empty());
}

#[test]
fn an_agents_new_ignored_file_is_not_handed_in_and_one_that_is_not_ignored_is() {
    let core = with_a_and_b();
    core.disk.ignore(".env");
    let agent = core.agent();
    core.makes(agent, ".env", "KEY=1");
    core.makes(agent, "src/new.txt", "new");

    let expected = [r#"claude-code for Ann changed: src/new.txt none -> "new""#];
    assert_eq!(core.kept(), expected);
}

/// What was there before is not known, so the store names nobody for the whole of it.
#[test]
fn a_file_that_was_ignored_and_is_renamed_names_no_author_of_its_text() {
    let core = HistoryCore::over(&[(".env", "KEY=1")]);
    core.disk.ignore(".env");
    core.text(".env");
    core.renames(PERSON, ".env", B);

    assert_eq!(core.kept(), [r#"Ann saved: src/b.txt ? -> "KEY=1""#]);
}

#[test]
fn a_file_renamed_to_an_ignored_path_is_gone_and_the_new_one_is_not_handed_in() {
    let core = with_a_and_b();
    core.disk.ignore(".env");
    saved(&core, A, "two");
    core.renames(PERSON, A, ".env");
    saved(&core, ".env", "three");

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"Ann saved: src/a.txt "two" -> none"#,
    ];
    assert_eq!(core.kept(), expected);
}

/// The rules are asked for the path of the change, and not of what is there by the time it is made ready.
#[test]
fn an_edit_of_a_file_that_was_renamed_since_is_judged_by_its_own_path() {
    let core = HistoryCore::over(&[(A, "one"), (".env", "KEY=1")]);
    core.disk.ignore(".env");
    let agent = core.agent();
    core.writes(agent, ".env", "KEY=2");
    core.renames(agent, ".env", B);
    core.writes(agent, A, "two");
    core.renames(agent, A, "src/c.txt");

    let expected = [
        r#"claude-code for Ann changed: src/b.txt ? -> "KEY=2""#,
        r#"claude-code for Ann changed: src/a.txt "one" -> "two""#,
        r#"claude-code for Ann changed: src/a.txt "two" -> none, src/c.txt none -> "two""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn nothing_is_handed_in_while_gits_rules_cannot_be_told() {
    let core = with_a_and_b();
    core.disk.lose_the_rules_of_git();
    saved(&core, A, "two");
    core.renames(PERSON, A, "src/c.txt");
    core.deletes(PERSON, B);

    assert!(core.kept().is_empty());
    assert!(core.versions.tried().is_empty());
}

/// Here Git's rules say nothing of the notes, and they are the person's own all the same.
#[test]
fn the_persons_notes_are_never_handed_in() {
    let notes = ".sorcerer-ide/notes.md";
    let core = HistoryCore::over(&[(notes, "a thought\n")]);
    saved(&core, notes, "- [?~1] why\n");
    core.writes(core.agent(), notes, "- [?x1] why\n  because\n");
    core.saves(notes);

    assert!(core.kept().is_empty());
    assert!(core.versions.tried().is_empty());
}

#[test]
fn a_change_of_many_files_goes_in_without_the_ignored_ones() {
    let core = HistoryCore::over(&[(A, "one"), (".env", "KEY=1")]);
    core.disk.ignore(".env");
    for path in [A, ".env"] {
        hold_file(&core.workspace, &file(path)).unwrap();
        core.disk.write(path, "two");
    }
    core.looks_and_ends_the_round();

    assert_eq!(
        core.kept(),
        [r#"nobody on the disk: src/a.txt "one" -> "two""#]
    );
}

#[test]
fn a_text_of_over_2_mb_is_left_out() {
    let core = with_a_and_b();
    saved(&core, A, &"x".repeat(2_000_001));
    assert!(core.kept().is_empty());

    saved(&core, A, "short again");
    assert_eq!(core.kept(), [r#"Ann saved: src/a.txt ? -> "short again""#]);
}

#[test]
fn without_a_name_in_git_it_is_nobodys() {
    let core = with_a_and_b();
    core.person.has_no_name();
    saved(&core, A, "two");
    core.writes(core.agent(), B, "due");

    let expected = [
        r#"nobody on the disk: src/a.txt "one" -> "two""#,
        r#"nobody on the disk: src/b.txt "uno" -> "due""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_wait_goes_on_when_a_change_comes_and_when_the_end_does() {
    let core = Arc::new(with_a_and_b());
    let waits = |core: &Arc<HistoryCore>| {
        let core = Arc::clone(core);
        std::thread::spawn(move || wait_for_a_change(&core.history))
    };
    let waiting = waits(&core);
    saved(&core, A, "two");
    assert_eq!(waiting.join().unwrap(), Some(ChangeWaits));

    core.records(1);
    let waiting = waits(&core);
    end_recording(&core.history);
    assert_eq!(waiting.join().unwrap(), None);
}

#[test]
fn the_end_keeps_what_is_in_line() {
    let core = with_a_and_b();
    saved(&core, A, "two");
    core.disk.write(A, "three");
    core.looks();
    end_recording(&core.history);

    for _ in 0..2 {
        assert_eq!(wait_for_a_change(&core.history), Some(ChangeWaits));
        assert_eq!(core.records(1), [Recorded::Done]);
    }

    assert_eq!(wait_for_a_change(&core.history), None);
    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"nobody on the disk: src/a.txt "two" -> "three""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn the_end_gives_up_after_five_seconds() {
    let core = with_a_and_b();
    core.versions.is_in_use();
    saved(&core, A, "two");
    end_recording(&core.history);
    core.clock.forward(4);
    assert_eq!(wait_for_a_change(&core.history), Some(ChangeWaits));
    core.records(1);

    core.clock.forward(1);

    assert_eq!(wait_for_a_change(&core.history), None);
}

/// A core that ends must not wait for an hour.
#[test]
fn the_end_gives_up_when_the_clock_is_set_back() {
    let core = with_a_and_b();
    core.versions.is_in_use();
    saved(&core, A, "two");
    end_recording(&core.history);

    core.clock.back(600);

    assert_eq!(wait_for_a_change(&core.history), None);
}
