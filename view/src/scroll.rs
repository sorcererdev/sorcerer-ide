//! Where the window stands in the rows: its top row and its height.

use std::ops::RangeInclusive;

/// The top row of the window and the number of rows it shows.
///
/// The top never goes below row 0, nor past the row that puts the last row at the bottom of the
/// window. With 39 rows and a window of 20, the top is at most 19.
///
/// A window of no rows keeps its top as it was, so that growing it again shows the same rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    top: usize,
    height: usize,
    /// The rows of a half window, when a count has set them.
    half: Option<usize>,
}

impl Scroll {
    /// The first row shown.
    pub fn top(&self) -> usize {
        self.top
    }

    /// The number of rows shown.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The window moved by `rows`, down when positive, with `total` rows in all. At 5 with 39
    /// rows and a window of 20, `scrolled(100, 39)` stands at 19. A window of no rows stops at the
    /// last row, 38.
    pub fn scrolled(self, rows: i32, total: usize) -> Scroll {
        let moved = self.top.saturating_add_signed(rows as isize);
        Scroll {
            top: moved.min(total.saturating_sub(1)),
            ..self
        }
        .within(total)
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

    /// The window pulled back to where `total` rows allow. A window of no rows is left as it is.
    pub fn within(self, total: usize) -> Scroll {
        if self.height == 0 {
            return self;
        }
        Scroll {
            top: self.top.min(total.saturating_sub(self.height)),
            ..self
        }
    }

    /// Half the rows shown, rounded down, and at least 1: a window of 20 gives 10, and one of no
    /// rows 1. Once `with_half_height` has set it, the rows it was given.
    pub fn half_height(&self) -> usize {
        self.half.unwrap_or(self.height / 2).max(1)
    }

    /// The window with a half window of `rows` rows from now on, until it has another height. It is
    /// at most the whole window: 99 in a window of 20 is 20.
    pub fn with_half_height(self, rows: usize) -> Scroll {
        Scroll {
            half: Some(rows.min(self.height)),
            ..self
        }
    }

    /// The window moved by as little as will show `rows`, which are among the rows there are. Where
    /// they do not all fit, the last of them are shown. At the top with a window of 20 rows,
    /// `showing(38..=38)` stands at 19. A window of no rows is left as it is.
    pub fn showing(self, rows: RangeInclusive<usize>) -> Scroll {
        if self.height == 0 {
            return self;
        }
        let lowest_top = (rows.end() + 1).saturating_sub(self.height);
        Scroll {
            top: self.top.min(*rows.start()).max(lowest_top),
            ..self
        }
    }
}
