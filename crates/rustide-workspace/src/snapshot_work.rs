//! The [`SnapshotWork`] type.

use std::time::Instant;

use parking_lot::Mutex;
use rustide_heap_snapshot::{AnalysisProgress, HeapSnapshotError};
use rustide_process_diagnostics::{HeapSnapshotCapture, HeapSnapshotProgress, HeapSnapshotStage};

use crate::{MemorySnapshotProgress, MemorySnapshotStage};

/// How far the work on a snapshot is, and the way to end it early. The thread that works and the session share it.
#[derive(Debug)]
pub(crate) struct SnapshotWork {
    /// When the work began.
    begin: Instant,
    /// How far the present step of the analysis is, and whether somebody has canceled.
    analysis: AnalysisProgress,
    /// The rest of the progress.
    state: Mutex<WorkState>,
}

/// What changes while a snapshot is worked on.
#[derive(Debug)]
struct WorkState {
    /// What is being done.
    stage: MemorySnapshotStage,
    /// How many objects the program has told.
    object_count: u64,
    /// How much of the file was read and how much there is, while it is read.
    reading: Option<(u64, u64)>,
    /// The snapshot that the runtime is asked for, until it has told everything.
    capture: Option<HeapSnapshotCapture>,
}

impl SnapshotWork {
    /// Creates the progress of work that begins now with `stage`.
    pub(crate) fn beginning_with(stage: MemorySnapshotStage) -> Self {
        let first = WorkState { stage, object_count: 0, reading: None, capture: None };
        Self { begin: Instant::now(), analysis: AnalysisProgress::default(), state: Mutex::new(first) }
    }

    /// Returns how far the work is.
    pub(crate) fn progress(&self) -> MemorySnapshotProgress {
        let state = self.state.lock();
        let (done, total) = state.reading.unwrap_or_else(|| (self.analysis.done(), self.analysis.total()));
        MemorySnapshotProgress { stage: state.stage, object_count: state.object_count, done, total, elapsed: self.begin.elapsed() }
    }

    /// Returns what the steps of the analysis tell their progress to.
    pub(crate) const fn analysis(&self) -> &AnalysisProgress {
        &self.analysis
    }

    /// Ends the work as soon as possible, without waiting for that. The runtime is told to stop.
    pub(crate) fn cancel(&self) {
        self.analysis.cancel();
        let capture = self.state.lock().capture.take();
        drop(capture);
    }

    /// Checks that nobody has canceled.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when somebody has.
    pub(crate) fn check(&self) -> Result<(), HeapSnapshotError> {
        if self.analysis.is_canceled() { Err(HeapSnapshotError::Canceled) } else { Ok(()) }
    }

    /// Keeps `capture` until it is finished or somebody cancels, or drops it at once when somebody already has.
    pub(crate) fn hold(&self, capture: HeapSnapshotCapture) {
        let mut state = self.state.lock();
        // Whoever cancels says so before looking for the capture, so that it is dropped here or there.
        if !self.analysis.is_canceled() {
            state.capture = Some(capture);
        }
    }

    /// Lets go of the capture, which has ended.
    pub(crate) fn release(&self) {
        let capture = self.state.lock().capture.take();
        drop(capture);
    }

    /// Takes note of how far the runtime is.
    pub(crate) fn tell(&self, progress: HeapSnapshotProgress) {
        let mut state = self.state.lock();
        state.stage = match progress.stage {
            HeapSnapshotStage::Collecting => MemorySnapshotStage::Collecting,
            HeapSnapshotStage::Telling => MemorySnapshotStage::Telling,
        };
        state.object_count = progress.object_count;
    }

    /// Goes on to `stage`.
    pub(crate) fn begin_stage(&self, stage: MemorySnapshotStage) {
        let mut now = self.state.lock();
        (now.stage, now.reading) = (stage, None);
    }

    /// Goes on to `stage`, which begins with reading `total` objects or references from the file.
    pub(crate) fn begin_reading(&self, stage: MemorySnapshotStage, total: u64) {
        let mut now = self.state.lock();
        (now.stage, now.reading) = (stage, Some((0, total)));
    }

    /// Takes note that `count` more were read.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when somebody has canceled.
    pub(crate) fn advance_reading(&self, count: usize) -> Result<(), HeapSnapshotError> {
        if let Some((done, _)) = &mut self.state.lock().reading {
            *done = done.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        }
        self.check()
    }

    /// Ends the reading, after which the steps of the analysis tell the progress.
    pub(crate) fn end_reading(&self) {
        self.state.lock().reading = None;
    }
}
