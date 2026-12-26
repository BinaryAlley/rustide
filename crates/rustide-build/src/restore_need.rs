//! Whether the packages of a solution have to be restored: [`restore_need`], [`RestoreNeed`] and [`RestoreReason`].

use std::path::PathBuf;

use rustide_host_protocol::RestoreFiles;

/// A project and why its packages have to be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RestoreNeed {
    /// The project's file.
    pub(crate) project: PathBuf,
    /// The reason.
    pub(crate) reason: RestoreReason,
}

/// Why the packages of a project have to be restored.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "nothing asks yet"))]
pub(crate) enum RestoreReason {
    /// They never were, or a file that the last restore wrote is not there any more.
    NeverRestored,
    /// The last restore failed.
    LastFailed,
    /// The file at the path, which decides which packages are needed, has changed since the last restore, or is not there any more.
    FileChanged(PathBuf),
    /// The file at the path, which says that a package is complete, is not in the package folder.
    PackageMissing(PathBuf),
    /// What the last restore wrote cannot be understood.
    Unreadable,
}

/// Returns the first of `projects`, each given as its file with what a restore reads and writes, whose packages have to be restored, or `None` when all are
/// there (RESTORE-003).
///
/// It looks only at files, so it does not matter who asks. It reads from the disk, so it must not run on the user interface thread.
#[cfg_attr(not(test), expect(dead_code, reason = "nothing asks yet"))]
pub(crate) fn restore_need(_projects: &[(PathBuf, RestoreFiles)]) -> Option<RestoreNeed> {
    None
}

#[cfg(test)]
#[path = "../tests/unit/restore_need.rs"]
mod tests;
