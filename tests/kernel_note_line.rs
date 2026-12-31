//! The mark at the beginning of a line of the notes.

use sorcerer_ide::kernel::note_line::{NoteKind, NoteMark, NoteState, belongs_to_the_line_above};

#[test]
fn each_mark_reads_back_as_written() {
    let marks = [
        (NoteKind::Task, NoteState::Open, "- [ ] "),
        (NoteKind::Task, NoteState::Given(3), "- [~3] "),
        (NoteKind::Task, NoteState::Done(12), "- [x12] "),
        (NoteKind::Task, NoteState::Failed(3), "- [!3] "),
        (NoteKind::Question, NoteState::Open, "- [?] "),
        (NoteKind::Question, NoteState::Given(3), "- [?~3] "),
        (NoteKind::Question, NoteState::Done(3), "- [?x3] "),
        (NoteKind::Question, NoteState::Failed(3), "- [?!3] "),
    ];
    for (kind, state, text) in marks {
        let mark = NoteMark { kind, state };
        assert_eq!(mark.text(), text);
        let line = format!("{text}why [so] ?");
        assert_eq!(NoteMark::read(&line), Some((mark, "why [so] ?")));
        assert_eq!(NoteMark::read(text), Some((mark, "")));
    }
}

#[test]
fn a_mark_off_by_one_byte_is_a_plain_line() {
    let notes = [
        "",
        "- ",
        "a",
        "- [",
        "- []",
        "- [] a",
        "- [ ]a",
        " - [ ] a",
        "-[ ] a",
        "- [x] a",
        "- [X3] a",
        "- [~] a",
        "- [~03] a",
        "- [~+3] a",
        "- [~-3] a",
        "- [~3 ] a",
        "- [ ?] a",
        "- [? ] a",
        "- [  ] a",
        "- [~3]\ta",
        "* [ ] a",
        "- [é] a",
        "- [see] it",
    ];
    for line in notes {
        assert_eq!(NoteMark::read(line), None, "{line:?}");
    }
}

#[test]
fn a_line_that_begins_with_two_blanks_belongs_to_the_one_above() {
    assert!(belongs_to_the_line_above("  and in the tests"));
    assert!(belongs_to_the_line_above("  "));
    assert!(!belongs_to_the_line_above(""));
    assert!(!belongs_to_the_line_above(" one blank"));
}
