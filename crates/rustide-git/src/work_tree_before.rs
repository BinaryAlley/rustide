//! The [`WorkTreeBefore`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use rustide_platform::{normalize_lexically, path_from_bytes};

use crate::{ChangeKind, ChangeSection, RepositoryPath, RepositoryReader, RepositorySnapshot, repository_state::RepositoryState};

/// How many files with changes are looked at on the disk before an operation, which waits for that. It is some tens of milliseconds for so many.
const MAXIMUM_LOOKED_AT_COUNT: usize = 5_000;

/// What is known of the files of a working folder right before an operation, from which [`Self::changed_files`] finds out afterwards which of them the
/// operation has changed (DIAG-016).
///
/// Only the commit and the changed files that Git tells are compared, and the length and the time of files, never what is in a file. So line endings and
/// filters make no difference, and the work grows with what differs and not with the repository.
#[derive(Debug)]
pub(crate) struct WorkTreeBefore {
    /// The repository as it was read last.
    state: Arc<RepositoryState>,
    /// Each file that had changes, as it was on the disk, or `None` when there were too many to look at.
    looked_at: Option<BTreeMap<RepositoryPath, FileOnDisk>>,
}

/// A file as the disk has it, by which one that was written is told from one that was left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileOnDisk {
    /// There is none.
    Gone,
    /// It is a folder, such as another repository in this one, which is no file.
    Folder,
    /// It has this length and was written at this time, if the system tells that.
    File(u64, Option<SystemTime>),
    /// Nobody can tell.
    Unknown,
}

impl WorkTreeBefore {
    /// Looks at the files with changes of the repository in `state` on the disk, so it belongs on a background thread.
    pub(crate) fn look(state: Arc<RepositoryState>) -> Self {
        let looked_at = state.snapshot().and_then(|snapshot| {
            let paths = changed_paths(snapshot);
            let is_few = paths.len() <= MAXIMUM_LOOKED_AT_COUNT;
            is_few.then(|| paths.into_iter().map(|path| (path.clone(), FileOnDisk::of(&snapshot.top_folder, path))).collect())
        });
        Self { state, looked_at }
    }

    /// Returns the top folder of the repository.
    pub(crate) fn top_folder(&self) -> Option<&Path> {
        self.state.snapshot().map(|snapshot| snapshot.top_folder.as_path())
    }

    /// Asks `reader` which files differ between the commit that was checked out and the one that is now. This starts a program and waits for it.
    pub(crate) fn committed_differences(&self, reader: &dyn RepositoryReader) -> Vec<RepositoryPath> {
        let Some(snapshot) = self.state.snapshot() else { return Vec::new() };
        reader.read_files_changed_since(&snapshot.top_folder, snapshot.commit.as_deref()).unwrap_or_else(|error| {
            tracing::warn!(%error, "nobody can tell which files an operation has changed between two commits");
            Vec::new()
        })
    }

    /// Returns the files that are other ones than before, where `after` is the repository as it is now and `committed` what [`Self::committed_differences`]
    /// has found. This looks at files on the disk.
    ///
    /// A file that had changes before is another one when its length or its time is, whatever Git says about it now. One that had none is another one when it
    /// has changes now, or when the commits differ in it. When there is doubt, a file is among them: whoever is told of it finds that nothing has changed.
    pub(crate) fn changed_files(&self, after: &RepositorySnapshot, committed: &[RepositoryPath]) -> Vec<PathBuf> {
        let Some(before) = self.state.snapshot() else { return Vec::new() };
        let changed_before = changed_paths(before);
        let changed_now = changed_paths(after);
        let mut changed: BTreeSet<&RepositoryPath> = BTreeSet::new();
        changed.extend(changed_before.iter().copied().filter(|path| self.is_another(&before.top_folder, path)));
        changed.extend(changed_now.iter().copied().filter(|path| !changed_before.contains(path) && is_written_or_gone(before, after, path)));
        changed.extend(committed.iter().filter(|path| !changed_before.contains(path) && !changed_now.contains(path)));
        let paths = changed.into_iter().filter_map(|path| path_from_bytes(path.as_bytes()));
        paths.map(|path| normalize_lexically(&before.top_folder.join(path))).collect()
    }

    /// Returns whether the file `path`, which had changes, is another one on the disk now than before.
    fn is_another(&self, top_folder: &Path, path: &RepositoryPath) -> bool {
        let Some(known) = self.looked_at.as_ref().and_then(|files| files.get(path)) else { return true };
        let now = FileOnDisk::of(top_folder, path);
        now == FileOnDisk::Unknown || now != *known
    }
}

impl FileOnDisk {
    /// Looks at the file `path` of the repository at `top_folder`.
    fn of(top_folder: &Path, path: &RepositoryPath) -> Self {
        let Some(relative) = path_from_bytes(path.as_bytes()) else { return Self::Unknown };
        match fs::metadata(top_folder.join(relative)) {
            Ok(found) if found.is_dir() => Self::Folder,
            Ok(found) => Self::File(found.len(), found.modified().ok()),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Self::Gone,
            Err(_) => Self::Unknown,
        }
    }
}

/// Returns the files of `snapshot` that have changes, with the names that renamed ones had before.
fn changed_paths(snapshot: &RepositorySnapshot) -> BTreeSet<&RepositoryPath> {
    snapshot.files.iter().flat_map(|file| [Some(&file.path), file.old_path.as_ref()]).flatten().collect()
}

/// Returns whether the file `path`, which had no changes in `before` and has some in `after`, was written or deleted. It was not when it is a folder, when Git
/// ignored it before and only names it now, or when it is still there and Git says no more than that it was deleted.
fn is_written_or_gone(before: &RepositorySnapshot, after: &RepositorySnapshot, path: &RepositoryPath) -> bool {
    match FileOnDisk::of(&before.top_folder, path) {
        FileOnDisk::Gone | FileOnDisk::Unknown => true,
        FileOnDisk::Folder => false,
        FileOnDisk::File(..) => {
            let first = after.files.partition_point(|file| file.path < *path);
            let mut entries = after.files.iter().skip(first).take_while(|file| file.path == *path);
            entries.any(|file| {
                let is_untracked = file.section == ChangeSection::Changes && file.kind == ChangeKind::Added;
                file.kind != ChangeKind::Deleted && !(is_untracked && was_ignored(before, path))
            })
        }
    }
}

/// Returns whether Git ignored the file `path` in `snapshot`, by itself or with a folder above it.
fn was_ignored(snapshot: &RepositorySnapshot, path: &RepositoryPath) -> bool {
    if snapshot.ignored_files.binary_search(path).is_ok() {
        return true;
    }
    let bytes = path.as_bytes();
    bytes.iter().enumerate().filter(|(_, byte)| **byte == b'/').any(|(end, _)| {
        let folder = RepositoryPath::from_bytes(bytes.get(..end).unwrap_or_default().to_vec());
        snapshot.all_ignored_folders.binary_search(&folder).is_ok()
    })
}

#[cfg(test)]
#[path = "../tests/unit/work_tree_before.rs"]
mod tests;
