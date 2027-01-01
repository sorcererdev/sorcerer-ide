//! How deep a block is below others is drawn as columns, which are no text.

#![expect(
    clippy::single_range_in_vec_init,
    reason = "a row with one selection has one range of columns"
)]

mod support;

use sorcerer_ide::protocol::messages::{WireBlock, WireRole};
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::by_hand::list_changed;
use support::wrapped::{cursor, in_cells, prose, view_in_cells};
use support::{block, head, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `block` as a note at `depth`.
fn at_depth(depth: usize, block: WireBlock) -> WireBlock {
    let role = WireRole {
        kind: "note".to_string(),
        depth,
        folded: false,
        state: None,
        at: None,
        why: None,
        place: None,
        changed: 0,
        sent: None,
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block
    }
}

fn folded(block: WireBlock) -> WireBlock {
    let role = WireRole {
        folded: true,
        ..*block.role.clone().unwrap()
    };
    WireBlock {
        role: Some(Box::new(role)),
        ..block
    }
}

/// Each row as it is drawn, a header with its text.
fn drawn(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.map(|row| match row {
        Row::Gap => String::new(),
        Row::Header { text, .. } => text,
        Row::Line { runs, .. } => runs.into_iter().map(|run| run.text).collect(),
    })
    .collect()
}

#[test]
fn the_header_and_each_row_begin_further_in_and_have_less_room() {
    let blocks = vec![
        at_depth(0, prose(1, "one two\n")),
        at_depth(1, prose(2, "one two three\n\nx\n")),
    ];
    // In 9 cells the lines of the deeper block have 7.
    let view = view_in_cells(9, blocks);

    let rows = [
        "note",
        "one two",
        "",
        "  note",
        "  one two ",
        "  three",
        "  ",
        "  x",
    ];
    assert_eq!(drawn(&view), rows);
}

#[test]
fn the_cursor_and_a_click_go_by_what_is_drawn() {
    let blocks = vec![
        at_depth(0, prose(1, "ab\n")),
        at_depth(1, prose(2, "abcd\n")),
    ];
    let mut view = view_in_cells(38, blocks);

    for (column, byte) in [(0, 0), (1, 0), (2, 0), (3, 1), (5, 3)] {
        view.take(Input::Click(Pointer { row: 4, column }));
        assert_eq!((head(&view), cursor(&view)), (byte, (4, byte + 2)));
    }
    // Down and up go by the column that is seen, as between any two rows.
    press(&mut view, "0 k");
    assert_eq!(cursor(&view), (1, 1));
}

/// A tab runs to the next stop of its text, which is 4, 8 and on behind the place where the text begins.
#[test]
fn a_tab_is_as_wide_as_it_is_in_a_block_that_is_under_none() {
    let blocks = vec![
        at_depth(0, prose(1, "a\tb\n")),
        at_depth(1, prose(2, "a\tb\n")),
    ];
    let view = view_in_cells(38, blocks);

    assert_eq!(drawn(&view)[1], "a   b");
    assert_eq!(drawn(&view)[4], "  a   b");
}

#[test]
fn what_is_selected_and_found_is_marked_where_it_is_drawn_and_copied_as_text() {
    let blocks = vec![
        at_depth(0, prose(1, "x\n")),
        at_depth(1, prose(2, "ab cd\n")),
    ];
    let mut view = view_in_cells(38, blocks);

    press(&mut view, "j / c d enter v l");

    let row = view.frame().rows.swap_remove(4);
    let Row::Line {
        selected,
        found_here,
        ..
    } = row
    else {
        panic!("not a line: {row:?}");
    };
    assert_eq!((selected, found_here), (vec![5..7], Some(5..7)));
    press(&mut view, "escape y y");
    assert_eq!(copied(&mut view), Some("ab cd\n".to_string()));
}

/// What the view last gave the clipboard.
fn copied(view: &mut View) -> Option<String> {
    let effects = std::iter::from_fn(|| view.next_effect());
    let texts = effects.filter_map(|effect| match effect {
        Effect::ToClipboard(text) => Some(text),
        _ => None,
    });
    texts.last()
}

/// The core gives a block in full that has another depth, and its text is the same.
#[test]
fn a_block_that_comes_out_is_broken_for_the_room_it_has_then() {
    let under = prose(2, "one two three\n");
    let blocks = vec![at_depth(0, prose(1, "x\n")), at_depth(1, under.clone())];
    let mut view = view_in_cells(13, blocks);
    assert_eq!(drawn(&view)[4..], ["  one two ", "  three"]);

    view.take(list_changed(1, &[2], vec![at_depth(0, under)]));

    assert_eq!(drawn(&view), ["note", "one two three"]);
}

/// Whatever a list says, no block is more than one deeper than that above it.
#[test]
fn a_depth_with_nothing_above_it_is_drawn_as_it_is_read() {
    let blocks = vec![at_depth(3, prose(1, "a\n")), at_depth(3, prose(2, "b\n"))];
    let view = view_in_cells(38, blocks);

    assert_eq!(drawn(&view), ["note", "a", "", "  note", "  b"]);
}

/// At most a third of the window, so that the text has room also in the narrowest one.
#[test]
fn a_block_that_is_very_deep_keeps_room_for_its_text() {
    let deep = (0..12).map(|depth| at_depth(depth, prose(depth as u64 + 1, "abcdef\n")));
    let mut view = view_of_blocks_with_mapping(BUILT_IN, deep.collect());
    view.take(Input::Resize { rows: 200 });
    assert!(drawn(&view).contains(&format!("{}abcdef", " ".repeat(22))));

    // 12 columns.
    view.take(in_cells(10));
    assert_eq!(*drawn(&view).last().unwrap(), "    abcdef");
    for cells in 1..6 {
        view.take(in_cells(cells));
        let text: String = drawn(&view).concat();
        assert_eq!(text.replace(' ', "").matches("abcdef").count(), 12);
    }
}

#[test]
fn the_header_of_a_folded_block_ends_with_a_sign() {
    let block = folded(at_depth(0, block(1, "a\n")));
    let unsaved = WireBlock {
        unsaved: true,
        ..block.clone()
    };

    assert_eq!(drawn(&view_in_cells(38, vec![block]))[0], "note  ▸");
    let header = &drawn(&view_in_cells(38, vec![unsaved]))[0];
    assert_eq!(header, "note  unsaved  ▸");
}
