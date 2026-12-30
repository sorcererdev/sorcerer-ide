//! Waiting: counts, registers and the copy operator. Unless a test says otherwise the view shows
//! version A of `fixed_clock.rs` with the built-in mapping. On its line 36, bytes 1020 to 1038,
//! `self` is 1028 to 1032, `.` is 1032 and `time` is 1033 to 1037; line 35 starts at 986 and
//! line 37 at 1038.

mod support;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::actions::action::{Action, Target};
use sorcerer_ide_view::actions::run::can_run;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::register::RegisterKind::{self, Characters, Lines};
use sorcerer_ide_view::selections::targets::{Reach, reach_of};
use sorcerer_ide_view::view::View;
use support::asked::edits_sent;
use support::{
    Clipboard, Desk, VERSION_A, anchor_and_head, block, head, lost_block, press, put_the_head_at,
    run, view_of_blocks_with_mapping, view_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn a_count_repeats_a_motion() {
    for (keys, line) in [("3 j", 4), ("1 0 j", 11), ("9 9 j", 38), ("5 j 2 k", 4)] {
        let mut view = view_of_version_a();
        press(&mut view, keys);
        assert_eq!(head(&view), start_of_line(line), "{keys}");
    }

    let mut view = view_of_version_a();
    press(&mut view, "3 w");
    assert_eq!(head(&view), 14);
    press(&mut view, "w");
    assert_eq!(head(&view), 19, "the count is used once");
}

#[test]
fn a_count_before_line_is_a_line_of_the_file() {
    let mut view = view_of_version_a();
    press(&mut view, "3");
    assert_eq!(view.context("count"), Some("begun"));
    press(&mut view, "6 G");
    assert_eq!(head(&view), 1020);
    assert_eq!(view.context("count"), Some("none"));

    press(&mut view, "9 9 G");
    assert_eq!(head(&view), start_of_line(38));
    press(&mut view, "5 g g");
    assert_eq!(head(&view), start_of_line(5));
    press(&mut view, "1 G");
    assert_eq!(head(&view), 0);
}

/// The second block is lines 10 to 12 of its file: line 11 is its second, and lines 2 and 40 are
/// not in it, so the nearest it has are its first and its last.
#[test]
fn a_line_of_the_file_is_one_of_the_block_the_cursor_is_in() {
    let mut second = block(2, "ten\neleven\ntwelve\n");
    second.lines = (10, 12);
    let mut view = view_of_blocks(vec![block(1, "a\nb\n"), second]);
    press(&mut view, "G");

    for (keys, byte) in [("1 1 G", 4), ("2 G", 0), ("4 0 G", 11), ("1 0 g g", 0)] {
        press(&mut view, keys);
        assert_eq!((view.selections()[0].head().block, head(&view)), (2, byte));
    }
    press(&mut view, "g g");
    assert_eq!(view.selections()[0].head().block, 1);
}

#[test]
fn zero_is_the_line_start_unless_a_count_has_begun() {
    let mut view = view_at(1028);
    press(&mut view, "0");
    assert_eq!(head(&view), 1020);

    let mut view = view_of_version_a();
    press(&mut view, "1 0 j");
    assert_eq!(head(&view), start_of_line(11));

    // The count before the operator is no number that is still being typed.
    let (view, copied) = after(1028, "2 y 0");
    assert_eq!(copied, Some(("        ".to_string(), Characters)));
    assert_eq!(head(&view), 1020);
}

/// As in `nvim --clean`: `2 $` ends on the line below, and on the last line goes nowhere.
#[test]
fn a_count_before_line_end_goes_down_lines() {
    let mut view = view_at(1020);
    press(&mut view, "2 $");
    assert_eq!(head(&view), 1042);
    press(&mut view, "k");
    assert_eq!(head(&view), 1036, "the line's end is still wanted");
    press(&mut view, "9 $");
    assert_eq!(head(&view), 1044);

    let mut view = view_of_blocks(vec![block(1, "abc def\n")]);
    press(&mut view, "2 $");
    assert_eq!(head(&view), 0);
}

/// As in `nvim --clean`: `3 ctrl-d` goes three lines down, and so do the next `ctrl-d` and
/// `ctrl-u`, until the window has another height.
#[test]
fn a_count_sets_the_lines_of_a_half_window() {
    let mut view = view_of_version_a();
    for (keys, line) in [("3 ctrl-d", 4), ("ctrl-d", 7), ("ctrl-u", 4)] {
        press(&mut view, keys);
        assert_eq!(head(&view), start_of_line(line), "{keys}");
    }

    view.take(Input::Resize { rows: 10 });
    press(&mut view, "ctrl-d");
    assert_eq!(head(&view), start_of_line(9));
    press(&mut view, "g g 9 9 ctrl-d");
    assert_eq!(head(&view), start_of_line(11), "at most a window");
}

#[test]
fn an_operator_waits_for_a_motion() {
    let mut view = view_at(1033);

    press(&mut view, "y");
    assert_eq!(view.context("waiting"), Some("copy"));
    assert!(view.register().is_none());

    press(&mut view, "i w");
    assert_eq!(copied(&view), characters("time"));
    assert_eq!(anchor_and_head(&view), (1033, 1033));
    assert_eq!(view.context("waiting"), Some("nothing"));
}

#[test]
fn what_a_target_reaches() {
    for (byte, keys, text, head_after) in [
        (1028, "y w", "self", 1028),
        (1028, "y e", "self", 1028),
        (1028, "y $", "self.time", 1028),
        (1028, "y f m", "self.tim", 1028),
        (1028, "y t m", "self.ti", 1028),
        (1028, "y l", "s", 1028),
        (1028, "y 0", "        ", 1020),
        (1036, "y l", "e", 1036),
        (1033, "y b", ".", 1032),
        (1033, "y h", ".", 1032),
        (1033, "y ^", "self.", 1028),
        (1033, "y w", "time", 1033),
    ] {
        let (view, copied) = after(byte, keys);
        assert_eq!(copied, characters(text), "{keys} at {byte}");
        assert_eq!(anchor_and_head(&view), (head_after, head_after), "{keys}");
    }

    for (keys, first, last, head_after) in [
        ("y j", 36, 37, 1028),
        ("y k", 35, 36, 994),
        ("y G", 36, 38, 1028),
        ("y 3 5 G", 35, 36, 994),
        ("y g g", 1, 36, 8),
    ] {
        let (view, copied) = after(1028, keys);
        assert_eq!(copied, lines(first, last), "{keys}");
        assert_eq!(anchor_and_head(&view), (head_after, head_after), "{keys}");
    }
}

#[test]
fn each_target_says_its_reach() {
    for target in [
        Target::NextWordEnd,
        Target::ToCharacter(Some('m')),
        Target::BeforeCharacter(Some('m')),
        Target::LineEnd,
    ] {
        assert_eq!(reach_of(&target), Reach::Through, "{target:?}");
    }
    for target in [
        Target::Up,
        Target::Down,
        Target::FirstLine,
        Target::Line,
        Target::HalfWindowDown,
        Target::HalfWindowUp,
    ] {
        assert_eq!(reach_of(&target), Reach::WholeLines, "{target:?}");
    }
    for target in [Target::Left, Target::NextWordStart, Target::LineStart] {
        assert_eq!(reach_of(&target), Reach::UpTo, "{target:?}");
    }
    for (target, reach) in [
        (Target::EndOfTheRun, Reach::Through),
        (
            Target::EndOfTheRunOrNextWordStart,
            Reach::ThroughOrUpToAWord,
        ),
        (
            Target::LineEndOrLinesLeftBlank,
            Reach::ThroughOrLinesLeftBlank,
        ),
        (
            Target::NextWordStartOrLinesLeftBlank,
            Reach::UpToOrLinesLeftBlank,
        ),
    ] {
        assert_eq!(reach_of(&target), reach, "{target:?}");
    }
}

/// Each row was recorded from `nvim --clean` 0.12.5: the text, the byte the keys start at, the
/// keys, what is copied and how, and the byte the cursor ends at.
#[test]
fn the_words_that_the_reference_editor_copies() {
    let text = "foo bar\nbaz qux\n\n  x y\n";
    let tails = "a foo  \n\n  bar\n";
    for (text, byte, keys, copied, kind, head_after) in [
        // A word's start on a later line is not gone to: the line's end is.
        (text, 4, "y w", "bar", Characters, 4),
        (text, 4, "y 2 w", "bar\nbaz ", Characters, 4),
        (
            text,
            0,
            "2 y 3 w",
            "foo bar\nbaz qux\n\n  x ",
            Characters,
            0,
        ),
        (text, 0, "y 9 w", "foo bar\nbaz qux\n\n  x y", Characters, 0),
        (tails, 2, "y w", "foo  ", Characters, 2),
        (tails, 2, "y 2 w", "foo  \n", Characters, 2),
        // From an empty line, and back over whole lines, the lines are taken.
        (text, 16, "y w", "\n", Lines, 16),
        (text, 8, "y b", "bar", Characters, 4),
        (text, 8, "y 2 b", "foo bar\n", Lines, 0),
        (text, 17, "y b", "\n", Lines, 16),
        (text, 19, "y 2 b", "qux\n\n  ", Characters, 12),
        // The last character of the document.
        (text, 21, "y w", "y", Characters, 21),
        (text, 21, "y e", "y", Characters, 21),
        (text, 6, "y e", "r\nbaz", Characters, 6),
        (text, 0, "y 2 $", "foo bar\nbaz qux", Characters, 0),
        (text, 10, "y 5 k", "foo bar\nbaz qux\n", Lines, 2),
        (text, 0, "y 9 j", "foo bar\nbaz qux\n\n  x y\n", Lines, 0),
    ] {
        let mut view = view_of_blocks(vec![block(1, text)]);
        put_the_head_at(&mut view, byte);
        press(&mut view, keys);
        assert_eq!(
            self::copied(&view),
            Some((copied.to_string(), kind)),
            "{keys} at {byte}"
        );
        assert_eq!(head(&view), head_after, "{keys} at {byte}");
    }
}

/// As in `nvim --clean`: after a copy the cursor wants the column it is at.
#[test]
fn a_copy_sets_the_wanted_column_anew() {
    let mut view = view_of_blocks(vec![block(1, "ab\nabcdef\nabcdef\n")]);
    put_the_head_at(&mut view, 8);

    press(&mut view, "y k j");

    assert_eq!(head(&view), 4);
}

#[test]
fn an_operator_takes_an_object() {
    let text = "f(a, \"b c\") {\n    x\n    y\n}\n";
    for (byte, keys, copied, kind, head_after) in [
        (2, "y i (", "a, \"b c\"", Characters, 2),
        (2, "y a (", "(a, \"b c\")", Characters, 1),
        (6, "y i \"", "b c", Characters, 6),
        (6, "y a w", "b ", Characters, 6),
        (18, "y i {", "    x\n    y\n", Lines, 14),
        (18, "y a {", "{\n    x\n    y\n}", Characters, 12),
    ] {
        let mut view = view_of_blocks(vec![block(1, text)]);
        put_the_head_at(&mut view, byte);
        press(&mut view, keys);
        assert_eq!(
            self::copied(&view),
            Some((copied.to_string(), kind)),
            "{keys} at {byte}"
        );
        assert_eq!(head(&view), head_after, "{keys} at {byte}");
    }
}

/// Between brackets on lines of their own there are whole lines, each with all of its line end. Where
/// no line is between them there is nothing to copy, and the cursor goes to the closing one.
#[test]
fn what_is_between_brackets_on_their_own_lines_keeps_two_byte_line_ends() {
    for (text, taken, head_after) in [
        ("{\r\n    x\r\n    y\r\n}\r\n", "    x\r\n    y\r\n", 3),
        ("{\r\n}\r\n", "", 3),
    ] {
        let mut view = view_of_blocks(vec![block(1, text)]);

        press(&mut view, "y i {");

        let copied = copied(&view).map_or(String::new(), |(text, _)| text);
        assert_eq!((copied.as_str(), head(&view)), (taken, head_after));
    }
}

#[test]
fn a_doubled_operator_takes_the_line() {
    let (view, copied) = after(85, "y y");
    assert_eq!(copied, lines(5, 5));
    assert_eq!(
        copied.unwrap().0,
        "use crate::platform::ports::clock::Clock;\n"
    );
    assert_eq!(head(&view), 85);

    for (keys, last) in [
        ("2 y j", 7),
        ("y 2 j", 7),
        ("3 y y", 7),
        ("y 3 y", 7),
        ("2 y 3 y", 10),
        ("2 \" \" 3 y y", 10),
    ] {
        assert_eq!(after(85, keys).1, lines(5, last), "{keys}");
    }

    let (view, copied) = after(1033, "y y");
    assert_eq!(copied, lines(36, 36));
    assert_eq!(head(&view), 1033, "the column is kept");
}

#[test]
fn a_whole_line_is_copied_with_a_line_end_even_where_it_has_none() {
    let mut view = view_of_blocks(vec![block(1, "a\nb")]);

    press(&mut view, "j y y");

    assert_eq!(copied(&view), Some(("b\n".to_string(), Lines)));
}

#[test]
fn with_a_selection_the_operator_acts_at_once() {
    let mut view = view_of_version_a();
    press(&mut view, "3 6 G w v e y");
    assert_eq!(copied(&view), characters("self"));
    assert_eq!(anchor_and_head(&view), (1028, 1028));
    assert_eq!(view.context("mode"), Some("normal"));

    let mut view = view_of_version_a();
    press(&mut view, "3 6 G w w w V k y");
    assert_eq!(copied(&view), lines(35, 36));
    assert_eq!(copied(&view).unwrap().0, VERSION_A[986..1038]);
    assert_eq!(anchor_and_head(&view), (999, 999));
    assert_eq!(view.context("mode"), Some("normal"));
}

#[test]
fn in_a_visual_mode_a_count_repeats_and_the_line_end_can_be_taken() {
    for (keys, text) in [
        ("v 2 e y", "self."),
        ("v $ y", "self.time\n"),
        ("v $ h y", "self.time"),
        ("v 2 i w y", "self."),
    ] {
        assert_eq!(after(1028, keys).1, characters(text), "{keys}");
    }
    assert_eq!(after(1028, "V 2 k y").1, lines(34, 36));
}

/// `v $` covers the line end, whether it is one byte or two, and on the last line, which may have
/// none, it covers the line.
#[test]
fn a_selection_to_the_line_end_takes_the_line_end() {
    for (text, keys, taken) in [
        ("one\ntwo\n", "v $ y", "one\n"),
        ("one\r\ntwo\r\n", "v $ y", "one\r\n"),
        ("one\ntwo", "j v $ y", "two"),
    ] {
        let mut view = view_of_blocks(vec![block(1, text)]);

        press(&mut view, keys);

        assert_eq!(copied(&view), characters(taken), "{text:?} {keys}");
    }
}

/// As in `nvim --clean`: at the start of the first line, or where the head is when it went up.
#[test]
fn after_a_copy_of_selected_lines_the_cursor_is_on_the_first() {
    for (keys, byte) in [
        ("V y", 1020),
        ("V j y", 1020),
        ("V h y", 1020),
        ("V k y", 994),
    ] {
        assert_eq!(head(&after(1028, keys).0), byte, "{keys}");
    }
}

#[test]
fn a_change_of_visual_mode_drops_a_count() {
    let mut view = view_of_version_a();

    press(&mut view, "v 3 V j");

    assert_eq!(head(&view), start_of_line(2));
}

#[test]
fn in_both_visual_modes_the_cursor_may_stand_on_a_line_end() {
    for keys in ["v $", "V $"] {
        assert_eq!(head(&after(1028, keys).0), 1037, "{keys}");
    }
}

#[test]
fn the_visual_modes_are_entered_changed_and_left_by_their_keys() {
    let mut view = view_at(1028);
    for (keys, mode) in [
        ("v", "visual"),
        ("V", "visual_line"),
        ("v", "visual"),
        ("v", "normal"),
        ("V", "visual_line"),
        ("V", "normal"),
        ("v l escape", "normal"),
    ] {
        press(&mut view, keys);
        assert_eq!(view.context("mode"), Some(mode), "{keys}");
    }
    assert_eq!(anchor_and_head(&view), (1029, 1029));
}

/// From the line end at 1037, where a visual mode lets the head stand, it goes back to the last
/// character, at column 16. Line 35 is longer, and `k` goes to that column of it.
#[test]
fn leaving_a_visual_mode_keeps_the_cursor_and_the_column_it_is_at() {
    for keys in ["v $ escape", "v $ v", "V $ escape", "V $ V"] {
        let mut view = view_at(1028);
        press(&mut view, keys);
        assert_eq!(anchor_and_head(&view), (1036, 1036), "{keys}");

        press(&mut view, "k");
        assert_eq!(head(&view), start_of_line(35) + 16, "{keys}");
    }
}

#[test]
fn with_no_text_a_visual_mode_is_left_by_its_keys() {
    for keys in ["v escape", "v v", "v y", "V escape", "V V", "V y"] {
        let mut view = view_of_blocks(vec![lost_block(1)]);
        press(&mut view, keys);
        assert_eq!(view.context("mode"), Some("normal"), "{keys}");
    }
}

#[test]
fn a_mapping_may_copy_a_selection_and_leave_it() {
    let mut view = view_with_mapping(
        r#"
        name = "test"
        [[layer]]
        keys."e" = "extend next_word_start"
        keys."c" = "operator copy"
        "#,
        20,
    );
    put_the_head_at(&mut view, 1028);

    press(&mut view, "e c");

    assert_eq!(copied(&view), characters("self"));
    assert_eq!(anchor_and_head(&view), (1028, 1032));
    assert_eq!(view.context("waiting"), Some("nothing"));
}

#[test]
fn a_selection_across_two_blocks_copies_both_texts() {
    let mut view = view_of_blocks(vec![block(1, "a\nb"), block(2, "c\n")]);

    press(&mut view, "j V j y");

    assert_eq!(copied(&view), Some(("b\nc\n".to_string(), Lines)));

    press(&mut view, "g g v 2 j y");
    assert_eq!(copied(&view), characters("a\nb\nc"));
}

#[test]
fn every_copy_goes_to_the_clipboard_once() {
    for keys in ["y i w", "\" + y i w", "\" \" y i w", "v e y", "v e cmd-c"] {
        let (mut view, copied) = after(1033, keys);
        assert_eq!(copied, characters("time"), "{keys}");
        assert_eq!(
            view.next_effect(),
            Some(Effect::ToClipboard("time".to_string())),
            "{keys}"
        );
        assert_eq!(view.next_effect(), None, "{keys}");
    }
}

#[test]
fn effects_are_given_oldest_first_and_the_register_may_follow_the_operator() {
    let (mut view, _) = after(1028, "y \" + i w w \" + v l y");

    assert_eq!(
        view.next_effect(),
        Some(Effect::ToClipboard("self".to_string()))
    );
    assert_eq!(
        view.next_effect(),
        Some(Effect::ToClipboard(".t".to_string()))
    );
    assert_eq!(view.next_effect(), None);
}

#[test]
fn a_register_that_there_is_not_cannot_be_named() {
    let view = view_of_version_a();

    for (register, there_is) in [('+', true), ('"', true), ('a', false)] {
        let action = Action::Register(Some(register));
        assert_eq!(can_run(&action, &view), there_is, "{register}");
    }
}

#[test]
fn giving_up_leaves_nothing_waiting() {
    for keys in [
        "y escape",
        "\" escape",
        "\" + escape",
        "3 escape",
        "y 3 escape",
        "y i escape",
        "y x",
        "y z",
        "3 z",
        "\" + z",
        "y i z",
        "y f z",
        "3 v 2 escape",
        "3 v 2 v",
        "y 3 ctrl-d",
        "y ctrl-u",
    ] {
        let mut view = view_of_version_a();
        Clipboard::default().press(&mut view, "y y");
        let register = copied(&view);
        press(&mut view, keys);

        assert_eq!(copied(&view), register, "{keys}");
        assert_the_next_keys_find_nothing_waiting(&mut view, keys);
    }
}

/// `3` before a `y` that takes no count: the copy is made, and the count is not left for the next
/// key.
#[test]
fn a_copy_of_a_selection_drops_a_count() {
    let mut view = view_of_version_a();

    Clipboard::default().press(&mut view, "v 3 y");

    assert_eq!(copied(&view), characters("/"));
    assert_the_next_keys_find_nothing_waiting(&mut view, "v 3 y");
}

#[test]
fn an_operator_followed_by_a_key_that_is_no_motion_is_given_up() {
    for keys in ["y v", "y V"] {
        let mut view = view_of_version_a();
        press(&mut view, keys);
        assert_nothing_waits(&view, keys);
        assert_eq!(view.context("mode"), Some("normal"), "{keys}");
        assert!(view.register().is_none(), "{keys}");
    }
}

/// What is typed behind it was meant for the prompt. Were the prompt not open, an `x` would take a letter out of the
/// code.
#[test]
fn an_operator_followed_by_a_key_that_opens_a_prompt_is_given_up_and_the_prompt_opens() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == normal and prompt == closed\"\nkeys.\"ctrl-a\" = \"add_to_document\"\n";
    for opens in [
        "/",
        ":",
        "space s s",
        "space s p",
        "space t",
        "space n",
        "space a",
        "space f",
        "ctrl-a",
    ] {
        for operator in ["d", "2 d", "c", "y", ">"] {
            let mut desk = Desk::with_mapping(own, VERSION_A);
            desk.press(operator);
            desk.press(opens);
            desk.press("x d d");

            let keys = format!("{operator} {opens}");
            assert_nothing_waits(&desk.view, &keys);
            let line = desk.view.frame().prompt.expect(&keys);
            assert!(line.ends_with("xdd"), "{keys}: {line}");
            assert_eq!(
                (edits_sent(&desk), desk.text().as_str()),
                (vec![], VERSION_A)
            );
            assert!(desk.view.register().is_none(), "{keys}");
        }
    }
}

