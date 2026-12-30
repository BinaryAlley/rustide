//! The [`ShownDisk`] type.

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::{PathSet, is_same_path};

use crate::FolderListing;

/// Which projects show all files of their folders (SETOOL-024), and what is known of those folders. Only folders that were opened are known, so a folder with
/// very many files costs nothing while it stays closed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShownDisk {
    /// The files of the projects.
    projects: BTreeSet<PathBuf>,
    /// What the folders hold that were read, by their paths as the tree writes them.
    listings: HashMap<PathBuf, Arc<FolderListing>>,
}

impl ShownDisk {
    /// Returns whether the project at `project_path` shows all files.
    pub fn is_shown_for(&self, project_path: &Path) -> bool {
        self.projects.contains(project_path)
    }

    /// Returns the files of the projects that show all files, in order.
    pub fn projects(&self) -> impl Iterator<Item = &Path> {
        self.projects.iter().map(PathBuf::as_path)
    }

    /// Returns what `folder` holds, if it was read.
    pub fn listing(&self, folder: &Path) -> Option<&Arc<FolderListing>> {
        self.listings.get(folder)
    }

    /// Returns the folders that were read and may hold something else now that something has changed at `paths`: those that one of them lies in, those
    /// that hold such a folder, since it can be empty now, and those at and below one of them. It takes a look at every folder that was read, so it belongs on
    /// a background thread.
    pub fn folders_changed_by(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let changed: PathSet = paths.iter().cloned().collect();
        let holding: PathSet = paths.iter().flat_map(|path| path.ancestors().skip(1).take(2)).map(Path::to_path_buf).collect();
        let is_changed = |folder: &&PathBuf| holding.contains(folder) || folder.ancestors().any(|above| changed.contains(above));
        self.listings.keys().filter(is_changed).cloned().collect()
    }

    /// Returns the folders that were read.
    pub fn listed_folders(&self) -> impl Iterator<Item = &Path> {
        self.listings.keys().map(PathBuf::as_path)
    }

    /// Has the project at `project_path` show all files. Returns whether it did not before.
    pub(crate) fn show_all(&mut self, project_path: &Path) -> bool {
        self.projects.insert(project_path.to_path_buf())
    }

    /// Has the project at `project_path` show only its own files, and forgets the folders that no other project shows. Returns whether it showed all before.
    pub(crate) fn show_own(&mut self, project_path: &Path) -> bool {
        if !self.projects.remove(project_path) {
            return false;
        }
        self.forget_folders_of(project_path);
        true
    }

    /// Forgets what the folders hold that no project but the one at `project_path` shows, so that they are read again once somebody opens them.
    pub(crate) fn forget_folders_of(&mut self, project_path: &Path) {
        let others = self.projects.iter().filter(|path| path.as_path() != project_path);
        let shown: Vec<PathBuf> = others.filter_map(|path| path.parent()).map(Path::to_path_buf).collect();
        self.listings.retain(|folder, _| shown.iter().any(|shown_folder| folder.ancestors().any(|above| is_same_path(above, shown_folder))));
    }

    /// Takes in that each folder of `listed` holds what is given with it. Returns whether that is new for one of them.
    pub(crate) fn set_listings(&mut self, listed: Vec<(PathBuf, FolderListing)>) -> bool {
        let mut is_changed = false;
        for (folder, listing) in listed {
            if self.listings.get(&folder).is_none_or(|known| **known != listing) {
                self.listings.insert(folder, Arc::new(listing));
                is_changed = true;
            }
        }
        is_changed
    }
}
