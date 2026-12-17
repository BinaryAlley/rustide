//! The [`SolutionLoadEvent`] type.

use std::path::PathBuf;

use rustide_host_protocol::ProjectEvaluationOutcome;

use crate::{SolutionFile, WorkspaceError};

/// Something that happened while a solution loads, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolutionLoadEvent {
    /// The solution file was read. Its projects are still loading.
    SolutionRead(SolutionFile),
    /// The language host finished one project.
    ProjectEvaluated {
        /// The project file.
        project_path: PathBuf,
        /// What the evaluation produced.
        outcome: ProjectEvaluationOutcome,
    },
    /// Every project was reported. No event follows.
    Finished,
    /// Loading stopped. Projects not reported are not coming. No event follows.
    Failed(WorkspaceError),
}
