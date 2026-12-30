//! Files that agents made, deleted and renamed, and what a person accepts and rejects of that: the marks of section 1 of
//! the design "Work with agents".

mod support;

use sorcerer_ide::review::{Hunk, Row, RowIs};
use sorcerer_ide::workspace::{Author, Refusal};
use support::document_core::file;
use support::review_core::{FIRST, ReviewCore, second, seen};
use support::{A_PATH, VERSION_A};

const PERSON: Author = Author::Person;
const NEW: &str = "src/new.rs";
const NEW_TEXT: &str = "fn one() {\n    two();\n}\n";
const OTHER: &str = "src/other.rs";

/// Line 36 of version A, and what an agent puts in its place.
const LINE_36: &str = "        self.time\n";
const TWO_LINES: &str = "        let time = self.time;\n        time\n";

fn over_version_a() -> ReviewCore {
    ReviewCore::over(A_PATH, VERSION_A)
}

/// Version A, and `src/new.rs` that session 1 made.
fn with_a_new_file() -> ReviewCore {
    let core = over_version_a();
    core.makes(FIRST, NEW, NEW_TEXT);
    core
}

/// Each row as its file and what it is.
fn rows(core: &ReviewCore) -> Vec<(String, RowIs)> {
    let rows = core.rows().into_iter();
    rows.map(|row| (row.file.to_string(), row.what)).collect()
}

fn only_row(core: &ReviewCore) -> Row {
    let rows = core.rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows[0].clone()
}

fn definition(name: &str) -> RowIs {
    RowIs::Definition {
        word: "fn".to_string(),
        name: name.to_string(),
    }
}

fn renamed_from(path: &str) -> RowIs {
    RowIs::Renamed { from: file(path) }
}

fn lines(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(String::from).collect()
}

/// The new and the old lines of each hunk, each in one text.
fn in_one(hunks: &[Hunk]) -> Vec<(String, String)> {
    let hunks = hunks.iter();
    hunks
        .map(|hunk| (hunk.new.concat(), hunk.old.concat()))
        .collect()
}

/// Rejects every row, and checks that all went well.
fn reject_all(core: &ReviewCore) {
    let rows: Vec<_> = core.rows().iter().map(Row::as_seen).collect();
    let rejected = core.reject(&rows);
    assert_eq!(rejected.decided.done, rows);
    assert_eq!(rejected.refused, []);
}

#[test]
fn a_new_file_is_one_row_with_all_its_lines() {
    let core = with_a_new_file();

    let row = only_row(&core);

    assert_eq!((row.file, row.what), (file(NEW), RowIs::NewFile));
    assert_eq!(row.lines, (1, 3));
    assert_eq!(row.by, [seen(FIRST)].into());
    assert_eq!(row.hunks.len(), 1);
    assert_eq!(row.hunks[0].new, lines(NEW_TEXT));
    assert_eq!(row.hunks[0].old, [""; 0]);
    assert_eq!(core.marked(NEW).lines, [(1, 3)]);
}

#[test]
fn a_new_file_is_deleted_by_a_reject_saved_or_not() {
    for is_saved in [false, true] {
        let core = with_a_new_file();
        if is_saved {
            core.core.agent_saves(NEW);
            core.follow();
        }

        reject_all(&core);

        assert_eq!(core.core.disk.read(NEW), None);
        assert_eq!(rows(&core), []);
        assert_eq!(core.try_text(NEW), None);
    }
}

#[test]
fn an_accepted_new_file_is_reviewed() {
    let core = with_a_new_file();

    core.accept(&[only_row(&core).as_seen()]);

    assert_eq!(rows(&core), []);
    assert_eq!(core.text(NEW), NEW_TEXT);
    core.replaces(FIRST, NEW, "two", "three");
    assert_eq!(rows(&core), [(NEW.to_string(), definition("one"))]);
}

/// An empty file has no line to review, and is to review all the same.
#[test]
fn an_empty_new_file_is_shown_too() {
    let core = over_version_a();
    core.makes(FIRST, "notes.txt", "");

    let row = only_row(&core);

    assert_eq!(row.what, RowIs::NewFile);
    assert_eq!(row.hunks, []);
    core.accept(&[row.as_seen()]);
    assert_eq!(rows(&core), []);
}

