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

    /// The time at `moment` as it is told at the moment `told`: `today 14:05`, `yesterday 14:05`, then `12-29 14:05`, and
    /// in another year `2025-12-29 14:05`. The days are those of the person, so 23:59 is `yesterday` two minutes later.
    pub(crate) fn told_on(self, told: u64, moment: u64) -> String {
        let (told, at) = (self.at(told).date(), self.at(moment));
        let day = if at.date() == told {
            "today".to_string()
        } else if told
            .yesterday()
            .is_ok_and(|yesterday| yesterday == at.date())
        {
            "yesterday".to_string()
        } else if at.year() == told.year() {
            at.strftime("%m-%d").to_string()
        } else {
            at.strftime("%Y-%m-%d").to_string()
        };
        format!("{day} {}", self.hour_and_minute(moment))
    }

    /// A moment that no calendar has counts as the start of 1970.
    fn at(self, moment: u64) -> DateTime {
        let seconds = i64::try_from(moment).unwrap_or(0);
        let ahead = Offset::from_seconds((self.seconds_ahead)(moment)).unwrap_or(Offset::UTC);
        ahead.to_datetime(Timestamp::from_second(seconds).unwrap_or_default())
    }
}
