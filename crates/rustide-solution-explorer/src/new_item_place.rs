//! The [`NewItemPlace`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_language::NewFilePlace;
use rustide_platform::is_same_path;
use rustide_user_interface::{Evaluations, FileAccess};
use rustide_workspace::{LoadedProject, NewItem, NodeId, NodeKey, NodeKind, ProjectChange, ProjectModel as _, ProjectState, SolutionSession, SolutionTree};

/// The project or the folder of a project that new files and folders go to (FILEOP-007, FILEOP-020).
#[derive(Debug, Clone)]
pub(crate) struct NewItemPlace {
    /// The project, whose kind decides what can be added (FILEOP-010).
    project: Arc<LoadedProject>,
    /// The path of the project's file.
    project_path: PathBuf,
    /// The key of the place's node in the tree.
    node: NodeKey,
    /// The place on the disk.
    folder: PathBuf,
    /// The name of the project, as the tree shows it.
    project_name: String,
    /// The names of the folders from the project's own one to the place, as the tree shows them.
    folder_names: Vec<String>,
    /// Whether the project shows all files of its folder, also what it does not include.
    shows_all_files: bool,
}

impl NewItemPlace {
    /// Returns the place that the node `node_id` of `tree` stands for, which for a file is the folder it is in.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be added there: the node is no part of a project, or the project is not loaded.
    pub(crate) fn of_node(tree: &SolutionTree, session: &SolutionSession, node_id: NodeId) -> Result<Self, String> {
        let chosen = tree.node(node_id).ok_or_else(|| "The node is not there any more.".to_owned())?;
        let refusal = || format!("New files and folders cannot be added to {}.", chosen.text());
        // A file can be shown under another one.
        let mut place = chosen;
        while matches!(place.kind(), NodeKind::File(_)) {
            place = place.parent().and_then(|parent| tree.node(parent)).ok_or_else(refusal)?;
        }
        let mut folder_names = Vec::new();
        let mut project_node = place;
        while matches!(project_node.kind(), NodeKind::Folder | NodeKind::PropertiesFolder | NodeKind::WebRootFolder) {
            folder_names.push(project_node.text().to_owned());
            project_node = project_node.parent().and_then(|parent| tree.node(parent)).ok_or_else(refusal)?;
        }
        folder_names.reverse();
        let is_project = matches!(project_node.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject);
        let project_path = project_node.path().filter(|_| is_project).ok_or_else(refusal)?;
        let project = match session.project_state(project_path) {
            Some(ProjectState::Loaded(project)) => Arc::clone(project),
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) => {
                return Err(format!("Nothing can be added to {}, because it could not be loaded.", project_node.text()));
            }
            Some(ProjectState::Unloaded) => {
                return Err(format!("Nothing can be added to {}. Reload the project first.", project_node.text()));
            }
            Some(ProjectState::Loading) | None => return Err(format!("{} is still loading.", project_node.text())),
        };
        let folder = if folder_names.is_empty() { project_path.parent() } else { place.path().map(PathBuf::as_path) };
        Ok(Self {
            project,
            project_path: project_path.clone(),
            node: place.key().clone(),
            folder: folder.ok_or_else(refusal)?.to_path_buf(),
            project_name: project_node.text().to_owned(),
            folder_names,
            shows_all_files: session.shown_disk().is_shown_for(project_path),
        })
    }

    /// Returns the key of the place's node in the tree.
    pub(crate) const fn node(&self) -> &NodeKey {
        &self.node
    }

    /// Returns the path of the file of the project that is added to.
    pub(crate) fn project_path(&self) -> &Path {
        &self.project_path
    }

    /// Returns those files of `items` that the project is made from when they are there, as far as that is known (MCPOPTIONS-061).
    pub(crate) fn build_files<'items>(&self, items: impl IntoIterator<Item = &'items NewItem>, app: &App) -> Vec<PathBuf> {
        let files = items.into_iter().filter(|item| item.file_name().is_some()).map(|item| item.path_in(&self.folder));
        files.filter(|path| Evaluations::is_read_by(app, &self.project_path, path)).collect()
    }

    /// Returns the place on the disk.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns the place as text: the project's name and the folders, with `/` after each, such as `Sample.Library/Models/` (FILEOP-021).
    pub(crate) fn text(&self) -> String {
        [&self.project_name].into_iter().chain(&self.folder_names).fold(String::new(), |text, name| text + name + "/")
    }

    /// Returns the name of the folder, or that of the project when it is the project's own one.
    pub(crate) fn name(&self) -> &str {
        self.folder_names.last().unwrap_or(&self.project_name)
    }

    /// Returns the place in the project of a file called `name` that the project links to here (FILEOP-036).
    pub(crate) fn link_place(&self, name: &str) -> String {
        self.folder_names.iter().fold(String::new(), |text, folder| text + folder + "/") + name
    }

    /// Returns whether the project has the file at `path`. This goes through all of its files, so it belongs on a background thread.
    pub(crate) fn has_file(&self, path: &Path) -> bool {
        self.project.items.iter().any(|item| is_same_path(Path::new(&item.path), path))
    }

    /// Returns the name with the number `number` that the project gives a new file at first (FILEOP-022).
    pub(crate) fn first_file_name(&self, number: usize) -> String {
        self.project.first_file_name(number)
    }

    /// Returns why `items` cannot be added here, if they cannot: the project leaves one of them out, or its file would have to change, which Rustide does not
    /// do yet.
    pub(crate) fn check(&self, items: &[NewItem]) -> Result<(), String> {
        let (files, folders): (Vec<&NewItem>, Vec<&NewItem>) = items.iter().partition(|item| item.file_name().is_some());
        let paths = |named: &[&NewItem]| named.iter().map(|item| item.path_in(&self.folder)).collect::<Vec<PathBuf>>();
        self.check_paths(&paths(&files), &paths(&folders))
    }

    /// Returns why not even a file with its first name can be added here, if that is so (FILEOP-010).
    pub(crate) fn check_first_file(&self) -> Result<(), String> {
        self.check_paths(&[self.folder.join(self.first_file_name(1))], &[])
    }

    /// Returns why `access` does not let anything be made here, if it does not, as far as the name of the folder tells.
    pub(crate) fn check_folder(&self, access: &FileAccess) -> Result<(), String> {
        access.check(&self.folder, None)
    }

    /// Returns why `access` does not let `items` be made here, if it does not, as far as their names tell. Where links lead, only the disk knows.
    pub(crate) fn check_access(&self, items: &[NewItem], access: &FileAccess) -> Result<(), String> {
        items.iter().try_for_each(|item| access.check(&item.path_in(&self.folder), None))
    }

    /// Returns why `files` and the empty `folders` cannot be added to the project, if they cannot. While it shows all files, what comes into a folder that it
    /// leaves out is only made on the disk, as with Paste (FILEOP-224).
    fn check_paths(&self, files: &[PathBuf], folders: &[PathBuf]) -> Result<(), String> {
        let is_listing = self.project.item_patterns.is_empty();
        if self.shows_all_files && is_listing && self.project.leaves_folder_out(&self.folder) {
            return Ok(());
        }
        // A new folder is no part yet of a project that lists its files, wherever it is made.
        let is_outside = |folder: &Path| self.shows_all_files && !is_listing && self.project.leaves_folder_out(folder);
        let files: Vec<PathBuf> = files.iter().filter(|file| !file.parent().is_some_and(is_outside)).cloned().collect();
        let folders: Vec<PathBuf> = folders.iter().filter(|folder| !is_outside(folder)).cloned().collect();
        match self.project.change_for_adding(&files, &folders) {
            ProjectChange::Nothing => Ok(()),
            ProjectChange::Files { paths } => {
                let names: Vec<_> = paths.iter().filter_map(|path| path.file_name()).map(|name| name.to_string_lossy()).collect();
                Err(format!("This would change {}, which Rustide cannot do yet.", names.join(", ")))
            }
            ProjectChange::Impossible { reason } => Err(reason),
        }
    }

    /// Returns what the language of the file `file_name`, which `item` makes here, needs to know of it (FILEOP-026).
    pub(crate) fn new_file_place(&self, item: &NewItem, file_name: &str) -> NewFilePlace {
        NewFilePlace {
            file_name: file_name.to_owned(),
            folders: self.folder_names.iter().chain(item.folders()).cloned().collect(),
            root_namespace: self.project.root_namespace.clone(),
            language_version: self.project.language_version.clone(),
        }
    }
}
