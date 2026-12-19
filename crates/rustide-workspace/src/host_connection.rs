//! The [`HostConnection`] type.

use std::{
    fmt,
    io::{BufRead, Write},
};

use rustide_platform::ProcessTree;

/// A started language host, as a [`crate::LanguageHostClient`] talks to it: where its messages come from, where
/// messages to it go, and its process, which is ended with everything it started when the client is done with it.
pub struct HostConnection {
    /// The host's messages, one per line, starting with its ready notification.
    pub reader: Box<dyn BufRead + Send>,
    /// Where messages to the host go.
    pub writer: Box<dyn Write + Send>,
    /// The host's process, if it is one.
    pub process: Option<ProcessTree>,
}

impl fmt::Debug for HostConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("HostConnection").field("process", &self.process).finish_non_exhaustive()
    }
}

/// Ends the host `process`, if there is one, with everything it started, without waiting until it is gone.
pub(crate) fn end_host(process: Option<&ProcessTree>) {
    if let Some(Err(error)) = process.map(ProcessTree::end_by_force) {
        tracing::warn!(%error, "the language host could not be ended");
    }
}
