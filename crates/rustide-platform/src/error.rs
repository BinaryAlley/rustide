//! The [`FolderWatchError`] and [`DownloadError`] types.

use std::path::PathBuf;

/// Why a resource could not be downloaded from a web address.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadError {
    /// The address does not use HTTPS.
    #[error("the address {url} is not an HTTPS address")]
    NotHttps {
        /// The rejected address.
        url: String,
    },
    /// The server answered with a status other than success.
    #[error("the server refused to send {url} with status {status}")]
    Refused {
        /// The address.
        url: String,
        /// The status the server answered with.
        status: u16,
    },
    /// The resource is larger than allowed.
    #[error("the resource at {url} is larger than {limit} bytes")]
    TooLarge {
        /// The address.
        url: String,
        /// The largest size allowed, in bytes.
        limit: u64,
    },
    /// The request failed or the connection broke before the whole resource arrived.
    #[error("downloading {url} failed: {reason}")]
    Failed {
        /// The address.
        url: String,
        /// What the network library reported.
        reason: String,
    },
}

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
