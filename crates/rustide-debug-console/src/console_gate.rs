//! The [`ConsoleGate`] type.

use crate::{ConsoleConversation, ConsoleError, ConsoleSecret};

/// Knows who may still connect for one window (DEBUGRUN-146): each of its two secrets opens one connection.
#[derive(Debug)]
pub struct ConsoleGate {
    /// Why nobody is let in.
    refusal: ConsoleError,
}

impl ConsoleGate {
    /// Creates the gate of a window whose host shows `host_secret` and whose startup hook shows `hook_secret`.
    pub fn new(host_secret: ConsoleSecret, hook_secret: ConsoleSecret) -> Self {
        drop((host_secret, hook_secret));
        Self { refusal: ConsoleError::Unsupported }
    }

    /// Returns the conversation of a connection that was just made, of which nobody knows yet whose it is.
    pub fn connect(&self) -> ConsoleConversation {
        ConsoleConversation::refused(self.refusal.clone())
    }

    /// Lets no startup hook in any more, because the hook was given up or the session has ended.
    pub const fn close_to_hook(&self) {
        let _: &ConsoleError = &self.refusal;
    }
}
