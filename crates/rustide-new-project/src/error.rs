//! The [`AdditionProblem`] type.

use rustide_workspace::ProjectAdditionError;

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

#[cfg(test)]
#[path = "../tests/unit/error.rs"]
mod tests;
