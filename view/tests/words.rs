//! Words, characters and objects: where the word and character targets go, and what each object
//! covers. Every value was read from `nvim --clean` (version 0.12), except where a test says it
//! differs. Unless a test says otherwise the view shows version A of `fixed_clock.rs`: line 36 is
//! bytes 1020 to 1038 (`self` at 1028, `.` at 1032, `time` at 1033 to 1037), line 37 starts at
//! 1038, with its `}` at 1042, and line 38 at 1044.

mod support;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::actions::action::{Action, Object, Target};
use sorcerer_ide_view::selections::objects::range_of;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::selection::Selection;
use sorcerer_ide_view::selections::targets::{Ground, position_of};
use sorcerer_ide_view::selections::text::{DocumentText, LineStarts};
use sorcerer_ide_view::view::View;
use support::{
    anchor_and_head, block, head, lost_block, press, put_the_head_at, run,
    view_of_blocks_with_mapping, view_with_mapping, whole_file,
};

const ON_A_CHARACTER: &str = r#"rests = "on_a_character""#;
const WHOLE_LINES: &str = "selection = \"whole_lines\"\nrests = \"on_a_character\"";
/// A row of a table of objects: the text, the object, the byte the head is at, how many times, and
/// the bytes the object covers, up to the second, or `None`.
type Row = (
    &'static str,
    &'static str,
    usize,
    usize,
    Option<(usize, usize)>,
);

#[test]
fn next_word_start_goes_word_by_word_and_over_the_line_end() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1020);

    for byte in [1028, 1032, 1033, 1042] {
        run(&mut view, "move next_word_start");
        assert_eq!(head(&view), byte);
    }
}

#[test]
fn next_word_start_three_times_from_the_start_of_the_document() {
    let view = view_of_a(ON_A_CHARACTER);

    assert_eq!(moved_from(&view, &Target::NextWordStart, 0, 3), Some(14));
}

#[test]
fn next_word_end_goes_to_the_last_character_of_a_word() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1028);

    run(&mut view, "move next_word_end");

    assert_eq!(head(&view), 1031);
}

#[test]
fn next_word_end_from_the_end_of_a_word_goes_to_the_end_of_the_next() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "foo bar\nbaz\n")]);
    for (action, byte) in [
        ("move next_word_end", 2),
        ("move next_word_end", 6),
        ("move next_word_end", 10),
        ("move next_word_end", 10),
    ] {
        run(&mut view, action);
        assert_eq!(head(&view), byte);
    }
}

#[test]
fn previous_word_start_goes_back_word_by_word() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1036);

    for byte in [1033, 1032, 1028] {
        run(&mut view, "move previous_word_start");
        assert_eq!(head(&view), byte);
    }
}

#[test]
fn next_word_start_stops_on_an_empty_line() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 54);

    run(&mut view, "move next_word_start");
    assert_eq!(head(&view), 56);
    run(&mut view, "move next_word_start");
    assert_eq!(head(&view), 57);
    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 56);
}

#[test]
fn a_line_of_blanks_is_no_word_and_is_passed_over() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "a\n  \nb\n")]);

    run(&mut view, "move next_word_start");
    assert_eq!(head(&view), 5);
    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 0);
    run(&mut view, "move next_word_end");
    assert_eq!(head(&view), 5);
}

#[test]
fn words_end_where_the_class_of_character_changes() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "foo.bar baz_1\n")]);
    for (action, byte) in [
        ("move next_word_start", 3),
        ("move next_word_start", 4),
        ("move next_word_start", 8),
        ("move next_word_end", 12),
    ] {
        run(&mut view, action);
        assert_eq!(head(&view), byte, "{action}");
    }
}

/// As in `nvim --clean`: an empty line is passed by `e` and `b` does stop on it, and `e` at the
/// end of a document that ends in an empty line goes to that line.
#[test]
fn the_end_of_the_word_motions_goes_over_empty_lines_but_back_stops_on_them() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "ab\n\ncd\n")]);
    run(&mut view, "move next_word_end");
    run(&mut view, "move next_word_end");
    assert_eq!(head(&view), 5);
    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 4);
    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 3);

    let mut ends_empty = view_of_blocks(ON_A_CHARACTER, vec![block(1, "ab\n\n")]);
    run(&mut ends_empty, "move next_word_end");
    assert_eq!(head(&ends_empty), 1);
    run(&mut ends_empty, "move next_word_end");
    assert_eq!(head(&ends_empty), 3);
    run(&mut ends_empty, "move next_word_end");
    assert_eq!(head(&ends_empty), 3);
}

#[test]
fn the_word_motions_cross_from_one_block_to_the_next() {
    let blocks = vec![block(1, "ab\n"), lost_block(2), block(3, "cd ef\n")];
    let mut view = view_of_blocks(ON_A_CHARACTER, blocks);

    run(&mut view, "move next_word_start");
    assert_eq!(head_position(&view), Position { block: 3, byte: 0 });
    run(&mut view, "move previous_word_start");
    assert_eq!(head_position(&view), Position { block: 1, byte: 0 });
    run(&mut view, "move next_word_end");
    assert_eq!(head_position(&view), Position { block: 1, byte: 1 });
    run(&mut view, "move next_word_end");
    assert_eq!(head_position(&view), Position { block: 3, byte: 1 });
}

