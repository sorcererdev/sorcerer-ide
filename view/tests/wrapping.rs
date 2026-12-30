//! Where a long line is broken into rows, and how far in the rows begin that go on with it.

mod support;

use std::iter::repeat_with;
use std::ops::Range;

use sorcerer_ide_view::selections::row_starts::Room;
use support::Chance;
use unicode_width::UnicodeWidthChar;

/// The room of a window that has `cells` cells for a row of `file`: two of its columns are spare.
fn room_of(cells: usize, file: &str) -> Room {
    Room::in_a_window(cells + 2, file)
}

/// The rows of `line`, a line of a file of no language, with `cells` cells for each.
fn rows_in(cells: usize, line: &str) -> Vec<&str> {
    pieces(room_of(cells, "a.txt"), line)
}

fn pieces(room: Room, line: &str) -> Vec<&str> {
    room.rows_of(line).map(|row| &line[row]).collect()
}

#[test]
fn a_line_breaks_after_the_last_blank_that_fits() {
    let line = "one two three four";

    assert_eq!(rows_in(7, line), ["one two ", "three ", "four"]);
    assert_eq!(rows_in(6, line), ["one ", "two ", "three ", "four"]);
    assert_eq!(rows_in(18, line), [line]);
}

#[test]
fn a_word_longer_than_the_row_is_broken_where_it_must_be() {
    let after_a_word = rows_in(10, "see abcdefghijklmnop");
    let alone = rows_in(10, "abcdefghijklmnopqrstuvwxyz");

    assert_eq!(after_a_word, ["see ", "abcdefghij", "klmnop"]);
    assert_eq!(alone, ["abcdefghij", "klmnopqrst", "uvwxyz"]);
}

#[test]
fn the_rows_that_go_on_hang_two_further_in() {
    let line = "    let now = clock.now() + one_hour;";
    let room = room_of(20, "src/a.rs");

    assert_eq!(room.hang_of(line), 6);
    assert_eq!(
        pieces(room, line),
        ["    let now = ", "clock.now() + ", "one_hour;"]
    );
}

#[test]
fn prose_hangs_at_its_indentation() {
    for file in ["notes.md", "notes.txt", "LICENSE"] {
        assert_eq!(room_of(20, file).hang_of("  one two"), 2, "{file}");
        assert_eq!(room_of(20, file).hang_of("one two"), 0, "{file}");
    }
}

#[test]
fn the_hang_is_at_most_half_the_room() {
    let line = " ".repeat(30) + "let now = 1;";

    assert_eq!(room_of(20, "a.rs").hang_of(&line), 10);
    assert_eq!(room_of(1, "a.rs").hang_of("a b"), 0);
}

#[test]
fn wide_characters_take_two_cells() {
    let rows = rows_in(7, "日本語の文章です");

    assert_eq!(rows, ["日本語", "の文章", "です"]);
}

/// The second row begins at column 2, so behind its `b` the tab is one cell wide, and behind `bb` it is four.
#[test]
fn a_tab_goes_to_the_next_stop_of_its_row() {
    let room = room_of(7, "a.rs");

    assert_eq!(pieces(room, "aaaaaa b\tccc"), ["aaaaaa ", "b\tccc"]);
    assert_eq!(pieces(room, "aaaaaa bb\tccc"), ["aaaaaa ", "bb\t", "ccc"]);
}

#[test]
fn a_line_of_blanks_and_an_empty_line_have_rows() {
    assert_eq!(rows_in(4, ""), [""]);
    assert_eq!(
        rows_in(4, &" ".repeat(12)),
        ["     ", "   ", "   ", " "],
        "the rows that go on hang at half the room"
    );
}

#[test]
fn a_window_of_no_columns_has_room_for_one_character() {
    let room = Room::in_a_window(0, "a.rs");

    assert_eq!(pieces(room, "a日b"), ["a", "日", "b"]);
}

#[test]
fn where_no_width_is_known_a_line_is_one_row() {
    let line = "one\ttwo ".repeat(1000);

    assert_eq!(pieces(Room::default(), &line), [line.as_str()]);
}

/// A row of ASCII is broken by looking back for a blank, and any other character by character. With one letter in the
/// place of another of the same width a line takes the second way, and is to break at the same characters.
#[test]
fn the_quick_way_and_the_long_way_break_alike() {
    let mut chance = Chance(64);
    for _ in 0..2000 {
        let line = line_of(&mut chance, &['a', 'b', '-', ' ', ' ']);
        let other: String = line.replace('b', "é");
        let room = room_of(1 + chance.below(40), "a.rs");
        let lengths = |line: &str| {
            let rows = pieces(room, line).into_iter();
            rows.map(|row| row.chars().count()).collect::<Vec<_>>()
        };

        assert_eq!(lengths(&line), lengths(&other), "{room:?} {line:?}");
    }
}

#[test]
fn every_byte_is_in_one_row_and_no_row_is_too_wide() {
    let mut chance = Chance(65);
    for _ in 0..4000 {
        let line = line_of(&mut chance, &['a', 'b', ' ', ' ', '\t', 'é', '日', '😀']);
        let cells = 1 + chance.below(40);
        let room = room_of(cells, "a.rs");
        let rows: Vec<Range<usize>> = room.rows_of(&line).collect();

        assert_eq!((rows[0].start, rows[rows.len() - 1].end), (0, line.len()));
        for pair in rows.windows(2) {
            assert_eq!(pair[0].end, pair[1].start, "{room:?} {line:?}");
        }
        for (index, row) in rows.iter().enumerate() {
            let hang = if index == 0 { 0 } else { room.hang_of(&line) };
            let text = &line[row.clone()];
            let fits = cells_of(text, hang) <= cells
                || cells_of(text.trim_end_matches([' ', '\t']), hang) <= cells
                    && text.ends_with([' ', '\t']);
            let is_one_character = text.chars().count() == 1;
            assert!(fits || is_one_character, "{room:?} {line:?} {text:?}");
            assert!(!text.is_empty() || line.is_empty(), "{room:?} {line:?}");
        }
    }
}

/// A line of up to 120 of these `characters`.
fn line_of(chance: &mut Chance, characters: &[char]) -> String {
    let length = chance.below(120);
    repeat_with(|| characters[chance.below(characters.len())])
        .take(length)
        .collect()
}

/// The cells up to the end of `text`, which is drawn from column `hang` on. A tab goes by the column, and there a
/// wide character is one.
fn cells_of(text: &str, hang: usize) -> usize {
    let (_, cells) = text.chars().fold((hang, hang), |(column, cells), one| {
        if one == '\t' {
            let wide = 4 - column % 4;
            (column + wide, cells + wide)
        } else {
            (column + 1, cells + one.width().unwrap())
        }
    });
    cells
}
