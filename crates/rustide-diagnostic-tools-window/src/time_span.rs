//! The [`TimeSpan`] type: a stretch of session time, such as the selected one (DIAGTOOLS-030).

use crate::session_time::SessionTime;

/// The time between two moments of the session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TimeSpan {
    /// Where it begins.
    start: SessionTime,
    /// Where it ends, which is not before the start.
    end: SessionTime,
}

impl TimeSpan {
    /// Returns the stretch between `one` moment and the `other`, whichever is the earlier one.
    pub(crate) const fn new(one: SessionTime, other: SessionTime) -> Self {
        Self { start: one.earlier_of(other), end: one.later_of(other) }
    }

    /// Returns where it begins.
    pub(crate) const fn start(self) -> SessionTime {
        self.start
    }

    /// Returns where it ends.
    pub(crate) const fn end(self) -> SessionTime {
        self.end
    }

    /// Returns how many milliseconds long it is.
    pub(crate) const fn length(self) -> f64 {
        self.end.milliseconds() - self.start.milliseconds()
    }

    /// Returns whether `time` lies in it: after its start and not after its end (DIAGTOOLS-134).
    pub(crate) fn holds(self, time: SessionTime) -> bool {
        !self.is_before(time) && time <= self.end
    }

    /// Returns whether `time` lies before what the stretch holds, which its start does unless the session begins there.
    pub(crate) fn is_before(self, time: SessionTime) -> bool {
        time <= self.start && self.start > SessionTime::default()
    }
}

#[cfg(test)]
#[path = "../tests/unit/time_span.rs"]
mod tests;
