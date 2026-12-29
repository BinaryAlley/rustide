//! Conversions between numbers to calculate with and numbers that count something.

use std::time::Duration;

/// Returns the whole number nearest to `number`, and 0 for one that is negative or none.
pub fn nearest_whole(number: f64) -> u64 {
    // A duration has the only conversion of the standard library that neither wraps nor needs a cast.
    let rounded = Duration::try_from_secs_f64((number + 0.5) / 1_000.0).unwrap_or_default();
    u64::try_from(rounded.as_millis()).unwrap_or(u64::MAX)
}

/// Returns `count` as a number to calculate with.
pub fn number_of(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::INFINITY, f64::from)
}

#[cfg(test)]
#[path = "../tests/unit/time_line_numbers.rs"]
mod tests;
