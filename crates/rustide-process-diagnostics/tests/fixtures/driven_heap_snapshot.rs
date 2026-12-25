//! The [`DrivenHeapSnapshot`] type.

use crate::{HeapSnapshotError, HeapSnapshotEvent, HeapSnapshotEvents, HeapSnapshotProgress, ToldHeap, fixtures::driven_events::wait_for};

/// Reads the events of a heap snapshot on the thread of a test.
#[derive(Debug)]
pub struct DrivenHeapSnapshot {
    /// The events.
    events: HeapSnapshotEvents,
}

impl DrivenHeapSnapshot {
    /// Creates a reader of `events`.
    pub const fn new(events: HeapSnapshotEvents) -> Self {
        Self { events }
    }

    /// Waits for the next event, and returns `None` when no more will come.
    ///
    /// # Panics
    ///
    /// When neither happens within a very long time.
    pub fn next_event(&mut self) -> Option<HeapSnapshotEvent> {
        let waited = wait_for(self.events.next());
        assert!(waited.is_some(), "the snapshot neither goes on nor ends");
        waited.flatten()
    }

    /// Returns the progress that is told up to the end, and what the snapshot has come to: `None` when it was canceled.
    ///
    /// # Panics
    ///
    /// When something follows the end, and as [`Self::next_event`] does.
    pub fn read_rest(&mut self) -> (Vec<HeapSnapshotProgress>, Option<Result<ToldHeap, HeapSnapshotError>>) {
        let mut progress = Vec::new();
        let outcome = loop {
            match self.next_event() {
                Some(HeapSnapshotEvent::Progressed(step)) => progress.push(step),
                Some(HeapSnapshotEvent::Finished(heap)) => break Some(Ok(heap)),
                Some(HeapSnapshotEvent::Failed(error)) => break Some(Err(error)),
                None => break None,
            }
        };
        assert!(self.next_event().is_none(), "something came after the end of the snapshot");
        (progress, outcome)
    }

    /// Returns what the snapshot has come to, as [`Self::read_rest`] does.
    ///
    /// # Panics
    ///
    /// As [`Self::read_rest`] does.
    pub fn outcome(&mut self) -> Option<Result<ToldHeap, HeapSnapshotError>> {
        self.read_rest().1
    }
}
