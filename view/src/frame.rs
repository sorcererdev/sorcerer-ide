//! The frame: the rows a window of the view shows, as plain values for the window to paint.

use crate::colour::colours::Colour;

/// A stretch of one line with one colour. Its text has tabs already turned into spaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub colour: Colour,
}

/// One row of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// The row above a block: `src/platform/adapters/fixed_clock.rs  lines 1-38`, with `  unsaved`
    /// and then `  behind`, `  lost` or `  unreadable: <reason>` added when they hold.
    Header { text: String },
    /// One line of a block; `line` is its number in the file, from 1.
    Line { line: usize, runs: Vec<Run> },
}

/// What the window shows: the rows of the document that fit it, and the status row's text.
///
/// With version A of `fixed_clock.rs` shown in a window of 20 rows, the frame holds the header and
/// lines 1 to 19, and its status reads `main  1 block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub rows: Vec<Row>,
    pub status: String,
}
