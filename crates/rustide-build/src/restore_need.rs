//! Whether the packages of a solution have to be restored: [`restore_need`], [`RestoreNeed`] and [`RestoreReason`].

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustide_host_protocol::RestoreFiles;

use crate::last_restore::{LastRestore, RESULTS_FILE, written_files};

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
pub(crate) enum RestoreReason {
    /// They never were, or a file that the last restore wrote is not there any more.
    NeverRestored,
    /// The last restore failed.
    LastFailed,
    /// The file at the path, which decides which packages are needed, has changed since the last restore, or is not there any more.
    FileChanged(PathBuf),
    /// The file at the path, which says that a package is complete, is not in the package folder.
    PackageMissing(PathBuf),
    /// What the last restore wrote cannot be understood, or what the language host said about the project cannot be right.
    Unreadable,
}

/// What was found out about files so far. Most projects of a solution share their packages and the files that they import, and the disk is asked once for
/// each.
#[derive(Debug, Default)]
struct KnownFiles {
    /// When each file that decides about packages was last changed, or `None` for one that is not there or cannot be looked at.
    changes: HashMap<PathBuf, Option<SystemTime>>,
    /// Whether the file is there that says that a package is complete.
    packages: HashMap<PathBuf, bool>,
}

impl KnownFiles {
    /// Returns when the file at `path` was last changed.
    fn last_change(&mut self, path: &Path) -> Option<SystemTime> {
        if let Some(known) = self.changes.get(path) {
            return *known;
        }
        let changed = fs::metadata(path).and_then(|metadata| metadata.modified()).ok();
        self.changes.insert(path.to_path_buf(), changed);
        changed
    }

    /// Returns whether the file at `path`, which says that a package is complete, is there.
    fn has_package(&mut self, path: &Path) -> bool {
        if let Some(known) = self.packages.get(path) {
            return *known;
        }
        let is_there = path.is_file();
        self.packages.insert(path.to_path_buf(), is_there);
        is_there
    }
}

/// Returns the first of `projects`, each given as its file with what a restore reads and writes, whose packages have to be restored, or `None` when all are
/// there (RESTORE-003).
///
/// It looks only at files, so it does not matter who asks. It reads from the disk, so it must not run on the user interface thread.
pub(crate) fn restore_need(projects: &[(PathBuf, RestoreFiles)]) -> Option<RestoreNeed> {
    let mut known = KnownFiles::default();
    projects.iter().find_map(|(project, files)| reason_for(project, files, &mut known).map(|reason| RestoreNeed { project: project.clone(), reason }))
}

/// Returns why the packages of the project at `project`, for which a restore reads and writes `files`, have to be restored, if they have to.
fn reason_for(project: &Path, files: &RestoreFiles, known: &mut KnownFiles) -> Option<RestoreReason> {
    if !files.is_plausible() {
        return Some(RestoreReason::Unreadable);
    }
    let folder = Path::new(&files.folder);
    if !written_files(folder, project).iter().all(|written| written.is_file()) {
        return Some(RestoreReason::NeverRestored);
    }
    let restored_at = match fs::metadata(folder.join(RESULTS_FILE)).and_then(|metadata| metadata.modified()) {
        Ok(time) => time,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(RestoreReason::NeverRestored),
        Err(_) => return Some(RestoreReason::Unreadable),
    };
    let Some(last) = LastRestore::read(folder) else { return Some(RestoreReason::Unreadable) };
    if !last.has_succeeded {
        return Some(RestoreReason::LastFailed);
    }
    let changed = files.inputs.iter().map(Path::new).find(|input| known.last_change(input).is_none_or(|time| time > restored_at));
    if let Some(input) = changed {
        return Some(RestoreReason::FileChanged(input.to_path_buf()));
    }
    last.package_files.into_iter().find(|package| !known.has_package(package)).map(RestoreReason::PackageMissing)
}

#[cfg(test)]
#[path = "../tests/unit/restore_need.rs"]
mod tests;