/// With a line that the person typed in it is no new file any more: a reject would delete that line.
#[test]
fn a_persons_line_makes_it_a_file_like_any_other_until_an_undo() {
    let core = with_a_new_file();
    core.replaces(PERSON, NEW, "    two();\n", "    mine();\n");
    assert_eq!(rows(&core), [(NEW.to_string(), definition("one"))]);

    core.undo();
    assert_eq!(rows(&core), [(NEW.to_string(), RowIs::NewFile)]);
    core.redo();
    reject_all(&core);

    assert_eq!(core.text(NEW), "    mine();\n");
    assert_eq!(rows(&core), []);
}

#[test]
fn a_new_file_that_changed_since_it_was_read_is_not_deleted() {
    let core = with_a_new_file();
    let read = only_row(&core).as_seen();
    core.replaces(second(), NEW, "two", "three");

    let rejected = core.reject(std::slice::from_ref(&read));

    assert_eq!(rejected.decided.changed, [read]);
    assert_eq!(rejected.decided.done, []);
    assert!(core.text(NEW).contains("three"));
}

#[test]
fn a_new_file_that_an_agent_deletes_again_leaves_nothing() {
    let core = with_a_new_file();

    core.deletes(second(), NEW);

    assert_eq!(rows(&core), []);
}

#[test]
fn a_file_that_a_person_makes_is_no_row() {
    let core = over_version_a();

    core.makes(PERSON, NEW, NEW_TEXT);

    assert_eq!(rows(&core), []);
    core.replaces(FIRST, NEW, "two", "three");
    assert_eq!(rows(&core), [(NEW.to_string(), definition("one"))]);
}

#[test]
fn a_deleted_file_is_one_row_with_the_lines_it_had() {
    let core = over_version_a();

    core.deletes(second(), A_PATH);

    let row = only_row(&core);
    assert_eq!((row.file, row.what), (file(A_PATH), RowIs::DeletedFile));
    assert_eq!(row.lines, (1, 38));
    assert_eq!(row.by, [seen(second())].into());
    assert_eq!(in_one(&row.hunks), [(String::new(), VERSION_A.to_string())]);
}

/// With the hunk that was in it, and unsaved.
#[test]
fn a_deleted_file_is_there_again_after_a_reject() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    let (text, hunks) = (core.text(A_PATH), core.hunks(A_PATH));
    core.deletes(second(), A_PATH);
    assert_eq!(rows(&core), [(A_PATH.to_string(), RowIs::DeletedFile)]);

    reject_all(&core);

    assert_eq!(core.text(A_PATH), text);
    assert_eq!(core.hunks(A_PATH), hunks);
    assert_eq!(rows(&core), [(A_PATH.to_string(), definition("now"))]);
    assert_eq!(core.core.disk.read(A_PATH), None);
}

/// The text was typed broken, and no text is lost for that.
#[test]
fn a_deleted_file_that_did_not_parse_is_there_again_too() {
    let core = over_version_a();
    core.types(PERSON, A_PATH, 0..0, "(");
    core.deletes(FIRST, A_PATH);

    reject_all(&core);

    assert_eq!(core.text(A_PATH), format!("({VERSION_A}"));
    assert_eq!(rows(&core), []);
}

#[test]
fn an_accepted_deletion_is_gone_from_the_list() {
    let core = over_version_a();
    core.deletes(FIRST, A_PATH);

    core.accept(&[only_row(&core).as_seen()]);

    assert_eq!(rows(&core), []);
    assert_eq!(core.try_text(A_PATH), None);
}

/// An agent that writes a file by deleting it and making it again has changed it, and no more.
#[test]
fn a_file_made_where_one_was_deleted_is_that_file_changed() {
    let core = over_version_a();
    core.deletes(second(), A_PATH);
    let changed = VERSION_A.replace("Self { time }", "FixedClock { time }");

    core.makes(second(), A_PATH, &changed);

    assert_eq!(core.text(A_PATH), changed);
    let of_line_29 = (
        "        FixedClock { time }\n".to_string(),
        "        Self { time }\n".to_string(),
    );
    assert_eq!(in_one(&core.hunks(A_PATH)), [of_line_29]);
    assert_eq!(rows(&core), [(A_PATH.to_string(), definition("at"))]);
}