#[test]
fn at_the_end_of_the_document_the_word_motions_go_to_the_last_character() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1038);
    for (action, byte) in [
        ("move next_word_start", 1042),
        ("move next_word_start", 1044),
        ("move next_word_start", 1044),
        ("move next_word_end", 1044),
    ] {
        run(&mut view, action);
        assert_eq!(head(&view), byte, "{action}");
    }

    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "ab cd\n")]);
    assert_eq!(moved_from(&view, &Target::NextWordStart, 0, 9), Some(5));
    assert_eq!(moved_from(&view, &Target::NextWordEnd, 0, 9), Some(5));
    assert_eq!(moved_from(&view, &Target::NextWordStart, 3, 1), Some(5));
    assert_eq!(moved_from(&view, &Target::NextWordEnd, 3, 1), Some(4));
    assert_eq!(moved_from(&view, &Target::NextWordStart, 4, 1), None);
    assert_eq!(moved_from(&view, &Target::NextWordEnd, 4, 1), None);
}

/// The line end after the last character is no place to go to, but an empty last line is.
#[test]
fn the_word_motions_reach_an_empty_last_line() {
    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "one\n\n\n")]);
    for target in [Target::NextWordStart, Target::NextWordEnd] {
        assert_eq!(moved_from(&view, &target, 4, 1), Some(5), "{target:?}");
        assert_eq!(moved_from(&view, &target, 4, 9), Some(5), "{target:?}");
        assert_eq!(moved_from(&view, &target, 5, 1), None, "{target:?}");
    }
}

/// The mapping says where the head may rest, not the word motions: `w` at the end of `ab cd` goes
/// to the line's end where the head may rest anywhere (as in the reference editor's visual mode,
/// where it goes to column 6 of 5), and to the last character where it must rest on one.
#[test]
fn where_a_word_motion_at_the_end_of_the_document_rests_is_for_the_mapping_to_say() {
    for (rests, after_a_move, after_another) in [("on_a_character", 4, 4), ("anywhere", 5, 5)] {
        let mut view = view_of_blocks(&format!("rests = \"{rests}\""), vec![block(1, "ab cd\n")]);
        run(&mut view, "move next_word_start");
        assert_eq!(head(&view), 3, "{rests}");
        run(&mut view, "move next_word_start");
        assert_eq!(head(&view), after_a_move, "{rests}");
        run(&mut view, "move next_word_start");
        assert_eq!(head(&view), after_another, "{rests}");
    }
}

#[test]
fn a_word_motion_or_the_end_of_the_document_goes_there_from_the_last_character() {
    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "ab cd\n")]);
    for (target, from_the_start) in [
        (Target::NextWordStartOrDocumentEnd, 3),
        (Target::NextWordEndOrDocumentEnd, 1),
    ] {
        assert_eq!(moved_from(&view, &target, 0, 1), Some(from_the_start));
        assert_eq!(moved_from(&view, &target, 4, 1), Some(5), "{target:?}");
        assert_eq!(moved_from(&view, &target, 5, 1), None, "{target:?}");
    }
}

/// The head's own character or line is the first of the count, so with 1 it stays.
#[test]
fn the_last_of_a_count_is_one_less_away() {
    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "abcd\nef\nghij\n")]);
    for (target, times, reached) in [
        (Target::LastCharacterOfTheCount, 1, None),
        (Target::LastCharacterOfTheCount, 3, Some(3)),
        (Target::LastCharacterOfTheCount, 9, Some(4)),
        (Target::LastLineOfTheCount, 1, None),
        (Target::LastLineOfTheCount, 2, Some(6)),
        (Target::LastLineOfTheCount, 9, Some(9)),
    ] {
        assert_eq!(moved_from(&view, &target, 1, times), reached, "{target:?}");
    }
}

#[test]
fn extending_by_a_word_to_the_end_of_the_document_covers_the_last_character() {
    for rests in ["on_a_character", "anywhere"] {
        let settings = format!("selection = \"between\"\nrests = \"{rests}\"");
        let mut view = view_of_blocks(&settings, vec![block(1, "ab cd\n")]);
        run(&mut view, "move next_word_start");

        run(&mut view, "extend next_word_start");

        assert_eq!(covered(&view), (3, 5), "{rests}");
    }
}

#[test]
fn at_the_start_of_the_document_previous_word_start_goes_nowhere() {
    let mut view = view_of_a(ON_A_CHARACTER);

    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 0);
    assert!(!view.status().contains("cannot"));
    assert_eq!(moved_from(&view, &Target::PreviousWordStart, 0, 5), None);
}

#[test]
fn a_word_of_letters_that_are_not_ascii() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "naïve über\n")]);

    run(&mut view, "move next_word_start");
    assert_eq!(head(&view), 7);
    run(&mut view, "move previous_word_start");
    assert_eq!(head(&view), 0);
    run(&mut view, "move next_word_end");
    assert_eq!(head(&view), 5);
}

#[test]
fn to_character_and_before_character_stay_on_the_line() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1020);

    run(&mut view, "move to_character t");
    assert_eq!(head(&view), 1033);
    put_the_head_at(&mut view, 1020);
    run(&mut view, "move before_character t");
    assert_eq!(head(&view), 1032);

    // `}` is on the next line.
    put_the_head_at(&mut view, 1020);
    run(&mut view, "move to_character }");
    assert_eq!(head(&view), 1020);
    assert!(!view.status().contains("cannot"), "{}", view.status());
    run(&mut view, "move before_character }");
    assert_eq!(head(&view), 1020);
    assert!(!view.status().contains("cannot"), "{}", view.status());
}

