//! A line that is longer than the window is drawn on several rows: what is on each, and the places on them.

#![expect(
    clippy::single_range_in_vec_init,
    reason = "a row with one selection has one range of columns"
)]

mod support;

use std::iter::repeat_with;
use std::ops::Range;

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::color::colors::{Color, NoColors};
use sorcerer_ide_view::color::grammar_colors::GrammarColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::layout::{Arrival, DocumentLayout};
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::to_review::Margin;
use sorcerer_ide_view::view::View;
use support::by_hand::{list_changed, lost};
use support::recording_link::WAIT;
use support::wrapped::{TWO_LINES, cursor, drawn, in_cells, prose, view_in_cells};
use support::{
    A_PATH, Chance, Desk, SYSTEM_CLOCK_PATH, TestCore, block, head, press, put_the_head_at, run,
};

const CODE: &str = "    let now = clock.now() + one_hour;\nx\n";

/// The columns of each row of text that are selected.
fn selected(view: &View) -> Vec<Vec<Range<usize>>> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line { selected, .. } => Some(selected),
        _ => None,
    })
    .collect()
}

/// The number of the line and the mark of each row of text.
fn margins(view: &View) -> Vec<(usize, Margin)> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Line { line, margin, .. } => Some((line, margin)),
        _ => None,
    })
    .collect()
}

/// `count` words, `w1` and on, on one line.
fn words(count: usize) -> String {
    let words: Vec<String> = (1..=count).map(|word| format!("w{word}")).collect();
    words.join(" ")
}

// --- What is drawn ----------------------------------------------------------------------------------

#[test]
fn a_long_line_goes_on_in_the_next_row_and_the_text_has_no_line_end() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    assert_eq!(drawn(&view), ["#", "one two ", "three ", "four", "five"]);
    let lines: Vec<usize> = margins(&view).iter().map(|(line, _)| *line).collect();
    assert_eq!(lines, [1, 1, 1, 2], "the numbers are those of the file");
    assert_eq!(view.blocks()[0].text, TWO_LINES);
    assert_eq!(view.next_request(), None);
}

#[test]
fn the_rows_of_code_that_go_on_are_drawn_further_in() {
    let view = view_in_cells(20, vec![block(1, CODE)]);

    let rows = [
        "#",
        "    let now = ",
        "      clock.now() + ",
        "      one_hour;",
        "x",
    ];
    assert_eq!(drawn(&view), rows);
}

/// The block hides four blanks, and what is hidden takes no cell of the row and none of the hang.
#[test]
fn a_block_that_hides_its_indentation_wraps_what_is_drawn() {
    let view = view_in_cells(16, vec![block(1, "    let now = clock.now();\n    x\n")]);

    assert_eq!(drawn(&view), ["#", "let now = ", "  clock.now();", "x"]);
    assert_eq!(cursor(&view), (1, 0));
}

#[test]
fn colors_go_on_over_a_break() {
    let blocks = [block(1, "let a = \"one two three\";\n")];
    let nothing = DocumentLayout::default();
    let layout = DocumentLayout::after(
        nothing,
        &blocks,
        Arrival::FromElsewhere,
        &GrammarColors::new(),
    );

    let rows = layout
        .in_columns(18, &blocks)
        .rows(&blocks, 0, 9, &[], None, None);

    let of_the_text = |row: &Row| match row {
        Row::Line { runs, .. } => {
            let of_it = runs.iter().filter(|run| run.color == Color::Text);
            of_it.map(|run| run.text.clone()).collect::<String>()
        }
        _ => String::new(),
    };
    let texts: Vec<String> = rows.iter().map(of_the_text).collect();
    assert_eq!(texts, ["", "\"one two ", "three\""]);
}

#[test]
fn the_bar_is_on_every_row_and_a_stroke_on_one() {
    let to_review = WireBlock {
        to_review: vec![(1, 1)],
        taken_out: vec![2, 3],
        ..prose(1, "one two three four\nfive six seven\n")
    };
    let taken_out_below = WireBlock {
        taken_out: vec![3],
        ..to_review.clone()
    };
    let bar = (1, Margin::ToReview);
    let (none, above) = ((2, Margin::Nothing), (2, Margin::TakenOutAbove));
    let below = (2, Margin::TakenOutBelow);

    let with_one_above = view_in_cells(7, vec![to_review]);
    let with_one_below = view_in_cells(7, vec![taken_out_below]);

    assert_eq!(margins(&with_one_above), [bar, bar, bar, above, none, none]);
    assert_eq!(margins(&with_one_below), [bar, bar, bar, none, none, below]);
}

