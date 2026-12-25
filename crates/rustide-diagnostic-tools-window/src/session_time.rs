//! The [`SessionTime`] type: a time of the session, which does not count while the program is paused (DIAGTOOLS-020).

use std::time::Duration;

/// The latest time there is: more than 300 years. It keeps every sum of times a number that can be drawn.
const LATEST: f64 = 1e13;

/// The milliseconds of a second.
const SECOND: f64 = 1_000.0;

/// How long the program of the session had run at some moment.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub(crate) struct SessionTime(f64);

impl SessionTime {
    /// Returns the time after `milliseconds`, which is the beginning of the session for a number that is none or lies before it.
    pub(crate) const fn from_milliseconds(milliseconds: f64) -> Self {
        // The greater of a number and one that is none is the number.
        Self(milliseconds.max(0.0).min(LATEST))
    }

    /// Returns how many milliseconds the time is after the beginning.
    pub(crate) const fn milliseconds(self) -> f64 {
        self.0
    }

    /// Returns the nearest whole number of milliseconds.
    pub(crate) fn whole_milliseconds(self) -> u64 {
        let rounded = Duration::try_from_secs_f64((self.0 + 0.5) / SECOND).unwrap_or_default();
        u64::try_from(rounded.as_millis()).unwrap_or(u64::MAX)
    }

    /// Returns the later one of the two.
    pub(crate) const fn later_of(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    /// Returns the earlier one of the two.
    pub(crate) const fn earlier_of(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }
}

impl From<Duration> for SessionTime {
    fn from(duration: Duration) -> Self {
        Self::from_milliseconds(duration.as_secs_f64() * SECOND)
    }
}

#[cfg(test)]
#[path = "../tests/unit/session_time.rs"]
mod tests;
