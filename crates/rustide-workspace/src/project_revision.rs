//! The [`ProjectRevision`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{ChangedFiles, LoadedProject};

/// What files that came and went change in one project of a session, as [`SolutionSession::compare`](crate::SolutionSession::compare) found it out in the
/// background. It holds for the project as it was then, so [`SolutionSession::revise`](crate::SolutionSession::revise) takes it only while that has not
/// changed.
#[derive(Debug, Clone)]
pub struct ProjectRevision {
    /// The project file.
    project_path: Arc<Path>,
    /// The project that was compared.
    before: Arc<LoadedProject>,
    /// The project as it is expected to be.
    after: Arc<LoadedProject>,
    /// The new files that the project compiles.
    new_sources: Vec<PathBuf>,
}

impl ProjectRevision {
    /// Compares the project `before`, whose file is at `project_path`, with `files`, and returns `None` when nothing changes for it.
    pub(crate) fn of(project_path: &Arc<Path>, before: &Arc<LoadedProject>, files: &ChangedFiles) -> Option<Self> {
        let (after, new_sources) = before.following(files)?;
        Some(Self { project_path: Arc::clone(project_path), before: Arc::clone(before), after: Arc::new(after), new_sources })
    }

    /// Returns the path of the project file.
    pub fn project_path(&self) -> &Path {
        &self.project_path
    }

    /// Returns the new files that the project compiles, for the language services.
    pub fn new_sources(&self) -> &[PathBuf] {
        &self.new_sources
    }

    /// Returns what takes the place of `current`, or `None` when that is not the project any more that was compared.
    pub(crate) fn replacement_of(&self, current: &Arc<LoadedProject>) -> Option<Arc<LoadedProject>> {
        Arc::ptr_eq(&self.before, current).then(|| Arc::clone(&self.after))
    }
}
