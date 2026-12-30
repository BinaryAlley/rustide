//! Remembers which projects of a solution show all files of their folders (SETOOL-026).

use std::path::{Path, PathBuf};

use rustide_platform::{is_same_path, normalize_lexically};
use serde_json::Value;

use crate::{
    SolutionFile, SolutionStateError, SolutionStateFolder,
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "all-files.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("all-files", "projects");

/// The projects that show all files of their folders, as `all-files.json` in the solution's state folder keeps them (SOLSTATE-015, SETOOL-026): by their paths
/// from the folder of the solution on, so that a solution can be moved.
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedShownFiles {
    /// The files of the projects.
    pub projects: Vec<PathBuf>,
}

impl RememberedShownFiles {
    /// Reads what is remembered in `folder` for `solution`. A project that the solution does not have is left out.
    pub fn read(folder: &SolutionStateFolder, solution: &SolutionFile) -> Self {
        let known = solution.project_paths();
        let listed = read_list(folder, FILE_NAME, KIND).unwrap_or_default();
        let remembered: Vec<PathBuf> = listed.iter().filter_map(Value::as_str).map(|path| normalize_lexically(&solution.folder().join(path))).collect();
        Self { projects: known.into_iter().filter(|project| remembered.iter().any(|path| is_same_path(path, project))).collect() }
    }

    /// Remembers the projects in `folder` for the solution whose folder is `solution_folder`, in place of what was remembered. Without any the file goes, and
    /// nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder, solution_folder: &Path) -> Result<(), SolutionStateError> {
        let written = |project: &PathBuf| Value::from(project.strip_prefix(solution_folder).unwrap_or(project).to_string_lossy().replace('\\', "/"));
        write_list(folder, FILE_NAME, KIND, self.projects.iter().map(written).collect())
    }
}