/// As in `nvim --clean`, in `abcc`: `t c` from `a` goes to `b`, from `b` stays, and `2 t c` from
/// `b` goes to the first `c`; `f c` from the first `c` goes to the second; and a count that is
/// more than there are goes nowhere.
#[test]
fn a_character_is_looked_for_after_the_head_that_many_times() {
    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "abcc\nxcx\n")]);
    let found = |target, byte, times| moved_from(&view, &target, byte, times);

    assert_eq!(found(Target::ToCharacter(Some('c')), 0, 1), Some(2));
    assert_eq!(found(Target::ToCharacter(Some('c')), 0, 2), Some(3));
    assert_eq!(found(Target::ToCharacter(Some('c')), 0, 3), None);
    assert_eq!(found(Target::ToCharacter(Some('c')), 2, 1), Some(3));
    assert_eq!(found(Target::ToCharacter(Some('a')), 0, 1), None);
    assert_eq!(found(Target::BeforeCharacter(Some('c')), 0, 1), Some(1));
    assert_eq!(found(Target::BeforeCharacter(Some('c')), 0, 2), Some(2));
    assert_eq!(found(Target::BeforeCharacter(Some('c')), 1, 1), Some(1));
    assert_eq!(found(Target::BeforeCharacter(Some('c')), 2, 1), Some(2));
    assert_eq!(found(Target::BeforeCharacter(Some('c')), 1, 2), Some(2));
    assert_eq!(found(Target::ToCharacter(Some('x')), 0, 1), None);
    assert_eq!(found(Target::ToCharacter(None), 0, 1), None);
}

#[test]
fn a_character_that_is_not_ascii_is_found() {
    let view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "aïb\n")]);

    assert_eq!(
        moved_from(&view, &Target::ToCharacter(Some('b')), 0, 1),
        Some(3)
    );
    assert_eq!(
        moved_from(&view, &Target::BeforeCharacter(Some('b')), 0, 1),
        Some(1)
    );
}

#[test]
fn the_built_in_keys_move_by_words_and_to_a_character() {
    let mut view = view_with_mapping("name = \"test\"\nparent = \"vim\"\n", 20);
    press(&mut view, "G k k");
    assert_eq!(head(&view), 1020);

    for (keys, byte) in [
        ("w", 1028),
        ("w", 1032),
        ("b", 1028),
        ("e", 1031),
        ("0", 1020),
        ("f t", 1033),
        ("0", 1020),
        ("t t", 1032),
        ("0", 1020),
        ("f z", 1020),
        ("f space", 1021),
    ] {
        press(&mut view, keys);
        assert_eq!(head(&view), byte, "{keys}");
    }
}

#[test]
fn extend_by_a_word_keeps_the_anchor() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1028);

    run(&mut view, "extend next_word_start");
    run(&mut view, "extend to_character t");

    assert_eq!(anchor_and_head(&view), (1028, 1033));
}

#[test]
fn inside_word_covers_the_run_of_the_character_at_the_head() {
    let mut view = view_of_a(ON_A_CHARACTER);
    put_the_head_at(&mut view, 1034);
    run(&mut view, "select inside_word");
    assert_eq!(covered(&view), (1033, 1037));

    put_the_head_at(&mut view, 1032);
    run(&mut view, "select inside_word");
    assert_eq!(covered(&view), (1032, 1033));
}

#[test]
fn around_word_takes_the_blanks_after_the_word_or_else_before_it() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "one two  three\n")]);
    for _ in 0..4 {
        run(&mut view, "move right");
    }
    run(&mut view, "select around_word");
    assert_eq!(covered(&view), (4, 9));

    // The head is now at the end, byte 9, the `t` of `three`.
    run(&mut view, "collapse head");
    run(&mut view, "select around_word");
    assert_eq!(covered(&view), (7, 14));
}

#[test]
fn a_pair_is_selected_inside_and_around() {
    let text = "f(a, [b], {c}, \"d e\")\n";

    for (head_at, object, covers) in [
        (6, "inside [", (6, 7)),
        (6, "around [", (5, 8)),
        (2, "inside (", (2, 20)),
        (2, "around (", (1, 21)),
        (16, "inside \"", (16, 19)),
        (16, "around \"", (14, 20)),
        (11, "inside {", (11, 12)),
    ] {
        let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, text)]);
        for _ in 0..head_at {
            run(&mut view, "move right");
        }
        run(&mut view, &format!("select {object}"));
        assert_eq!(covered(&view), covers, "{object} at {head_at}");
    }
}

#[test]
fn a_pair_with_the_head_outside_every_one_cannot_be_selected() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "(a) b\n")]);
    for _ in 0..4 {
        run(&mut view, "move right");
    }
    let before = view.selections().to_vec();

    run(&mut view, "select inside (");

    assert_eq!(view.status(), "select inside ( cannot run now");
    assert_eq!(view.selections(), before);
}

#[test]
fn a_pair_after_the_head_is_the_next_one_as_in_neovim_0_12() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "x\nf(a)\n")]);

    run(&mut view, "select inside (");

    assert_eq!(covered(&view), (4, 5));
}

#[test]
fn select_line_covers_whole_lines_whatever_the_head() {
    let mut view = view_of_a(WHOLE_LINES);
    put_the_head_at(&mut view, 1030);

    run(&mut view, "select line");

    let line = view.covered()[0];
    assert_eq!((line.start.byte, line.end.byte), (1020, 1038));
    assert!(line.whole_lines);
}

