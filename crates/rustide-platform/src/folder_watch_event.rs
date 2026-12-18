//! The [`FolderWatchEvent`] type.

use std::path::PathBuf;

/// What a [`FolderWatch`](crate::FolderWatch) says about the folders it follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderWatchEvent {
    /// Something may have changed at some paths.
    ///
    /// A path says where to look and not what happened there: what it names may be new, changed, renamed or gone, or may already be as it was before.
    Changed {
        /// Where to look: each path once, in the order they were first reported. Each begins with the followed folder as it was given to
        /// [`FolderWatch::watch`](crate::FolderWatch::watch).
        paths: Vec<PathBuf>,
    },
    /// Changes were lost, so everything in the followed folders has to be looked at again. The watch goes on, but a folder that the operating system has given
    /// up is no longer in [`FolderWatch::folders`](crate::FolderWatch::folders).
    ChangesLost,
}
