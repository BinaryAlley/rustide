//! The [`DeletionPlan`] and [`DeletedItem`] types.

use std::path::{Path, PathBuf};

use rustide_platform::PathSet;
use rustide_text::EncodingDetection;

use crate::{EntryRemoval, ItemPlanError, ProjectFileChange, SolutionSession, loaded_project::FOLDER_ITEM, tied_files::TiedFiles};

/// What goes when files and folders of the solution are deleted: these, the files that the projects tie to them, and everything below the folders. The project
/// files that name one of these change with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionPlan {
    /// What is deleted, one after the other.
    items: Vec<DeletedItem>,
    /// What is written into project files.
    project_files: Vec<ProjectFileChange>,
    /// The files of the projects that go.
    files: Vec<PathBuf>,
    /// The folders without files that the projects have, as far as they go.
    folders: Vec<PathBuf>,
    /// The files that a project does not link to any more, which stay on the disk.
    links: Vec<PathBuf>,
}

/// One of the files and folders that somebody wants to delete, which goes as a whole or not at all (FILEOP-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedItem {
    /// The path of the file or folder, which goes first.
    path: PathBuf,
    /// Whether it is a folder.
    is_folder: bool,
    /// The files that a project ties to it, which go along (FILEOP-055).
    tied: Vec<PathBuf>,
}

impl DeletionPlan {
    /// Creates the plan for `items`, each with whether it is a folder. One that lies in another or is tied to another goes with that one (FILEOP-142). The
    /// entries of the project files go too (FILEOP-091); how the encoding of these is found is up to `detection`. This reads them, so it belongs on a
    /// background thread, with a clone of the session.
    ///
    /// # Errors
    ///
    /// Returns the file that is in the way: the solution file, when it would go itself, one that a project imports and that names an item (FILEOP-092), or one
    /// that Rustide cannot change (FILEOP-097).
    pub fn new(session: &SolutionSession, items: &[(PathBuf, bool)], detection: EncodingDetection) -> Result<Self, ItemPlanError> {
        let items = deleted_items(session, items);
        let removal = EntryRemoval::new(items.iter().flat_map(DeletedItem::paths).map(Path::to_path_buf));
        let solution = session.solution().path();
        if removal.covers(solution) {
            return Err(ItemPlanError::WouldChange { path: solution.to_path_buf() });
        }
        let project_files = ProjectFileChange::of_removal(session, &removal, detection)?;
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        for item in session.evaluated_projects().flat_map(|project| project.items.iter()) {
            let path = Path::new(&item.path);
            if removal.covers(path) {
                let list = if item.item_type == FOLDER_ITEM { &mut folders } else { &mut files };
                list.push(path.to_path_buf());
            }
        }
        // A folder that has files is no item, but one that was made here can be.
        folders.extend(items.iter().filter(|item| item.is_folder).map(|item| item.path.clone()));
        for list in [&mut files, &mut folders] {
            // Several projects can have the same file.
            list.sort_unstable();
            list.dedup();
        }
        Ok(Self { items, project_files, files, folders, links: Vec::new() })
    }

    /// Creates the plan that deletes nothing and only takes the entries of the files at `links` out of the project at `project_path` (FILEOP-170). It has no
    /// project file when that one does not name them itself. This reads project files, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns the file that is in the way, as [`Self::new`] does.
    pub fn of_links(session: &SolutionSession, project_path: &Path, links: Vec<PathBuf>, detection: EncodingDetection) -> Result<Self, ItemPlanError> {
        let project_files = ProjectFileChange::of_removed_links(session, project_path, &links, detection)?.into_iter().collect();
        Ok(Self { items: Vec::new(), project_files, files: Vec::new(), folders: Vec::new(), links })
    }

    /// Returns what is deleted, one after the other.
    pub fn items(&self) -> &[DeletedItem] {
        &self.items
    }

    /// Returns what is written into project files, in the order of their paths.
    pub fn project_files(&self) -> &[ProjectFileChange] {
        &self.project_files
    }

    /// Returns the paths of all files of the projects that go.
    pub fn file_paths(&self) -> &[PathBuf] {
        &self.files
    }

    /// Returns the paths of the folders that go, as far as they are items or were chosen.
    pub fn folder_paths(&self) -> &[PathBuf] {
        &self.folders
    }

    /// Returns the files that a project does not link to any more, which stay on the disk.
    pub fn links(&self) -> &[PathBuf] {
        &self.links
    }

    /// Returns the projects of `session` whose files lie in one of the folders that go.
    pub fn projects_inside<'session>(&self, session: &'session SolutionSession) -> Vec<&'session Path> {
        let folders: PathSet = self.items.iter().filter(|item| item.is_folder).map(|item| item.path.clone()).collect();
        let projects = session.projects_in_order().into_iter().map(|(path, _)| path);
        projects.filter(|path| path.ancestors().any(|above| folders.contains(above))).collect()
    }
}

impl DeletedItem {
    /// Returns the path of the file or folder.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns whether it is a folder.
    pub const fn is_folder(&self) -> bool {
        self.is_folder
    }

    /// Returns the files that a project ties to it.
    pub fn tied(&self) -> &[PathBuf] {
        &self.tied
    }

    /// Returns everything that is deleted with it on the disk: the item itself, then the tied files.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        [self.path.as_path()].into_iter().chain(self.tied.iter().map(PathBuf::as_path))
    }
}

/// Returns those of `items` that go by themselves, each with the files that the projects of `session` tie to it, in their order.
fn deleted_items(session: &SolutionSession, items: &[(PathBuf, bool)]) -> Vec<DeletedItem> {
    let chosen_folders: PathSet = items.iter().filter(|(_, is_folder)| *is_folder).map(|(path, _)| path.clone()).collect();
    let is_in_chosen = |path: &Path| path.ancestors().skip(1).any(|above| chosen_folders.contains(above));
    let tied_files = TiedFiles::of(session);
    let mut going = PathSet::default();
    let mut deleted = Vec::new();
    for (path, is_folder) in items.iter().filter(|(path, _)| !is_in_chosen(path)) {
        if going.contains(path) {
            continue;
        }
        let along = if *is_folder { Vec::new() } else { tied_files.with_tied(path, |_| true) };
        let tied: Vec<PathBuf> = along.into_iter().skip(1).filter(|file| !going.contains(file)).collect();
        going.extend(tied.iter().cloned().chain([path.clone()]));
        deleted.push(DeletedItem { path: path.clone(), is_folder: *is_folder, tied });
    }
    deleted
}

#[cfg(test)]
#[path = "../tests/unit/deletion_plan.rs"]
mod tests;
