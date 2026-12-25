//! The [`TraceClock`] type.

use std::time::Duration;

use crate::trace_end::TraceEnd;

/// How many nanoseconds a second has.
const NANOSECONDS_PER_SECOND: u128 = 1_000_000_000;

/// The clock whose ticks a runtime writes beside its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TraceClock {
    /// The tick at which the runtime began to tell.
    start: i64,
    /// How many ticks a second has, which is not zero.
    frequency: u64,
}

impl TraceClock {
    /// Creates the clock that stood at `start` when the runtime began to tell and has `frequency` ticks a second.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when such a clock would not go forward.
    pub(crate) fn new(start: i64, frequency: i64) -> Result<Self, TraceEnd> {
        match u64::try_from(frequency) {
            Ok(frequency) if frequency > 0 => Ok(Self { start, frequency }),
            _ => Err(TraceEnd::Unreadable("its clock does not go forward")),
        }
    }

    /// Returns how long after the start of the trace the clock stood at `ticks`. An earlier tick counts as the start.
    pub(crate) fn since_start(self, ticks: i64) -> Duration {
        self.between(self.start, ticks)
    }

    /// Returns how much time is between `first` and `last`, which is none when `last` is earlier.
    pub(crate) fn between(self, first: i64, last: i64) -> Duration {
        let passed = u128::try_from(i128::from(last) - i128::from(first)).unwrap_or(0);
        let frequency = u128::from(self.frequency);
        let seconds = u64::try_from(passed / frequency).unwrap_or(u64::MAX);
        let nanoseconds = u32::try_from(passed % frequency * NANOSECONDS_PER_SECOND / frequency).unwrap_or(0);
        Duration::new(seconds, nanoseconds)
    }
}