/// `y` with a motion that goes nowhere, and with an object that is not there or is empty.
#[test]
fn an_operator_with_nothing_to_take_copies_nothing() {
    for (byte, keys) in [
        (1044, "y j"),
        (1044, "y 2 $"),
        (1044, "2 y y"),
        (0, "y k"),
        (0, "y b"),
        (0, "y h"),
        (0, "y 0"),
        (56, "y $"),
        (1028, "y f z"),
        (1028, "y i \""),
        (1044, "y 9 i w"),
    ] {
        let (view, copied) = after(byte, keys);
        assert_eq!(copied, None, "{keys} at {byte}");
        assert_eq!(anchor_and_head(&view), (byte, byte), "{keys} at {byte}");
        assert_nothing_waits(&view, keys);
    }
}

/// The cursor goes into the brackets, and what was copied before is kept.
#[test]
fn an_operator_over_an_empty_object_copies_nothing_and_goes_into_it() {
    for (keys, head_after) in [("y i (", 5), ("y i \"", 8)] {
        let mut view = view_of_blocks(vec![block(1, "ab c() \"\"\n")]);
        press(&mut view, "y l");
        put_the_head_at(&mut view, 3);

        press(&mut view, keys);

        assert_eq!(copied(&view), characters("a"), "{keys}");
        assert_eq!(anchor_and_head(&view), (head_after, head_after), "{keys}");
        assert_nothing_waits(&view, keys);
    }
}

