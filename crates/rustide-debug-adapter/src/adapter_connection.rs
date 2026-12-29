//! The [`AdapterConnection`] type.

use std::{
    fmt,
    io::{BufRead, Write},
};

use rustide_platform::ProcessTree;

/// A started debugger, as a [`crate::DebugAdapterClient`] talks to it: where its messages come from, where messages to
/// it go, and its process, which is ended with everything it started when the client is done with it.
pub struct AdapterConnection {
    /// The debugger's messages, each behind its header.
    pub reader: Box<dyn BufRead + Send>,
    /// Where messages to the debugger go.
    pub writer: Box<dyn Write + Send>,
    /// The debugger's process, if it is one.
    pub process: Option<ProcessTree>,
}

impl fmt::Debug for AdapterConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AdapterConnection").field("process", &self.process).finish_non_exhaustive()
    }
}

/// Ends the debugger `process`, if there is one, with everything it started, without waiting until it is gone.
pub(crate) fn end_adapter(process: Option<&ProcessTree>) {
    if let Some(Err(error)) = process.map(ProcessTree::end_by_force) {
        tracing::warn!(%error, "the debugger could not be ended");
    }
}

/// Ends the debugger `process`, if there is one, without waiting until it is gone, and leaves the program running that it has let go of (DEBUGRUN-161).
pub(crate) fn end_adapter_alone(process: Option<&ProcessTree>) {
    if let Some(Err(error)) = process.map(ProcessTree::end_alone_by_force) {
        tracing::warn!(%error, "the debugger could not be ended after it had let go of the program");
    }
}

#[cfg(test)]
#[path = "../tests/unit/adapter_connection.rs"]
mod tests;
