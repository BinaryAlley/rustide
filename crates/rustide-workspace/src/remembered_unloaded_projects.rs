//! The [`RememberedUnloadedProjects`] type.

use std::path::PathBuf;

use serde_json::Value;

use crate::{
    SolutionStateError, SolutionStateFolder,
    remembered_document::{full_path, path_inside},
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "unloaded-projects.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("unloaded-projects", "projects");

/// The projects of a solution that the user has unloaded, as `unloaded-projects.json` in its state folder keeps them (SOLSTATE-014, SECTX-055).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedUnloadedProjects {
    /// The full paths of the project files.
    pub projects: Vec<PathBuf>,
}

impl RememberedUnloadedProjects {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. A path that makes no sense is left out.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let listed = read_list(folder, FILE_NAME, KIND)?;
        Some(Self { projects: listed.iter().filter_map(|path| full_path(path.as_str()?, folder.solution_folder())).collect() })
    }

    /// Remembers the projects in `folder`, in place of what was remembered. Without projects the file goes, and nothing is created (SOLSTATE-004). A project
    /// whose path is no text is not remembered.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let written = |path: &PathBuf| path_inside(path, folder.solution_folder()).or_else(|| path.to_str().map(str::to_owned)).map(Value::String);
        write_list(folder, FILE_NAME, KIND, self.projects.iter().filter_map(written).collect())
    }
}
