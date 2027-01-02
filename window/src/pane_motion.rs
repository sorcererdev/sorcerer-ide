#![cfg(target_os = "macos")]
//! What moves in one pane of the window, from one paint to the next: each pane slides, and is scrolled, by itself.

use std::mem;
use std::time::{Duration, Instant};

use gpui::{App, Pixels, ScrollDelta};
use sorcerer_ide_view::frame::Row;

use crate::glowing::{GlowFading, GlowsShown};
use crate::kept_rows::{InSight, KeptRows, SlidingRows};
use crate::lines_pushed::{LinesShown, PaintedPush};
use crate::moving::{Homes, Moving};
use crate::shaped_rows::LINE_HEIGHT;

/// What moves in a pane, as it was painted last. A pane that comes on the screen begins with nothing on its way.
#[derive(Default)]
pub(crate) struct PaneMotion {
    moving: Moving,
    moved_at: Option<Instant>,
    /// The rows painted last, for those that slide out of the pane.
    kept: KeptRows,
    /// The part of a row the wheel has turned.
    wheel: Wheel,
    /// What the agents did as it was painted last.
    lines: LinesShown,
    /// The headers that glowed as they were painted last.
    glows: GlowsShown,
}

impl PaneMotion {
    /// What moves, as it is painted now that things belong at `homes`.
    pub(crate) fn moved_on(&mut self, homes: Homes, cx: &App) -> Moving {
        let now = cx.background_executor().now();
        let elapsed = self.moved_at.map_or(Duration::ZERO, |before| now - before);
        self.moved_at = Some(now);
        self.moving = self.moving_to(homes, elapsed, cx);
        self.moving.clone()
    }

    /// What moves, `elapsed` after it was painted last, if things now belong at `homes`. With no time in between it is
    /// where the person sees it. With the movement off everything is in its place.
    pub(crate) fn moving_to(&self, homes: Homes, elapsed: Duration, cx: &App) -> Moving {
        match cx.reduce_motion() {
            true => Moving::at_rest(homes),
            false => self.moving.clone().after(homes, elapsed),
        }
    }

    /// The rows that slide, now that those of the frame are `rows`: with them the ones of before that are still in
    /// sight, as the text is painted `text_away` from its place.
    pub(crate) fn rows_in_sight(&mut self, rows: SlidingRows, text_away: Pixels) -> InSight {
        self.kept = mem::take(&mut self.kept).with(rows, text_away);
        self.kept.in_sight(text_away)
    }

    /// What changes of what the pane shows of its agents, now that `rows` are painted in it, each `width` wide. It is `now`,
    /// or `None` while nothing of it is to move: then all is in its place.
    pub(crate) fn agents_go_on(
        &mut self,
        rows: &[Row],
        width: Pixels,
        now: Option<Instant>,
    ) -> AgentsChange {
        self.lines = mem::take(&mut self.lines).with(rows, width, now);
        self.glows = mem::take(&mut self.glows).with(rows, now);
        now.map_or_else(AgentsChange::default, |now| AgentsChange {
            pushed: self.lines.pushed_out(rows, now),
            fading: self.glows.fading(rows, now),
        })
    }

    /// The next cursor is in its place at once: the pane has another width, at which nobody has moved it.
    pub(crate) fn forget_the_cursor(&mut self) {
        self.moving = mem::take(&mut self.moving).without_the_cursor();
    }

    /// The whole rows that the wheel moves with a turn by `delta`: down the text when positive. The part of a row left
    /// over waits for the next turn.
    pub(crate) fn rows_turned(&mut self, delta: ScrollDelta) -> i32 {
        // The system reports a turn down the text as a negative `y`.
        let (wheel, rows) = self.wheel.turned(-delta.pixel_delta(LINE_HEIGHT).y);
        self.wheel = wheel;
        rows
    }
}

/// What is on its way of what a pane shows of its agents. At rest both are empty.
#[derive(Default)]
pub(crate) struct AgentsChange {
    pub(crate) pushed: Vec<PaintedPush>,
    pub(crate) fading: Vec<GlowFading>,
}

impl AgentsChange {
    pub(crate) fn is_at_rest(&self) -> bool {
        self.pushed.is_empty() && self.fading.is_empty()
    }
}

/// The part of a row the wheel has turned down the text and the view has not yet moved, in pixels.
/// It is negative for a turn up.
#[derive(Clone, Copy, Debug, Default)]
struct Wheel {
    left_over: Pixels,
}

impl Wheel {
    /// The wheel after a turn of `distance` down the text, and the whole rows that turn moves.
    /// With rows of 20 pixels, a turn of 50 moves 2 rows and leaves 10; a further 10 moves the
    /// third and leaves none.
    fn turned(self, distance: Pixels) -> (Wheel, i32) {
        let turned = self.left_over + distance;
        let rows = (turned / LINE_HEIGHT).trunc();
        let left_over = turned - LINE_HEIGHT * rows;
        (Wheel { left_over }, rows as i32)
    }
}
