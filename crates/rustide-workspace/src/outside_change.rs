//! The [`OutsideChange`] type.

use std::path::PathBuf;

use rustide_platform::is_same_path;

use crate::{ChangedFiles, ProjectRevision, SolutionFile, SolutionSession, WorkspaceError};

/// What files that something else than Rustide's own file operations has made, changed or removed mean for an open solution (OUTSIDE-066, OUTSIDE-070,
/// OUTSIDE-073).
#[derive(Debug)]
pub struct OutsideChange {
    /// What the files that came and went change in the projects, in the order of their paths.
    pub revisions: Vec<ProjectRevision>,
    /// The projects that are made from one of the files, in the order of their paths, so that they have to be read again.
    pub remade_projects: Vec<PathBuf>,
    /// The solution file as it is now, or why it cannot be read; `None` when it is not among the files or says what it said before.
    pub solution: Option<Result<SolutionFile, WorkspaceError>>,
}

impl OutsideChange {
    /// Finds out what `files` mean for `session`. This reads the solution file and takes time that grows with the files and the projects, so it belongs on a
    /// background thread, with a clone of the session.
    pub fn find(session: &SolutionSession, files: &ChangedFiles) -> Self {
        let solution_path = session.solution().path();
        let is_solution_named = files.paths().any(|path| is_same_path(path, solution_path));
        let read = is_solution_named.then(|| SolutionFile::read(solution_path));
        let solution = read.filter(|result| result.as_ref().ok() != Some(session.solution()));
        Self { revisions: session.compare(files), remade_projects: session.projects_made_from(files), solution }
    }
}

#[cfg(test)]
#[path = "../tests/unit/outside_change.rs"]
mod tests;