#[test]
fn an_object_covers_exactly_its_range_under_each_setting() {
    for (settings, whole_lines) in [
        (ON_A_CHARACTER, false),
        (
            "selection = \"with_its_ends\"\nrests = \"on_a_character\"",
            false,
        ),
        (WHOLE_LINES, true),
    ] {
        let mut view = view_of_a(settings);
        put_the_head_at(&mut view, 1034);
        run(&mut view, "select inside_word");
        let covered = view.covered()[0];
        let range = (covered.start.byte, covered.end.byte);
        let expected = if whole_lines {
            (1020, 1038)
        } else {
            (1033, 1037)
        };
        assert_eq!(range, expected, "{settings}");
        assert_eq!(covered.whole_lines, whole_lines);
    }
}

#[test]
fn an_object_over_several_lines_covers_its_range_under_each_setting() {
    // The inside of `(` here is 3 to 12: the two lines `  a,` and `  b`, each with its line end.
    // A selection that covers its ends has the line end of `  b` as its last character, and a
    // line end is not covered by `covered`, so it ends at 11.
    for (settings, expected) in [
        (ON_A_CHARACTER, (3, 12, false)),
        (
            "selection = \"with_its_ends\"\nrests = \"on_a_character\"",
            (3, 11, false),
        ),
        (WHOLE_LINES, (3, 12, true)),
    ] {
        let mut view = view_of_blocks(settings, vec![block(1, "f(\n  a,\n  b\n)\n")]);
        run(&mut view, "move right");

        run(&mut view, "select inside (");

        let covered = view.covered()[0];
        let range = (covered.start.byte, covered.end.byte, covered.whole_lines);
        assert_eq!(range, expected, "{settings}");
    }
}

/// The inside of `()` covers nothing, and a selection that covers its ends covers the character
/// at its head, so `select` cannot run and leaves the selection, whatever the setting. `range_of`
/// still gives the empty range, for an operator that waits for it.
#[test]
fn an_object_that_covers_nothing_cannot_be_selected_under_any_setting() {
    let settings = [
        "selection = \"between\"\nrests = \"anywhere\"",
        "selection = \"with_its_ends\"\nrests = \"anywhere\"",
        "selection = \"whole_lines\"\nrests = \"anywhere\"",
    ];
    let objects = [
        ("f() x\n", "inside (", 1),
        ("a \"\" x\n", "inside \"", 2),
        ("[] x\n", "inside [", 0),
        ("{} x\n", "inside {", 0),
    ];
    for settings in settings {
        for (text, object, rights) in objects {
            let mut view = view_of_blocks(settings, vec![block(1, text)]);
            for _ in 0..rights {
                run(&mut view, "move right");
            }
            let before = view.selections().to_vec();

            run(&mut view, &format!("select {object}"));

            assert_eq!(
                view.status(),
                format!("select {object} cannot run now"),
                "{text:?} {settings}"
            );
            assert_eq!(view.selections(), before, "{text:?} {settings}");
        }
    }
    let table: &[Row] = &[
        ("f() x\n", "inside (", 1, 1, Some((2, 2))),
        ("a \"\" x\n", "inside \"", 2, 1, Some((3, 3))),
    ];
    check_the_table(table);
}

#[test]
fn a_selection_with_an_empty_object_does_not_stop_the_others() {
    let mut view = view_of_blocks(
        "selection = \"with_its_ends\"\nrests = \"anywhere\"",
        vec![block(1, "f(a) g()\n")],
    );
    run(&mut view, "move right");

    run(&mut view, "select inside (");

    assert_eq!(covered(&view), (2, 3));
}

/// A line of 20,000 strings, JSON on one line: each lookup reads the line once, and does not run
/// out of stack however many strings come before the head.
#[test]
fn a_line_of_twenty_thousand_strings_is_read_without_trouble() {
    let line = format!("{}\n", "\"ab\":1,".repeat(20_000));
    let last_quote = line.len() - 5;
    assert_eq!(
        range_in(&line, "inside \"", last_quote),
        Some((last_quote - 2, last_quote))
    );
    assert_eq!(
        range_in(&line, "around \"", last_quote),
        Some((last_quote - 3, last_quote + 1))
    );
    assert_eq!(range_in(&line, "inside \"", 0), Some((1, 3)));
    assert_eq!(range_in(&line, "inside (", last_quote), None);

    let calls = format!("{}\n", "f(a)".repeat(20_000));
    let last = calls.len() - 3;
    assert_eq!(range_in(&calls, "inside (", last), Some((last, last + 1)));
    assert_eq!(range_in(&calls, "around (", 0), Some((1, 4)));
    assert_eq!(range_in(&calls, "inside [", 0), None);

    let backslashes = format!("({}\"x)\n", "\\".repeat(20_000));
    assert_eq!(range_in(&backslashes, "inside (", 1), Some((1, 20_003)));
}

#[test]
fn an_object_that_is_not_there_leaves_the_selection() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "one\n")]);

    run(&mut view, "select inside \"");

    assert_eq!(view.status(), "select inside \" cannot run now");
    assert!(view.selections()[0].is_empty());
}

