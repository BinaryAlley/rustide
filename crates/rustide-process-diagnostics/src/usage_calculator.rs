//! The [`UsageCalculator`] type.

use std::{num::NonZeroU32, time::Duration};

use rustide_platform::ProcessUsage;

use crate::{ProcessorShare, UsageMeasurement, session_clock::SessionMoment};

/// Works out how much of the processors a process used from how much processor time it had at different moments (DIAGTOOLS-113).
#[derive(Debug)]
pub(crate) struct UsageCalculator {
    /// How many processors the computer has.
    processor_count: NonZeroU32,
    /// The shortest stretch of session time that a value is worked out for.
    shortest_stretch: Duration,
    /// Where the stretch of the next value begins, once there was a reading.
    beginning: Option<Beginning>,
}

/// Where the stretch of the next value begins, and what was read last.
#[derive(Debug, Clone, Copy)]
struct Beginning {
    /// The session time.
    session_time: Duration,
    /// The processor time that the process had then, and what it used in pauses since.
    processor_time: Duration,
    /// The processor time of the last reading.
    last_processor_time: Duration,
    /// Whether the program ran at the last reading.
    was_running: bool,
}

impl UsageCalculator {
    /// Creates a calculator for a computer with `processor_count` processors that returns values for stretches from `shortest_stretch` on.
    pub(crate) const fn new(processor_count: NonZeroU32, shortest_stretch: Duration) -> Self {
        Self { processor_count, shortest_stretch, beginning: None }
    }

    /// Takes what the process used at `moment`, and returns the value for the time since the last one, unless too little time has passed. The first reading is
    /// only where the first stretch begins.
    pub(crate) fn take(&mut self, moment: SessionMoment, usage: ProcessUsage) -> Option<UsageMeasurement> {
        let processor_time = usage.processor_time;
        let next = Beginning { session_time: moment.session_time, processor_time, last_processor_time: processor_time, was_running: moment.is_running };
        let Some(beginning) = &mut self.beginning else {
            self.beginning = Some(next);
            return None;
        };
        if !beginning.was_running {
            // What the program did in a pause, it did for the debugger.
            beginning.processor_time += processor_time.saturating_sub(beginning.last_processor_time);
        }
        beginning.last_processor_time = processor_time;
        beginning.was_running = moment.is_running;
        let stretch = moment.session_time.saturating_sub(beginning.session_time);
        if stretch.is_zero() || stretch < self.shortest_stretch {
            return None;
        }
        let used = processor_time.saturating_sub(beginning.processor_time);
        let processor_share = ProcessorShare::new(used.div_duration_f64(stretch) / f64::from(self.processor_count.get()) * 100.0);
        *beginning = next;
        Some(UsageMeasurement { time: moment.session_time, private_bytes: usage.private_bytes, processor_share })
    }
}

#[cfg(test)]
#[path = "../tests/unit/usage_calculator.rs"]
mod tests;
