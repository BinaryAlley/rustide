//! The [`ChangedFiles`] type.

use std::path::{Path, PathBuf};

use rustide_host_protocol::ProjectItem;
use rustide_platform::is_same_path;

use crate::{EntryRemoval, FilePresence, ProjectFileChange, named_file::NamedFile};

/// Files that something other than a file operation of the Solution Explorer has made, changed or removed, such as a checkout of Git, and which of them are
/// there now. [`SolutionSession::compare`](crate::SolutionSession::compare) finds out what that means for the projects (OUTSIDE-066).
#[derive(Debug, Clone)]
pub struct ChangedFiles {
    /// The files that are there, sorted.
    present: Vec<NamedFile>,
    /// The files that are gone, sorted.
    gone: Vec<NamedFile>,
    /// Folders without files that are there.
    present_folders: Vec<PathBuf>,
    /// Folders that are gone.
    gone_folders: Vec<PathBuf>,
    /// What is there under another name than before, each with the path that it had and the one that it has.
    renames: Vec<(PathBuf, PathBuf)>,
    /// What project files have no entry for any more, each project file with the files and folders.
    without_entry: Vec<(PathBuf, EntryRemoval)>,
    /// What project files have a new entry for, each project file with the items.
    with_entry: Vec<(PathBuf, Vec<ProjectItem>)>,
    /// The project files that Rustide has written, in the order in which it did.
    project_files: Vec<ProjectFileChange>,
}

impl ChangedFiles {
    /// Looks on the disk which of the files at `paths`, all absolute, are there. One of which nobody can tell is left out. This asks the disk for each, so it
    /// belongs on a background thread.
    pub fn on_disk<'paths>(paths: impl IntoIterator<Item = &'paths Path>) -> Self {
        let (mut present, mut gone) = (Vec::new(), Vec::new());
        for path in paths {
            match FilePresence::of(path) {
                FilePresence::Present => present.push(path.to_path_buf()),
                FilePresence::Gone => gone.push(path.to_path_buf()),
                FilePresence::Unreachable => {}
            }
        }
        Self::new(present, gone)
    }

    /// Looks on the disk which of the folders at `paths`, all absolute, are there too. A project shows a folder by itself only when it has no files, so only
    /// such folders are to be named. This belongs on a background thread too.
    #[must_use]
    pub fn with_folders_on_disk<'paths>(mut self, paths: impl IntoIterator<Item = &'paths Path>) -> Self {
        for path in paths {
            let list = if path.is_dir() { &mut self.present_folders } else { &mut self.gone_folders };
            list.push(path.to_path_buf());
        }
        self
    }

    /// Adds the files and folders among `renames` that are there under their second path, which had the first one before. An entry of a project that names one
    /// has been changed with it, so that the project keeps the item (FILEOP-091). This asks the disk, so it belongs on a background thread too.
    #[must_use]
    pub fn with_renames_on_disk<'renames>(mut self, renames: impl IntoIterator<Item = &'renames (PathBuf, PathBuf)>) -> Self {
        self.renames.extend(renames.into_iter().filter(|(_, new)| new.exists()).cloned());
        self
    }

    /// Adds that the entries of the project file at `project_path` do not name what `removal` has any more, so that the project loses these items, whether or
    /// not they are still on the disk (FILEOP-091).
    #[must_use]
    pub fn with_removed_entries(mut self, project_path: PathBuf, removal: EntryRemoval) -> Self {
        self.without_entry.push((project_path, removal));
        self
    }

    /// Adds that the entries of the project file at `project_path` name `items` from now on. An item of the same path that the project has already becomes the
    /// new one, such as a link that has another place in the tree (FILEOP-036, FILEOP-091).
    #[must_use]
    pub fn with_added_entries(mut self, project_path: PathBuf, items: Vec<ProjectItem>) -> Self {
        self.with_entry.push((project_path, items));
        self
    }

    /// Adds that Rustide has made `changes` in project files. What an entry takes out from then on is in the project no more, although a pattern takes it
    /// (FILEOP-012, FILEOP-223).
    #[must_use]
    pub fn with_project_files(mut self, changes: impl IntoIterator<Item = ProjectFileChange>) -> Self {
        self.project_files.extend(changes);
        self
    }

    /// Creates the value for files of which it is known that those at `present` are there and those at `gone` are not.
    pub(crate) fn new(present: impl IntoIterator<Item = PathBuf>, gone: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            present: NamedFile::sorted(present),
            gone: NamedFile::sorted(gone),
            present_folders: Vec::new(),
            gone_folders: Vec::new(),
            renames: Vec::new(),
            without_entry: Vec::new(),
            with_entry: Vec::new(),
            project_files: Vec::new(),
        }
    }

    /// Returns the paths of all the files, whether they are there or gone.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &Path> {
        self.present.iter().chain(&self.gone).map(NamedFile::path)
    }

    /// Returns the files that are there, sorted.
    pub(crate) fn present(&self) -> &[NamedFile] {
        &self.present
    }

    /// Returns the files that are gone, sorted.
    pub(crate) fn gone(&self) -> &[NamedFile] {
        &self.gone
    }

    /// Returns the folders without files that are there.
    pub(crate) fn present_folders(&self) -> &[PathBuf] {
        &self.present_folders
    }

    /// Returns the folders that are gone.
    pub(crate) fn gone_folders(&self) -> &[PathBuf] {
        &self.gone_folders
    }

    /// Returns what is there under another name than before, each with the path that it had and the one that it has.
    pub(crate) fn renames(&self) -> &[(PathBuf, PathBuf)] {
        &self.renames
    }

    /// Returns the items that the project file at `project_path` has a new entry for.
    pub(crate) fn added_entries(&self, project_path: &Path) -> impl Iterator<Item = &ProjectItem> {
        self.with_entry.iter().filter(move |(path, _)| is_same_path(path, project_path)).flat_map(|(_, items)| items)
    }

    /// Returns what Rustide has written into the project file at `project_path`, in the order in which it did.
    pub(crate) fn project_files(&self, project_path: &Path) -> impl Iterator<Item = &ProjectFileChange> {
        self.project_files.iter().filter(move |change| is_same_path(change.path(), project_path))
    }

    /// Returns what the project file at `project_path` has no entry for any more.
    pub(crate) fn removed_entries(&self, project_path: &Path) -> impl Iterator<Item = &EntryRemoval> {
        self.without_entry.iter().filter(move |(path, _)| is_same_path(path, project_path)).map(|(_, removal)| removal)
    }
}

#[cfg(test)]
#[path = "../tests/unit/changed_files.rs"]
mod tests;
