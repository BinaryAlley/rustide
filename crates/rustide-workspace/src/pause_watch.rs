//! The [`PauseWatch`] type.

use async_channel::{Receiver, Sender};

/// Tells whoever waits for an answer that a [`crate::DebugSession`] asked for about a pause of the program when that pause is over, so that the answer is
/// waited for no longer (DEBUGRUN-027). Every copy tells of the same pause.
#[derive(Debug, Clone)]
pub(crate) struct PauseWatch {
    /// Closed when the pause is over. Nothing is ever sent through it.
    sender: Sender<()>,
    /// Where those that wait learn that the pause is over.
    receiver: Receiver<()>,
}

impl PauseWatch {
    /// Creates the watch of a pause that lasts.
    pub(crate) fn new() -> Self {
        let (sender, receiver) = async_channel::bounded(1);
        Self { sender, receiver }
    }

    /// Says that the pause is over, to this watch and to every copy of it. Nothing changes when that was said already.
    pub(crate) fn end(&self) {
        self.sender.close();
    }

    /// Waits until the pause is over, and not at all when it is.
    pub(crate) async fn ended(&self) {
        // Nothing is sent, so this ends when the channel is closed.
        while self.receiver.recv().await.is_ok() {}
    }
}

#[cfg(test)]
#[path = "../tests/unit/pause_watch.rs"]
mod tests;