/// The line end of a block's last line goes with a selection that stands on it, but that of the
/// document's last line does not: there is no line below it.
#[test]
fn a_selection_takes_every_line_end_but_the_documents_last() {
    let mut view = view_of_blocks(vec![block(1, "one\n"), block(2, "two\n")]);
    press(&mut view, "v $ y");
    assert_eq!(copied(&view), characters("one\n"));

    press(&mut view, "j v $ y");
    assert_eq!(copied(&view), characters("two"));
}

#[test]
fn copy_with_nothing_covered_cannot_run() {
    let mut view = view_with_mapping("name = \"test\"\n", 20);

    view.run(Action::Copy);

    assert!(view.register().is_none());
    assert_eq!(view.status(), "copy cannot run now");
}

#[test]
fn an_action_by_name_that_cannot_run_gives_up_what_waits() {
    let mut view = view_at(1028);
    press(&mut view, "2 y");

    run(&mut view, "select inside \"");

    assert_nothing_waits(&view, "select");
    assert_eq!(view.status(), "select inside \" cannot run now");
}

/// The keys pressed before an action that is run by name are no start for the next key.
#[test]
fn an_action_by_name_drops_the_pending_keys() {
    let mut view = view_at(1028);
    press(&mut view, "y i");
    assert_eq!(view.pending_keys(), "i");

    run(&mut view, "move right");
    assert_eq!(copied(&view), characters("s"));
    assert_nothing_waits(&view, "move right");

    press(&mut view, "w");
    assert_eq!(anchor_and_head(&view), (1032, 1032));
}

