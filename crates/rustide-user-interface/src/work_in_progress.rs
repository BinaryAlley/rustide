//! The [`WorkInProgress`] and [`WorkGuard`] types.

use std::sync::Arc;

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

/// Knows which pieces of one kind of work are under way on any thread, such as files being saved, so that the way out of Rustide can wait for them
/// ([`crate::ExitWork`]). Its clones know the same work.
#[derive(Debug, Clone, Default)]
pub struct WorkInProgress {
    /// A channel for each piece of work that was under way when the last one began. It is closed once the piece has ended.
    begun: Arc<Mutex<Vec<Receiver<()>>>>,
}

/// A piece of work that is under way for as long as this lives.
#[derive(Debug)]
pub struct WorkGuard {
    /// Closes its channel when it is dropped.
    _open: Sender<()>,
}

impl WorkInProgress {
    /// Says that a piece of work has begun. It ends when the returned value is dropped.
    #[must_use = "the work ends when this is dropped"]
    pub fn begin(&self) -> WorkGuard {
        let (open, ended) = async_channel::bounded(1);
        let mut begun = self.begun.lock();
        begun.retain(|piece| !piece.is_closed());
        begun.push(ended);
        WorkGuard { _open: open }
    }

    /// Returns whether anything is under way now.
    pub fn is_under_way(&self) -> bool {
        self.first_open().is_some()
    }

    /// Waits until nothing is under way, which also covers what begins while this waits.
    pub async fn finished(self) {
        while let Some(piece) = self.first_open() {
            let _closed = piece.recv().await;
        }
    }

    /// Returns the channel of the first piece of work that has not ended.
    fn first_open(&self) -> Option<Receiver<()>> {
        self.begun.lock().iter().find(|piece| !piece.is_closed()).cloned()
    }
}

#[cfg(test)]
#[path = "../tests/unit/work_in_progress.rs"]
mod tests;
