//! The kernel's edits and kept bytes: which bytes of one text are in the next, where they landed,
//! and how sure we are of it.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::edit::{Change, Edit, EditError};
use sorcerer_ide::kernel::kept::{Applied, Coverage, Evidence, Kept, KeptError, Run};
use sorcerer_ide::kernel::text::{Text, TextError};
use support::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST};

use Evidence::{Exact, Guessed, Moved};

fn run(old: usize, new: usize, len: usize, evidence: Evidence) -> Run {
    Run {
        old,
        new,
        len,
        evidence,
    }
}

fn exact(range: Range<usize>, text: &str) -> Edit {
    Edit::Exact {
        range,
        text: text.to_string(),
    }
}

/// A moved edit that brings back `bytes` of the example file.
fn moved_from_a(at: usize, bytes: Range<usize>) -> Edit {
    let a = Text::new(MONEY_TEST);
    Edit::Moved {
        at,
        text: a.slice(bytes.clone()).unwrap(),
        from: a.version(),
        bytes,
    }
}

fn apply(text: &Text, edits: Vec<Edit>) -> Applied {
    Kept::of_change(text, &Change { edits }).unwrap()
}

fn the_move_down() -> Vec<Edit> {
    vec![
        exact(70..150, ""),
        exact(149..149, "\n"),
        moved_from_a(150, 70..149),
    ]
}

#[test]
fn the_teammates_change() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(
        &a,
        vec![exact(59..59, ": cents"), exact(157..157, NEGATIVE_TEST)],
    );

    assert_eq!(applied.text.len(), 331);
    assert_eq!(
        applied.kept.runs(),
        [
            run(0, 0, 59, Exact),
            run(59, 66, 91, Exact),
            run(150, 248, 83, Exact)
        ]
    );
    assert_eq!(applied.kept.coverage(), Coverage::Whole);
    assert_eq!(applied.kept.from_version(), a.version());
    assert_eq!(applied.kept.to_version(), applied.text.version());
    assert!(applied.brought_back.is_empty());
}

#[test]
fn moving_a_test_down() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(&a, the_move_down());

    assert_eq!(applied.text.len(), 233);
    assert_eq!(
        applied.kept.runs(),
        [
            run(0, 0, 70, Exact),
            run(70, 150, 79, Moved),
            run(150, 70, 79, Exact),
            run(229, 229, 4, Exact)
        ]
    );
    assert!(applied.brought_back.is_empty());
}

#[test]
fn pasting_before_cutting_is_the_same_move() {
    let a = Text::new(MONEY_TEST);
    let cut_then_paste = apply(&a, the_move_down());

    let paste_then_cut = apply(
        &a,
        vec![
            moved_from_a(229, 70..149),
            exact(70..150, ""),
            exact(149..149, "\n"),
        ],
    );

    assert_eq!(paste_then_cut.text, cut_then_paste.text);
    assert_eq!(paste_then_cut.kept.runs(), cut_then_paste.kept.runs());
}

#[test]
fn a_copy_is_new_text() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(&a, vec![moved_from_a(150, 70..149)]);

    assert_eq!(applied.text.len(), 312);
    assert_eq!(
        applied.kept.runs(),
        [run(0, 0, 150, Exact), run(150, 229, 83, Exact)]
    );
}

#[test]
fn cut_paste_then_type_inside_the_pasted_text() {
    let a = Text::new(MONEY_TEST);
    let typed_inside = [the_move_down(), vec![exact(160..160, "x")]].concat();

    let applied = apply(&a, typed_inside);

    assert_eq!(applied.text.len(), 234);
    assert_eq!(
        applied.kept.runs(),
        [
            run(0, 0, 70, Exact),
            run(70, 150, 10, Moved),
            run(80, 161, 69, Moved),
            run(150, 70, 79, Exact),
            run(229, 230, 4, Exact)
        ]
    );
}

