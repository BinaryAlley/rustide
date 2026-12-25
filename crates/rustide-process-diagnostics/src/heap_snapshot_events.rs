//! The [`HeapSnapshotEvents`] type.

use std::sync::Arc;

use crate::{HeapSnapshotEvent, heap_snapshot_reporter::SharedHeapSnapshot};

/// Where the events of a [`HeapSnapshotCapture`](crate::HeapSnapshotCapture) are read.
#[derive(Debug)]
pub struct HeapSnapshotEvents {
    /// What was not read yet.
    shared: Arc<SharedHeapSnapshot>,
    /// Gets a signal after something was told, and is closed when nothing more will come.
    signal: async_channel::Receiver<()>,
    /// Whether the last event was read.
    is_over: bool,
}

impl HeapSnapshotEvents {
    /// Creates the reader of what `shared` has, which is told through `signal` when there is something to read.
    pub(crate) const fn new(shared: Arc<SharedHeapSnapshot>, signal: async_channel::Receiver<()>) -> Self {
        Self { shared, signal, is_over: false }
    }

    /// Waits for the next event. A newer progress takes the place of one that was not read, so nothing piles up. Returns `None` after
    /// [`Finished`](HeapSnapshotEvent::Finished) or [`Failed`](HeapSnapshotEvent::Failed), and after the snapshot was canceled.
    ///
    /// The events arrive on the thread that polls this. A call that is given up while it waits loses nothing.
    pub async fn next(&mut self) -> Option<HeapSnapshotEvent> {
        while !self.is_over {
            if let Some(event) = self.shared.take() {
                self.is_over = !matches!(event, HeapSnapshotEvent::Progressed(_));
                return Some(event);
            }
            if self.signal.recv().await.is_err() {
                // What was told last can have come just before the end.
                self.is_over = true;
                return self.shared.take();
            }
        }
        None
    }
}
