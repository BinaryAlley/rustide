//! The [`FakeOperationRunner`] type.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_channel::{Receiver, Sender};

use crate::{GitOperation, OperationOutcome, OperationProgress, OperationRunner, RunningOperation};

/// An operation runner whose operations the test ends: nothing is changed, and an operation runs until the test says how it went. Only commits can be
/// cancelled, as with the installed Git.
#[derive(Debug, Clone)]
pub struct FakeOperationRunner {
    /// Where started operations go.
    started: Sender<FakeOperation>,
    /// The operations that were started and that the test has not taken yet.
    operations: Receiver<FakeOperation>,
}

impl Default for FakeOperationRunner {
    fn default() -> Self {
        let (started, operations) = async_channel::unbounded();
        Self { started, operations }
    }
}

impl FakeOperationRunner {
    /// Returns the next operation that was started, or `None` when none was since the last call.
    pub fn next_operation(&self) -> Option<FakeOperation> {
        self.operations.try_recv().ok()
    }
}

impl OperationRunner for FakeOperationRunner {
    fn start_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation {
        let (sender, outcome) = async_channel::bounded(1);
        let (progress_sender, progress) = async_channel::unbounded();
        let is_cancelled = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&is_cancelled);
        let can_be_cancelled = Arc::new(AtomicBool::new(true));
        let can_cancel = matches!(
            operation,
            GitOperation::Commit { .. }
                | GitOperation::Amend { .. }
                | GitOperation::Fetch { .. }
                | GitOperation::Pull { .. }
                | GitOperation::Push { .. }
                | GitOperation::PushTags { .. }
                | GitOperation::ForcePush { .. }
                | GitOperation::Sync { .. }
                | GitOperation::CommitAndPush { .. }
                | GitOperation::CommitAndSync { .. }
                | GitOperation::DeleteRemoteBranch { .. }
        );
        // The receiver is kept above, so this cannot fail.
        let _is_sent = self
            .started
            .try_send(FakeOperation { top_folder: top_folder.to_owned(), operation, sender, progress_sender, is_cancelled: Arc::clone(&is_cancelled) })
            .is_ok();
        let canceller = can_cancel.then(|| -> Box<dyn FnOnce() + Send> { Box::new(move || signal.store(true, Ordering::SeqCst)) });
        RunningOperation { outcome, canceller, progress, is_cancellable: can_cancel.then_some(can_be_cancelled) }
    }
}

/// An operation that runs until it is ended. Dropping it without an outcome is an operation that could not be followed to its end.
#[derive(Debug)]
pub struct FakeOperation {
    /// The top folder of the repository it runs in.
    top_folder: PathBuf,
    /// What it is.
    operation: GitOperation,
    /// Where the outcome goes.
    sender: Sender<OperationOutcome>,
    /// Where Git's progress goes.
    progress_sender: Sender<OperationProgress>,
    /// Whether it was asked to stop.
    is_cancelled: Arc<AtomicBool>,
}

impl FakeOperation {
    /// Returns the top folder of the repository it runs in.
    pub fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns what it is.
    pub const fn operation(&self) -> &GitOperation {
        &self.operation
    }

    /// Returns whether it was asked to stop.
    pub fn is_cancelled(&self) -> bool {
        self.is_cancelled.load(Ordering::SeqCst)
    }

    /// Reports `progress`, as Git would while the operation runs, and returns whether anybody still wanted to know.
    pub fn report_progress(&self, progress: OperationProgress) -> bool {
        self.progress_sender.try_send(progress).is_ok()
    }

    /// Ends the operation with `outcome`, and returns whether anybody still wanted to know.
    pub fn end(self, outcome: OperationOutcome) -> bool {
        self.sender.try_send(outcome).is_ok()
    }
}
