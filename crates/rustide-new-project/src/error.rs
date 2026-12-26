//! The [`AdditionProblem`] and [`CreationProblem`] types.

use rustide_user_interface::{SaveProblem, TextByReader};
use rustide_workspace::ProjectAdditionError;

use crate::stop_signal::StopReason;

/// Why a project was not added to the solution. The texts are what the status bar says.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum AdditionProblem {
    /// This project cannot be added, but another one could be, so a person may choose again (NEWPROJ-051).
    #[error("{0}")]
    Refused(String),
    /// Whoever was asked about unsaved edits gave it up, or the solution was closed.
    #[error("{0}")]
    Cancelled(String),
    /// Something else went wrong, which another project would not change.
    #[error("{0}")]
    Failed(String),
}

impl From<ProjectAdditionError> for AdditionProblem {
    fn from(error: ProjectAdditionError) -> Self {
        let text = error.to_string();
        match error {
            ProjectAdditionError::AlreadyThere { .. }
            | ProjectAdditionError::SameName { .. }
            | ProjectAdditionError::UnknownKind { .. }
            | ProjectAdditionError::UnwritablePath { .. } => Self::Refused(text),
            ProjectAdditionError::NoSuchFolder { .. } | ProjectAdditionError::Unusable { .. } | ProjectAdditionError::Broken(_) => Self::Failed(text),
        }
    }
}

impl From<SaveProblem> for AdditionProblem {
    fn from(problem: SaveProblem) -> Self {
        match problem {
            SaveProblem::Cancelled(text) => Self::Cancelled(text),
            SaveProblem::Failed(text) => Self::Failed(text),
        }
    }
}

/// Why no kinds were listed or no project was created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CreationProblem {
    /// Somebody gave it up, or the open solution that it was for is gone.
    Cancelled,
    /// It failed, for this reason.
    Failed(TextByReader),
}

impl CreationProblem {
    /// Returns the failure for `reason`, which everybody may read who may know of the project.
    pub(crate) fn failed(reason: impl Into<String>) -> Self {
        Self::Failed(TextByReader::new(reason))
    }
}

impl From<StopReason> for CreationProblem {
    fn from(reason: StopReason) -> Self {
        match reason {
            StopReason::Cancelled => Self::Cancelled,
            StopReason::Refused(text) => Self::failed(text),
        }
    }
}

impl From<AdditionProblem> for CreationProblem {
    fn from(problem: AdditionProblem) -> Self {
        match problem {
            AdditionProblem::Cancelled(_) => Self::Cancelled,
            AdditionProblem::Refused(text) | AdditionProblem::Failed(text) => Self::failed(text),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/error.rs"]
mod tests;
