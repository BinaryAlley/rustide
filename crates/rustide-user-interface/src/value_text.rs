//! The texts of values that several features show.

use std::time::SystemTime;

use jiff::{Timestamp, tz::TimeZone};

/// Returns `digits`, those of a whole number, with a comma before each three from the end.
pub fn group_digits(digits: &str) -> String {
    let mut text = String::with_capacity(digits.len().saturating_mul(2));
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && digits.len().saturating_sub(place).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns `time` as the date and the time of the computer's time zone, such as `2026-03-01 17:05:09`, or `None` when it is too far away to be written.
pub fn local_time_text(time: SystemTime) -> Option<String> {
    Some(Timestamp::try_from(time).ok()?.to_zoned(TimeZone::system()).strftime("%Y-%m-%d %H:%M:%S").to_string())
}
