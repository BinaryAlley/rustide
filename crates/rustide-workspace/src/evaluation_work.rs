//! The [`EvaluationWork`] type.

use std::path::PathBuf;

/// What an [`crate::EvaluationGate`] is asked about: work that runs what project files say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationWork {
    /// Loading the solution as a whole: evaluating all its projects, or having the language services load it.
    Load,
    /// Evaluating the project at the path alone.
    Project(PathBuf),
    /// Building the solution, with its restore.
    Build,
    /// Finding or running tests, or starting a program of the solution.
    Run,
}

impl EvaluationWork {
    /// Returns whether an agent needs Run Programs for the work, whatever was written.
    pub(crate) const fn runs_programs(&self) -> bool {
        match self {
            Self::Load | Self::Project(_) => false,
            Self::Build | Self::Run => true,
        }
    }
}