#[test]
fn pasting_twice_moves_the_bytes_once() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(
        &a,
        vec![
            exact(70..150, ""),
            moved_from_a(70, 70..150),
            moved_from_a(150, 70..150),
        ],
    );

    assert_eq!(
        applied.kept.runs(),
        [
            run(0, 0, 70, Exact),
            run(70, 70, 80, Moved),
            run(150, 230, 83, Exact)
        ]
    );
}

#[test]
fn typing_a_test_joins_to_one_insert() {
    let a = Text::new(MONEY_TEST);
    let first = apply(&a, vec![exact(150..150, &NEW_TEST[..1])]);

    let (_, joined) = NEW_TEST.char_indices().skip(1).fold(
        (first.text, first.kept),
        |(text, kept), (offset, key)| {
            let at = 150 + offset;
            let typed = apply(&text, vec![exact(at..at, &key.to_string())]);
            (typed.text, kept.then(&typed.kept).unwrap())
        },
    );

    let one_insert = apply(&a, vec![exact(150..150, NEW_TEST)]);
    assert_eq!(joined, one_insert.kept);
    assert_eq!(
        joined.runs(),
        [run(0, 0, 150, Exact), run(150, 231, 83, Exact)]
    );
}

#[test]
fn joining_takes_the_weaker_evidence() {
    let a = Text::new(MONEY_TEST);
    let typed = apply(&a, vec![exact(209..209, "5")]);
    let pulled = apply(
        &typed.text,
        vec![Edit::Guessed {
            range: 59..59,
            text: ": cents".to_string(),
            diffed: 0..234,
        }],
    );

    let joined = typed.kept.then(&pulled.kept).unwrap();

    assert_eq!(
        joined.runs(),
        [
            run(0, 0, 59, Guessed),
            run(59, 66, 150, Guessed),
            run(209, 217, 24, Guessed)
        ]
    );
    assert_eq!(joined.diffed(), [(0..233, 0..241)]);
    assert_eq!(
        typed.kept.then(&typed.kept),
        Err(KeptError::NotTheNextVersion {
            ends_at: typed.text.version(),
            starts_at: a.version()
        })
    );
}

#[test]
fn a_guessed_edit_marks_only_its_diffed_range() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(
        &a,
        vec![Edit::Guessed {
            range: 209..209,
            text: "5".to_string(),
            diffed: 152..227,
        }],
    );

    assert_eq!(
        applied.kept.runs(),
        [
            run(0, 0, 152, Exact),
            run(152, 152, 57, Guessed),
            run(209, 210, 18, Guessed),
            run(227, 228, 6, Exact)
        ]
    );
    assert_eq!(applied.kept.diffed(), [(152..227, 152..228)]);
}

#[test]
fn positions_move_through() {
    let a = Text::new(MONEY_TEST);
    let inserted = apply(&a, vec![exact(150..150, NEW_TEST)]).kept;
    let deleted = apply(&a, vec![exact(70..150, "")]).kept;

    assert_eq!(inserted.move_position(209), 290);
    assert_eq!(inserted.move_range(152..227), Some(233..308));
    assert_eq!(inserted.move_position(150), 231);
    assert_eq!(inserted.move_position(233), 314);
    assert_eq!(deleted.move_position(100), 70);
    assert_eq!(deleted.move_range(72..147), None);
}

#[test]
fn reversing_typing_deletes_it() {
    let a = Text::new(MONEY_TEST);
    let typing = Change {
        edits: vec![exact(209..209, "5")],
    };

    assert_eq!(
        typing.reverse(&a).unwrap(),
        Change {
            edits: vec![exact(209..210, "")]
        }
    );
}

#[test]
fn reversing_a_delete_brings_the_bytes_back() {
    let a = Text::new(MONEY_TEST);
    let delete = Change {
        edits: vec![exact(70..150, "")],
    };
    let b = Kept::of_change(&a, &delete).unwrap().text;

    let undo = delete.reverse(&a).unwrap();
    let undone = Kept::of_change(&b, &undo).unwrap().text;

    assert_eq!(
        undo,
        Change {
            edits: vec![moved_from_a(70, 70..150)]
        }
    );
    assert_eq!(b.len(), 153);
    assert_eq!(undone, a);
    assert_eq!(undone.version(), a.version());
}

