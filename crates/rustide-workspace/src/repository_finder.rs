//! The [`RepositoryFinder`] trait.

use std::{fmt::Debug, path::PathBuf};

/// Knows for an [`crate::EvaluationGate`] in which Git repositories a write of an AI agent has to be noted (GITBASE-103).
pub trait RepositoryFinder: Debug + Send + Sync {
    /// Returns the top folders of the repositories where a program is configured that Git runs for reading and that an agent could change, or where one could
    /// be added, among those that the files and folders at `paths` are in and the one that is shown. It is asked on a background thread, before each write.
    fn repositories_to_note(&self, paths: &[PathBuf]) -> Vec<PathBuf>;
}
