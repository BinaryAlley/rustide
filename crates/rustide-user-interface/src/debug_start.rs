//! The [`DebugStart`] type.

use std::{fmt, path::PathBuf};

use rustide_debug_adapter::{AdapterConnection, DebugAdapterError, LaunchRequest};

/// Starts the debugger of one debugging session and returns the connection to it. It is called once, off the user interface thread.
pub type DebuggerStarter = Box<dyn FnOnce() -> Result<AdapterConnection, DebugAdapterError> + Send>;

/// What a debugging session debugs, with which debugger, and for which start: what a feature gives to [`crate::DebugService::begin`].
pub struct DebugStart {
    /// The number by which the feature knows the start that the session belongs to. The state `debug.session` tells it as `startNumber`, and
    /// [`crate::DebugService::progress_of`] answers by it.
    pub number: u64,
    /// The project file of the project that is started.
    pub project: PathBuf,
    /// The project's name.
    pub name: String,
    /// The program, as the debugger starts it.
    pub launch: LaunchRequest,
    /// Starts the debugger. It is not called when the session is refused.
    pub connect: DebuggerStarter,
}

impl fmt::Debug for DebugStart {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DebugStart")
            .field("number", &self.number)
            .field("project", &self.project)
            .field("name", &self.name)
            .field("launch", &self.launch)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_start.rs"]
mod tests;
