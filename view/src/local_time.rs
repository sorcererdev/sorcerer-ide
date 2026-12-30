//! The time as a person reads it on their own clock.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::Offset;

/// How far the person's clock is ahead of UTC at a moment. Without anything said it is UTC.
///
/// The view reads no clock and no settings: who opens it says how far it is, as `link::time_zone` finds it.
#[derive(Clone, Copy, Debug)]
pub struct LocalTime {
    /// The seconds ahead of UTC at a moment, which is given in seconds since the start of 1970. In New York it is
    /// -18,000 in winter.
    seconds_ahead: fn(u64) -> i32,
}

impl Default for LocalTime {
    fn default() -> LocalTime {
        LocalTime::east_of_utc(|_| 0)
    }
}

impl LocalTime {
    pub fn east_of_utc(seconds_ahead: fn(u64) -> i32) -> LocalTime {
        LocalTime { seconds_ahead }
    }

    /// The time of the day at `moment`, in seconds since the start of 1970: `14:05`.
    pub(crate) fn hour_and_minute(self, moment: u64) -> String {
        self.at(moment).strftime("%H:%M").to_string()
    }

    /// The same with the day before it: `12-29 14:05`.
    pub(crate) fn day_and_time(self, moment: u64) -> String {
        self.at(moment).strftime("%m-%d %H:%M").to_string()
    }

    /// A moment that no calendar has counts as the start of 1970.
    fn at(self, moment: u64) -> DateTime {
        let seconds = i64::try_from(moment).unwrap_or(0);
        let ahead = Offset::from_seconds((self.seconds_ahead)(moment)).unwrap_or(Offset::UTC);
        ahead.to_datetime(Timestamp::from_second(seconds).unwrap_or_default())
    }
}
