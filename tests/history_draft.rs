//! What becomes a change that is kept, and by whom: each test says what is done to the files, and reads the changes that the
//! store was handed.

mod support;

use sorcerer_ide::history::By;
use sorcerer_ide::history::commands::note_the_held_files::note_the_held_files;
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use support::history_core::{HistoryCore, PERSON, file};

const A: &str = "src/a.txt";
const B: &str = "src/b.txt";

/// `src/a.txt` with the text `one`.
fn with_a() -> HistoryCore {
    HistoryCore::over(&[(A, "one")])
}

#[test]
fn ten_keys_and_a_save_are_one_change_by_the_person() {
    let core = with_a();
    for keys in 1..=10 {
        core.writes(PERSON, A, &"x".repeat(keys));
    }
    core.clock.forward(7);
    core.saves(A);

    assert_eq!(
        core.kept(),
        [r#"Ann saved: src/a.txt "one" -> "xxxxxxxxxx""#]
    );
    let at = core.versions.kept()[0].change.at;
    let seconds = at.duration_since(std::time::SystemTime::UNIX_EPOCH);
    assert_eq!(seconds.unwrap().as_secs(), 1_007);
}

#[test]
fn keys_that_are_not_saved_are_no_change() {
    let core = with_a();
    core.writes(PERSON, A, "two");

    assert!(core.kept().is_empty());
}

#[test]
fn a_save_of_nothing_new_is_no_change() {
    let core = with_a();
    core.writes(PERSON, A, "two");
    core.saves(A);
    core.saves(A);

    assert_eq!(core.kept(), [r#"Ann saved: src/a.txt "one" -> "two""#]);
}

#[test]
fn typed_and_undone_before_the_save_is_nothing() {
    let core = with_a();
    let typed = core.writes(PERSON, A, "two");
    core.undoes(typed);
    core.saves(A);

    assert!(core.kept().is_empty());
}

#[test]
fn an_undo_after_a_save_is_a_change_at_the_next_save() {
    let core = with_a();
    let typed = core.writes(PERSON, A, "two");
    core.saves(A);
    core.undoes(typed);
    assert_eq!(core.kept().len(), 1);

    core.saves(A);

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"Ann saved: src/a.txt "two" -> "one""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn an_agents_change_is_kept_before_anybody_saves_it() {
    let core = with_a();
    let agent = core.agent();
    core.writes(agent, A, "two");
    let expected = [r#"claude-code for Ann changed: src/a.txt "one" -> "two""#];
    assert_eq!(core.kept(), expected);

    core.saves(A);

    assert_eq!(core.kept(), expected);
}

#[test]
fn what_the_person_typed_before_it_is_kept_first_as_theirs() {
    let core = HistoryCore::over(&[(A, "one"), (B, "uno")]);
    core.writes(PERSON, A, "two");
    core.writes(PERSON, B, "typed elsewhere");
    core.writes(core.agent(), A, "three");
    core.writes(PERSON, A, "four");
    core.saves(A);

    let expected = [
        r#"Ann was built on: src/a.txt "one" -> "two""#,
        r#"claude-code for Ann changed: src/a.txt "two" -> "three""#,
        r#"Ann saved: src/a.txt "three" -> "four""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_discard_after_an_agents_change_is_the_persons_change_back() {
    let core = with_a();
    core.writes(core.agent(), A, "two");
    core.discards(A);

    let expected = [
        r#"claude-code for Ann changed: src/a.txt "one" -> "two""#,
        r#"Ann saved: src/a.txt "two" -> "one""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn two_sessions_of_one_program_are_two_agents() {
    let core = with_a();
    core.writes(core.agent(), A, "two");
    core.writes(core.agent(), A, "three");
    core.kept();

    let by = core.versions.kept().into_iter().map(|one| one.change.by);
    let drawn = by.map(|by| match by {
        By::Agent(agent) => agent.drawn,
        other => panic!("{other:?}"),
    });
    let drawn: Vec<_> = drawn.collect();
    assert_ne!(drawn[0], drawn[1]);
}

#[test]
fn a_file_made_and_dropped_was_never_there() {
    let core = with_a();
    core.makes(PERSON, B, "new");
    core.writes(PERSON, B, "newer");
    core.discards(B);

    assert!(core.kept().is_empty());
}

#[test]
fn a_file_that_an_agent_made_and_the_person_dropped_was_there() {
    let core = with_a();
    core.makes(core.agent(), B, "new");
    core.discards(B);

    let expected = [
        r#"claude-code for Ann changed: src/b.txt none -> "new""#,
        r#"Ann saved: src/b.txt "new" -> none"#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_file_made_where_one_went_is_told_once() {
    let core = with_one_saved();
    core.deletes(PERSON, A);
    core.makes(core.agent(), A, "again");
    core.deletes(PERSON, A);
    core.makes(PERSON, A, "once more");
    core.saves(A);

    let expected = [
        r#"Ann saved: src/a.txt "one" -> none"#,
        r#"claude-code for Ann changed: src/a.txt none -> "again""#,
        r#"Ann saved: src/a.txt "again" -> none"#,
        r#"Ann saved: src/a.txt none -> "once more""#,
    ];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn a_rename_is_one_change_of_two_files_with_the_unsaved_text() {
    let core = with_a();
    core.writes(PERSON, A, "two");
    core.renames(core.agent(), A, B);
    core.writes(PERSON, B, "three");
    core.saves(B);

    let expected = [
        r#"Ann was built on: src/a.txt "one" -> "two""#,
        r#"claude-code for Ann changed: src/a.txt "two" -> none, src/b.txt none -> "two""#,
        r#"Ann saved: src/b.txt "two" -> "three""#,
    ];
    assert_eq!(core.kept(), expected);
}

/// The saved text goes along with the file, so a discard under the new name is known as one.
#[test]
fn a_discard_after_a_rename_is_nothing() {
    let core = with_two_typed_and_renamed();
    core.discards(B);

    assert_eq!(core.kept()[1..], [RENAMED_WITHOUT_WHAT_IS_TYPED]);
}

/// What is typed goes along with the file, and is the person's once it is saved there.
#[test]
fn what_was_typed_before_a_rename_is_a_change_at_the_save_after_it() {
    let core = with_two_typed_and_renamed();
    assert_eq!(core.kept()[1..], [RENAMED_WITHOUT_WHAT_IS_TYPED]);
    core.saves(B);

    let expected = [
        RENAMED_WITHOUT_WHAT_IS_TYPED,
        r#"Ann saved: src/b.txt "one" -> "two""#,
    ];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn what_was_typed_before_a_rename_is_kept_when_an_agent_goes_on_from_it() {
    let core = with_two_typed_and_renamed();
    core.writes(core.agent(), B, "three");

    let expected = [
        RENAMED_WITHOUT_WHAT_IS_TYPED,
        r#"Ann was built on: src/b.txt "one" -> "two""#,
        r#"claude-code for Ann changed: src/b.txt "two" -> "three""#,
    ];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn a_new_file_that_is_renamed_before_its_first_save_is_made_where_it_is_saved() {
    let core = with_a();
    core.makes(PERSON, B, "new");
    core.renames(PERSON, B, "src/c.txt");
    assert!(core.kept().is_empty());
    core.saves("src/c.txt");

    assert_eq!(core.kept(), [r#"Ann saved: src/c.txt none -> "new""#]);
}

#[test]
fn a_new_file_that_is_renamed_and_dropped_was_never_there() {
    let core = with_a();
    core.makes(PERSON, B, "new");
    core.renames(PERSON, B, "src/c.txt");
    core.discards("src/c.txt");

    assert!(core.kept().is_empty());
}

/// The agent made its text, saved or not. The person moved it, and typed over it.
#[test]
fn an_agents_unsaved_text_goes_along_with_the_persons_rename() {
    let core = with_one_saved();
    core.writes(core.agent(), A, "of the agent");
    core.writes(PERSON, A, "typed");
    core.renames(PERSON, A, B);

    let expected = [
        r#"claude-code for Ann changed: src/a.txt "one" -> "of the agent""#,
        r#"Ann saved: src/a.txt "of the agent" -> none, src/b.txt none -> "of the agent""#,
    ];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn what_a_person_typed_in_a_file_and_deleted_with_it_is_not_kept() {
    let core = with_one_saved();
    core.writes(PERSON, A, "typed");
    core.deletes(PERSON, A);

    let expected = [r#"Ann saved: src/a.txt "one" -> none"#];
    assert_eq!(core.kept()[1..], expected);
}

const RENAMED_WITHOUT_WHAT_IS_TYPED: &str =
    r#"Ann saved: src/a.txt "one" -> none, src/b.txt none -> "one""#;

/// The person saved `one`, typed `two` and renamed `src/a.txt` to `src/b.txt`.
fn with_two_typed_and_renamed() -> HistoryCore {
    let core = with_one_saved();
    core.writes(PERSON, A, "two");
    core.renames(PERSON, A, B);
    core
}

/// The store does not have the old path, so it is not said that the text was there. What was there is not known, and the one
/// who renamed the file is not named for what is in it.
#[test]
fn a_file_never_changed_and_renamed_names_no_author_of_its_text() {
    let core = with_a();
    core.text(A);
    core.renames(PERSON, A, B);

    assert_eq!(core.kept(), [r#"Ann saved: src/b.txt ? -> "one""#]);
}

#[test]
fn a_deleted_file_is_gone_by_who_deleted_it() {
    let core = with_one_saved();
    core.makes(core.agent(), B, "uno");
    core.writes(PERSON, A, "two");
    core.deletes(core.agent(), A);
    core.deletes(PERSON, B);

    let expected = [
        r#"Ann was built on: src/a.txt "one" -> "two""#,
        r#"claude-code for Ann changed: src/a.txt "two" -> none"#,
        r#"Ann saved: src/b.txt "uno" -> none"#,
    ];
    assert_eq!(core.kept()[2..], expected);
}

/// Its text would be all that is kept of it, and nobody could say that it was never meant to be.
#[test]
fn a_deleted_file_that_the_store_never_had_leaves_nothing() {
    let core = with_a();
    core.deletes(PERSON, A);

    assert!(core.kept().is_empty());
}

#[test]
fn a_round_of_looks_at_40_files_is_one_change() {
    let paths: Vec<String> = (10..50).map(|number| format!("src/{number}.txt")).collect();
    let files: Vec<_> = paths.iter().map(|path| (path.as_str(), "one")).collect();
    let core = HistoryCore::over(&files);
    for path in &paths {
        hold_file(&core.workspace, &file(path)).unwrap();
    }
    note_the_held_files(&core.history);
    assert_eq!(core.kept().len(), 1, "the start");
    for path in &paths[1..] {
        core.disk.write(path, "two");
    }
    core.disk.delete(&paths[0]);

    core.looks();
    assert_eq!(core.kept().len(), 1, "the round goes on");
    core.looks_and_ends_the_round();

    let kept = core.kept();
    assert_eq!(kept.len(), 2);
    let begins = r#"nobody on the disk: src/10.txt "one" -> none, src/11.txt "one" -> "two""#;
    assert!(kept[1].starts_with(begins), "{}", kept[1]);
    assert_eq!(core.versions.kept()[1].change.files.len(), 40);
}

#[test]
fn a_file_found_twice_in_a_round_is_told_from_its_first_text_to_its_last() {
    let core = HistoryCore::over(&[(A, "one"), (B, "uno")]);
    for path in [A, B] {
        hold_file(&core.workspace, &file(path)).unwrap();
        core.disk.write(path, "two");
    }
    core.looks();
    core.disk.write(A, "three");
    core.disk.write(B, "uno");
    core.looks_and_ends_the_round();

    let expected = [r#"nobody on the disk: src/a.txt "one" -> "three""#];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_save_during_a_round_comes_after_what_was_found_before_it() {
    let core = HistoryCore::over(&[(A, "one"), (B, "uno")]);
    core.writes(PERSON, B, "due");
    hold_file(&core.workspace, &file(A)).unwrap();
    core.disk.write(A, "two");
    core.looks();
    core.saves(B);
    core.disk.write(A, "three");
    core.looks_and_ends_the_round();

    let expected = [
        r#"nobody on the disk: src/a.txt "one" -> "two""#,
        r#"Ann saved: src/b.txt "uno" -> "due""#,
        r#"nobody on the disk: src/a.txt "two" -> "three""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn our_own_save_is_told_once() {
    let core = with_a();
    core.writes(PERSON, A, "two");
    core.saves(A);
    core.looks_and_ends_the_round();

    assert_eq!(core.kept(), [r#"Ann saved: src/a.txt "one" -> "two""#]);
}

/// Nobody discarded anything here. The typed text was on the disk for a while, but the person never saved it.
#[test]
fn typed_text_that_another_program_wrote_too_is_not_kept_when_the_disk_goes_on_from_it() {
    let core = with_two_typed_and_written_by_another_program();
    core.disk.write(A, "three");
    core.looks_and_ends_the_round();

    let expected = [r#"nobody on the disk: src/a.txt "one" -> "three""#];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn typed_text_that_another_program_wrote_too_is_not_kept_when_the_file_is_deleted_there() {
    let core = with_two_typed_and_written_by_another_program();
    core.disk.delete(A);
    core.looks_and_ends_the_round();

    let expected = [r#"nobody on the disk: src/a.txt "one" -> none"#];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn typed_text_that_another_program_wrote_too_is_the_persons_once_it_is_saved() {
    let core = with_two_typed_and_written_by_another_program();
    core.writes(PERSON, A, "two!");
    core.saves(A);

    let expected = [r#"Ann saved: src/a.txt "one" -> "two!""#];
    assert_eq!(core.kept()[1..], expected);
}

/// The person typed `two` over `one` and did not save, and another program wrote `two` then. The look finds the file with
/// nothing unsaved and tells of nothing.
fn with_two_typed_and_written_by_another_program() -> HistoryCore {
    let core = with_one_saved();
    core.writes(PERSON, A, "two");
    core.disk.write(A, "two");
    assert!(core.looks_and_ends_the_round().is_empty());
    core
}

/// The store has `one` as the first change, by the person.
fn with_one_saved() -> HistoryCore {
    let core = HistoryCore::over(&[(A, "zero")]);
    core.writes(PERSON, A, "one");
    core.saves(A);
    core
}

/// What the person typed was never saved, so it is in no version, and the text of the other program is not theirs.
#[test]
fn a_discard_where_another_program_wrote_the_file_is_by_nobody() {
    let core = with_a();
    core.writes(PERSON, A, "typed");
    core.disk.write(A, "from elsewhere");
    core.discards(A);
    core.looks_and_ends_the_round();

    let expected = [r#"nobody on the disk: src/a.txt "one" -> "from elsewhere""#];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_discard_of_a_file_that_another_program_deleted_drops_what_was_typed() {
    let core = with_one_saved();
    core.writes(PERSON, A, "typed");
    core.disk.delete(A);
    core.tries_to_discard(A).unwrap_err();
    core.follows();
    core.looks_and_ends_the_round();

    let expected = [r#"nobody on the disk: src/a.txt "one" -> none"#];
    assert_eq!(core.kept()[1..], expected);
}

#[test]
fn a_file_that_is_not_text_for_a_while_goes_on_from_its_last_text() {
    let core = with_a();
    core.writes(PERSON, A, "two");
    core.saves(A);
    core.disk.write_bytes(A, &[0xff]);
    core.looks_and_ends_the_round();
    core.disk.write(A, "three");
    core.looks_and_ends_the_round();

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"nobody on the disk: src/a.txt "two" -> "three""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn a_file_held_while_it_was_gone_is_not_said_to_have_been_empty() {
    let core = with_a();
    hold_file(&core.workspace, &file(B)).unwrap();
    core.disk.write(B, "back");
    core.looks_and_ends_the_round();

    assert_eq!(
        core.kept(),
        [r#"nobody on the disk: src/b.txt ? -> "back""#]
    );
}

/// Nobody told of the text that it came back with, so the person is not named for it.
#[test]
fn a_file_that_was_away_goes_on_from_the_text_it_is_opened_with() {
    let core = with_a();
    core.renames(PERSON, A, B);
    core.disk.write(A, "from elsewhere");
    core.writes(PERSON, A, "typed");
    core.saves(A);

    let expected = [
        r#"Ann saved: src/b.txt ? -> "one""#,
        r#"Ann saved: src/a.txt "from elsewhere" -> "typed""#,
    ];
    assert_eq!(core.kept(), expected);
}

#[test]
fn the_start_is_one_change_by_nobody_of_the_files_with_nothing_unsaved() {
    let core = HistoryCore::over(&[(A, "one"), (B, "uno"), ("src/c.txt", "never opened")]);
    hold_file(&core.workspace, &file(A)).unwrap();
    hold_file(&core.workspace, &file("src/gone.txt")).unwrap();
    core.writes(PERSON, B, "typed");

    note_the_held_files(&core.history);

    assert_eq!(core.kept(), [r#"nobody on the disk: src/a.txt ? -> "one""#]);
}

/// The thread that records may begin only after the first save was followed. What it finds then is older than that save, or
/// the same.
#[test]
fn the_start_leaves_out_a_file_that_was_changed_already() {
    let core = HistoryCore::over(&[(A, "one"), (B, "uno")]);
    hold_file(&core.workspace, &file(B)).unwrap();
    core.writes(PERSON, A, "two");
    core.saves(A);

    note_the_held_files(&core.history);

    let expected = [
        r#"Ann saved: src/a.txt "one" -> "two""#,
        r#"nobody on the disk: src/b.txt ? -> "uno""#,
    ];
    assert_eq!(core.kept(), expected);
}