/// `git checkout` puts back what an agent deleted: the file is there, and so are its hunks.
#[test]
fn a_deleted_file_that_the_disk_has_again_is_no_deleted_one() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    core.core.agent_saves(A_PATH);
    let (text, hunks) = (core.text(A_PATH), core.hunks(A_PATH));
    core.deletes(second(), A_PATH);

    core.core.disk.write(A_PATH, &text);
    core.looks_at_the_disk();

    assert_eq!(rows(&core), [(A_PATH.to_string(), definition("now"))]);
    assert_eq!(core.hunks(A_PATH), hunks);
}

#[test]
fn a_renamed_file_has_a_row_and_its_hunks_go_with_it() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    let hunks = core.hunks(A_PATH);

    core.renames(second(), A_PATH, OTHER);

    assert_eq!(
        rows(&core),
        [
            (OTHER.to_string(), definition("now")),
            (OTHER.to_string(), renamed_from(A_PATH)),
        ]
    );
    assert_eq!(core.hunks(OTHER), hunks);

    reject_all(&core);

    assert_eq!(rows(&core), []);
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.try_text(OTHER), None);
}

/// Two renames are one, from the first path, and back at the first path it is none.
#[test]
fn a_file_renamed_twice_was_renamed_from_its_first_path() {
    let core = over_version_a();
    core.renames(FIRST, A_PATH, OTHER);
    core.renames(second(), OTHER, "src/third.rs");
    let row = only_row(&core);
    assert_eq!(row.what, renamed_from(A_PATH));
    assert_eq!(row.by, [seen(FIRST), seen(second())].into());

    core.renames(FIRST, "src/third.rs", A_PATH);

    assert_eq!(rows(&core), []);
}

#[test]
fn a_rename_is_not_taken_back_while_the_old_path_is_taken() {
    let core = over_version_a();
    core.renames(FIRST, A_PATH, OTHER);
    let read = only_row(&core).as_seen();
    core.makes(PERSON, A_PATH, NEW_TEXT);

    let rejected = core.reject(std::slice::from_ref(&read));

    assert_eq!(rejected.decided.done, []);
    assert_eq!(rejected.refused.len(), 1);
    assert_eq!(rejected.refused[0].row, read);
    let taken = Refusal::AlreadyThere { file: file(A_PATH) };
    assert_eq!(rejected.refused[0].refusal, taken);
    assert_eq!(only_row(&core).as_seen(), read);
    core.accept(&[read]);
    assert_eq!(rows(&core), []);
}

/// The other file is no part of the deleted one: its changes are its own, and the row of the deleted one stays.
#[test]
fn a_file_renamed_over_a_deleted_one_is_another() {
    let core = over_version_a();
    core.makes(PERSON, OTHER, NEW_TEXT);
    core.deletes(FIRST, A_PATH);
    core.renames(FIRST, OTHER, A_PATH);

    core.replaces(second(), A_PATH, "two", "three");

    assert_eq!(
        in_one(&core.hunks(A_PATH)),
        [("    three();\n".to_string(), "    two();\n".to_string())]
    );
    let mut found: Vec<RowIs> = rows(&core).into_iter().map(|(_, what)| what).collect();
    found.sort_by_key(|what| format!("{what:?}"));
    assert_eq!(
        found,
        [definition("one"), RowIs::DeletedFile, renamed_from(OTHER),]
    );
}

/// A person who renames or deletes a file has decided on it.
#[test]
fn what_a_person_does_to_a_file_is_reviewed() {
    let core = over_version_a();
    core.renames(FIRST, A_PATH, OTHER);
    core.renames(PERSON, OTHER, "src/third.rs");
    assert_eq!(rows(&core), []);

    core.replaces(FIRST, "src/third.rs", LINE_36, TWO_LINES);
    core.deletes(PERSON, "src/third.rs");

    assert_eq!(rows(&core), []);
}

/// All that agents did goes at one key on the header.
#[test]
fn rows_of_files_and_of_lines_are_rejected_together() {
    let core = with_a_new_file();
    core.makes(PERSON, OTHER, NEW_TEXT);
    core.replaces(FIRST, A_PATH, LINE_36, TWO_LINES);
    core.deletes(FIRST, OTHER);

    reject_all(&core);

    assert_eq!(rows(&core), []);
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.text(OTHER), NEW_TEXT);
    assert_eq!(core.try_text(NEW), None);
}
