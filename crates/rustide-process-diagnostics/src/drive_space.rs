//! The [`DriveSpace`] type.

use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use crate::{HeapSnapshotError, heap_snapshot_limits::HeapSnapshotLimits};

/// Tells how many bytes are free on the drive of a folder.
type FreeSpace = Box<dyn FnMut(&Path) -> io::Result<u64> + Send>;

/// Watches that the file of a heap snapshot does not fill its drive (MEMPROF-107).
pub(crate) struct DriveSpace {
    /// Tells how much is free.
    free_space: FreeSpace,
    /// The folder of the file.
    folder: PathBuf,
    /// How much has to be free.
    minimum: u64,
    /// After how many written bytes to look again.
    interval: u64,
    /// How many bytes were written since the last look.
    unchecked: u64,
}

impl DriveSpace {
    /// Creates the watch over the drive with the folder of the file `path`, of which `free_space` tells how much is free.
    pub(crate) fn new(path: &Path, limits: &HeapSnapshotLimits, free_space: FreeSpace) -> Self {
        // A name without a folder is in the current one.
        let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        Self { free_space, folder: folder.to_owned(), minimum: limits.minimum_free_space, interval: limits.free_space_interval, unchecked: 0 }
    }

    /// Looks how much is free.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when it is too little, or the operating system does not tell.
    pub(crate) fn check(&mut self) -> Result<(), HeapSnapshotError> {
        self.unchecked = 0;
        if (self.free_space)(&self.folder)? < self.minimum {
            let reason = format!("less than {} MB are free on its drive", self.minimum / (1024 * 1024));
            return Err(HeapSnapshotError::FileFailed { reason });
        }
        Ok(())
    }

    /// Takes in that `count` more bytes were written, and looks how much is free when these are enough since the last time.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check`] returns.
    pub(crate) fn take_written(&mut self, count: u64) -> Result<(), HeapSnapshotError> {
        self.unchecked = self.unchecked.saturating_add(count);
        if self.unchecked >= self.interval { self.check() } else { Ok(()) }
    }
}

impl fmt::Debug for DriveSpace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DriveSpace").field("minimum", &self.minimum).field("unchecked", &self.unchecked).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/drive_space.rs"]
mod tests;
