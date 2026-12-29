//! The [`ProcessDiagnostics`] type.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use crate::{
    DiagnosticSource, ProcessDiagnosticsError, ProcessDiagnosticsEvents, SessionClock,
    collection_limits::CollectionLimits,
    event_reporter::EventReporter,
    measured_process::{MeasuredProcess, RunningProcess},
    runtime_topic::RuntimeTopic,
    runtime_watch::RuntimeWatch,
    usage_watch::UsageWatch,
};

/// Collects the numbers of one process while it runs: its memory and its use of the processors four to five times a second, its garbage collections, and the
/// exceptions that it throws.
///
/// This happens on three threads of its own, which end when the process ends or this handle is dropped. Nothing here waits for them, and they wait for nothing
/// without a limit: a program that is paused, never answers or sends nonsense only costs what it does not tell.
#[derive(Debug)]
#[must_use = "dropping it ends the collection"]
pub struct ProcessDiagnostics {
    /// Whether the numbers are still wanted. The threads look at it.
    is_wanted: Arc<AtomicBool>,
    /// The clock that the threads wait on.
    clock: SessionClock,
}

impl ProcessDiagnostics {
    /// Starts to collect the numbers of the process with the number `process_id`, with times of `clock`, and returns the events that tell them. Returns at
    /// once.
    ///
    /// Whoever controls the program pauses the `clock` when the program pauses and resumes it when the program goes on. One more measurement is made at a
    /// pause, and none until the program goes on.
    ///
    /// Everything that does not work is told as [`SourceFailed`](crate::ProcessDiagnosticsEvent::SourceFailed). A process that has ended already has no events.
    pub fn start(process_id: u32, clock: &SessionClock) -> (Self, ProcessDiagnosticsEvents) {
        Self::start_with(clock, CollectionLimits::default(), RuntimeTopic::ALL, move || {
            let process = RunningProcess::find(process_id)?;
            Some(Arc::new(process))
        })
    }

    /// Starts to collect as [`Self::start`] does, but only the memory: how much the process uses, its garbage collections, and what the runtime tells of its
    /// heap (MEMPROF-023).
    pub fn start_for_memory(process_id: u32, clock: &SessionClock) -> (Self, ProcessDiagnosticsEvents) {
        Self::start_with(clock, CollectionLimits::default(), &[RuntimeTopic::Memory], move || {
            let process = RunningProcess::find(process_id)?;
            Some(Arc::new(process))
        })
    }

    /// Starts to collect the numbers of the process that `find` returns, which is called on a thread of the collection, within `limits`. Its runtime is asked
    /// for `topics`.
    pub(crate) fn start_with(
        clock: &SessionClock,
        limits: CollectionLimits,
        topics: &'static [RuntimeTopic],
        find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>> + Send + 'static,
    ) -> (Self, ProcessDiagnosticsEvents) {
        let is_wanted = Arc::new(AtomicBool::new(true));
        let (reporter, events) = EventReporter::new(Arc::clone(&is_wanted));
        let thread_clock = clock.clone();
        let thread_reporter = reporter.clone();
        start_thread("process usage", DiagnosticSource::ProcessUsage, &reporter, move || {
            let Some(process) = find() else { return };
            for topic in topics.iter().copied() {
                let watch = RuntimeWatch { topic, process: Arc::clone(&process), clock: thread_clock.clone(), limits, reporter: thread_reporter.clone() };
                start_thread(topic.thread_name(), topic.source(), &thread_reporter, move || watch.run());
            }
            UsageWatch { process, clock: thread_clock, limits, reporter: thread_reporter }.run();
        });
        (Self { is_wanted, clock: clock.clone() }, events)
    }
}

impl Drop for ProcessDiagnostics {
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
        self.clock.wake();
    }
}

/// Runs `work`, which brings the numbers of `source`, on a thread of its own called `name`, or reports that there is no such thread.
fn start_thread(name: &str, source: DiagnosticSource, reporter: &EventReporter, work: impl FnOnce() + Send + 'static) {
    if let Err(error) = thread::Builder::new().name(name.to_owned()).spawn(work) {
        reporter.report_failure(source, ProcessDiagnosticsError::NoThread { reason: error.to_string() });
    }
}