#[test]
fn a_lost_block_wraps_the_text_it_kept() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES), prose(2, "x\n")]);

    view.take(lost(1, 1));
    assert_eq!(drawn(&view)[..4], ["#", "one two ", "three ", "four"]);
    view.take(in_cells(11));

    assert_eq!(drawn(&view)[..4], ["#", "one two ", "three four", "five"]);
}

/// The new name is that of a file of code, whose rows hang.
#[test]
fn a_block_with_another_name_is_broken_for_that() {
    let mut view = view_in_cells(10, vec![prose(1, TWO_LINES)]);
    let renamed = WireBlock {
        file: "notes.rs".to_string(),
        ..prose(1, TWO_LINES)
    };

    view.take(list_changed(1, &[1], vec![renamed]));

    assert_eq!(
        drawn(&view),
        ["#", "one two ", "  three ", "  four", "five"]
    );
}

// --- Places -----------------------------------------------------------------------------------------

/// Each place of a random text that a cursor can be at, over two blocks and in many widths.
#[test]
fn every_place_and_its_position_give_each_other_back() {
    let mut chance = Chance(64);
    for _ in 0..200 {
        let texts = [some_text(&mut chance), some_text(&mut chance)];
        let blocks = [prose(1, &texts[0]), block(2, &texts[1])];
        let nothing = DocumentLayout::default();
        let layout = DocumentLayout::after(nothing, &blocks, Arrival::FromElsewhere, &NoColors)
            .in_columns(3 + chance.below(30), &blocks);
        let text = layout.text(&blocks);

        for block in &blocks {
            for (byte, _) in block.text.char_indices() {
                let position = Position {
                    block: block.number,
                    byte,
                };
                if text.nearest(position) != Some(position) {
                    continue;
                }
                let place = text.place_of(position).unwrap();
                assert_eq!(text.nearest_to_place(place), Some(position), "{texts:?}");
                let row = text.text_row(place.row).unwrap();
                assert_eq!(row.byte_at(row.column_of(byte)), byte, "{texts:?}");
            }
        }
    }
}

/// Up to eight lines of up to 60 characters.
fn some_text(chance: &mut Chance) -> String {
    let characters = ['a', 'b', '(', ' ', ' ', '\t', 'é', '日'];
    let lines = 1 + chance.below(8);
    let line = |chance: &mut Chance| {
        let length = chance.below(60);
        repeat_with(|| characters[chance.below(characters.len())])
            .take(length)
            .chain(['\n'])
            .collect::<String>()
    };
    repeat_with(|| line(chance)).take(lines).collect()
}

#[test]
fn the_cursor_at_a_break_is_on_the_row_that_begins_there() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    for _ in 0..7 {
        press(&mut view, "l");
    }
    assert_eq!((head(&view), cursor(&view)), (7, (1, 7)), "on the blank");
    press(&mut view, "l");

    assert_eq!((head(&view), cursor(&view)), (8, (2, 0)));
}

#[test]
fn a_click_past_a_row_goes_to_its_last_character() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    for (row, expected) in [(1, 7), (2, 13), (3, 17), (4, 22)] {
        view.take(Input::Click(Pointer { row, column: 40 }));
        assert_eq!((row, head(&view)), (row, expected));
    }
}

#[test]
fn a_click_in_the_hang_goes_to_the_rows_first() {
    let mut view = view_in_cells(20, vec![block(1, CODE)]);

    for column in [0, 5, 6] {
        view.take(Input::Click(Pointer { row: 2, column }));
        assert_eq!((head(&view), cursor(&view)), (14, (2, 6)), "{column}");
    }
}

// --- Selections and matches -------------------------------------------------------------------------

/// Only the last row has the column of the line end, and no hang is selected.
#[test]
fn a_selection_over_a_break_is_in_both_rows() {
    let mut view = view_in_cells(20, vec![block(1, CODE)]);

    press(&mut view, "V");
    assert_eq!(
        selected(&view),
        [vec![0..14], vec![6..20], vec![6..16], vec![]]
    );
    press(&mut view, "escape 0 w w v w w");

    let expected = [vec![8..14], vec![6..7], vec![], vec![]];
    assert_eq!(
        selected(&view),
        expected,
        "from the `now` to the `c` of `clock`"
    );
}