/// Forty `9`s are more than a number can hold. The count is then as large as one can be.
#[test]
fn a_huge_count_goes_as_far_as_there_is_text() {
    let nines = ["9"; 40].join(" ");

    for (keys, byte) in [("j", 1044), ("w", 1044), ("G", 1044), ("k", 0), ("b", 0)] {
        let (view, _) = after(85, &format!("{nines} {keys}"));
        assert_eq!(head(&view), byte, "{keys}");
    }
    for (before, keys, copied) in [
        ("", "y y", lines(5, 38)),
        ("y ", "y", lines(5, 38)),
        ("y ", "a w", None),
        ("y ", "i (", None),
    ] {
        let (view, found) = after(85, &format!("{before}{nines} {keys}"));
        assert_eq!(found, copied, "{before}{keys}");
        assert_eq!(head(&view), 85, "{before}{keys}");
        assert_nothing_waits(&view, keys);
    }
}

/// A view of version A with the built-in mapping and 20 rows of text.
fn view_of_version_a() -> View {
    view_with_mapping(BUILT_IN, 20)
}

/// The same with its cursor at `byte`.
fn view_at(byte: usize) -> View {
    let mut view = view_of_version_a();
    put_the_head_at(&mut view, byte);
    view
}

/// The view at `byte` of version A after `keys`, and what its register holds.
fn after(byte: usize, keys: &str) -> (View, Option<(String, RegisterKind)>) {
    let mut view = view_at(byte);
    press(&mut view, keys);
    let copied = copied(&view);
    (view, copied)
}