/// Each row: the text, the object, the byte the head is at, how many times, and the bytes the
/// object covers (up to the second), or `None`. Read from `nvim --clean` 0.12 with `v` and the
/// object: its columns, counted from 1 and inclusive, are these bytes, counted from 0 and up to
/// the end.
#[test]
fn the_words_that_the_reference_editor_selects() {
    let table: &[Row] = &[
        ("one two  three\n", "inside_word", 0, 1, Some((0, 3))),
        ("one two  three\n", "around_word", 0, 1, Some((0, 4))),
        ("one two  three\n", "inside_word", 3, 1, Some((3, 4))),
        ("one two  three\n", "around_word", 3, 1, Some((3, 7))),
        ("one two  three\n", "inside_word", 4, 1, Some((4, 7))),
        ("one two  three\n", "around_word", 4, 1, Some((4, 9))),
        ("one two  three\n", "inside_word", 7, 1, Some((7, 9))),
        ("one two  three\n", "around_word", 7, 1, Some((7, 14))),
        ("one two  three\n", "inside_word", 8, 1, Some((7, 9))),
        ("one two  three\n", "around_word", 8, 1, Some((7, 14))),
        ("one two  three\n", "inside_word", 9, 1, Some((9, 14))),
        ("one two  three\n", "around_word", 9, 1, Some((7, 14))),
        ("one two  three\n", "inside_word", 13, 1, Some((9, 14))),
        ("one two  three\n", "around_word", 13, 1, Some((7, 14))),
        ("one two  three\n", "inside_word", 0, 2, Some((0, 4))),
        ("one two  three\n", "inside_word", 0, 3, Some((0, 7))),
        ("one two  three\n", "around_word", 0, 2, Some((0, 9))),
        ("one two  three\n", "around_word", 4, 2, Some((3, 14))),
        ("one two  three\n", "around_word", 4, 9, None),
        ("one two  three\n", "inside_word", 4, 9, None),
        ("one two  three\n", "inside_word", 8, 2, Some((7, 14))),
        ("one two  three\n", "around_word", 8, 2, None),
        ("a.b\n", "inside_word", 1, 1, Some((1, 2))),
        ("a.b\n", "around_word", 1, 1, Some((1, 2))),
        ("a.b\n", "around_word", 0, 1, Some((0, 1))),
        ("  one\n", "inside_word", 0, 1, Some((0, 2))),
        ("  one\n", "around_word", 0, 1, Some((0, 5))),
        ("  one\n", "around_word", 3, 1, Some((2, 5))),
        ("one  \n", "around_word", 1, 1, Some((0, 5))),
        ("one  \n", "around_word", 3, 1, None),
        ("one  \n", "inside_word", 3, 1, Some((3, 5))),
        ("x  one\n", "around_word", 3, 1, Some((1, 6))),
        ("x  one two\n", "around_word", 3, 1, Some((3, 7))),
        (" x\n", "around_word", 1, 1, Some((1, 2))),
        ("a \n", "around_word", 0, 1, Some((0, 2))),
        ("ab\n", "around_word", 0, 1, Some((0, 2))),
        ("ab\n", "inside_word", 0, 2, None),
        ("a b\n", "around_word", 2, 1, Some((1, 3))),
        ("a b\n", "around_word", 0, 2, Some((0, 3))),
        ("a b\n", "inside_word", 0, 3, Some((0, 3))),
        ("a b\n", "inside_word", 0, 4, None),
        ("a b c\n", "around_word", 2, 2, Some((1, 5))),
        ("a b c\n", "around_word", 4, 2, None),
        ("a b c\n", "around_word", 0, 3, Some((0, 5))),
        ("a\n\nb\n", "inside_word", 2, 1, Some((2, 3))),
        ("a\n\nb\n", "around_word", 2, 1, Some((2, 4))),
        ("a\n\nb\n", "inside_word", 2, 2, Some((2, 4))),
        ("a  \nb\n", "around_word", 1, 1, Some((1, 5))),
        ("a  \nb\n", "inside_word", 1, 1, Some((1, 3))),
        ("a  \nb\n", "inside_word", 1, 2, Some((1, 5))),
        ("a  \nb\n", "around_word", 0, 2, Some((0, 5))),
        ("a  \nb\n", "around_word", 1, 2, None),
        ("a b\nc d\n", "inside_word", 0, 3, Some((0, 3))),
        ("a b\nc d\n", "around_word", 0, 3, Some((0, 6))),
        ("a b\nc d\n", "inside_word", 1, 4, Some((1, 6))),
        ("a b\nc d\n", "around_word", 2, 2, Some((2, 6))),
        ("a b\nc\n", "around_word", 0, 3, Some((0, 5))),
        ("a b\nc\n", "around_word", 0, 4, None),
        ("a b\nc\n", "around_word", 2, 2, Some((1, 5))),
        ("a b\nc\n", "inside_word", 2, 2, Some((2, 5))),
        ("naïve über\n", "inside_word", 2, 1, Some((0, 6))),
        ("naïve über\n", "around_word", 2, 1, Some((0, 7))),
        ("naïve über\n", "around_word", 7, 1, Some((6, 12))),
    ];
    check_the_table(table);
}

