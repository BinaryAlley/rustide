//! The [`FolderWatchEvents`] type.

use std::sync::Arc;

use parking_lot::Mutex;

use crate::{FolderWatchEvent, waiting_changes::WaitingChanges};

/// Where the events of a [`FolderWatch`](crate::FolderWatch) are read.
#[derive(Debug)]
pub struct FolderWatchEvents {
    /// The changes that were not read yet.
    waiting: Arc<Mutex<WaitingChanges>>,
    /// Gets a signal after changes were added, and is closed when the watch is dropped.
    signal: async_channel::Receiver<()>,
}

impl FolderWatchEvents {
    /// Creates the reader of `waiting`, which is told through `signal` when there is something to read.
    pub(crate) const fn new(waiting: Arc<Mutex<WaitingChanges>>, signal: async_channel::Receiver<()>) -> Self {
        Self { waiting, signal }
    }

    /// Waits until something has changed and returns everything that was reported since the last call, or `None` when the watch was dropped and nothing is
    /// left.
    ///
    /// A call that is given up while it waits loses nothing.
    pub async fn next(&mut self) -> Option<FolderWatchEvent> {
        loop {
            let event = self.waiting.lock().take();
            if event.is_some() {
                return event;
            }
            if self.signal.recv().await.is_err() {
                return self.waiting.lock().take();
            }
        }
    }
}
