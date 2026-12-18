//! The [`FolderWatchError`] type.

use std::path::PathBuf;

/// Why folders or one folder cannot be watched.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FolderWatchError {
    /// There is no folder at the path.
    #[error("there is no folder {}", path.display())]
    NoFolder {
        /// The path.
        path: PathBuf,
    },
    /// The operating system does not let the folder be watched, for example because too many are watched already.
    #[error("cannot watch the folder {}: {reason}", path.display())]
    CannotWatch {
        /// The folder.
        path: PathBuf,
        /// What the operating system reported.
        reason: String,
    },
    /// The operating system offers no way to watch folders.
    #[error("cannot start watching folders: {reason}")]
    CannotStart {
        /// What the operating system reported.
        reason: String,
    },
}
