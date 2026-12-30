//! The marks in the margin: which lines agents wrote and no person has reviewed, what a person's keys do to them
//! before the core says it, and the way from one such place to the next.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireRowSeen,
};
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::to_review::Margin;
use sorcerer_ide_view::view::View;
use support::by_hand::{block_after, change, list_changed, lost, pushed, replacing, typed};
use support::{
    A_PATH, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, block, press, run, view_of_blocks_with_mapping,
};

const FN_NOW: &str = "fn now(&self) -> SystemTime {";

const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// The one line of the system clock that an agent changes here.
const START_OF_2026: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// `now` with two lines in place of its one, line 36.
const NOW_WITH_A_NOTE: &str =
    "fn now(&self) -> SystemTime {\n        // The time it was set to.\n        self.time()\n    }";

/// Where `self.time` begins on line 36.
const LINE_36: usize = 1028;

/// What an edit is, the bytes it takes, the text it puts there, and the lines that are marked after it.
type Case = (&'static str, (usize, usize), &'static str, &'static [usize]);

// --- What the tests see and do ---------------------------------------------------------------------

/// The marked lines of the frame, by their numbers in the file, top first.
fn marked(view: &View) -> Vec<(usize, Margin)> {
    let rows = view.frame().rows.into_iter();
    let marks = rows.filter_map(|row| match row {
        Row::Line { line, margin, .. } => Some((line, margin)),
        _ => None,
    });
    marks
        .filter(|(_, margin)| *margin != Margin::Nothing)
        .collect()
}

fn to_review(lines: &[usize]) -> Vec<(usize, Margin)> {
    lines.iter().map(|line| (*line, Margin::ToReview)).collect()
}

/// The lines of the frame as they are drawn.
fn drawn(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line { runs, .. } => Some(runs.into_iter().map(|run| run.text).collect()),
        _ => None,
    })
    .collect()
}

/// A desk whose window shows the whole of version A, in which an agent wrote lines 36 and 37.
fn desk_with_a_note() -> Desk {
    let mut desk = Desk::on_version_a();
    desk.view.take(Input::Resize { rows: 60 });
    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    desk
}

/// The line of the file that the cursor is on.
fn line_of_the_cursor(desk: &Desk) -> usize {
    let head = desk.view.selections()[0].head();
    let mut blocks = desk.view.blocks().iter();
    let block = blocks.find(|block| block.number == head.block).unwrap();
    block.lines.0 + block.text[..head.byte].matches('\n').count()
}

/// The rows to review, as a person reads and then accepts them.
fn rows_of(desk: &Desk) -> Vec<WireRowSeen> {
    match send(&desk.core.protocol, &Request::ToReview).unwrap() {
        Reply::Ok(Answer::ToReview { groups }) => {
            let rows = groups.iter().flat_map(|group| &group.rows);
            rows.filter(|row| row.file != "marks.txt")
                .map(|row| row.as_seen())
                .collect()
        }
        other => panic!("not what is to review: {other:?}"),
    }
}

/// What the core says is to review in the file of [`block`] after change `number`.
fn said(number: u64, lines: &[(usize, usize)], taken_out: &[usize]) -> Input {
    Input::FromCore(Message::Push(Push::ToReview {
        file: "src/a.rs".to_string(),
        change: number,
        lines: lines.to_vec(),
        taken_out: taken_out.to_vec(),
    }))
}

/// A block of the lines `text` with the marks `to_review`, and a window over it.
fn view_with(text: &str, to_review: &[(usize, usize)], taken_out: &[usize]) -> View {
    let block = WireBlock {
        to_review: to_review.to_vec(),
        taken_out: taken_out.to_vec(),
        ..block(1, text)
    };
    view_of_blocks_with_mapping("name = \"test\"\nparent = \"vim\"\n", vec![block])
}

// --- The marks -------------------------------------------------------------------------------------

#[test]
fn the_lines_that_an_agent_wrote_have_a_bar_and_no_text_moves() {
    let desk = desk_with_a_note();

    assert_eq!(marked(&desk.view), to_review(&[36, 37]));
    let expected: Vec<&str> = desk.view.blocks()[0].text.lines().collect();
    assert_eq!(drawn(&desk.view), expected);
}

