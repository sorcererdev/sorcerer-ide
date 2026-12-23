//! The kernel's diff: a change worked out from two texts, every edit marked as a guess.

mod support;

use sorcerer_ide::kernel::diff::{diff, diff_within};
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::{Evidence, Kept, Place, Run};
use sorcerer_ide::kernel::text::{Text, TextError};
use support::{MONEY_TEST, NEGATIVE_TEST};

use Evidence::{Exact, Guessed};

fn stayed(old: usize, new: usize, len: usize, evidence: Evidence) -> Run {
    Run {
        old,
        new,
        len,
        place: Place::Stayed,
        evidence,
    }
}

/// The teammate's text: the suite renamed and a test of 91 bytes between the two tests.
fn the_teammates_text() -> String {
    let mut text = MONEY_TEST.to_string();
    text.insert_str(150, NEGATIVE_TEST);
    text.insert_str(59, ": cents");
    text
}

#[test]
fn the_teammates_change_as_a_diff() {
    let a = Text::new(MONEY_TEST);
    let d = Text::new(&the_teammates_text());
    assert_eq!(d.len(), 331);

    let change = diff(&a, &d);

    let applied = Kept::of_change(&a, &change).unwrap();
    assert_eq!(applied.text, d);
    assert_eq!(
        applied.kept.runs(),
        [
            stayed(0, 0, 59, Guessed),
            stayed(59, 66, 91, Guessed),
            stayed(150, 248, 83, Guessed)
        ]
    );
    assert_eq!(applied.kept.diffed(), [(0..233, 0..331)]);
    assert!(
        change
            .edits
            .iter()
            .all(|edit| matches!(edit, Edit::Guessed { .. }))
    );
}

#[test]
fn a_tool_replaces_the_second_test() {
    let a = Text::new(MONEY_TEST);
    let new = a.slice(152..227).unwrap().replace("4.2", "4.25");

    let change = diff_within(&a, 152..227, &new).unwrap();

    let applied = Kept::of_change(&a, &change).unwrap();
    assert_eq!(applied.text.len(), 235);
    assert_eq!(applied.kept.diffed(), [(152..227, 152..229)]);
    for run in applied.kept.runs() {
        let inside = run.old >= 152 && run.old + run.len <= 227;
        let outside = run.old + run.len <= 152 || run.old >= 227;
        assert!(inside || outside, "{run:?} straddles the range");
        assert_eq!(run.evidence, if inside { Guessed } else { Exact });
    }
    assert!(
        applied
            .kept
            .runs()
            .iter()
            .any(|run| run.evidence == Exact && run.old == 0)
    );
    assert!(
        applied
            .kept
            .runs()
            .iter()
            .any(|run| run.evidence == Exact && run.old + run.len == 233)
    );
}

#[test]
fn a_diff_always_applies_to_the_new_text() {
    let pairs = [
        ("same\ntext\n", "same\ntext\n"),
        ("", "something\nnew"),
        ("something\nnew", ""),
        ("one\r\ntwo\r\nthree\r\n", "one\r\n2\r\nthree\r\n"),
        ("one\ntwo\nthree", "one\ntwo\nthree\nfour"),
        ("one\ntwo\nthree", "one\ntwo\nthrees"),
        ("price: €4.20\nend\n", "price: £4.20\nend\n"),
        ("a 😀 b\nend\n", "a  b\nend\n"),
        ("a\nb\n", "b\na\n"),
        ("abc", "xbz"),
    ];
    for (old, new) in pairs {
        let (old, new) = (Text::new(old), Text::new(new));

        let change = diff(&old, &new);

        let applied = Kept::of_change(&old, &change).unwrap();
        assert_eq!(applied.text, new, "{old} to {new}");
    }
}

#[test]
fn equal_texts_have_no_edits() {
    let a = Text::new(MONEY_TEST);

    assert_eq!(diff(&a, &a), Change { edits: vec![] });
}

#[test]
fn a_diff_over_a_range_applies_to_the_new_text() {
    let old = Text::new("start €1\nmiddle 😀\nend\n");
    let range = old.start_of_line(2).unwrap()..old.len() - 4;

    let change = diff_within(&old, range, "middle 😀 and £\n").unwrap();

    let applied = Kept::of_change(&old, &change).unwrap();
    assert_eq!(applied.text.to_string(), "start €1\nmiddle 😀 and £\nend\n");
}

#[test]
fn diff_within_refuses_a_range_inside_a_character() {
    let old = Text::new("a €4");

    assert_eq!(
        diff_within(&old, 3..4, "x"),
        Err(TextError::InsideACharacter { offset: 3 })
    );
    assert_eq!(
        diff_within(&old, 2..9, "x"),
        Err(TextError::OutOfRange { offset: 9, len: 6 })
    );
}
