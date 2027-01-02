//! How long something goes on, as a clock that counts up.

use unicode_width::UnicodeWidthStr;

use crate::columns::cut_to_fit;

/// The fewest blanks between a header and the clock behind it.
const BLANKS_BETWEEN: usize = 2;

/// The time from `since` to `now`, both in seconds since the start of 1970: `0:04`, `12:30`, and from an hour on `1:02:30`. A
/// clock that was set back gives `0:00`.
///
/// ```
/// use sorcerer_ide_view::clock::clock_text;
/// assert_eq!(clock_text(100, 104), "0:04");
/// assert_eq!(clock_text(0, 750), "12:30");
/// assert_eq!(clock_text(0, 3_750), "1:02:30");
/// assert_eq!(clock_text(100, 99), "0:00");
/// ```
pub fn clock_text(since: u64, now: u64) -> String {
    let all = now.saturating_sub(since);
    let (hours, minutes, seconds) = (all / 3_600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// A header with a clock at its end.
pub(crate) struct WithAClock {
    /// The text of the header, cut with a `…` where the clock leaves it no room.
    pub(crate) header: String,
    /// The blanks up to the clock, and that.
    pub(crate) clock: String,
}

impl WithAClock {
    /// `header` and behind it `clock`, which ends at the last of so many `columns`. In 24 of them `✦ question  src/clock.rs:35`
    /// is `✦ question  src/c…` and the clock `  0:04`. While no width is known two blanks are between them.
    pub(crate) fn of(header: &str, clock: &str, columns: Option<usize>) -> WithAClock {
        let room = columns.map(|columns| columns.saturating_sub(clock.width()));
        let header = match room {
            Some(room) => cut_to_fit(header, room.saturating_sub(BLANKS_BETWEEN)),
            None => header.to_string(),
        };
        let left = room.map_or(0, |room| room.saturating_sub(header.width()));
        let blanks = " ".repeat(left.max(BLANKS_BETWEEN));
        WithAClock {
            clock: format!("{blanks}{clock}"),
            header,
        }
    }
}
