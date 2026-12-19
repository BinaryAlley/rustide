//! The [`OperationRunner`] trait.

use std::{fmt, path::Path};

use async_channel::Receiver;

use crate::{GitOperation, OperationOutcome};

/// Runs operations in repositories. [`crate::GitProgram`] does it with the installed Git.
pub trait OperationRunner: fmt::Debug + Send + Sync {
    /// Starts `operation` in the repository whose top folder is `top_folder` and returns at once. Whoever calls it never has two operations running
    /// (GITBASE-030).
    fn start_operation(&self, top_folder: &Path, operation: GitOperation) -> RunningOperation;
}

/// An operation that was started. Unlike a read it goes on when this is dropped, because nothing may be ended halfway (GITBASE-095).
pub struct RunningOperation {
    /// Where the one outcome arrives. It closes without one when the operation could not be followed to its end.
    pub outcome: Receiver<OperationOutcome>,
    /// Asks the operation to stop, or `None` when it cannot be stopped (GITBASE-032). The outcome still arrives, and it can be another one than
    /// [`OperationOutcome::Cancelled`] when the operation had ended before.
    pub canceller: Option<Box<dyn FnOnce() + Send>>,
}

impl fmt::Debug for RunningOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningOperation").field("outcome", &self.outcome).field("can_cancel", &self.canceller.is_some()).finish()
    }
}