#[test]
fn lines_that_were_only_taken_out_are_marked_on_the_line_below() {
    let mut desk = Desk::on_version_a();
    desk.view.take(Input::Resize { rows: 60 });

    let empty = "fn now(&self) -> SystemTime {\n    }";
    desk.core.agent_replaces(A_PATH, FN_NOW, empty);
    desk.take_all_that_is_told();

    assert_eq!(marked(&desk.view), [(36, Margin::TakenOutAbove)]);
}

/// No line is below them, so the last one that is there has the mark, and the keys go to it.
#[test]
fn lines_taken_out_at_the_end_of_the_file_are_marked_on_its_last_line() {
    let mut desk = Desk::on_the_file("fn a() {\n    one();\n}\n\nfn b() {}\n");

    desk.core.agent_takes_out(A_PATH, "fn b() {}");
    desk.take_all_that_is_told();

    assert_eq!(marked(&desk.view), [(3, Margin::TakenOutBelow)]);
    assert_eq!(desk.view.frame().status, "main  1 block  1 to review");
    desk.press("] c");
    assert_eq!(line_of_the_cursor(&desk), 3);
}

/// Lines 1 and 2 are one block, and 3 and 4 another. Agents took lines out between the two.
#[test]
fn lines_taken_out_between_two_blocks_are_one_place() {
    let upper = |taken_out: &[usize]| WireBlock {
        taken_out: taken_out.to_vec(),
        ..block(1, "one\ntwo\n")
    };
    let lower = |state: &str| WireBlock {
        lines: (3, 4),
        taken_out: vec![3],
        state: state.to_string(),
        ..block(2, "six\nten\n")
    };
    let of = |blocks| view_of_blocks_with_mapping("name = \"test\"\nparent = \"vim\"\n", blocks);

    let both = of(vec![upper(&[3]), lower("shown")]);
    assert_eq!(marked(&both), [(3, Margin::TakenOutAbove)]);
    assert_eq!(both.frame().status, "main  2 blocks  1 to review");

    // Nothing shows line 3 as it is now, so the block above it has the mark.
    for view in [of(vec![upper(&[3])]), of(vec![upper(&[3]), lower("lost")])] {
        assert_eq!(marked(&view), [(2, Margin::TakenOutBelow)]);
        assert!(view.frame().status.ends_with("  1 to review"));
    }
}

/// A line has one mark, and what is marked with it is one place.
#[test]
fn lines_taken_out_below_a_line_with_a_mark_are_one_place_with_it() {
    let below_a_bar = view_with("one\ntwo\n", &[(1, 2)], &[3]);
    assert_eq!(marked(&below_a_bar), to_review(&[1, 2]));
    assert_eq!(below_a_bar.frame().status, "main  1 block  1 to review");

    let around_a_line = view_with("one\n", &[], &[1, 2]);
    assert_eq!(marked(&around_a_line), [(1, Margin::TakenOutAbove)]);
    assert_eq!(around_a_line.frame().status, "main  1 block  1 to review");
}

#[test]
fn a_window_that_opens_later_has_the_marks_with_the_document() {
    let mut desk = desk_with_a_note();

    desk.lose_the_connection();
    desk.connect_again();

    assert_eq!(marked(&desk.view), to_review(&[36, 37]));
}

#[test]
fn a_letter_takes_the_bar_of_its_line_away_and_an_undo_brings_it_back() {
    let mut desk = desk_with_a_note();
    run(&mut desk.view, "move next_to_review");

    desk.press("j x");
    assert_eq!(marked(&desk.view), to_review(&[36]));
    desk.take_all_that_is_told();
    assert_eq!(marked(&desk.view), to_review(&[36]));

    desk.press("u");
    desk.take_all_that_is_told();
    assert_eq!(marked(&desk.view), to_review(&[36, 37]));
}

/// The reply to a key comes before the core says what is to review after it. The marks are right in that moment too.
#[test]
fn the_marks_go_through_a_key_with_nothing_said_of_them_yet() {
    let cases: [Case; 6] = [
        ("a line opened above", (0, 0), "new\n", &[3, 4]),
        ("a letter in a marked line", (4, 4), "x", &[3]),
        ("a letter in the line above", (1, 1), "x", &[2, 3]),
        ("a line opened between the two", (8, 8), "new\n", &[2, 4]),
        ("the first of them taken out", (4, 8), "", &[2]),
        ("a letter below", (12, 12), "x", &[2, 3]),
    ];
    for (what, range, text, expected) in cases {
        let mut view = view_with("one\ntwo\nsix\nten\n", &[(2, 3)], &[]);

        view.take(pushed(replacing(1, range, text)));

        assert_eq!(marked(&view), to_review(expected), "{what}");
    }
}

