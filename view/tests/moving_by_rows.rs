//! The keys in lines that take several rows: `j` and `k` go by rows, and what is counted or acted on is lines.
//! In 7 cells `one two three four` has the rows `one two `, `three ` and `four`, which begin at the bytes 0, 8 and
//! 14, and `five` is the line below, at 19.

mod support;

use sorcerer_ide_view::actions::action::Target;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::layout::{Arrival, DocumentLayout};
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::selection::Selection;
use sorcerer_ide_view::selections::targets::{Ground, Steps, position_of};
use sorcerer_ide_view::view::View;
use support::wrapped::{BUILT_IN, TWO_LINES, cursor, drawn, in_cells, prose, view_in_cells};
use support::{Chance, Desk, anchor_and_head, head, press, view_of_blocks_with_mapping};

/// `keys` pressed one by one, and the byte the cursor is at after each.
fn heads_after_each(view: &mut View, keys: &str) -> Vec<usize> {
    let after = |key| {
        press(view, key);
        head(view)
    };
    keys.split(' ').map(after).collect()
}

/// A desk on `text` with the cursor at `byte`, in a window of 7 cells.
fn desk_in_seven_cells(text: &str, byte: usize) -> Desk {
    let mut desk = Desk::on_text(text).at(byte);
    desk.view.take(in_cells(7));
    desk
}

// --- By rows ----------------------------------------------------------------------------------------

#[test]
fn down_and_up_go_a_row_at_a_time() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    assert_eq!(
        heads_after_each(&mut view, "j j j j"),
        [8, 14, 19, 19],
        "and nowhere from the last row"
    );
    assert_eq!(
        heads_after_each(&mut view, "k k k k"),
        [14, 8, 0, 0],
        "and nowhere from the first"
    );
}

/// The gap and the header between two blocks take no step.
#[test]
fn down_and_up_go_over_a_header_and_a_gap() {
    let blocks = vec![prose(1, "one two three\n"), prose(2, "one two three\n")];
    let mut view = view_in_cells(7, blocks);

    press(&mut view, "j j");
    assert_eq!((view.selections()[0].head().block, head(&view)), (2, 0));
    assert_eq!(cursor(&view), (5, 0));
    press(&mut view, "k");

    assert_eq!((view.selections()[0].head().block, head(&view)), (1, 8));
}

/// From the `w` of `two`, at column 5: `three` has a blank there, `four` ends before it.
#[test]
fn the_wanted_column_is_kept_across_short_rows() {
    let text = "one two three four\none two three\n";
    let mut view = view_in_cells(7, vec![prose(1, text)]);

    press(&mut view, "l l l l l");

    assert_eq!(heads_after_each(&mut view, "j j j"), [13, 17, 24]);
    assert_eq!(heads_after_each(&mut view, "k k k"), [17, 13, 5]);
}

#[test]
fn after_the_lines_end_down_goes_to_each_rows_end() {
    let text = "five\none two three four\nfive\n";
    let mut view = view_in_cells(7, vec![prose(1, text)]);

    assert_eq!(
        heads_after_each(&mut view, "$ j j j j"),
        [3, 12, 18, 22, 27]
    );
    assert_eq!(heads_after_each(&mut view, "k k"), [22, 18]);
}

/// The column that was wanted in 100 cells is of a row that is gone in 40.
#[test]
fn after_a_new_width_down_goes_by_the_column_the_cursor_is_drawn_at() {
    let words: Vec<String> = (1..=60).map(|word| format!("w{word}")).collect();
    let text = format!("{}\n", words.join(" ")).repeat(4);
    let mut view = view_in_cells(100, vec![prose(1, &text)]);
    press(&mut view, "7 0 l j");

    view.take(in_cells(40));
    let (row, column) = cursor(&view);
    press(&mut view, "j");

    assert_eq!(cursor(&view), (row + 1, column));
}

#[test]
fn after_a_new_width_the_lines_end_is_still_wanted() {
    let mut view = view_in_cells(100, vec![prose(1, "one two\none two three four\n")]);
    press(&mut view, "$");

    view.take(in_cells(40));
    press(&mut view, "j");

    assert_eq!(head(&view), 25);
}

/// The blanks before a row that goes on are no place for a cursor: from the left edge it goes to the first letter.
#[test]
fn down_goes_past_the_blanks_that_a_row_of_code_begins_with() {
    let code = support::block(1, "x\n    let now = clock.now() + one_hour;\n");
    let mut view = view_in_cells(20, vec![code]);

    press(&mut view, "j j");

    assert_eq!((head(&view), cursor(&view)), (16, (3, 6)));
}

#[test]
fn characters_are_selected_a_row_at_a_time() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    press(&mut view, "l v j");

    assert_eq!(anchor_and_head(&view), (1, 9));
}

