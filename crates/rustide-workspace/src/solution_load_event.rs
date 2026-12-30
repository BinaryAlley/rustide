//! The [`SolutionLoadEvent`] type.

use std::path::PathBuf;

use rustide_host_protocol::ProjectEvaluationOutcome;
use rustide_platform::SaveRecovery;

use crate::{SolutionFile, WorkspaceError};

/// Something that happened while a solution loads, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolutionLoadEvent {
    /// The user has unloaded these projects of the solution that is being read, so they are not evaluated (SECTX-055). It comes before [`Self::SolutionRead`],
    /// and only when there are any.
    ProjectsUnloaded(Vec<PathBuf>),
    /// The solution file was read. Its projects are still loading.
    SolutionRead(SolutionFile),
    /// The language host finished one project.
    ProjectEvaluated {
        /// The project file.
        project_path: PathBuf,
        /// What the evaluation produced.
        outcome: ProjectEvaluationOutcome,
    },
    /// A save that was cut off in the solution was found, and this became of it (FILECMD-042). It can come at any time, also when everything is loaded.
    SaveRecovered {
        /// The file that was being saved.
        target: PathBuf,
        /// The temporary file with the new text, which is gone once the save is finished.
        temporary_path: PathBuf,
        /// What became of the save.
        recovery: SaveRecovery,
    },
    /// Every project was reported. Nothing but [`Self::SaveRecovered`] follows.
    Finished,
    /// Loading stopped. Projects not reported are not coming. Nothing but [`Self::SaveRecovered`] follows.
    Failed(WorkspaceError),
}
