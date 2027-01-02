#![cfg(target_os = "macos")]
//! The one line that says what an agent does now: a new one pushes the one before up and out of its row, and comes up from
//! below. Nothing around it moves.

use std::collections::BTreeMap;
use std::time::Instant;

use gpui::{Bounds, Pixels, ShapedLine, point, px};
use sorcerer_ide_view::frame::Row;

use crate::timings::LINE_PUSH;

/// How far a line goes up as it goes out, and how far below its place the new one begins.
const WAY_OF_A_LINE: Pixels = px(14.);

/// A line that goes out of row `row`, as it was painted. The line that pushes it is the text of that row.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedPush {
    pub row: usize,
    pub text: String,
    /// The part of its way that it has gone: 0 in its place, and 1 once it is out.
    pub gone: f32,
}

/// The lines that were painted last in a pane, by the number of the block that the agent works on. They were cut to `width`.
#[derive(Default)]
pub(crate) struct LinesShown {
    width: Pixels,
    lines: BTreeMap<u64, LineShown>,
}

struct LineShown {
    text: String,
    pushes: Option<Pushes>,
}

/// The line that is pushed out, and since when.
#[derive(Clone)]
struct Pushes {
    out: String,
    since: Instant,
}

impl LinesShown {
    /// The lines as they are once `rows` are painted, where a row is `width` wide. It is `now`, or `None` while nothing is to
    /// move.
    ///
    /// A line that was not painted before pushes nothing out, nor does one that was cut to another width, as the agent may do
    /// the same as before. One that changes while another goes out pushes the one that came last.
    pub(crate) fn with(self, rows: &[Row], width: Pixels, now: Option<Instant>) -> LinesShown {
        let now = now.filter(|_| self.width == width);
        let line_of = |(block, text): (u64, &String)| {
            let pushes = now.and_then(|now| self.pushes_by(block, text, now));
            let text = text.clone();
            (block, LineShown { text, pushes })
        };
        LinesShown {
            width,
            lines: rows.iter().filter_map(line_in).map(line_of).collect(),
        }
    }

    /// What the line `text` of `block` pushes out, if it is painted `now`.
    fn pushes_by(&self, block: u64, text: &str, now: Instant) -> Option<Pushes> {
        let before = self.lines.get(&block)?;
        if before.text == text {
            return before.pushes.clone();
        }
        Some(Pushes {
            out: before.text.clone(),
            since: now,
        })
    }

    /// The lines among `rows` that are on their way out `now`.
    pub(crate) fn pushed_out(&self, rows: &[Row], now: Instant) -> Vec<PaintedPush> {
        let pushed_from = |(row, shown): (usize, &Row)| {
            let (block, _) = line_in(shown)?;
            let pushes = self.lines.get(&block)?.pushes.as_ref()?;
            let of_the_time = (now - pushes.since).as_secs_f32() / LINE_PUSH.as_secs_f32();
            (of_the_time < 1.).then(|| PaintedPush {
                row,
                text: pushes.out.clone(),
                gone: fast_at_first(of_the_time),
            })
        };
        rows.iter().enumerate().filter_map(pushed_from).collect()
    }
}

/// The line that says what the agent of a block does, and the number of that block, where `row` is one.
fn line_in(row: &Row) -> Option<(u64, &String)> {
    match row {
        Row::Doing { block, text } => Some((*block, text)),
        Row::Gap | Row::Header { .. } | Row::Line { .. } => None,
    }
}

/// The part of a way that is gone after this part of its time. It is 0.75 after half of it.
fn fast_at_first(of_the_time: f32) -> f32 {
    1. - (1. - of_the_time).powi(2)
}

/// Both lines of a row in which one pushes the other out, shaped in the colors that they have now.
#[derive(Clone)]
pub(crate) struct LinesOfAPush {
    pub(crate) goes: ShapedLine,
    pub(crate) comes: ShapedLine,
    pub(crate) gone: f32,
}

impl LinesOfAPush {
    /// Each of the two and where it is drawn in `row`. A part of both is outside it, where they are not to be seen.
    pub(crate) fn in_their_places(
        &self,
        row: Bounds<Pixels>,
    ) -> [(&ShapedLine, Bounds<Pixels>); 2] {
        let below = |distance: Pixels| Bounds::new(row.origin + point(px(0.), distance), row.size);
        [
            (&self.goes, below(-WAY_OF_A_LINE * self.gone)),
            (&self.comes, below(WAY_OF_A_LINE * (1. - self.gone))),
        ]
    }
}
