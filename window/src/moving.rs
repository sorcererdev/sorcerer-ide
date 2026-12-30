#![cfg(target_os = "macos")]
//! What moves in the window, as distances: the text, down, and each corner of the cursor. A frame says where they
//! belong. What is on the screen does not jump when that changes: the distance takes up the difference, and then
//! goes to 0. So there is no movement that starts or ends, and nothing to interrupt.

use std::time::Duration;

use gpui::{Bounds, Pixels, Point, point, px};

use crate::away::Away;
use crate::shaped_rows::LINE_HEIGHT;
use crate::timings::{
    AT_REST, COLUMNS_OF_A_SHORT_GLIDE, GLIDE, GLIDE_IN_FRONT, LONGEST_STEP, ROWS_OF_A_FAR_SLIDE,
    SHORT_GLIDE, SLIDE,
};

/// Where the things that move belong in one frame. Places are counted from where the text begins: from the right edge
/// of the margin and the top of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Homes {
    /// How far the view was scrolled in all. `None` where no text is on the screen: before the first frame, in a
    /// document with no block, and behind a panel. What was not on the screen has no distance in the next frame.
    pub scrolled: Option<i64>,
    /// The rows there are for the text, with the header that is always on the first one.
    pub rows: usize,
    /// `None` where no cursor is drawn.
    pub cursor: Option<CursorHome>,
    /// The width of one column.
    pub column: Pixels,
}

/// Where the cursor belongs, and what it moves with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorHome {
    pub bounds: Bounds<Pixels>,
    pub on: CursorIsOn,
}

/// What the cursor is on. The text slides and takes it along; the status row, with the prompt, does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorIsOn {
    TheText,
    TheStatusRow,
}

/// What moves, as it was drawn last: where each thing belongs, and how far from there it is drawn.
///
/// After `ctrl-d` in a window of 19 rows the text belongs 9 rows higher. It is drawn 180 pixels below that at first,
/// where it was, and in its place about 0.7 seconds later.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moving {
    homes: Homes,
    text: Away,
    /// It has no meaning while no cursor is drawn.
    cursor: Glide,
}

/// The way of the cursor: how far each corner is from its place, from the top left one round with the clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Glide {
    corners: [Corner; 4],
    way: Way,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Corner {
    across: Away,
    down: Away,
}

/// How far the cursor had to go when its place changed last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    /// At most [`COLUMNS_OF_A_SHORT_GLIDE`], on its row.
    #[default]
    Short,
    Long,
}

/// Which side of the cursor's middle each corner is on, across and down.
const SIDES: [(f32, f32); 4] = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];

impl Moving {
    /// Everything in its place.
    pub fn at_rest(homes: Homes) -> Moving {
        Moving {
            homes,
            ..Moving::default()
        }
    }

    /// The next paint, `elapsed` after the last one, now that things belong at `homes`. They are where they were on the
    /// screen, and then a step nearer to their places.
    pub fn after(self, homes: Homes, elapsed: Duration) -> Moving {
        self.taking_up(homes).moved_on(elapsed.min(LONGEST_STEP))
    }

    /// The same things on the same places of the screen, with the distances from `homes`.
    pub fn taking_up(self, homes: Homes) -> Moving {
        let text = self.text_from(&homes);
        let cursor = match (self.cursor_bounds(), homes.cursor_as_drawn(text.distance())) {
            (Some(before), Some(now)) => self.cursor.taking_up(before, now, homes.column),
            _ => Glide::default(),
        };
        Moving {
            homes,
            text,
            cursor,
        }
    }

    /// The same with no cursor on the screen, so that the next one is in its place at once: for a new width, at which
    /// nobody has moved it.
    pub fn without_the_cursor(self) -> Moving {
        Moving {
            homes: Homes {
                cursor: None,
                ..self.homes
            },
            cursor: Glide::default(),
            ..self
        }
    }

    /// The text's distance from its place in `homes`. It is a screen of rows at most. Where that many were scrolled
    /// at once, the text of before is nowhere near, and only the last row of the way is left to slide. A screen is the
    /// smaller of the one before and the one now: an open list leaves the text fewer rows, and no others were painted.
    fn text_from(&self, homes: &Homes) -> Away {
        let (Some(before), Some(now)) = (self.homes.scrolled, homes.scrolled) else {
            return Away::default();
        };
        let rows = (now - before) as f32;
        let screen = homes.rows.min(self.homes.rows) as f32;
        if rows.abs() >= screen {
            return Away::of(LINE_HEIGHT * ROWS_OF_A_FAR_SLIDE * rows.signum());
        }
        self.text
            .taking_up(LINE_HEIGHT * rows)
            .held_to(LINE_HEIGHT * screen)
    }

    fn moved_on(self, elapsed: Duration) -> Moving {
        Moving {
            text: self.text.after(elapsed, SLIDE),
            cursor: self.cursor.after(elapsed),
            ..self
        }
    }

