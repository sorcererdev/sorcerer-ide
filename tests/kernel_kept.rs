//! The kernel's edits and kept bytes: which bytes of one text are in the next, where they landed,
//! and how sure we are of it.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::edit::{Change, Edit, EditError};
use sorcerer_ide::kernel::kept::{Applied, Coverage, Evidence, Kept, KeptError, Place, Run};
use sorcerer_ide::kernel::text::{Text, TextError};
use support::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST};

use Evidence::{Exact, Guessed, Moved};

/// A run of bytes that stayed in place.
fn stayed(old: usize, new: usize, len: usize, evidence: Evidence) -> Run {
    Run {
        old,
        new,
        len,
        place: Place::Stayed,
        evidence,
    }
}

/// A run of bytes a moved edit put in.
fn moved(old: usize, new: usize, len: usize, evidence: Evidence) -> Run {
    Run {
        old,
        new,
        len,
        place: Place::Moved,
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

/// Each range as (start, end), which reads better in an assertion than a list of ranges.
fn starts_and_ends(ranges: &[Range<usize>]) -> Vec<(usize, usize)> {
    ranges
        .iter()
        .map(|range| (range.start, range.end))
        .collect()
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
            stayed(0, 0, 59, Exact),
            stayed(59, 66, 91, Exact),
            stayed(150, 248, 83, Exact)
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
            stayed(0, 0, 70, Exact),
            moved(70, 150, 79, Moved),
            stayed(150, 70, 79, Exact),
            stayed(229, 229, 4, Exact)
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
        [stayed(0, 0, 150, Exact), stayed(150, 229, 83, Exact)]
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
            stayed(0, 0, 70, Exact),
            moved(70, 150, 10, Moved),
            moved(80, 161, 69, Moved),
            stayed(150, 70, 79, Exact),
            stayed(229, 230, 4, Exact)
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
            stayed(0, 0, 70, Exact),
            moved(70, 70, 80, Moved),
            stayed(150, 230, 83, Exact)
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
        [stayed(0, 0, 150, Exact), stayed(150, 231, 83, Exact)]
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
            stayed(0, 0, 59, Guessed),
            stayed(59, 66, 150, Guessed),
            stayed(209, 217, 24, Guessed)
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
            stayed(0, 0, 152, Exact),
            stayed(152, 152, 57, Guessed),
            stayed(209, 210, 18, Guessed),
            stayed(227, 228, 6, Exact)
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
fn a_change_back_to_another_text_is_refused() {
    let old = Text::new("one two");
    let another = Text::new("six two, and more");
    let kept = apply(&old, vec![exact(0..1, "")]).kept;

    assert_eq!(
        kept.change_back(&another),
        Err(EditError::NotTheOldText {
            from: old.version(),
            given: another.version(),
        })
    );
    assert!(kept.change_back(&old).is_ok());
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
        [stayed(0, 0, 77, Exact), stayed(77, 157, 83, Exact)]
    );
    assert_eq!(c.brought_back.len(), 1);
    let brought_back = &c.brought_back[0];
    assert_eq!(brought_back.coverage(), Coverage::Partial);
    assert_eq!(brought_back.from_version(), a.version());
    assert_eq!(brought_back.to_version(), c.text.version());
    assert_eq!(brought_back.runs(), [moved(70, 77, 80, Moved)]);
}

#[test]
fn bytes_brought_back_and_then_removed_are_left_out() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]).text;

    let c = apply(&b, vec![moved_from_a(70, 70..150), exact(100..110, "")]);

    assert_eq!(
        c.brought_back[0].runs(),
        [moved(70, 70, 30, Moved), moved(110, 100, 40, Moved)]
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
    assert_eq!(applied.kept.runs(), [stayed(0, 0, 233, Exact)]);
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

#[test]
fn a_moved_run_stays_moved_when_joined_with_a_guess() {
    let a = Text::new(MONEY_TEST);
    let moved_down = apply(
        &a,
        vec![
            exact(65..150, ""),
            exact(144..144, "\n"),
            moved_from_a(145, 70..149),
        ],
    );
    let whole = 0..moved_down.text.len();
    let diffed_without_change = apply(
        &moved_down.text,
        vec![Edit::Guessed {
            range: 0..0,
            text: String::new(),
            diffed: whole,
        }],
    );

    let joined = moved_down.kept.then(&diffed_without_change.kept).unwrap();

    assert_eq!(moved_down.kept.move_position(67), 65);
    assert_eq!(joined.move_position(67), 65);
    assert!(joined.runs().contains(&moved(70, 145, 79, Guessed)));
}

fn guessed_with_diffed(diffed: Range<usize>) -> Change {
    Change {
        edits: vec![Edit::Guessed {
            range: 0..0,
            text: String::new(),
            diffed,
        }],
    }
}

#[test]
fn a_diffed_range_inside_a_character_is_refused() {
    let text = Text::new("it(\"formats €4.20\", () => {});");

    let result = Kept::of_change(&text, &guessed_with_diffed(13..20));

    assert_eq!(
        result.err(),
        Some(EditError::Text(TextError::InsideACharacter { offset: 13 }))
    );
}

#[test]
fn a_diffed_range_past_the_end_is_refused() {
    let a = Text::new(MONEY_TEST);

    let result = Kept::of_change(&a, &guessed_with_diffed(0..10_000));

    assert_eq!(
        result.err(),
        Some(EditError::Text(TextError::OutOfRange {
            offset: 10_000,
            len: 233
        }))
    );
}

#[test]
fn a_position_far_past_the_end_goes_to_the_end_of_the_new_text() {
    let a = Text::new(MONEY_TEST);
    let inserted = apply(&a, vec![exact(150..150, NEW_TEST)]).kept;

    assert_eq!(inserted.move_position(1_000), 314);
    assert_eq!(inserted.move_position(usize::MAX), 314);
}

#[test]
fn a_moved_edit_from_the_old_text_must_carry_those_bytes() {
    let old = Text::new("(a x)(a y)");
    let not_those_bytes = Edit::Moved {
        at: 5,
        text: "(a y)".to_string(),
        from: old.version(),
        bytes: 0..5,
    };

    let result = Kept::of_change(
        &old,
        &Change {
            edits: vec![exact(0..5, ""), not_those_bytes],
        },
    );

    assert_eq!(
        result.err(),
        Some(EditError::MovedTextIsNotThoseBytes { at: 5 })
    );
}

#[test]
fn a_guessed_edit_outside_its_diffed_range_is_refused() {
    let old = Text::new("(a x)(a x)");
    let outside = Edit::Guessed {
        range: 0..5,
        text: String::new(),
        diffed: 10..10,
    };

    let result = Kept::of_change(
        &old,
        &Change {
            edits: vec![outside],
        },
    );

    assert_eq!(
        result.err(),
        Some(EditError::GuessedEditOutsideItsDiffedRange { at: 0 })
    );
}

/// The diffed range is in the change's old text; a guessed edit's range is in the text the edits
/// before it left. After 5 bytes are typed at the start, the diffed range 10 to 15 is at 15 to 20.
#[test]
fn a_guessed_edit_is_held_to_its_diffed_range_where_earlier_edits_left_it() {
    let old = Text::new("0123456789abcdefghij");
    let guessed_at = |range: Range<usize>| Change {
        edits: vec![
            exact(0..0, "typed"),
            Edit::Guessed {
                range,
                text: "!".to_string(),
                diffed: 10..15,
            },
        ],
    };

    let inside = Kept::of_change(&old, &guessed_at(15..20));
    let outside = Kept::of_change(&old, &guessed_at(10..12));

    assert_eq!(inside.unwrap().text.to_string(), "typed0123456789!fghij");
    assert_eq!(
        outside.err(),
        Some(EditError::GuessedEditOutsideItsDiffedRange { at: 10 })
    );
}

#[test]
fn of_two_moved_edits_bringing_the_same_earlier_bytes_the_earlier_brings_them() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]).text;

    let c = apply(
        &b,
        vec![moved_from_a(70, 70..150), moved_from_a(150, 70..150)],
    );

    assert_eq!(c.brought_back.len(), 2);
    assert_eq!(c.brought_back[0].runs(), [moved(70, 70, 80, Moved)]);
    assert_eq!(c.brought_back[1].runs(), []);
}