/// `two three` begins on the first row and ends on the second.
#[test]
fn a_match_over_a_break_is_marked_in_both_rows() {
    let mut view = view_in_cells(7, vec![prose(1, &TWO_LINES.repeat(2))]);

    press(&mut view, "/ t w o space t h r e e enter");
    let found: Vec<_> = view
        .frame()
        .rows
        .into_iter()
        .filter_map(|row| match row {
            Row::Line {
                found, found_here, ..
            } => Some((found, found_here)),
            _ => None,
        })
        .collect();

    assert_eq!(head(&view), 4);
    assert_eq!(found[0], (vec![4..8], Some(4..8)));
    assert_eq!(found[1], (vec![0..5], Some(0..5)));
    assert_eq!(found[2], (vec![], None));
    assert_eq!(found[4], (vec![4..8], None), "the next match");
    assert_eq!(found[5], (vec![0..5], None));
}

// --- The window -------------------------------------------------------------------------------------

/// A block of 30 lines of 40 words, about 15 rows each in 11 cells.
fn view_of_long_lines() -> View {
    let text = format!("{}\n", words(40)).repeat(30);
    let mut view = view_in_cells(11, vec![prose(1, &text)]);
    press(&mut view, "1 0 G w w w w w w w w w w w w");
    view.take(Input::Wheel { rows: 4 });
    view
}

#[test]
fn a_new_width_leaves_the_cursors_row_where_it_was() {
    let mut view = view_of_long_lines();
    let scrolled = view.frame().scrolled;
    let (row, _) = cursor(&view);
    assert!((2..18).contains(&row), "{row}");

    for cells in [30, 9, 40, 11] {
        view.take(in_cells(cells));

        assert_eq!(cursor(&view).0, row, "{cells}");
        assert_eq!(view.frame().scrolled, scrolled, "nobody scrolled");
    }
}

#[test]
fn a_new_width_leaves_the_first_row_with_the_cursor_out_of_sight() {
    let mut view = view_of_long_lines();
    view.take(Input::Wheel { rows: 60 });
    let scrolled = view.frame().scrolled;
    assert_eq!(view.frame().cursor, None);
    let first_word = |view: &View| drawn(view)[1].split(' ').next().unwrap().to_string();
    let line = margins(&view)[0].0;
    let before = first_word(&view);

    view.take(in_cells(30));

    let row = &drawn(&view)[1];
    assert!(
        row.split(' ').any(|word| word == before),
        "{before}: {row:?}"
    );
    assert_eq!(margins(&view)[0].0, line);
    assert_eq!(view.frame().scrolled, scrolled);
}

/// 30 lines of 30 words that differ, so that no two rows are drawn alike.
fn lines_that_differ() -> Vec<WireBlock> {
    let lines = (1..=30).map(|line| format!("L{line} {}\n", words(30)));
    vec![prose(1, &lines.collect::<String>())]
}

/// In 150 cells the document is short, and the window cannot stand as far above the cursor's line as it did.
#[test]
fn a_width_there_and_back_shows_the_same_rows_again() {
    let mut view = view_in_cells(40, lines_that_differ());
    press(&mut view, "4 G");
    let before = drawn(&view);

    view.take(in_cells(150));
    assert_ne!(drawn(&view), before);
    view.take(in_cells(40));

    assert_eq!(drawn(&view), before);
}

#[test]
fn many_small_widths_there_and_back_show_the_same_rows_with_the_cursor_out_of_sight() {
    let mut view = view_in_cells(40, lines_that_differ());
    view.take(Input::Wheel { rows: 34 });
    let before = drawn(&view);
    assert_eq!(view.frame().cursor, None);

    for cells in (25..40).rev().chain(26..=40) {
        view.take(in_cells(cells));
    }

    assert_eq!(drawn(&view), before);
}

/// As when a corner of the window is dragged: the width and the height change by turns.
#[test]
fn a_width_and_a_height_there_and_back_show_the_same_rows_again() {
    for keys in ["4 G", "1 5 G"] {
        let mut view = view_in_cells(40, lines_that_differ());
        press(&mut view, keys);
        let before = drawn(&view);

        for step in (0..15).chain((0..15).rev()) {
            view.take(in_cells(40 + 5 * step));
            view.take(Input::Resize { rows: 20 - step });
        }

        assert_eq!(drawn(&view), before, "{keys}");
    }
}

