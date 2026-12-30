//! The time zone that the system is set to.

use std::sync::OnceLock;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::local_time::LocalTime;

/// The time as the person's system shows it. The zone is read once, so a window that stays open while they travel
/// goes on with the one it began in.
pub fn local_time() -> LocalTime {
    LocalTime::east_of_utc(seconds_ahead)
}

/// How far the system's clock was ahead of UTC at `moment`, in seconds since the start of 1970.
fn seconds_ahead(moment: u64) -> i32 {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    let zone = ZONE.get_or_init(TimeZone::system);
    let moment = i64::try_from(moment).ok();
    let moment = moment.and_then(|seconds| Timestamp::from_second(seconds).ok());
    zone.to_offset(moment.unwrap_or_default()).seconds()
}