/// Read from `nvim --clean` 0.12 as above, with `i(` and `a(`, `i[`, `i{` and the others. Where
/// the head is on no pair, it is the first pair after it, as there; an empty pair is the one
/// place this differs, for the reference editor cannot select what is empty.
#[test]
fn the_brackets_that_the_reference_editor_selects() {
    let table: &[Row] = &[
        ("((a) b)\n", "inside (", 0, 1, Some((1, 6))),
        ("((a) b)\n", "inside (", 1, 1, Some((2, 3))),
        ("((a) b)\n", "inside (", 2, 1, Some((2, 3))),
        ("((a) b)\n", "inside (", 3, 1, Some((2, 3))),
        ("((a) b)\n", "inside (", 4, 1, Some((1, 6))),
        ("((a) b)\n", "inside (", 5, 1, Some((1, 6))),
        ("((a) b)\n", "inside (", 6, 1, Some((1, 6))),
        ("((a) b)\n", "inside (", 0, 2, None),
        ("((a) b)\n", "inside (", 1, 2, Some((1, 6))),
        ("((a) b)\n", "inside (", 3, 2, Some((1, 6))),
        ("((a) b)\n", "inside (", 4, 2, None),
        ("((a) b)\n", "around (", 0, 1, Some((0, 7))),
        ("((a) b)\n", "around (", 1, 1, Some((1, 4))),
        ("((a) b)\n", "around (", 4, 1, Some((0, 7))),
        ("((a) b)\n", "around (", 1, 2, Some((0, 7))),
        ("((a) b)\n", "around (", 0, 2, None),
        ("x\n(a)\n", "inside (", 0, 1, Some((3, 4))),
        ("(a) b\n", "inside (", 4, 1, None),
        ("a (b) (c)\n", "inside (", 0, 1, Some((3, 4))),
        ("a (b) (c)\n", "inside (", 4, 1, Some((3, 4))),
        ("a (b) (c)\n", "inside (", 5, 1, Some((7, 8))),
        ("a (b) (c)\n", "inside (", 6, 1, Some((7, 8))),
        ("a (b) (c)\n", "inside (", 2, 1, Some((3, 4))),
        ("()\n", "inside (", 0, 1, Some((1, 1))),
        ("()\n", "around (", 0, 1, Some((0, 2))),
        ("( )\n", "inside (", 0, 1, Some((1, 2))),
        ("f(\n  a,\n  b\n)\n", "inside (", 1, 1, Some((3, 12))),
        ("f(\n  a,\n  b\n)\n", "around (", 1, 1, Some((1, 13))),
        ("f(\n  a,\n  b\n)\n", "inside (", 10, 1, Some((3, 12))),
        ("f(\n  a,\n  b\n)\n", "around (", 12, 1, Some((1, 13))),
        ("f(a\n", "inside (", 2, 1, None),
        ("a)\n", "inside (", 0, 1, None),
        ("a)(b\n", "inside (", 0, 1, None),
        ("(a(b\n", "inside (", 2, 1, None),
        ("{\n  x\n}\n", "inside {", 4, 1, Some((2, 6))),
        ("{\n  x\n}\n", "around {", 4, 1, Some((0, 7))),
        ("{ x\n}\n", "inside {", 2, 1, Some((1, 4))),
        ("{\n x }\n", "inside {", 3, 1, Some((2, 5))),
        ("(a\n)\n", "inside (", 1, 1, Some((1, 3))),
        ("(\na)\n", "inside (", 2, 1, Some((2, 3))),
        ("( \n  a\n )\n", "inside (", 5, 1, Some((1, 7))),
        ("(a\n(b)\nc)\n", "inside (", 7, 1, Some((1, 8))),
        ("(a\n(b)\nc)\n", "inside (", 1, 1, Some((1, 8))),
        ("(a\n(b)\nc)\n", "around (", 4, 1, Some((3, 6))),
        ("x (a (b) c)\n", "inside (", 5, 2, Some((3, 10))),
        ("x (a (b) c)\n", "inside (", 3, 2, None),
        ("x (a (b) c)\n", "inside (", 0, 2, Some((6, 7))),
        ("x (a)\n", "inside (", 0, 1, Some((3, 4))),
        ("x\n)(a)\n", "inside (", 0, 1, None),
        ("x )(a)\n", "inside (", 0, 1, None),
        ("x ((a)(b))\n", "inside (", 0, 2, Some((4, 5))),
        ("x ((a)(b))\n", "around (", 0, 2, Some((3, 6))),
        ("x (a\\)b) y\n", "around (", 0, 1, Some((2, 8))),
        ("x (a\\\\)b) y\n", "around (", 3, 1, Some((2, 7))),
        ("s.find(')') + 1\n", "inside (", 0, 1, Some((7, 10))),
        ("s.find(')') + 1\n", "inside (", 6, 1, Some((7, 10))),
        ("s.find(')') + 1\n", "inside (", 8, 1, Some((7, 10))),
        ("s.find(')') + 1\n", "around (", 6, 1, Some((6, 11))),
        (
            "let a = f(\"1) foo\", b);\n",
            "inside (",
            0,
            1,
            Some((10, 21)),
        ),
        (
            "let a = f(\"1) foo\", b);\n",
            "inside (",
            9,
            1,
            Some((10, 21)),
        ),
        (
            "let a = f(\"1) foo\", b);\n",
            "inside (",
            11,
            1,
            Some((10, 21)),
        ),
        (
            "let a = f(\"1) foo\", b);\n",
            "inside (",
            12,
            1,
            Some((10, 21)),
        ),
        (
            "let a = f(\"1) foo\", b);\n",
            "around (",
            9,
            1,
            Some((9, 22)),
        ),
        ("x = { a: \"}\", b }\n", "around {", 4, 1, Some((4, 17))),
        ("x = { a: \"}\", b }\n", "around {", 6, 1, Some((4, 17))),
        ("x = { a: \"}\", b }\n", "around {", 10, 1, Some((4, 17))),
        ("p(\"(\", x);\n", "around (", 1, 1, Some((1, 9))),
        ("p(\"(\", x);\n", "around (", 8, 1, Some((1, 9))),
        ("(\"(\")\n", "around (", 0, 1, Some((0, 5))),
        ("(\"(\")\n", "around (", 1, 1, Some((0, 5))),
        ("(\")\")\n", "around (", 0, 1, Some((0, 5))),
        ("(\")\")\n", "around (", 2, 1, Some((0, 5))),
        ("f(\") x\n)\n", "around (", 1, 1, Some((1, 4))),
        ("x \"(\" (a) y\n", "around (", 7, 1, Some((6, 9))),
        ("x (a (b) c)\n", "around (", 0, 2, Some((5, 8))),
        ("f(a, [b], {c}, \"d e\")\n", "inside [", 6, 1, Some((6, 7))),
        ("f(a, [b], {c}, \"d e\")\n", "inside [", 7, 1, Some((6, 7))),
        ("f(a, [b], {c}, \"d e\")\n", "inside [", 8, 1, None),
        ("f(a, [b], {c}, \"d e\")\n", "inside [", 0, 1, Some((6, 7))),
        (
            "f(a, [b], {c}, \"d e\")\n",
            "inside {",
            10,
            1,
            Some((11, 12)),
        ),
        (
            "f(a, [b], {c}, \"d e\")\n",
            "inside (",
            15,
            1,
            Some((2, 20)),
        ),
    ];
    check_the_table(table);
}

