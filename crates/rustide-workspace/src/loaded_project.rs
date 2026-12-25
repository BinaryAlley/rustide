//! The [`LoadedProject`] type.

use std::{
    cell::LazyCell,
    ops::Deref,
    path::{Path, PathBuf},
    slice,
    sync::OnceLock,
};

use rustide_host_protocol::{EvaluatedProject, ProjectItem};
use rustide_platform::{PathSet, is_same_path, normalize_lexically};

use crate::{
    ProjectChange, ProjectModel, project_patterns::ProjectPatterns, project_tree_builder::project_files, solution_file::file_stem_text,
    solution_tree::SharedFiles,
};

/// The type of the item that is an empty folder.
const FOLDER_ITEM: &str = "Folder";

/// A project as the language host evaluated it, which a session shares with its clones and reads like the evaluation.
#[derive(Debug)]
pub struct LoadedProject {
    /// The project file.
    path: PathBuf,
    /// The evaluation.
    project: EvaluatedProject,
    /// The files the project shows, once a tree needed them. Collecting them takes time that grows with the project, so it is
    /// left to whoever builds the tree, and done once for every tree.
    files: OnceLock<SharedFiles>,
}

impl LoadedProject {
    /// Creates the project at `path` from its evaluation.
    pub(crate) const fn new(path: PathBuf, project: EvaluatedProject) -> Self {
        Self { path, project, files: OnceLock::new() }
    }

    /// Returns whether Start can start the project: it builds a program, or it is a web project or a test project (STARTBAR-014).
    pub fn can_be_started(&self) -> bool {
        self.project.start_target.is_some() || self.project.is_web_project || self.project.is_test_project
    }

    /// Returns the normalized paths of the files the project shows, collecting them the first time.
    pub(crate) fn files(&self) -> &SharedFiles {
        self.files.get_or_init(|| project_files(&self.path, &self.project).into())
    }

    /// Returns the project with those of `files` and of the empty `folders` that its patterns take and that it does not have yet, or `None` when there are
    /// none. All are absolute paths.
    pub(crate) fn with_items(&self, files: &[PathBuf], folders: &[PathBuf]) -> Option<Self> {
        if self.project.item_patterns.is_empty() {
            return None;
        }
        let patterns = ProjectPatterns::of(&self.path, &self.project);
        // Most projects take none of the files, so this is collected for the first one that is taken.
        let known = LazyCell::new(|| self.project.items.iter().map(|item| PathBuf::from(&item.path)).collect::<PathSet>());
        let item = |path: &Path, item_type: &str| {
            let new_item = || ProjectItem { item_type: item_type.to_owned(), path: path.to_string_lossy().into_owned(), link: None, dependent_upon: None };
            (!known.contains(path)).then(new_item)
        };
        let new_files = files.iter().filter_map(|path| patterns.item_type_of(path).and_then(|item_type| item(path, item_type)));
        let new_folders = folders.iter().filter(|path| patterns.take_files_in(path)).filter_map(|path| item(path, FOLDER_ITEM));
        let mut new_items = new_files.chain(new_folders).peekable();
        new_items.peek()?;
        let mut project = self.project.clone();
        project.items.extend(new_items);
        Some(Self::new(self.path.clone(), project))
    }

    /// Returns the project with references to the projects `added` and without those to `removed`, or `None` when that changes nothing.
    pub(crate) fn with_references(&self, added: &[PathBuf], removed: &[PathBuf]) -> Option<Self> {
        let has = |projects: &[PathBuf], reference: &str| projects.iter().any(|project| is_same_path(&normalize_lexically(Path::new(reference)), project));
        let mut project = self.project.clone();
        project.project_references.retain(|reference| !has(removed, reference));
        for path in added {
            if !project.project_references.iter().any(|reference| has(slice::from_ref(path), reference)) {
                project.project_references.push(path.to_string_lossy().into_owned());
            }
        }
        (project.project_references != self.project.project_references).then(|| Self::new(self.path.clone(), project))
    }
}

impl Deref for LoadedProject {
    type Target = EvaluatedProject;

    fn deref(&self) -> &EvaluatedProject {
        &self.project
    }
}

impl ProjectModel for LoadedProject {
    fn change_for_adding(&self, files: &[PathBuf], folders: &[PathBuf]) -> ProjectChange {
        if files.is_empty() && folders.is_empty() {
            return ProjectChange::Nothing;
        }
        let entry_needed = ProjectChange::Files { paths: vec![self.path.clone()] };
        if self.project.item_patterns.is_empty() {
            return entry_needed;
        }
        let patterns = ProjectPatterns::of(&self.path, &self.project);
        let not_taken: Vec<&PathBuf> = files.iter().filter(|path| patterns.item_type_of(path).is_none()).collect();
        let folders_of_not_taken = not_taken.iter().filter_map(|path| path.parent());
        if folders.iter().map(PathBuf::as_path).chain(folders_of_not_taken).any(|folder| !patterns.take_files_in(folder)) {
            return ProjectChange::Impossible { reason: format!("{} leaves this folder out.", file_stem_text(&self.path)) };
        }
        if not_taken.is_empty() { ProjectChange::Nothing } else { entry_needed }
    }

    fn first_file_name(&self, number: usize) -> String {
        let is_csharp = self.path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("csproj"));
        if is_csharp { format!("Class{number}.cs") } else { format!("File{number}.txt") }
    }
}

impl Eq for LoadedProject {}

impl PartialEq for LoadedProject {
    /// Compares what was evaluated. The files follow from it, so whether they were collected yet makes no difference.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.project == other.project
    }
}

#[cfg(test)]
#[path = "../tests/unit/loaded_project.rs"]
mod tests;
