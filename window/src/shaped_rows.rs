#![cfg(target_os = "macos")]
//! The rows shaped in the window's font, and the way between a column and a distance in pixels.
//! Both ways go through the shaped row, never through the width of one character, so a wide
//! character throws neither off.

use gpui::{Hsla, Pixels, Point, ShapedLine, TextRun, Window, font};
use sorcerer_ide_view::input::Pointer;

use crate::frame_element::{FONT_FAMILY, FONT_SIZE, LINE_HEIGHT, PaintedRun};

/// One row shaped in the window's font. A run's length is its text's length in bytes.
pub(crate) fn shaped(runs: &[PaintedRun], window: &Window) -> ShapedLine {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let text_runs: Vec<TextRun> = runs
        .iter()
        .map(|run| TextRun {
            len: run.text.len(),
            font: font(FONT_FAMILY),
            color: run.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        })
        .collect();
    window
        .text_system()
        .shape_line(text.into(), FONT_SIZE, &text_runs, None)
}

pub(crate) fn width_of_a_space(window: &Window) -> Pixels {
    let space = PaintedRun {
        text: " ".to_string(),
        colour: Hsla::default(),
    };
    shaped(&[space], window).width()
}

/// How far from the start of `line` the character at `column` is drawn. The column after the last
/// character is where the line ends, and each one after that is a `space` further: a line of 17
/// characters with its line end selected ends at column 18, one space past its text.
///
/// The line's tabs are already spaces, so each character is one column.
pub(crate) fn x_of_column(line: &ShapedLine, column: usize, space: Pixels) -> Pixels {
    match line.text.char_indices().nth(column) {
        Some((byte, _)) => line.x_for_index(byte),
        None => {
            let past_the_end = column - line.text.chars().count();
            line.width() + space * past_the_end as f32
        }
    }
}

/// The column of the character drawn over `x`, or the one after the last character when `x` is
/// past the end of `line`. On `日本語` every `x` within the second character gives column 1, also
/// one that is nearer to the third.
fn column_at(line: &ShapedLine, x: Pixels) -> usize {
    let byte = line.index_for_x(x).unwrap_or(line.text.len());
    line.text
        .char_indices()
        .take_while(|(start, _)| *start < byte)
        .count()
}

/// The rows of text as they were painted, for finding what the pointer is over.
pub(crate) struct ShownText {
    /// The top left corner of the first row.
    pub(crate) origin: Point<Pixels>,
    /// The rows that can be seen, top first.
    pub(crate) lines: Vec<ShapedLine>,
    /// The rows there are for text, down to the list of keys or the status row. A short document
    /// has fewer lines than this.
    pub(crate) room: usize,
}

impl ShownText {
    /// What is at `position`, or `None` when that is on the list of keys, on the status row or
    /// outside the rows. Below a short document it is the last line.
    pub(crate) fn pointer_at(&self, position: Point<Pixels>) -> Option<Pointer> {
        let is_in_the_room = (0. ..self.room as f32).contains(&self.rows_down_to(position));
        is_in_the_room.then(|| self.pointer_nearest_to(position))?
    }

    /// The same for a `position` anywhere: above the first row it is on that row, and below the
    /// last on that one. `None` when no row is shown.
    pub(crate) fn pointer_nearest_to(&self, position: Point<Pixels>) -> Option<Pointer> {
        let last = self.lines.len().checked_sub(1)?;
        let row = (self.rows_down_to(position).max(0.) as usize).min(last);
        Some(Pointer {
            row,
            column: column_at(&self.lines[row], position.x - self.origin.x),
        })
    }

    /// How many rows `position` is below the top of the first: 5.5 half way down row 5, and less
    /// than 0 above it.
    fn rows_down_to(&self, position: Point<Pixels>) -> f32 {
        (position.y - self.origin.y) / LINE_HEIGHT
    }
}