/// Read from `nvim --clean` 0.12 as above, with `i"` and `a"`.
#[test]
fn the_quotes_that_the_reference_editor_selects() {
    let table: &[Row] = &[
        ("a \"b\" c \"d\" e\n", "inside \"", 0, 1, Some((3, 4))),
        ("a \"b\" c \"d\" e\n", "inside \"", 2, 1, Some((3, 4))),
        ("a \"b\" c \"d\" e\n", "inside \"", 4, 1, Some((3, 4))),
        ("a \"b\" c \"d\" e\n", "around \"", 0, 1, Some((2, 6))),
        ("a \"b\" c \"d\" e\n", "around \"", 4, 1, Some((2, 6))),
        ("a \"b\" c \"d\" e\n", "inside \"", 5, 1, Some((5, 8))),
        ("a \"b\" c \"d\" e\n", "inside \"", 7, 1, Some((5, 8))),
        ("a \"b\" c \"d\" e\n", "around \"", 5, 1, Some((4, 9))),
        ("a \"b\" c \"d\" e\n", "around \"", 7, 1, Some((4, 9))),
        ("a \"b\" c \"d\" e\n", "inside \"", 8, 1, Some((9, 10))),
        ("a \"b\" c \"d\" e\n", "inside \"", 10, 1, Some((9, 10))),
        ("a \"b\" c \"d\" e\n", "around \"", 8, 1, Some((8, 12))),
        ("a \"b\" c \"d\" e\n", "inside \"", 11, 1, None),
        ("a \"b\" c \"d\" e\n", "around \"", 12, 1, None),
        ("\"a\" \"b\"\n", "inside \"", 0, 1, Some((1, 2))),
        ("\"a\" \"b\"\n", "inside \"", 2, 1, Some((1, 2))),
        ("\"a\" \"b\"\n", "around \"", 0, 1, Some((0, 4))),
        ("\"a\" \"b\"\n", "inside \"", 3, 1, Some((3, 4))),
        ("\"a\" \"b\"\n", "around \"", 3, 1, Some((2, 5))),
        ("\"a\" \"b\"\n", "inside \"", 4, 1, Some((5, 6))),
        ("\"a\" \"b\"\n", "around \"", 4, 1, Some((3, 7))),
        ("\"a\" \"b\"\n", "inside \"", 0, 2, Some((0, 3))),
        ("x \"a\" \"b\" y\n", "inside \"", 6, 1, Some((7, 8))),
        ("x \"a\" \"b\" y\n", "around \"", 6, 1, Some((6, 10))),
        ("x \"a\" \"b\" y\n", "inside \"", 9, 1, None),
        ("\"a\\\"b\" c\n", "inside \"", 3, 1, Some((1, 5))),
        ("\"a\\\"b\" c\n", "around \"", 3, 1, Some((0, 7))),
        ("\"a\\\"b\" c\n", "inside \"", 6, 1, None),
        ("\"\" x\n", "inside \"", 0, 1, Some((1, 1))),
        ("\"\" x\n", "around \"", 0, 1, Some((0, 3))),
        ("\"a\" x \"b\"\n", "inside \"", 4, 1, Some((3, 6))),
        ("\"a\" x \"b\"\n", "around \"", 4, 1, Some((2, 7))),
        ("\"a\" \"b\" \"c\"\n", "inside \"", 7, 1, Some((7, 8))),
        ("\"a\" \"b\" \"c\"\n", "inside \"", 8, 1, Some((9, 10))),
        ("\"ab\n", "inside \"", 1, 1, None),
        ("a\"b\n", "inside \"", 0, 1, None),
        ("a \"b\"\n", "around \"", 0, 1, Some((1, 5))),
    ];
    check_the_table(table);
}

#[test]
fn a_line_object_takes_as_many_lines_as_there_are() {
    let text = "ab\ncd\nef\n";
    let line_starts = LineStarts::of(text);
    let document = DocumentText::of([whole_file(1, text, &line_starts)].into_iter());
    let covered = |byte, times| {
        range_of(&Object::Line, Position { block: 1, byte }, times, &document)
            .map(|covered| (covered.start.byte, covered.end.byte, covered.whole_lines))
    };

    assert_eq!(covered(3, 1), Some((3, 6, true)));
    assert_eq!(covered(3, 2), Some((3, 9, true)));
    assert_eq!(covered(3, 9), Some((3, 9, true)));
    assert_eq!(covered(0, 3), Some((0, 9, true)));
}

