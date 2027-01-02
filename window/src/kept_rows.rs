#![cfg(target_os = "macos")]
//! The rows of text as they were painted, by their place in all that was scrolled. While the text slides, rows that are
//! no more in the frame are still in sight, and are drawn from here.

use std::collections::BTreeMap;
use std::ops::Range;

use gpui::{Hsla, Pixels, ShapedLine};
use sorcerer_ide_view::to_review::Margin;

use crate::lines_pushed::LinesOfAPush;
use crate::shaped_rows::LINE_HEIGHT;

/// One row as it is drawn, wherever that is: its text, and all that belongs to the row and moves with it.
#[derive(Clone)]
pub(crate) struct DrawnRow {
    pub(crate) line: ShapedLine,
    /// What is drawn in place of `line` while that pushes out the one before.
    pub(crate) push: Option<LinesOfAPush>,
    /// Where its text starts: 0, but less than that for a line of the prompt that is longer than the window, and more for
    /// one of the start page, which is in the middle.
    pub(crate) x: Pixels,
    /// The color of the band across the window behind a header.
    pub(crate) band: Option<Hsla>,
    /// Whether it is the header of what an agent works at, so that the light goes over its band.
    pub(crate) is_at_work: bool,
    /// The colors behind its text, those on top last.
    pub(crate) behind: Vec<Stretch>,
    /// What stands before it, in the margin.
    pub(crate) margin: Margin,
}

/// A color behind a part of a row, `across` from where the text begins.
#[derive(Clone)]
pub(crate) struct Stretch {
    pub(crate) across: Range<Pixels>,
    pub(crate) color: Hsla,
}

/// A row and how far below the top of the window it is drawn.
pub(crate) struct RowAt {
    pub(crate) top: Pixels,
    pub(crate) drawn: DrawnRow,
}

/// A row painted beside those of the frame, as plain values.
#[derive(Clone, Debug, PartialEq)]
pub struct RowBeside {
    /// The row of the window it would be on with the text in its place: 0 and less above the frame's rows that slide,
    /// and from the number of rows for the text on below them.
    pub row: i64,
    pub text: String,
}

/// The rows of one frame that slide, for [`KeptRows::with`].
pub(crate) struct SlidingRows {
    /// How far the view was scrolled in all: the place of the first row of the window.
    pub(crate) scrolled: i64,
    /// The rows of text below the first one, top first. A short document has fewer than there is room for.
    pub(crate) rows: Vec<DrawnRow>,
    /// The rows there are for the text, with the first.
    pub(crate) room: usize,
}

/// The rows to draw while the text is `text_away` below its place.
pub(crate) struct InSight {
    pub(crate) text_away: Pixels,
    pub(crate) rows: Vec<RowAt>,
    /// Those among `rows` that are not the frame's.
    pub(crate) beside: Vec<RowBeside>,
}

/// The rows that can be drawn, by place. The place of a row is how far the view was scrolled and the row of the window
/// it is on, added up: line 12 of the first block is on place 12 before and after `ctrl-d`, until text is put in above.
#[derive(Default)]
pub(crate) struct KeptRows {
    rows: BTreeMap<i64, DrawnRow>,
    /// The places there are in the frame painted last, for rows that slide.
    of_the_frame: Range<i64>,
}

impl KeptRows {
    /// The rows of the frame that is painted now, and beside them those of before that are in sight while the text is
    /// drawn `text_away` below its place. At rest there are none of before.
    pub(crate) fn with(self, frame: SlidingRows, text_away: Pixels) -> KeptRows {
        let of_the_frame = frame.scrolled + 1..frame.scrolled + frame.room.max(1) as i64;
        let rows_away = text_away / LINE_HEIGHT;
        let seen_from = of_the_frame.start - rows_away.ceil() as i64;
        let seen_to = of_the_frame.end - rows_away.floor() as i64;
        let is_kept =
            |place: &i64| (seen_from..seen_to).contains(place) && !of_the_frame.contains(place);
        let kept = self.rows.into_iter().filter(|(place, _)| is_kept(place));
        // What was pushed out of such a row would stand still half way.
        let kept = kept.map(|(place, row)| (place, DrawnRow { push: None, ..row }));
        let rows = kept.chain(of_the_frame.clone().zip(frame.rows)).collect();
        KeptRows { rows, of_the_frame }
    }

    /// All of them, where they are drawn.
    pub(crate) fn in_sight(&self, text_away: Pixels) -> InSight {
        let row_of = |place: i64| place - (self.of_the_frame.start - 1);
        let beside = self
            .rows
            .iter()
            .filter(|(place, _)| !self.of_the_frame.contains(place));
        InSight {
            text_away,
            rows: self
                .rows
                .iter()
                .map(|(place, drawn)| RowAt {
                    top: LINE_HEIGHT * row_of(*place) as f32 + text_away,
                    drawn: drawn.clone(),
                })
                .collect(),
            beside: beside
                .map(|(place, drawn)| RowBeside {
                    row: row_of(*place),
                    text: drawn.line.text.to_string(),
                })
                .collect(),
        }
    }
}
