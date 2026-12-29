//! Where the window stands in the rows: its top row, its height, and how much of it is taken.

use std::ops::RangeInclusive;

/// The top row of the window and the number of rows it shows: its height, less the rows at its
/// bottom that something else has taken, which is the open list, of keys or to add from. A window of 20 with 12
/// taken shows 8.
///
/// The top never goes below row 0, nor past the row that puts the last row at the bottom of the
/// rows shown. With 39 rows and 20 of them shown, the top is at most 19.
///
/// A window that shows no rows keeps its top as it was, so that growing it again shows the same
/// rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    top: usize,
    height: usize,
    taken: usize,
    /// The rows of a half window, when a count has set them.
    half: Option<usize>,
}

impl Scroll {
    /// The first row shown.
    pub fn top(&self) -> usize {
        self.top
    }

    /// The rows of the window, those that are taken too.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The number of rows shown: none when more are taken than there are.
    pub fn rows_shown(&self) -> usize {
        self.height.saturating_sub(self.taken)
    }

    /// The window moved by `rows`, down when positive, with `total` rows in all. At 5 with 39
    /// rows and 20 of them shown, `scrolled(100, 39)` stands at 19. A window that shows none stops
    /// at the last row, 38.
    pub fn scrolled(self, rows: i32, total: usize) -> Scroll {
        let moved = self.top.saturating_add_signed(rows as isize);
        Scroll {
            top: moved.min(total.saturating_sub(1)),
            ..self
        }
        .within(total)
    }

    /// The window with `row` at its top, with `total` rows in all, or as near to that as it can be: with 20 of 39
    /// rows shown, `beginning_at(30, 39)` stands at 19. A window that shows no rows yet begins there once it does.
    pub fn beginning_at(self, row: usize, total: usize) -> Scroll {
        Scroll { top: row, ..self }.within(total)
    }

    /// The window now `height` rows tall, with `total` rows in all.
    pub fn resized(self, height: usize, total: usize) -> Scroll {
        Scroll {
            height,
            half: self.half.filter(|_| height == self.height),
            ..self
        }
        .within(total)
    }

    /// The window with `taken` rows at its bottom not its own, with `total` rows in all. Its height
    /// is as it was, and so is a half window that a count has set.
    pub fn with_rows_taken(self, taken: usize, total: usize) -> Scroll {
        Scroll { taken, ..self }.within(total)
    }

    /// The window pulled back to where `total` rows allow. One that shows no rows is left as it is.
    pub fn within(self, total: usize) -> Scroll {
        if self.rows_shown() == 0 {
            return self;
        }
        Scroll {
            top: self.top.min(total.saturating_sub(self.rows_shown())),
            ..self
        }
    }

    /// Half the rows shown, rounded down, and at least 1: 20 give 10, and none gives 1. Once
    /// `with_half_height` has set it, the rows it was given.
    pub fn half_height(&self) -> usize {
        self.half.unwrap_or(self.rows_shown() / 2).max(1)
    }

    /// The window with a half window of `rows` rows from now on, until it has another height. It is
    /// at most the whole window, taken rows too: 99 in a window of 20 is 20.
    pub fn with_half_height(self, rows: usize) -> Scroll {
        Scroll {
            half: Some(rows.min(self.height)),
            ..self
        }
    }

    /// The window moved by as little as will show `rows`, which are among the rows there are. Where
    /// they do not all fit, the last of them are shown. At the top with 20 rows shown,
    /// `showing(38..=38)` stands at 19. A window that shows no rows is left as it is.
    pub fn showing(self, rows: RangeInclusive<usize>) -> Scroll {
        if self.rows_shown() == 0 {
            return self;
        }
        let lowest_top = (rows.end() + 1).saturating_sub(self.rows_shown());
        Scroll {
            top: self.top.min(*rows.start()).max(lowest_top),
            ..self
        }
    }

    /// Whether `row` is among the rows shown.
    pub fn shows(&self, row: usize) -> bool {
        (self.top..self.top + self.rows_shown()).contains(&row)
    }
}