/// What moves the window in between is where the next width begins from.
#[test]
fn a_width_holds_what_a_person_scrolled_to_since() {
    let mut view = view_in_cells(40, lines_that_differ());
    view.take(Input::Wheel { rows: 34 });
    view.take(in_cells(30));
    view.take(Input::Wheel { rows: 7 });
    let before = drawn(&view);

    view.take(in_cells(60));
    view.take(in_cells(30));

    assert_eq!(drawn(&view), before);
}

/// The view settles, and its window then tells its size: the block to show is still at the top.
#[test]
fn a_window_that_opens_on_a_block_begins_with_it() {
    let core = TestCore::with_version_a();
    core.add_at_the_bottom(
        SYSTEM_CLOCK_PATH,
        "fn the_system_clock_gives_a_time_after_this_code_was_written() {",
    );
    core.add_at_the_bottom(A_PATH, "fn now(&self) -> SystemTime {");
    let mut view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(NoColors),
        default_mapping(),
    );
    settle(&mut view, &core.watching_main(), WAIT).unwrap();

    view.take(in_cells(12));
    view.take(Input::Resize { rows: 3 });

    let frame = view.frame();
    let is_of_it = |row: &Row| matches!(row, Row::Header { text, .. } if text.starts_with(A_PATH));
    assert!(is_of_it(&frame.rows[0]), "{:?}", frame.rows);
    assert_eq!(cursor(&view), (1, 0));
}

#[test]
fn a_line_longer_than_the_window_can_be_scrolled_through() {
    let mut view = view_in_cells(11, vec![prose(1, &words(200))]);
    let mut seen: Vec<String> = Vec::new();

    for _ in 0..200 {
        seen.extend(drawn(&view)[1..].iter().cloned());
        view.take(Input::Wheel { rows: 1 });
    }
    seen.dedup();
    let all = seen.join(" ");

    for word in 1..=200 {
        let word = format!("w{word}");
        assert!(all.split(' ').any(|seen| seen == word), "{word}");
    }
    assert!(drawn(&view).last().unwrap().ends_with("w200"));
}

/// The window begins in the middle of a long line, and does so again.
#[test]
fn a_search_given_up_in_a_long_line_goes_back_to_its_row() {
    let mut view = view_in_cells(11, vec![prose(1, &words(400))]);
    view.take(Input::Wheel { rows: 57 });
    let before = view.frame();

    press(&mut view, "/ w 3 9 9");
    assert_ne!(view.frame().rows, before.rows);
    press(&mut view, "escape");

    assert_eq!(view.frame().rows, before.rows);
    assert_eq!(view.frame().scrolled, before.scrolled);
}

// --- Typing -----------------------------------------------------------------------------------------

#[test]
fn typing_moves_a_word_to_the_next_row() {
    let mut desk = Desk::on_text("one two\nx\n");
    desk.view.take(in_cells(7));
    assert_eq!(drawn(&desk.view), ["#", "one two", "x"]);

    desk.press("A s");
    assert_eq!(drawn(&desk.view), ["#", "one ", "twos", "x"]);
    assert_eq!(cursor(&desk.view), (2, 4));
    desk.press("backspace");

    assert_eq!(drawn(&desk.view), ["#", "one two", "x"]);
    assert_eq!(desk.text(), "one two\nx\n");
}

/// What a core answers has the lines broken again, and so has another block that comes.
#[test]
fn a_block_that_comes_later_is_wrapped_too() {
    let mut view = view_in_cells(7, vec![prose(1, "x\n")]);

    view.take(list_changed(1, &[1, 2], vec![prose(2, TWO_LINES)]));

    assert_eq!(
        drawn(&view)[3..],
        ["#", "one two ", "three ", "four", "five"]
    );
}

/// `J` and `dd` are of the line, on whatever row of it the cursor is.
#[test]
fn an_edit_of_a_line_is_of_all_its_rows() {
    let mut desk = Desk::on_text(TWO_LINES).at(10);
    desk.view.take(in_cells(7));

    desk.press("d d");

    assert_eq!(desk.text(), "five\n");
    assert_eq!(head(&desk.view), 2, "at the column it had in its row");
}

#[test]
fn without_a_width_a_long_line_is_one_row() {
    let text = format!("{}\nx\n", words(300));
    let mut view =
        support::view_of_blocks_with_mapping(support::wrapped::BUILT_IN, vec![prose(1, &text)]);
    put_the_head_at(&mut view, 900);

    assert_eq!(drawn(&view).len(), 3);
    assert_eq!(cursor(&view), (1, 900));
    run(&mut view, "move down");
    assert_eq!(cursor(&view).0, 2);
}
