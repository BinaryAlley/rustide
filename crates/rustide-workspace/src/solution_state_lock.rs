//! The [`SolutionStateLock`] type.

use std::{io, path::Path};

use crate::{
    folder_lock::FolderLock,
    hidden_folder::{EntryKind, entry_kind, in_the_way},
};

/// The name of the lock file in the folder of a solution. It exists only while the lock is held, or after a crash, which does no harm.
const LOCK_FILE_NAME: &str = "folder.lock";

/// The lock of a solution's folder ([`crate::SolutionStateFolder::lock`]), the file `folder.lock` in it (ADR 0007, point 14). Dropping it gives it up, and so
/// does the end of the process.
#[derive(Debug)]
#[must_use]
pub struct SolutionStateLock {
    /// The lock, which is held as long as this lives.
    _lock: FolderLock,
}

impl SolutionStateLock {
    /// Waits until nobody else holds the lock of the solution's own folder `folder`, which exists, and takes it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the lock file cannot be created or locked, and an error of its own when something that no Rustide made has
    /// its name (SOLSTATE-008), also a link (SOLSTATE-009). That is left as it is.
    pub(crate) fn take(folder: &Path) -> io::Result<Self> {
        let path = folder.join(LOCK_FILE_NAME);
        if entry_kind(&path)?.is_some_and(|kind| kind != EntryKind::File) {
            return Err(in_the_way(&path));
        }
        Ok(Self { _lock: FolderLock::take(folder, LOCK_FILE_NAME)? })
    }
}