#[test]
fn reversing_a_move_gives_the_old_text_back() {
    let a = Text::new(MONEY_TEST);
    let move_down = Change {
        edits: the_move_down(),
    };
    let moved = Kept::of_change(&a, &move_down).unwrap().text;

    let undo = move_down.reverse(&a).unwrap();

    assert_eq!(Kept::of_change(&moved, &undo).unwrap().text, a);
}

#[test]
fn an_undo_after_another_edit_names_the_old_version() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]).text;
    let b2 = apply(&b, vec![exact(59..59, ": cents")]).text;

    let c = apply(&b2, vec![moved_from_a(77, 70..150)]);

    assert_eq!(c.text.len(), 240);
    assert_eq!(
        c.kept.runs(),
        [run(0, 0, 77, Exact), run(77, 157, 83, Exact)]
    );
    assert_eq!(c.brought_back.len(), 1);
    let brought_back = &c.brought_back[0];
    assert_eq!(brought_back.coverage(), Coverage::Partial);
    assert_eq!(brought_back.from_version(), a.version());
    assert_eq!(brought_back.to_version(), c.text.version());
    assert_eq!(brought_back.runs(), [run(70, 77, 80, Moved)]);
}

#[test]
fn bytes_brought_back_and_then_removed_are_left_out() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]).text;

    let c = apply(&b, vec![moved_from_a(70, 70..150), exact(100..110, "")]);

    assert_eq!(
        c.brought_back[0].runs(),
        [run(70, 70, 30, Moved), run(110, 100, 40, Moved)]
    );
}

#[test]
fn a_moved_edit_must_carry_its_own_text() {
    let a = Text::new(MONEY_TEST);
    let too_short = Edit::Moved {
        at: 150,
        text: "  it(".to_string(),
        from: a.version(),
        bytes: 70..149,
    };

    let result = Kept::of_change(
        &a,
        &Change {
            edits: vec![too_short],
        },
    );

    assert_eq!(
        result.err(),
        Some(EditError::MovedTextHasAnotherLength { text: 5, bytes: 79 })
    );
}

#[test]
fn a_moved_edit_from_the_old_text_must_name_bytes_inside_it() {
    let a = Text::new(MONEY_TEST);
    let past_the_end = Edit::Moved {
        at: 0,
        text: "abc".to_string(),
        from: a.version(),
        bytes: 232..235,
    };

    let result = Kept::of_change(
        &a,
        &Change {
            edits: vec![past_the_end],
        },
    );

    assert_eq!(
        result.err(),
        Some(EditError::Text(TextError::OutOfRange {
            offset: 235,
            len: 233
        }))
    );
}

#[test]
fn an_edit_inside_a_character_is_refused() {
    let text = Text::new("it(\"formats €4.20\", () => {});");

    let result = Kept::of_change(
        &text,
        &Change {
            edits: vec![exact(13..13, "x")],
        },
    );

    assert_eq!(
        result.err(),
        Some(EditError::Text(TextError::InsideACharacter { offset: 13 }))
    );
}

#[test]
fn an_insert_at_the_end_of_the_file() {
    let a = Text::new(MONEY_TEST);

    let applied = apply(&a, vec![exact(233..233, "// end\n")]);

    assert_eq!(applied.text.len(), 240);
    assert_eq!(applied.kept.runs(), [run(0, 0, 233, Exact)]);
    assert_eq!(applied.kept.move_position(233), 240);
}

#[test]
fn a_change_to_an_empty_file() {
    let empty = Text::new("");

    let applied = apply(&empty, vec![exact(0..0, "describe();\n")]);
    let emptied = apply(&applied.text, vec![exact(0..12, "")]);

    assert_eq!(applied.text.to_string(), "describe();\n");
    assert!(applied.kept.runs().is_empty());
    assert_eq!(applied.kept.move_position(0), 12);
    assert!(emptied.kept.runs().is_empty());
    assert_eq!(emptied.text, empty);
}