#[test]
fn an_object_does_not_reach_into_another_block() {
    let mut view = view_of_blocks(ON_A_CHARACTER, vec![block(1, "(a\n"), block(2, "b)\n")]);
    run(&mut view, "move right");

    run(&mut view, "select inside (");

    assert_eq!(view.status(), "select inside ( cannot run now");
}

/// An operator takes these. The inside of the last pair is whole lines, which keep their line end.
#[test]
fn an_object_before_the_line_end_leaves_out_a_last_line_end() {
    check_the_table(&[
        ("(a\n)\n", "inside (", 1, 1, Some((1, 3))),
        ("(a\n)\n", "inside_before_line_end (", 1, 1, Some((1, 2))),
        ("(a\nb)\n", "inside_before_line_end (", 1, 1, Some((1, 4))),
        ("()\n", "inside_before_line_end (", 0, 1, Some((1, 1))),
        ("(\n)\n", "inside_before_line_end (", 0, 1, Some((2, 2))),
        ("(\na\n)\n", "inside_before_line_end (", 0, 1, Some((2, 4))),
    ]);
}

/// The word as an operator takes it: nothing of an empty line, and whole lines where a count ends
/// on one and only blanks are before the first word.
#[test]
fn a_word_for_an_operator_may_be_whole_lines() {
    let word = "inside_word_or_whole_lines";
    check_the_table(&[
        ("one two\n", word, 4, 1, Some((4, 7))),
        ("one two\n", word, 0, 3, Some((0, 7))),
        ("one two\n", word, 0, 4, None),
        // An empty line alone, and at the end of the document.
        ("a\n\nb\n", word, 2, 1, Some((2, 2))),
        ("a\n\n", word, 2, 1, Some((2, 2))),
        // Whole lines, to the empty line the count ends on.
        ("a\n\n\nb\n", word, 0, 2, Some((0, 3))),
        ("a\n\n\nb\n", word, 2, 2, Some((2, 4))),
        ("  a\n\nb\n", word, 2, 2, Some((0, 5))),
        // Not from the middle of a line, where the empty line's own line end is left out.
        ("x a\n\n\nb\n", word, 2, 2, Some((2, 4))),
        // After an empty line the next word begins one character on.
        ("a\n\n\nb\n", word, 0, 3, Some((0, 5))),
        ("a\n\n\nb\n", word, 2, 3, None),
        ("a\n\nbcd e\n", word, 0, 3, Some((0, 6))),
    ]);
}

fn check_the_table(table: &[Row]) {
    for (text, object, byte, times, expected) in table {
        let line_starts = LineStarts::of(text);
        let document = DocumentText::of([whole_file(1, text, &line_starts)].into_iter());
        let at = Position {
            block: 1,
            byte: *byte,
        };
        let found = range_of(&object_of(object), at, *times, &document)
            .map(|covered| (covered.start.byte, covered.end.byte));
        assert_eq!(
            found, *expected,
            "{text:?} {object} at {byte} {times} times"
        );
    }
}

/// The bytes `object` covers in `text` for a head at `byte` of its one block, once.
fn range_in(text: &str, object: &str, byte: usize) -> Option<(usize, usize)> {
    let line_starts = LineStarts::of(text);
    let document = DocumentText::of([whole_file(1, text, &line_starts)].into_iter());
    let at = Position { block: 1, byte };
    range_of(&object_of(object), at, 1, &document)
        .map(|covered| (covered.start.byte, covered.end.byte))
}

/// The object an action text names: `inside (`.
fn object_of(text: &str) -> Object {
    match Action::of_text(&format!("select {text}")).unwrap() {
        Action::Select(object) => object,
        other => panic!("not a selection: {}", other.text()),
    }
}

fn view_of_a(settings: &str) -> View {
    view_with_mapping(&mapping_text(settings), 20)
}

fn view_of_blocks(settings: &str, blocks: Vec<WireBlock>) -> View {
    view_of_blocks_with_mapping(&mapping_text(settings), blocks)
}

fn mapping_text(settings: &str) -> String {
    format!("name = \"test\"\n[[layer]]\n{settings}\n")
}

/// The byte `target` goes to from `byte` of the first block of `view`, `times` over.
fn moved_from(view: &View, target: &Target, byte: usize, times: usize) -> Option<usize> {
    let blocks = view.blocks();
    let starts: Vec<LineStarts> = blocks
        .iter()
        .map(|block| LineStarts::of(&block.text))
        .collect();
    let document = DocumentText::of(
        blocks
            .iter()
            .zip(&starts)
            .map(|(block, starts)| whole_file(block.number, &block.text, starts)),
    );
    let from = Selection::empty_at(Position {
        block: blocks[0].number,
        byte,
    });
    let ground = Ground {
        text: document,
        count: Some(times),
        half_window: 10,
    };
    position_of(target, &from, &ground).map(|reached| reached.byte)
}

fn head_position(view: &View) -> Position {
    view.selections()[0].head()
}

/// What the first selection covers, as its first and last byte.
fn covered(view: &View) -> (usize, usize) {
    let covered = view.covered()[0];
    (covered.start.byte, covered.end.byte)
}
