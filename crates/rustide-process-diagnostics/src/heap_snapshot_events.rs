//! The [`HeapSnapshotEvents`] type.

use std::{convert::Infallible, sync::Arc};

use crate::{HeapSnapshotEvent, heap_snapshot_reporter::SharedHeapSnapshot};

/// Where the events of a [`HeapSnapshotCapture`](crate::HeapSnapshotCapture) are read.
#[derive(Debug)]
pub struct HeapSnapshotEvents {
    /// What was not read yet.
    shared: Arc<SharedHeapSnapshot>,
    /// Gets a signal after something was told, and is closed when nothing more will come.
    signal: async_channel::Receiver<()>,
    /// Is closed when the thread of the snapshot is gone. Nothing is ever sent.
    presence: async_channel::Receiver<Infallible>,
    /// Whether the last event was read.
    is_over: bool,
}

impl HeapSnapshotEvents {
    /// Creates the reader of what `shared` has, which is told through `signal` when there is something to read. The thread of the snapshot holds the other
    /// end of `presence` until its end.
    pub(crate) const fn new(shared: Arc<SharedHeapSnapshot>, signal: async_channel::Receiver<()>, presence: async_channel::Receiver<Infallible>) -> Self {
        Self { shared, signal, presence, is_over: false }
    }

    /// Waits for the next event. A newer progress takes the place of one that was not read, so nothing piles up. Returns `None` after
    /// [`Finished`](HeapSnapshotEvent::Finished) or [`Failed`](HeapSnapshotEvent::Failed), and after the snapshot was canceled.
    ///
    /// The events arrive on the thread that polls this. A call that is given up while it waits loses nothing.
    pub async fn next(&mut self) -> Option<HeapSnapshotEvent> {
        while !self.is_over {
            if let Some(event) = self.take() {
                return Some(event);
            }
            if self.signal.recv().await.is_err() {
                return self.take_last();
            }
        }
        None
    }

    /// Does what [`Self::next`] does for a thread that has nothing else to do, and holds it up. It is not for the UI thread.
    pub fn next_blocking(&mut self) -> Option<HeapSnapshotEvent> {
        while !self.is_over {
            if let Some(event) = self.take() {
                return Some(event);
            }
            if self.signal.recv_blocking().is_err() {
                return self.take_last();
            }
        }
        None
    }

    /// Waits until the thread of the snapshot is gone, and with it the connection to the runtime and, unless the snapshot has finished, its file. That comes a
    /// moment after the last event and after a cancellation. This holds up the thread that calls it, so it is not for the UI thread.
    pub fn wait_until_gone(&self) {
        // Nothing can be sent, so this only returns when the channel is closed.
        let is_gone = self.presence.recv_blocking().is_err();
        debug_assert!(is_gone, "nobody can send what does not exist");
    }

    /// Returns what waits, if anything does.
    fn take(&mut self) -> Option<HeapSnapshotEvent> {
        let event = self.shared.take()?;
        self.is_over = !matches!(event, HeapSnapshotEvent::Progressed(_));
        Some(event)
    }

    /// Returns what waits when nothing more will come: what was told last can have come just before the end.
    fn take_last(&mut self) -> Option<HeapSnapshotEvent> {
        self.is_over = true;
        self.shared.take()
    }
}
