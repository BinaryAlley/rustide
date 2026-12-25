//! The [`UsageWatch`] type.

use std::{sync::Arc, time::Instant};

use rustide_platform::processor_count;

use crate::{
    DiagnosticSource, ProcessDiagnosticsError, ProcessDiagnosticsEvent, SessionClock, collection_limits::CollectionLimits, event_reporter::EventReporter,
    measured_process::MeasuredProcess, usage_calculator::UsageCalculator,
};

/// Measures the memory and the use of the processors of a process again and again.
#[derive(Debug)]
pub(crate) struct UsageWatch {
    /// The process.
    pub(crate) process: Arc<dyn MeasuredProcess>,
    /// The clock of the session.
    pub(crate) clock: SessionClock,
    /// How often to measure.
    pub(crate) limits: CollectionLimits,
    /// Where the measurements go.
    pub(crate) reporter: EventReporter,
}

impl UsageWatch {
    /// Measures until the process has ended, the operating system refuses, or nobody wants to know any more.
    pub(crate) fn run(&self) {
        let mut calculator = UsageCalculator::new(processor_count(), self.limits.shortest_stretch);
        while self.reporter.is_wanted() {
            // A pause or its end is a reason to measure at once, so that the values reach up to the pause and leave out what happens in it.
            let seen = self.clock.change_count();
            let deadline = Instant::now() + self.limits.measuring_interval;
            match self.process.usage() {
                Ok(Some(usage)) => {
                    if let Some(measurement) = calculator.take(self.clock.moment(), usage) {
                        self.reporter.report([ProcessDiagnosticsEvent::UsageMeasured(measurement)]);
                    }
                }
                Ok(None) => return,
                Err(error) => {
                    let refusal = ProcessDiagnosticsError::UsageRefused { reason: error.to_string() };
                    return self.reporter.report_failure(DiagnosticSource::ProcessUsage, refusal);
                }
            }
            self.clock.wait_for_change(seen, deadline);
        }
    }
}
