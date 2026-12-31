#![cfg(target_os = "macos")]
//! The rows shaped in the window's font, and the way between a column and a distance in pixels.
//! Both ways go through the shaped row, never through the width of one character, so a wide
//! character throws neither off.

use gpui::{
    Bounds, Hsla, Pixels, Point, ShapedLine, TextRun, UnderlineStyle, Window, font, point, px, size,
};
use sorcerer_ide_view::buffers::{Buffer, Panes};
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::Pointer;

use crate::painted_rows::{PaintedRun, Places, placed_rows};
use crate::theme::Palette;

/// The font the text is painted in, at [`FONT_SIZE`].
pub const FONT_FAMILY: &str = "Menlo";

/// The size of the text: 13 pixels.
pub const FONT_SIZE: Pixels = px(13.);

/// The height of one row: 20 pixels, so a window 400 pixels high holds 20 rows, 19 of text and the
/// status row.
pub const LINE_HEIGHT: Pixels = px(20.);

/// The empty stretch before every row, 8 pixels wide, where the bars of the lines to review stand. No text goes there,
/// so none moves as they come and go.
pub const MARGIN: Pixels = px(8.);

/// What is left of an element at `bounds` for the text of its rows, past the margin.
pub(crate) fn past_the_margin(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let origin = point(bounds.origin.x + MARGIN, bounds.origin.y);
    Bounds::new(origin, size(bounds.size.width - MARGIN, bounds.size.height))
}

/// How wide the tree beside the text is, where a space is `space` wide: 251 pixels for 32 columns of 7.83, and 0 while it
/// is closed.
pub(crate) fn width_of_the_side(frame: &Frame, space: Pixels) -> Pixels {
    let side = frame.side.as_ref();
    side.map_or(px(0.), |side| space * side.columns as f32)
}

/// What a tree that is `side` wide leaves of an element at `bounds` for the text, with the margin before that. The rows of
/// the text and all that is drawn with them go here, and nowhere else. The lists and the status row keep the whole width.
pub(crate) fn beside_the_side(bounds: Bounds<Pixels>, side: Pixels) -> Bounds<Pixels> {
    let origin = point(bounds.origin.x + side, bounds.origin.y);
    Bounds::new(origin, size(bounds.size.width - side, bounds.size.height))
}

/// The whole rows a height holds, the status row among them: 400 pixels hold 20, and 19 pixels
/// none.
pub(crate) fn rows_that_fit(height: Pixels) -> usize {
    (height / LINE_HEIGHT).floor().max(0.) as usize
}

/// The whole columns of ordinary characters that a width holds past the margin, where a space is `space` wide: 800 pixels
/// hold 101 of 7.83.
pub(crate) fn columns_that_fit(width: Pixels, space: Pixels) -> usize {
    ((width - MARGIN) / space).floor().max(0.) as usize
}

/// The width of the line between two panes.
pub(crate) const LINE_BETWEEN: Pixels = px(1.);

/// The part of an element at `bounds` that each of `panes` has, left first, where a space is `space` wide. Two of them
/// have a line between them, which is in neither.
///
/// In a window of 960 pixels, which holds 121 columns, the code has 473 pixels for its margin and 59 columns and a half,
/// and the notes have the 486 behind the line, for their margin and 60 columns.
pub(crate) fn parts_of_the_panes(
    bounds: Bounds<Pixels>,
    panes: Panes,
    space: Pixels,
) -> Vec<(Buffer, Bounds<Pixels>)> {
    let columns = match panes {
        Panes::One(buffer) => return vec![(buffer, bounds)],
        Panes::Both { left } => left as f32 + 0.5,
    };
    let left = (MARGIN + space * columns).floor();
    let of_the_code = Bounds::new(bounds.origin, size(left, bounds.size.height));
    let of_the_notes = beside_the_side(bounds, left + LINE_BETWEEN);
    vec![(Buffer::Code, of_the_code), (Buffer::Notes, of_the_notes)]
}

/// One row shaped in the window's font. A run's length is its text's length in bytes.
pub(crate) fn shaped(runs: &[PaintedRun], window: &Window) -> ShapedLine {
    shaped_with(runs, None, window)
}