#[test]
fn bytes_brought_from_another_version_are_recorded_and_moved_on() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]).text;
    let c = apply(&b, vec![moved_from_a(70, 70..150)]);
    let typed = apply(&c.text, vec![exact(0..0, "// x\n")]);

    let joined = c.kept.then(&typed.kept).unwrap();

    assert_eq!(starts_and_ends(c.kept.brought()), [(70, 150)]);
    assert!(c.brought_back[0].brought().is_empty());
    assert_eq!(starts_and_ends(joined.brought()), [(75, 155)]);
    assert!(typed.kept.brought().is_empty());
}

/// Edits that go from the start of the text to its end are applied in one sweep, and edits in
/// any other order one at a time; the two give the same kept bytes.
#[test]
fn edits_in_either_order_give_the_same_kept_bytes() {
    let a = Text::new(MONEY_TEST);
    let from_the_start = vec![exact(59..59, ": cents"), exact(157..157, NEGATIVE_TEST)];
    let from_the_end = vec![exact(150..150, NEGATIVE_TEST), exact(59..59, ": cents")];

    let forwards = apply(&a, from_the_start);
    let backwards = apply(&a, from_the_end);

    assert_eq!(forwards.text, backwards.text);
    assert_eq!(forwards.kept, backwards.kept);
}

/// The range followed through the change, as (start, end, touched).
fn followed(kept: &Kept, old: Range<usize>) -> (usize, usize, bool) {
    let followed = kept.follow_range(old);
    (followed.range.start, followed.range.end, followed.touched)
}

#[test]
fn a_range_follows_an_insert() {
    let a = Text::new(MONEY_TEST);
    let inserted = apply(&a, vec![exact(150..150, NEW_TEST)]).kept;

    assert_eq!(followed(&inserted, 152..227), (233, 308, false));
    assert_eq!(followed(&inserted, 150..150), (231, 231, false));
    assert_eq!(followed(&inserted, 100..150), (100, 150, false));
    assert_eq!(followed(&inserted, 150..233), (231, 314, false));
    assert_eq!(followed(&inserted, 100..200), (100, 281, true));
}

#[test]
fn a_range_follows_a_delete() {
    let a = Text::new(MONEY_TEST);
    let deleted = apply(&a, vec![exact(70..150, "")]).kept;

    assert_eq!(followed(&deleted, 100..120), (70, 70, true));
    assert_eq!(followed(&deleted, 60..160), (60, 80, true));
    assert_eq!(followed(&deleted, 100..100), (70, 70, false));
}

#[test]
fn a_range_cut_and_pasted_elsewhere_is_removed_and_touched() {
    let a = Text::new(MONEY_TEST);
    let cut_and_pasted = apply(&a, vec![exact(70..150, ""), moved_from_a(153, 70..150)]).kept;

    let (start, end, touched) = followed(&cut_and_pasted, 70..150);

    assert_eq!(start, end);
    assert!(touched);
}
