//! The [`HeapSnapshotReporter`] and [`SharedHeapSnapshot`] types.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use parking_lot::Mutex;

use crate::{HeapSnapshotError, HeapSnapshotEvent, HeapSnapshotProgress, ToldHeap};

/// What the thread of a heap snapshot, the one who wants it and the one who reads its events share.
#[derive(Debug)]
pub(crate) struct SharedHeapSnapshot {
    /// Whether the snapshot is still wanted. Once it is not, nothing waits any more.
    is_wanted: AtomicBool,
    /// What was not read yet.
    waiting: Mutex<WaitingEvents>,
}

/// What a heap snapshot has told and nobody has read.
#[derive(Debug, Default)]
struct WaitingEvents {
    /// The newest progress.
    progress: Option<HeapSnapshotProgress>,
    /// What the snapshot has come to.
    outcome: Option<Result<ToldHeap, HeapSnapshotError>>,
}

/// Reports how a heap snapshot goes on. The events end when all clones of the reporter are gone.
#[derive(Debug, Clone)]
pub(crate) struct HeapSnapshotReporter {
    /// What is shared.
    shared: Arc<SharedHeapSnapshot>,
    /// Wakes the reader. One signal is enough, however much waits.
    signal: async_channel::Sender<()>,
}

impl SharedHeapSnapshot {
    /// Creates what is shared about a snapshot that is wanted.
    pub(crate) fn new() -> Self {
        Self { is_wanted: AtomicBool::new(true), waiting: Mutex::default() }
    }

    /// Returns what holds as long as the snapshot is wanted.
    pub(crate) const fn is_wanted(&self) -> &AtomicBool {
        &self.is_wanted
    }

    /// Ends the snapshot, but keeps an outcome that nobody has read, which cannot be read any more, until [`Self::cancel`].
    pub(crate) fn stop(&self) {
        self.is_wanted.store(false, Ordering::Relaxed);
    }

    /// Ends the snapshot. An outcome that nobody has read goes with it, and so does its file.
    pub(crate) fn cancel(&self) {
        self.stop();
        // The lock makes sure that an outcome that comes later sees the change. The file is deleted after the lock is open again.
        let unread = self.waiting.lock().outcome.take();
        drop(unread);
    }

    /// Returns what waits: first the progress, then the outcome.
    pub(crate) fn take(&self) -> Option<HeapSnapshotEvent> {
        let mut waiting = self.waiting.lock();
        if !self.is_wanted.load(Ordering::Relaxed) {
            return None;
        }
        let progress = waiting.progress.take().map(HeapSnapshotEvent::Progressed);
        progress.or_else(|| waiting.outcome.take().map(|outcome| outcome.map_or_else(HeapSnapshotEvent::Failed, HeapSnapshotEvent::Finished)))
    }
}

impl HeapSnapshotReporter {
    /// Creates a reporter for the snapshot of `shared` that wakes the reader through `signal`.
    pub(crate) const fn new(shared: Arc<SharedHeapSnapshot>, signal: async_channel::Sender<()>) -> Self {
        Self { shared, signal }
    }

    /// Returns what holds as long as the snapshot is wanted.
    pub(crate) fn is_wanted(&self) -> &AtomicBool {
        self.shared.is_wanted()
    }

    /// Reports `progress`, which takes the place of one that was not read.
    pub(crate) fn report_progress(&self, progress: HeapSnapshotProgress) {
        self.shared.waiting.lock().progress = Some(progress);
        self.wake_reader();
    }

    /// Reports what the snapshot has come to, unless it was canceled.
    pub(crate) fn report_outcome(&self, outcome: Result<ToldHeap, HeapSnapshotError>) {
        if let Err(error) = &outcome {
            tracing::warn!(%error, "there is no heap snapshot");
        }
        let mut waiting = self.shared.waiting.lock();
        let unwanted = if self.is_wanted().load(Ordering::Relaxed) {
            waiting.outcome = Some(outcome);
            None
        } else {
            Some(outcome)
        };
        drop(waiting);
        // With a heap that nobody wants goes its file.
        drop(unwanted);
        self.wake_reader();
    }

    /// Makes the reader look at what waits.
    fn wake_reader(&self) {
        // A full channel already holds the signal, and a closed one has nobody to wake.
        let _is_first_signal: bool = self.signal.try_send(()).is_ok();
    }
}
