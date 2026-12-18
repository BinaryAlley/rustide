//! The [`LoadedProject`] type.

use std::{ops::Deref, path::PathBuf, sync::OnceLock};

use rustide_host_protocol::EvaluatedProject;

use crate::{project_tree_builder::project_files, solution_tree::SharedFiles};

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

    /// Returns the normalized paths of the files the project shows, collecting them the first time.
    pub(crate) fn files(&self) -> &SharedFiles {
        self.files.get_or_init(|| project_files(&self.path, &self.project).into())
    }
}

impl Deref for LoadedProject {
    type Target = EvaluatedProject;

    fn deref(&self) -> &EvaluatedProject {
        &self.project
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
