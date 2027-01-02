//! Views of a narrow window, in which the lines take more than one row.

use sorcerer_ide::protocol::messages::WireBlock;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::documents::{block, view_of_blocks_with_mapping};

pub const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// `one two three four` in 7 cells has the rows `one two `, `three ` and `four`, and `five` is a line of one.
pub const TWO_LINES: &str = "one two three four\nfive\n";

/// A block of a file of no language, whose rows all begin at the indentation of their line.
pub fn prose(number: u64, text: &str) -> WireBlock {
    WireBlock {
        file: format!("notes-{number}.txt"),
        ..block(number, text)
    }
}

/// A view of `blocks` with 20 rows of text, in a window that has `cells` cells for a row. The cursor is at the
/// start of the first block.
pub fn view_in_cells(cells: usize, blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    view.take(in_cells(cells));
    view
}

/// Tells the view a window in which a row has `cells` cells: two of its columns are spare.
pub fn in_cells(cells: usize) -> Input {
    Input::Width { columns: cells + 2 }
}

/// The rows of the frame as they are drawn. A header is `#`, and a gap is empty.
pub fn drawn(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.map(|row| match row {
        Row::Gap | Row::Doing { .. } => String::new(),
        Row::Header { .. } => "#".to_string(),
        Row::Line { runs, .. } => runs.into_iter().map(|run| run.text).collect(),
    })
    .collect()
}

/// The row of the window and the column that the cursor is drawn at.
pub fn cursor(view: &View) -> (usize, usize) {
    let cursor = view.frame().cursor.expect("the cursor is in the window");
    (cursor.row, cursor.column)
}
