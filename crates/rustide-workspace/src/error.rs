//! The [`WorkspaceError`] type.

use std::path::PathBuf;

/// Why opening or loading a solution failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkspaceError {
    /// The solution file could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    SolutionFileUnreadable {
        /// The solution file.
        path: PathBuf,
        /// What the operating system reported.
        reason: String,
    },
    /// The solution file is not a valid `.sln` or `.slnx` file.
    #[error("{path:?} is not a valid solution file: {reason}")]
    SolutionFileInvalid {
        /// The solution file.
        path: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The file is neither a `.sln` nor a `.slnx` file.
    #[error("{path:?} is not a solution file")]
    UnsupportedSolutionFormat {
        /// The file.
        path: PathBuf,
    },
    /// The language host could not be started.
    #[error("the language host could not be started: {reason}")]
    HostStartFailed {
        /// What went wrong.
        reason: String,
    },
    /// The language host broke the protocol, exited, or reported a failure for the whole request.
    #[error("the language host failed: {reason}")]
    HostFailed {
        /// What went wrong, with the host's own message where it gave one.
        reason: String,
    },
}
