//! The [`EventReporter`] type.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use parking_lot::Mutex;

use crate::{DiagnosticSource, ProcessDiagnosticsError, ProcessDiagnosticsEvent, ProcessDiagnosticsEvents};

/// Reports what the threads of a collection find out to whoever reads the [`ProcessDiagnosticsEvents`]. These end when all clones of the reporter are gone.
#[derive(Debug, Clone)]
pub(crate) struct EventReporter {
    /// The events that were not read yet.
    waiting: Arc<Mutex<Vec<ProcessDiagnosticsEvent>>>,
    /// Wakes the reader. One signal is enough, however many events wait.
    signal: async_channel::Sender<()>,
    /// Whether the events are still wanted.
    is_wanted: Arc<AtomicBool>,
}

impl EventReporter {
    /// Creates a reporter that reports as long as `is_wanted` holds, and the reader of what it reports.
    pub(crate) fn new(is_wanted: Arc<AtomicBool>) -> (Self, ProcessDiagnosticsEvents) {
        let waiting = Arc::default();
        let (signal, receiver) = async_channel::bounded(1);
        let events = ProcessDiagnosticsEvents::new(Arc::clone(&waiting), receiver);
        (Self { waiting, signal, is_wanted }, events)
    }

    /// Returns whether anybody still wants to know something.
    pub(crate) fn is_wanted(&self) -> bool {
        self.is_wanted.load(Ordering::Relaxed)
    }

    /// Returns what tells the same to others.
    pub(crate) fn wanted_mark(&self) -> &AtomicBool {
        &self.is_wanted
    }

    /// Reports `events` together. When too many wait already, those that have no room are left out.
    pub(crate) fn report(&self, events: impl IntoIterator<Item = ProcessDiagnosticsEvent>) {
        let mut waiting = self.waiting.lock();
        let room = ProcessDiagnosticsEvents::MAXIMUM_WAITING.saturating_sub(waiting.len());
        waiting.extend(events.into_iter().take(room));
        drop(waiting);
        self.wake_reader();
    }

    /// Reports that `source` tells no more because of `error`. This is never left out: there is one for each source at most.
    pub(crate) fn report_failure(&self, source: DiagnosticSource, error: ProcessDiagnosticsError) {
        tracing::warn!(?source, %error, "some numbers of the debugged program are not collected");
        self.waiting.lock().push(ProcessDiagnosticsEvent::SourceFailed { source, error });
        self.wake_reader();
    }

    /// Makes the reader look at what waits.
    fn wake_reader(&self) {
        // A full channel already holds the signal, and a closed one has nobody to wake.
        let _is_first_signal: bool = self.signal.try_send(()).is_ok();
    }
}
