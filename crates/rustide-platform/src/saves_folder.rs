//! The [`SavesFolder`] type.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::PathDestination;

/// A folder for the temporary files of saves, so that they are not beside the files of the user: `.rt/saves` beside a solution file (FILECMD-044). It serves
/// the files in the solution's folder and below it.
///
/// Somebody else may have made the folder and what is in it, such as the author of a repository that was cloned. So it is not used when it is a link or behind
/// one, and nothing in it becomes a file outside the solution's folder, in Git's own data or in a folder named `.rt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavesFolder {
    /// The folder that the files are in.
    root: PathBuf,
    /// The folder for the temporary files.
    path: PathBuf,
}

impl SavesFolder {
    /// Names the folder `path` for the temporary files of what is in `root`. It must be below `root`. Nothing is created.
    pub fn new(root: &Path, path: &Path) -> Self {
        Self { root: root.to_path_buf(), path: path.to_path_buf() }
    }

    /// Returns the folder that the files are in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the folder for the temporary files.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns whether the temporary file of the file at `path` can be in this folder: after following links the file is in the root or below it, and neither
    /// in Git's own data nor in a folder named `.rt`. The file does not have to be there. This reads the disk, so it belongs on a background thread.
    pub fn serves(&self, path: &Path) -> bool {
        place_below(&self.root, path).is_some()
    }

    /// Returns whether the folder is there and neither it nor a folder between the root and it is a link. This reads the disk, so
    /// it belongs on a background thread.
    pub fn is_usable(&self) -> bool {
        let Ok(below) = self.path.strip_prefix(&self.root) else { return false };
        let is_folder = |folder: &Path| fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir());
        below.ancestors().filter(|part| !part.as_os_str().is_empty()).all(|part| is_folder(&self.root.join(part)))
    }
}

/// Returns where `file` is below `root`, after following links, or `None` when no save may be finished there: the file is elsewhere, in Git's own data or in a
/// folder named `.rt`, or nobody can say where it is. This reads the disk.
pub(crate) fn place_below(root: &Path, file: &Path) -> Option<PathBuf> {
    let (real_root, real_file) = (PathDestination::of(root), PathDestination::of(file));
    let root_path = real_root.path()?;
    if real_file.is_in_git_folder() || real_file.is_in_rustide_folder() || !real_file.lies_in(root_path) {
        return None;
    }
    let place: PathBuf = real_file.path()?.components().skip(root_path.components().count()).collect();
    place.file_name().is_some().then_some(place)
}

#[cfg(test)]
#[path = "../tests/unit/saves_folder.rs"]
mod tests;
