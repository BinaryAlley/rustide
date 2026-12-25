//! The [`DrivenEvents`] type.

use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread::{self, Thread},
    time::{Duration, Instant},
};

use crate::{ProcessDiagnosticsEvent, ProcessDiagnosticsEvents};

/// How long a test waits for an event. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(120);

/// Wakes the thread that waits for events.
struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Reads the events of a collection on the thread of a test.
#[derive(Debug)]
pub struct DrivenEvents {
    /// The events.
    events: ProcessDiagnosticsEvents,
}

impl DrivenEvents {
    /// Creates a reader of `events`.
    pub const fn new(events: ProcessDiagnosticsEvents) -> Self {
        Self { events }
    }

    /// Waits for the next events, and returns `None` when no more will come or none came for a very long time.
    pub fn next_batch(&mut self) -> Option<Vec<ProcessDiagnosticsEvent>> {
        let begin = Instant::now();
        let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
        let mut future = pin!(self.events.next());
        while begin.elapsed() < PATIENCE {
            if let Poll::Ready(batch) = future.as_mut().poll(&mut Context::from_waker(&waker)) {
                return batch;
            }
            thread::park_timeout(PATIENCE);
        }
        None
    }

    /// Returns the events up to the ones that came together with the first for which `is_wanted` holds, or all when none does.
    pub fn until(&mut self, is_wanted: impl Fn(&ProcessDiagnosticsEvent) -> bool) -> Vec<ProcessDiagnosticsEvent> {
        let mut read = Vec::new();
        while let Some(batch) = self.next_batch() {
            let has_come = batch.iter().any(&is_wanted);
            read.extend(batch);
            if has_come {
                break;
            }
        }
        read
    }

    /// Returns all events up to the end.
    pub fn read_rest(&mut self) -> Vec<ProcessDiagnosticsEvent> {
        self.until(|_| false)
    }
}