fn view_of_blocks(blocks: Vec<WireBlock>) -> View {
    view_of_blocks_with_mapping(BUILT_IN, blocks)
}

/// The register's text and kind.
fn copied(view: &View) -> Option<(String, RegisterKind)> {
    view.register()
        .map(|register| (register.text.clone(), register.kind))
}

fn characters(text: &str) -> Option<(String, RegisterKind)> {
    Some((text.to_string(), Characters))
}

/// Lines `first` to `last` of version A, as a register holds them.
fn lines(first: usize, last: usize) -> Option<(String, RegisterKind)> {
    let text = VERSION_A
        .split_inclusive('\n')
        .skip(first - 1)
        .take(last + 1 - first)
        .collect();
    Some((text, Lines))
}

/// The byte that line `number` of version A starts at, counted from 1.
fn start_of_line(number: usize) -> usize {
    VERSION_A
        .split_inclusive('\n')
        .take(number - 1)
        .map(str::len)
        .sum()
}

fn assert_nothing_waits(view: &View, keys: &str) {
    assert_eq!(view.context("waiting"), Some("nothing"), "{keys}");
    assert_eq!(view.context("count"), Some("none"), "{keys}");
    assert_eq!(view.pending_keys(), "", "{keys}");
}

/// Nothing waits and nothing was copied, and from the first line `j` goes one line down.
fn assert_the_next_keys_find_nothing_waiting(view: &mut View, keys: &str) {
    assert_nothing_waits(view, keys);
    assert_eq!(view.next_effect(), None, "{keys}");
    press(view, "j");
    assert_eq!(head(view), start_of_line(2), "{keys}");
}
