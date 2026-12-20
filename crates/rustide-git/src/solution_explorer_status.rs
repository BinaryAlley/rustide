//! The [`SolutionExplorerStatus`] type.

use std::path::Path;

use rustide_platform::PathSet;
use rustide_user_interface::TreeStatus;

use crate::{ChangeKind, ChangeSection, RepositoryPath, RepositorySnapshot};

/// What the Git provider of the Solution Explorer answers about files and folders, worked out from one [`RepositorySnapshot`] away from the user
/// interface thread (GITLINK-020, GITLINK-025).
///
/// Paths are compared as the operating system compares paths ([`PathSet`]): where disks usually ignore case, another spelling of a path names the same file
/// (GITLINK-020, GITLINK-025).
#[derive(Debug)]
pub(crate) struct SolutionExplorerStatus {
    /// The changed files that are in conflict.
    conflicts: PathSet,
    /// The changed files that are new: added or copied.
    new_files: PathSet,
    /// The changed files that are modified, renamed or deleted.
    modified_files: PathSet,
    /// The changed files whose changes are all staged, whose menu offers Unstage instead of Stage (GITLINK-025).
    only_staged_files: PathSet,
    /// The ignored files that Git names one by one.
    ignored_files: PathSet,
    /// Every ignored folder, so that a file in one shows as ignored however many there are (GITLINK-020).
    ignored_folders: PathSet,
}

impl SolutionExplorerStatus {
    /// Works out what the provider answers for `snapshot`. This walks the changed and ignored paths, so it belongs on a background thread.
    pub(crate) fn new(snapshot: &RepositorySnapshot) -> Self {
        let mut conflicts = Vec::new();
        let mut new_files = Vec::new();
        let mut modified_files = Vec::new();
        let mut only_staged_files = Vec::new();
        let mut next = 0_usize;
        while let Some(file) = snapshot.files.get(next) {
            let path = &file.path;
            let mut has_conflict = false;
            let mut has_new = false;
            let mut has_modified = false;
            let mut has_staged = false;
            let mut has_unstaged = false;
            while let Some(current) = snapshot.files.get(next).filter(|current| current.path == *path) {
                match current.kind {
                    ChangeKind::InConflict(_) => has_conflict = true,
                    ChangeKind::Added | ChangeKind::Copied => has_new = true,
                    ChangeKind::Modified | ChangeKind::Renamed | ChangeKind::Deleted => has_modified = true,
                }
                match current.section {
                    ChangeSection::Staged => has_staged = true,
                    ChangeSection::Changes | ChangeSection::Unmerged => has_unstaged = true,
                }
                next = next.saturating_add(1);
            }
            let Some(os_path) = path.to_path() else { continue };
            if has_staged && !has_unstaged {
                only_staged_files.push(os_path.clone());
            }
            if has_conflict {
                conflicts.push(os_path);
            } else if has_new {
                new_files.push(os_path);
            } else if has_modified {
                modified_files.push(os_path);
            }
        }
        Self {
            conflicts: conflicts.into_iter().collect(),
            new_files: new_files.into_iter().collect(),
            modified_files: modified_files.into_iter().collect(),
            only_staged_files: only_staged_files.into_iter().collect(),
            ignored_files: snapshot.ignored_files.iter().filter_map(RepositoryPath::to_path).collect(),
            ignored_folders: snapshot.all_ignored_folders.iter().filter_map(RepositoryPath::to_path).collect(),
        }
    }

    /// Returns the status that the file at `relative`, a path below the repository's top folder, shows (GITLINK-020).
    pub(crate) fn file_status(&self, relative: &Path) -> TreeStatus {
        if self.conflicts.contains(relative) {
            TreeStatus::InConflict
        } else if self.new_files.contains(relative) {
            TreeStatus::New
        } else if self.modified_files.contains(relative) {
            TreeStatus::Modified
        } else if self.is_ignored(relative) {
            TreeStatus::Ignored
        } else {
            TreeStatus::Unchanged
        }
    }

    /// Returns whether the file at `relative` has staged changes and none that are not staged, so that its row offers Unstage (GITLINK-025).
    pub(crate) fn has_only_staged_changes(&self, relative: &Path) -> bool {
        self.only_staged_files.contains(relative)
    }

    /// Returns whether the file at `relative` is ignored, by name or by lying in an ignored folder.
    fn is_ignored(&self, relative: &Path) -> bool {
        if self.ignored_files.contains(relative) {
            return true;
        }
        let mut folder = relative.parent();
        while let Some(ancestor) = folder.filter(|ancestor| !ancestor.as_os_str().is_empty()) {
            if self.ignored_folders.contains(ancestor) {
                return true;
            }
            folder = ancestor.parent();
        }
        false
    }
}
