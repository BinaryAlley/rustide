//! The [`AnalysisProgress`] type.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::{HeapSnapshotError, numbers::to_count};

/// After how much work a step tells how far it is and looks whether it was canceled: a few milliseconds of it.
const STEPS_BETWEEN_LOOKS: usize = 1 << 16;

/// How far a step of the analysis is, and the way to end it early. The thread that works and the one that shows the progress share it.
///
/// One value can serve steps one after the other: each begins again at nothing. Once canceled it stays so.
#[derive(Debug, Default)]
pub struct AnalysisProgress {
    /// Whether somebody wants the step to end.
    is_canceled: AtomicBool,
    /// How much of the work is done.
    done: AtomicU64,
    /// How much work there is.
    total: AtomicU64,
}

impl AnalysisProgress {
    /// Makes the step that runs, and every later one, end with [`HeapSnapshotError::Canceled`].
    pub fn cancel(&self) {
        self.is_canceled.store(true, Ordering::Relaxed);
    }

    /// Returns whether the step was canceled.
    pub fn is_canceled(&self) -> bool {
        self.is_canceled.load(Ordering::Relaxed)
    }

    /// Returns how much of the present step is done, in the unit of [`AnalysisProgress::total`].
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed).min(self.total())
    }

    /// Returns how much work the present step has. It says nothing about the time of another step.
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// Begins a step with `total` units of work.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when the progress was canceled before.
    pub(crate) fn begin(&self, total: usize) -> Result<WorkMeter<'_>, HeapSnapshotError> {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(to_count(total), Ordering::Relaxed);
        self.check()?;
        Ok(WorkMeter { progress: self, untold: 0 })
    }

    /// Checks that nobody has canceled.
    fn check(&self) -> Result<(), HeapSnapshotError> {
        if self.is_canceled() { Err(HeapSnapshotError::Canceled) } else { Ok(()) }
    }
}

/// Counts the work of one step, so that the threads share a number only now and then.
#[derive(Debug)]
pub(crate) struct WorkMeter<'progress> {
    /// Where the work is told.
    progress: &'progress AnalysisProgress,
    /// The work that was not told yet.
    untold: usize,
}

impl WorkMeter<'_> {
    /// Takes note of `steps` units of work.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when the step was canceled.
    #[inline]
    pub(crate) fn advance(&mut self, steps: usize) -> Result<(), HeapSnapshotError> {
        self.untold = self.untold.saturating_add(steps);
        if self.untold < STEPS_BETWEEN_LOOKS {
            return Ok(());
        }
        self.progress.done.fetch_add(to_count(self.untold), Ordering::Relaxed);
        self.untold = 0;
        self.progress.check()
    }

    /// Ends the step: all of its work is done.
    pub(crate) fn finish(self) {
        self.progress.done.store(self.progress.total(), Ordering::Relaxed);
    }
}

#[cfg(test)]
#[path = "../tests/unit/analysis_progress.rs"]
mod tests;
