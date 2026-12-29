//! The [`BackgroundWork`] type.

use std::sync::Arc;

use gpui::Task;
use rustide_heap_snapshot::AnalysisProgress;

/// Work on a snapshot that goes on in the background. Dropping it cancels the work (MEMPROF-130).
#[derive(Debug)]
pub(crate) struct BackgroundWork {
    /// The way to cancel it.
    progress: Arc<AnalysisProgress>,
    /// The task that waits for it.
    _task: Task<()>,
}

impl BackgroundWork {
    /// Creates the work that `progress` can cancel and for which `task` waits.
    pub(crate) const fn new(progress: Arc<AnalysisProgress>, task: Task<()>) -> Self {
        Self { progress, _task: task }
    }
}

impl Drop for BackgroundWork {
    fn drop(&mut self) {
        self.progress.cancel();
    }
}