    /// How far below its place the text is drawn: 200 pixels when 10 rows of 20 were just scrolled down.
    pub fn text_away(&self) -> Pixels {
        self.text.distance()
    }

    /// Where the cursor belongs in the text as that is drawn, or on the status row. It is drawn there unless it has
    /// [`Moving::cursor_corners`].
    pub fn cursor_bounds(&self) -> Option<Bounds<Pixels>> {
        self.homes.cursor_as_drawn(self.text.distance())
    }

    /// The four corners of a cursor on its way to there, from the top left one round with the clock. `None` when it has
    /// arrived, and where none is drawn.
    pub fn cursor_corners(&self) -> Option<[Point<Pixels>; 4]> {
        let bounds = self.cursor_bounds()?;
        (!self.cursor.is_at_rest()).then(|| self.cursor.drawn_from(bounds))
    }

    /// Whether everything is in its place, so that no other frame is needed.
    pub fn is_at_rest(&self) -> bool {
        self.text.is_at_rest() && self.cursor.is_at_rest()
    }
}

impl Homes {
    /// Where the cursor belongs while the text is drawn `text_away` from its place. It is on its line, but held within
    /// the rows of text below the first one: its line can still be on its way in.
    fn cursor_as_drawn(&self, text_away: Pixels) -> Option<Bounds<Pixels>> {
        let CursorHome { bounds, on } = self.cursor?;
        if on == CursorIsOn::TheStatusRow {
            return Some(bounds);
        }
        let last_row = LINE_HEIGHT * self.rows.saturating_sub(1) as f32;
        let down = (bounds.origin.y + text_away).min(last_row).max(LINE_HEIGHT);
        Some(Bounds::new(point(bounds.origin.x, down), bounds.size))
    }
}

impl Glide {
    /// The same corners on the screen, now that the cursor belongs at `now` and not at `before`.
    fn taking_up(self, before: Bounds<Pixels>, now: Bounds<Pixels>, column: Pixels) -> Glide {
        if before == now {
            return self;
        }
        let (before, now) = (corners_of(before), corners_of(now));
        let corners = std::array::from_fn(|at| Corner {
            across: self.corners[at].across.taking_up(before[at].x - now[at].x),
            down: self.corners[at].down.taking_up(before[at].y - now[at].y),
        });
        Glide {
            corners,
            way: way_left(&corners, column),
        }
    }

    fn after(self, elapsed: Duration) -> Glide {
        let to_go = self.way_to_go();
        let corners = std::array::from_fn(|at| {
            let length = self.length_of(SIDES[at], to_go);
            Corner {
                across: self.corners[at].across.after(elapsed, length),
                down: self.corners[at].down.after(elapsed, length),
            }
        });
        Glide { corners, ..self }
    }

    /// The length for the corner on `side`. On a long way one at the front has a shorter length, so that the cursor
    /// stretches.
    fn length_of(&self, side: (f32, f32), to_go: Point<Pixels>) -> Duration {
        let is_in_front = to_go.x * side.0 + to_go.y * side.1 > px(0.);
        match (self.way, is_in_front) {
            (Way::Short, _) => SHORT_GLIDE,
            (Way::Long, true) => GLIDE_IN_FRONT,
            (Way::Long, false) => GLIDE,
        }
    }

    /// The way that the four corners have to go, added up: to the right and down when positive.
    fn way_to_go(&self) -> Point<Pixels> {
        self.corners.iter().fold(Point::default(), |sum, corner| {
            sum - point(corner.across.distance(), corner.down.distance())
        })
    }

    /// The corners as they are drawn for a cursor that belongs at `bounds`.
    fn drawn_from(&self, bounds: Bounds<Pixels>) -> [Point<Pixels>; 4] {
        let places = corners_of(bounds);
        std::array::from_fn(|at| {
            let Corner { across, down } = self.corners[at];
            places[at] + point(across.distance(), down.distance())
        })
    }

    fn is_at_rest(&self) -> bool {
        let is_there = |corner: &Corner| corner.across.is_at_rest() && corner.down.is_at_rest();
        self.corners.iter().all(is_there)
    }
}

/// Whether each of `corners` has only a short way left.
fn way_left(corners: &[Corner; 4], column: Pixels) -> Way {
    let farthest = column * COLUMNS_OF_A_SHORT_GLIDE + AT_REST;
    let is_near = |corner: &Corner| {
        corner.across.distance().abs() <= farthest && corner.down.distance().abs() <= AT_REST
    };
    match corners.iter().all(is_near) {
        true => Way::Short,
        false => Way::Long,
    }
}

/// The corners of `bounds`, in the order of [`SIDES`].
fn corners_of(bounds: Bounds<Pixels>) -> [Point<Pixels>; 4] {
    [
        bounds.origin,
        bounds.top_right(),
        bounds.bottom_right(),
        bounds.bottom_left(),
    ]
}
