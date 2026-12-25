//! The [`ConsoleGate`] type.

use std::sync::Arc;

use parking_lot::Mutex;

use crate::{ConsoleConversation, ConsoleSecret, expected_secrets::ExpectedSecrets};

/// Knows who may still connect for one window (DEBUGRUN-146): each of its two secrets opens one connection.
#[derive(Debug)]
pub struct ConsoleGate {
    /// The secrets that still let somebody in.
    secrets: Arc<Mutex<ExpectedSecrets>>,
}

impl ConsoleGate {
    /// Creates the gate of a window whose host shows `host_secret` and whose startup hook shows `hook_secret`.
    pub fn new(host_secret: ConsoleSecret, hook_secret: ConsoleSecret) -> Self {
        Self { secrets: Arc::new(Mutex::new(ExpectedSecrets { host: Some(host_secret), hook: Some(hook_secret) })) }
    }

    /// Returns the conversation of a connection that was just made, of which nobody knows yet whose it is.
    pub fn connect(&self) -> ConsoleConversation {
        ConsoleConversation::new(Arc::clone(&self.secrets), true)
    }

    /// Lets no startup hook in any more, because the hook was given up or the session has ended.
    pub fn close_to_hook(&self) {
        self.secrets.lock().hook = None;
    }

    /// Returns the conversation of a connection from another process than the one that Rustide started as the host. The secret of the host lets nobody in
    /// there, and stays good for the host.
    pub(crate) fn connect_other_process(&self) -> ConsoleConversation {
        ConsoleConversation::new(Arc::clone(&self.secrets), false)
    }

    /// Returns whether the startup hook can still come.
    pub(crate) fn expects_hook(&self) -> bool {
        self.secrets.lock().hook.is_some()
    }
}
