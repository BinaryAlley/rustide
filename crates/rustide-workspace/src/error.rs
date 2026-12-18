//! The [`WorkspaceError`], [`TextFileError`] and [`SettingsFileError`] types.

use std::path::PathBuf;

use rustide_text::TextError;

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

/// Why reading or saving a document failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextFileError {
    /// The file could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file is not text in an encoding the editor reads.
    #[error("cannot open {path:?} as text: {source}")]
    NotText {
        /// The file.
        path: PathBuf,
        /// Why its bytes are not text.
        source: TextError,
    },
    /// The file could not be written.
    #[error("cannot save {path:?}: {reason}")]
    Unwritable {
        /// The file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}

/// Why reading or writing the settings file failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsFileError {
    /// The file exists and could not be read from disk.
    #[error("cannot read {path:?}: {reason}")]
    Unreadable {
        /// The settings file.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
    /// The file is not a JSON object, and was kept under another name.
    #[error("{path:?} does not hold settings and was kept as {kept_as:?}: {reason}")]
    Broken {
        /// The settings file, which no longer exists.
        path: PathBuf,
        /// What the file is called now.
        kept_as: PathBuf,
        /// What is wrong with it.
        reason: String,
    },
    /// The file, or what is needed to write it, could not be written.
    #[error("cannot write {path:?}: {reason}")]
    Unwritable {
        /// The file or folder that could not be written.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}
