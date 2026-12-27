//! The dates of commits as Rustide writes them. Any program can make a commit with a date that Git itself cannot write, and Git then ends without telling
//! anything of the other commits. So Git is asked for the numbers that the commit holds, and they are written here (GITBASE-097).

use std::time::{Duration, UNIX_EPOCH};

use jiff::{
    Timestamp,
    tz::{Offset, TimeZone},
};
use rustide_user_interface::local_time_text;

/// Returns the date and the time, to the minute, of `seconds`, counted from 1970 as Git tells them, in the computer's time zone, such as `2026-12-21 10:00`. It
/// is empty when that is no date (GITHISTORY-036).
pub(crate) fn local_minute_text(seconds: &str) -> String {
    let time = seconds.parse().ok().and_then(|counted| UNIX_EPOCH.checked_add(Duration::from_secs(counted)));
    let text = time.and_then(local_time_text).unwrap_or_default();
    text.rsplit_once(':').map_or_default(|(minute, _)| minute.to_owned())
}

/// Returns the date that Git tells as `raw`, the seconds from 1970 and the author's time zone, in the form of ISO 8601, such as `2026-12-19T10:30:00+01:00`. It
/// is empty when that is no date. One that is in that form already, without a time zone behind a space, stays as it is.
pub(crate) fn iso_date_text(raw: &str) -> String {
    let Some((seconds, zone)) = raw.split_once(' ') else { return raw.to_owned() };
    let offset = offset_of(zone).unwrap_or(Offset::UTC);
    let form = if offset == Offset::UTC { "%Y-%m-%dT%H:%M:%SZ" } else { "%Y-%m-%dT%H:%M:%S%:z" };
    written(seconds, offset, form)
}

/// Returns the date that Git tells as `raw`, as [`iso_date_text`] takes it, as Git itself writes it for people, such as `2026-12-19 10:30:00 +0100`. It is
/// empty when that is no date.
pub(crate) fn spaced_date_text(raw: &str) -> String {
    let Some((seconds, zone)) = raw.split_once(' ') else { return String::new() };
    written(seconds, offset_of(zone).unwrap_or(Offset::UTC), "%Y-%m-%d %H:%M:%S %z")
}

/// Returns the moment `seconds`, counted from 1970, in the form `form` at the offset `offset`, or nothing when it is no date.
fn written(seconds: &str, offset: Offset, form: &str) -> String {
    let timestamp = seconds.parse().ok().and_then(|counted| Timestamp::from_second(counted).ok());
    timestamp.map_or_default(|known| known.to_zoned(TimeZone::fixed(offset)).strftime(form).to_string())
}

/// Returns how far `zone`, such as `+0130`, is from UTC, or `None` when no place on Earth has it.
fn offset_of(zone: &str) -> Option<Offset> {
    let written: i32 = zone.parse().ok()?;
    let minutes = (written / 100).checked_mul(60)?.checked_add(written % 100)?;
    Offset::from_seconds(minutes.checked_mul(60)?).ok()
}

#[cfg(test)]
#[path = "../tests/unit/commit_date.rs"]
mod tests;