#[test]
fn a_place_where_lines_went_moves_with_its_line_and_goes_when_that_goes() {
    let cases: [Case; 4] = [
        ("a line opened above", (0, 0), "new\n", &[4]),
        ("a letter in the line below it", (8, 8), "x", &[3]),
        ("the lines around it taken out", (4, 12), "", &[]),
        ("a letter in the line above it", (4, 4), "x", &[3]),
    ];
    for (what, range, text, expected) in cases {
        let mut view = view_with("one\ntwo\nsix\nten\n", &[], &[3]);

        view.take(pushed(replacing(1, range, text)));

        let expected = expected.iter().map(|line| (*line, Margin::TakenOutAbove));
        assert_eq!(marked(&view), expected.collect::<Vec<_>>(), "{what}");
    }
}

/// Lines 29 to 31 above the block at line 35 are an agent's. Once 4 lines above it go, the block begins at line 31.
#[test]
fn a_mark_above_a_block_that_moves_up_is_on_no_line_of_it() {
    let below = WireBlock {
        lines: (35, 37),
        to_review: vec![(29, 31), (36, 36)],
        taken_out: vec![32],
        ..block(1, "one\ntwo\nsix\n")
    };
    let mut view = view_of_blocks_with_mapping("name = \"test\"\nparent = \"vim\"\n", vec![below]);

    view.take(pushed(WireBlockChange {
        edits: Vec::new(),
        lines: (31, 33),
        ..change(1, 0, "")
    }));

    assert_eq!(marked(&view), to_review(&[32]));
}

/// An `Accept` elsewhere can have the review ahead of the documents: what it says is of a text that this window does
/// not have yet. No bar is put on a line of the older text, nor on one of the newer that has none.
#[test]
fn what_is_said_of_a_change_that_has_not_come_marks_no_line_of_the_text_before_it() {
    let mut view = view_with("one\ntwo\nsix\n", &[(2, 2)], &[]);

    view.take(said(1, &[(1, 1)], &[]));
    assert_eq!(marked(&view), []);

    view.take(pushed(change(1, 0, "new\n")));
    assert_eq!(marked(&view), []);

    view.take(said(1, &[(1, 1)], &[]));
    assert_eq!(marked(&view), to_review(&[1]));
}

#[test]
fn what_is_said_of_a_change_before_the_last_one_is_passed_over() {
    let mut view = view_with("one\ntwo\nsix\n", &[(2, 2)], &[]);
    press(&mut view, "i x");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, 0, "x"), change(2, 0, "new\n")]));

    view.take(said(1, &[(1, 2)], &[]));
    assert_eq!(marked(&view), to_review(&[3]));

    view.take(said(2, &[(2, 3)], &[]));
    assert_eq!(marked(&view), to_review(&[2, 3]));
}

/// All was accepted in another window while a key of this one was under way: the reply to the key comes first, and
/// after it nothing more is said of the file, as nothing is to review in it.
#[test]
fn that_nothing_is_left_to_review_holds_after_a_later_change_too() {
    let mut view = view_with("one\ntwo\nsix\n", &[(2, 2)], &[]);
    press(&mut view, "i x");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, 0, "x")]));

    view.take(said(0, &[], &[]));

    assert_eq!(marked(&view), []);
}

#[test]
fn a_block_that_comes_and_one_whose_file_goes_have_the_marks_of_their_text() {
    let mut view = view_with("one\ntwo\n", &[(2, 2)], &[]);

    view.take(lost(1, 1));
    assert_eq!(marked(&view), [], "nothing says which lines it has now");

    let new = WireBlock {
        number: 2,
        to_review: vec![(1, 1)],
        ..block_after(1, "six\n")
    };
    view.take(list_changed(2, &[2], vec![new]));
    assert_eq!(marked(&view), to_review(&[1]));
}

