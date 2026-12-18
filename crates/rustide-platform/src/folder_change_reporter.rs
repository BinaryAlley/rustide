//! The [`FolderChangeReporter`] type.

use std::{path::PathBuf, sync::Arc};

use parking_lot::Mutex;

use crate::{FolderWatchEvents, waiting_changes::WaitingChanges};

/// Reports changes to whoever reads the events of a [`FolderWatch`](crate::FolderWatch).
#[derive(Debug, Clone)]
pub struct FolderChangeReporter {
    /// The changes that were not read yet.
    waiting: Arc<Mutex<WaitingChanges>>,
    /// Wakes the reader. One signal is enough, however many changes wait.
    signal: async_channel::Sender<()>,
}

impl FolderChangeReporter {
    /// Creates a reporter and the reader of what it reports, between which at most `maximum` paths wait.
    pub(crate) fn new(maximum: usize) -> (Self, FolderWatchEvents) {
        let waiting = Arc::new(Mutex::new(WaitingChanges::new(maximum)));
        let (sender, receiver) = async_channel::bounded(1);
        (Self { waiting: Arc::clone(&waiting), signal: sender }, FolderWatchEvents::new(waiting, receiver))
    }

    /// Reports that something may have changed at `paths`.
    pub fn changed(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut waiting = self.waiting.lock();
        for path in paths {
            waiting.add(path);
        }
        drop(waiting);
        self.wake_reader();
    }

    /// Reports that changes were lost, so that everything has to be looked at again.
    pub fn changes_lost(&self) {
        self.waiting.lock().add_loss();
        self.wake_reader();
    }

    /// Ends the events after what is still waiting.
    pub(crate) fn close(&self) {
        self.signal.close();
    }

    /// Makes the reader look at what waits.
    fn wake_reader(&self) {
        // A full channel already holds the signal, and a closed one has nobody to wake.
        let _is_first_signal: bool = self.signal.try_send(()).is_ok();
    }
}
