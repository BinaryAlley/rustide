//! The [`ProcessDiagnosticsEvents`] type.

use std::{mem, sync::Arc};

use parking_lot::Mutex;

use crate::ProcessDiagnosticsEvent;

/// Where the events of a [`ProcessDiagnostics`](crate::ProcessDiagnostics) are read.
#[derive(Debug)]
pub struct ProcessDiagnosticsEvents {
    /// The events that were not read yet.
    waiting: Arc<Mutex<Vec<ProcessDiagnosticsEvent>>>,
    /// Gets a signal after events were added, and is closed when no more will come.
    signal: async_channel::Receiver<()>,
}

impl ProcessDiagnosticsEvents {
    /// How many measurements, garbage collections and exceptions can wait to be read, more than half an hour of measurements. When nobody reads for so long,
    /// newer ones are left out. Garbage collections that were left out show as a gap in their [`number`](crate::GarbageCollection::number).
    pub const MAXIMUM_WAITING: usize = 10_000;

    /// Creates the reader of `waiting`, which is told through `signal` when there is something to read.
    pub(crate) const fn new(waiting: Arc<Mutex<Vec<ProcessDiagnosticsEvent>>>, signal: async_channel::Receiver<()>) -> Self {
        Self { waiting, signal }
    }

    /// Waits until something was found out and returns everything since the last call, in the order in which it was found out. Returns `None` when nothing more
    /// will come: the process has ended, the [`ProcessDiagnostics`](crate::ProcessDiagnostics) was dropped, or every source has failed.
    ///
    /// The events arrive on the thread that polls this, never on one of the collection. A call that is given up while it waits loses nothing.
    pub async fn next(&mut self) -> Option<Vec<ProcessDiagnosticsEvent>> {
        loop {
            let events = self.take();
            if events.is_some() {
                return events;
            }
            if self.signal.recv().await.is_err() {
                return self.take();
            }
        }
    }

    /// Returns what waits, unless that is nothing.
    fn take(&self) -> Option<Vec<ProcessDiagnosticsEvent>> {
        let events = mem::take(&mut *self.waiting.lock());
        (!events.is_empty()).then_some(events)
    }
}