/// The core gives the marks by the lines of the file, and a block shows some of those.
#[test]
fn each_block_marks_the_lines_it_shows() {
    let mut desk = Desk::on_nodes(&[FN_AT, FN_NOW]);
    desk.view.take(Input::Resize { rows: 60 });

    desk.core.agent_replaces(A_PATH, FN_NOW, NOW_WITH_A_NOTE);
    desk.take_all_that_is_told();
    assert_eq!(marked(&desk.view), to_review(&[36, 37]));

    // Two lines more in the block above, by a person: the marks of the other move with its text.
    desk.press("o / / space a enter b escape");
    assert_eq!(marked(&desk.view), to_review(&[38, 39]));
    desk.take_all_that_is_told();
    assert_eq!(marked(&desk.view), to_review(&[38, 39]));
}

#[test]
fn a_function_that_is_divided_off_takes_its_bars_along() {
    let mut desk = Desk::on_nodes(&[FN_NOW]);
    desk.view.take(Input::Resize { rows: 60 });

    let two = "fn now(&self) -> SystemTime {\n        self.time\n    }\n\n    fn later(&self) {}";
    desk.core.agent_replaces(A_PATH, FN_NOW, two);
    desk.take_all_that_is_told();

    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(marked(&desk.view), to_review(&[38, 39]));
}

#[test]
fn an_accepted_row_leaves_no_bar() {
    let mut desk = desk_with_a_note();

    let rows = rows_of(&desk);
    send(&desk.core.protocol, &Request::Accept { rows }).unwrap();
    desk.take_all_that_is_told();

    assert_eq!(marked(&desk.view), []);
    assert_eq!(desk.view.frame().status, "main  1 block");
}

// --- From one place to the next --------------------------------------------------------------------

/// Version A and the system clock, each a block, with lines 36 and 37 of the one and a line of the other to review.
fn desk_with_two_places() -> Desk {
    let mut desk = desk_with_a_note();
    let first_line = SYSTEM_CLOCK.lines().next().unwrap();
    desk.core.add_at_the_bottom(SYSTEM_CLOCK_PATH, first_line);
    desk.core
        .agent_replaces(SYSTEM_CLOCK_PATH, START_OF_2026, "const START: u64 = 1;");
    desk.take_all_that_is_told();
    desk
}

#[test]
fn the_status_row_ends_with_the_number_of_places_to_review() {
    assert_eq!(Desk::on_version_a().view.frame().status, "main  1 block");
    assert_eq!(
        desk_with_a_note().view.frame().status,
        "main  1 block  1 to review"
    );
    assert_eq!(
        desk_with_two_places().view.frame().status,
        "main  2 blocks  2 to review"
    );
}

#[test]
fn a_question_stands_alone_on_the_status_row() {
    let mut desk = desk_with_a_note();

    desk.press("] c");
    desk.press("space d");

    let status = desk.view.frame().status;
    assert!(status.ends_with("y/n"), "{status}");
}

#[test]
fn the_keys_go_from_one_place_to_the_next_over_the_blocks_and_back() {
    let mut desk = desk_with_two_places();

    desk.press("] c");
    assert_eq!(line_of_the_cursor(&desk), 36);
    assert_eq!(desk.view.selections()[0].head().byte, LINE_36);

    desk.press("] c");
    let in_the_other = desk.view.selections()[0].head();
    assert_ne!(in_the_other.block, 1);

    desk.press("] c");
    assert_eq!(desk.view.selections()[0].head(), in_the_other);
    assert_eq!(
        desk.view.frame().status,
        "no more to review below  2 to review"
    );

    desk.press("[ c");
    assert_eq!(line_of_the_cursor(&desk), 36);
    desk.press("[ c");
    assert_eq!(line_of_the_cursor(&desk), 36);
    assert_eq!(
        desk.view.frame().status,
        "no more to review above  2 to review"
    );
    desk.press("j");
    assert_eq!(desk.view.frame().status, "main  2 blocks  2 to review");
}

#[test]
fn a_count_goes_as_far_as_there_are_places() {
    let mut desk = desk_with_two_places();

    desk.press("9 ] c");

    assert_ne!(desk.view.selections()[0].head().block, 1);
}

#[test]
fn from_inside_a_run_of_lines_the_way_back_is_to_its_first() {
    let mut desk = desk_with_two_places();

    desk.press("] c j [ c");

    assert_eq!(line_of_the_cursor(&desk), 36);
}

#[test]
fn no_operator_takes_the_text_up_to_a_place_to_review() {
    let mut desk = desk_with_a_note();
    let before = desk.text();

    desk.press("d ] c");

    assert_eq!(desk.text(), before);
    assert_eq!(desk.view.pending_keys(), "");
}