#[test]
fn a_half_window_is_counted_in_rows() {
    let text = TWO_LINES.repeat(20);
    let mut view = view_in_cells(7, vec![prose(1, &text)]);
    let row_before = cursor(&view).0;

    press(&mut view, "ctrl-d");

    assert_eq!(view.frame().scrolled, 10);
    assert_eq!(cursor(&view).0, row_before);
    // Ten rows are two times both lines, of 24 bytes, and the first two rows after them.
    assert_eq!(head(&view), 2 * 24 + 14);
}

/// Each from its own row, over the text that the window has.
#[test]
fn each_cursor_goes_down_from_its_own_row() {
    let blocks = [prose(1, TWO_LINES)];
    let nothing = DocumentLayout::default();
    let layout = DocumentLayout::after(nothing, &blocks, Arrival::FromElsewhere, &NoColors)
        .in_columns(9, &blocks);
    let ground = Ground {
        text: layout.text(&blocks),
        count: None,
        steps: Steps::Rows,
        half_window: 10,
    };
    let down_from = |byte| {
        let from = Selection::empty_at(Position { block: 1, byte });
        position_of(&Target::Down, &from, &ground).map(|reached| reached.byte)
    };

    let reached = [1, 9, 15, 20].map(down_from);

    assert_eq!(reached, [Some(9), Some(15), Some(20), None]);
}

// --- By lines ---------------------------------------------------------------------------------------

/// They land on the first row of the line, at the column the cursor was at.
#[test]
fn with_a_count_down_goes_by_lines() {
    let text = "one two three four\none two three four\nfive\n";
    let mut view = view_in_cells(7, vec![prose(1, text)]);

    press(&mut view, "l j");
    assert_eq!(head(&view), 9);
    press(&mut view, "1 j");
    assert_eq!(head(&view), 20);
    press(&mut view, "1 k");
    assert_eq!(head(&view), 1);
    press(&mut view, "2 j");
    assert_eq!(head(&view), 39);
}

#[test]
fn after_the_lines_end_a_count_goes_to_the_ends_of_lines() {
    let mut view = view_in_cells(7, vec![prose(1, &TWO_LINES.repeat(2))]);

    press(&mut view, "$ 2 j");

    assert_eq!(head(&view), 24 + 17);
}

/// `d j` from the middle row of the first line takes that line and the next.
#[test]
fn an_operator_takes_whole_lines_of_the_file() {
    let text = "one two three four\nfive\nsix\nseven\neight\n";
    let mut desk = desk_in_seven_cells(text, 8);

    desk.press("d j");
    assert_eq!(desk.text(), "six\nseven\neight\n");
    desk.press(".");

    assert_eq!(desk.text(), "eight\n");
}

#[test]
fn with_whole_lines_selected_down_takes_the_next_line() {
    let text = "one two three four\nfive\nsix\n";
    let mut desk = desk_in_seven_cells(text, 8);

    desk.press("V j d");

    assert_eq!(desk.text(), "six\n");
}

#[test]
fn zero_and_dollar_are_of_the_line() {
    let mut view = view_in_cells(7, vec![prose(1, TWO_LINES)]);

    assert_eq!(heads_after_each(&mut view, "j $ 0"), [8, 17, 0]);
}

/// The line has more rows than the window, which goes to its end and back.
#[test]
fn the_window_follows_to_the_ends_of_a_long_line() {
    let text = format!("{}end\n", "word ".repeat(100));
    let mut view = view_in_cells(10, vec![prose(1, &text)]);

    press(&mut view, "j $");
    assert_eq!(head(&view), 502);
    assert_eq!(drawn(&view).last().unwrap(), "end");
    press(&mut view, "0");

    assert_eq!(cursor(&view), (1, 0));
}

// --- No width, and a wide one -----------------------------------------------------------------------

/// Where every line fits, keys do the same as in a view that was told no width.
#[test]
fn without_a_width_all_is_as_before() {
    let keys = [
        "j", "k", "l", "h", "w", "b", "e", "$", "0", "3", "2", "ctrl-d", "ctrl-u", "g g", "G", "v",
        "V", "escape",
    ];
    for seed in 1..=20 {
        let mut chance = Chance(seed);
        let text = "fn a() {\n    one(two);\n\n\tthree\n}\n".repeat(10);
        let blocks = vec![prose(1, &text), support::block(2, &text)];
        let mut without = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());
        let mut with = view_of_blocks_with_mapping(BUILT_IN, blocks);
        with.take(Input::Width { columns: 10_000 });

        for _ in 0..60 {
            let key = keys[chance.below(keys.len())];
            press(&mut without, key);
            press(&mut with, key);
            assert_eq!(with.frame(), without.frame(), "seed {seed}, key {key}");
        }
    }
}
