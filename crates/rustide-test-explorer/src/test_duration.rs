//! How the duration of a test is written (TESTEXP-022).

/// The microseconds in a millisecond.
const MILLISECOND: u64 = 1_000;

/// The microseconds in a second.
const SECOND: u64 = 1_000_000;

/// The microseconds in a minute.
const MINUTE: u64 = 60_000_000;

/// Returns `microseconds` as the Duration column writes it: "< 1 ms" under a millisecond, whole milliseconds under a second, seconds with one decimal under a
/// minute, and minutes with one decimal from there on, also beyond an hour. Nothing is rounded up, so that a test never looks slower than it was.
pub(crate) fn duration_text(microseconds: u64) -> String {
    if microseconds < MILLISECOND {
        return "< 1 ms".to_owned();
    }
    if microseconds < SECOND {
        return format!("{} ms", microseconds / MILLISECOND);
    }
    let (unit, word) = if microseconds < MINUTE { (SECOND, "sec") } else { (MINUTE, "min") };
    let tenths = microseconds / (unit / 10);
    format!("{}.{} {word}", tenths / 10, tenths % 10)
}

/// Returns whether a test that took `microseconds` is slow, which the list shows in the color of a warning: from one second on.
pub(crate) const fn is_slow(microseconds: u64) -> bool {
    microseconds >= SECOND
}

#[cfg(test)]
#[path = "../tests/unit/test_duration.rs"]
mod tests;