/// Text that is not in the document yet, a composition for example, shaped as [`shaped`] does a row and
/// with a line under it.
pub(crate) fn shaped_open_text(text: &str, color: Hsla, window: &Window) -> ShapedLine {
    let run = PaintedRun {
        text: on_one_row(text),
        color,
        behind: None,
    };
    let underline = UnderlineStyle {
        thickness: px(1.),
        ..UnderlineStyle::default()
    };
    shaped_with(&[run], Some(underline), window)
}

fn shaped_with(
    runs: &[PaintedRun],
    underline: Option<UnderlineStyle>,
    window: &Window,
) -> ShapedLine {
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    let text_runs: Vec<TextRun> = runs
        .iter()
        .map(|run| TextRun {
            len: run.text.len(),
            font: font(FONT_FAMILY),
            color: run.color,
            background_color: None,
            underline,
            strikethrough: None,
        })
        .collect();
    window
        .text_system()
        .shape_line(text.into(), FONT_SIZE, &text_runs, None)
}

/// `text` with a space for each line end, which no row can hold.
fn on_one_row(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// How wide `text` is drawn.
pub(crate) fn width_of(text: &str, window: &Window) -> Pixels {
    shaped_open_text(text, Hsla::default(), window).width()
}

pub(crate) fn width_of_a_space(window: &Window) -> Pixels {
    width_of(" ", window)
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

/// The rows of text of one frame, shaped, for finding what the pointer is over.
pub(crate) struct ShownText {
    /// The top left corner of the first row.
    origin: Point<Pixels>,
    /// How far below their places the rows but the first are drawn.
    text_away: Pixels,
    /// The rows that can be seen, top first.
    lines: Vec<ShapedLine>,
    /// The rows there are for text, down to the open list or the status row. A short document
    /// has fewer lines than this.
    room: usize,
}

impl ShownText {
    /// The rows of text of `frame` in an element at `bounds`, drawn `text_away` below their places. The colors of
    /// `palette` do not matter here; shaping a row takes them.
    pub(crate) fn of(
        frame: &Frame,
        palette: &Palette,
        places: &Places,
        bounds: Bounds<Pixels>,
        text_away: Pixels,
        window: &Window,
    ) -> ShownText {
        ShownText {
            origin: past_the_margin(bounds).origin,
            text_away,
            lines: placed_rows(frame, palette, places)[places.text.clone()]
                .iter()
                .map(|placed| shaped(&placed.runs, window))
                .collect(),
            room: places.rows_for_the_text(),
        }
    }

    /// What is at `position`, or `None` when that is on the open list, on the status row or
    /// outside the rows. Below a short document it is the last line.
    pub(crate) fn pointer_at(&self, position: Point<Pixels>) -> Option<Pointer> {
        let is_in_the_room = (0. ..self.room as f32).contains(&self.rows_down_to(position));
        is_in_the_room.then(|| self.pointer_nearest_to(position))?
    }

    /// The same for a `position` anywhere: above the first row it is on that row, and below the
    /// last on that one. On a line that is sliding out of the window it is the nearest that stays. `None` when no
    /// row is shown.
    pub(crate) fn pointer_nearest_to(&self, position: Point<Pixels>) -> Option<Pointer> {
        let last = self.lines.len().checked_sub(1)?;
        let row = self.row_seen_at(position).min(last);
        Some(Pointer {
            row,
            column: column_at(&self.lines[row], position.x - self.origin.x),
        })
    }

    /// The row of the tree at `position`, counted from the top of the window, whether the tree has one there or not. `None`
    /// from the text's margin on, and on the open list and the status row. The tree does not slide.
    pub(crate) fn row_beside_at(&self, position: Point<Pixels>) -> Option<usize> {
        let is_beside = position.x < self.origin.x - MARGIN;
        let rows_down = self.rows_down_to(position);
        let is_in_the_room = (0. ..self.room as f32).contains(&rows_down);
        (is_beside && is_in_the_room).then_some(rows_down as usize)
    }

    /// The row whose place in the frame is drawn at `position`. The first one does not slide, and the others are not
    /// seen on it.
    fn row_seen_at(&self, position: Point<Pixels>) -> usize {
        let rows_down = self.rows_down_to(position);
        if rows_down < 1. {
            return 0;
        }
        (rows_down - self.text_away / LINE_HEIGHT).max(1.) as usize
    }

    /// How many rows `position` is below the top of the first: 5.5 half way down row 5, and less
    /// than 0 above it.
    fn rows_down_to(&self, position: Point<Pixels>) -> f32 {
        (position.y - self.origin.y) / LINE_HEIGHT
    }
}
