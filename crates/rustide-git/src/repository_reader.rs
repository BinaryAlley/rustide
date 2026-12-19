//! The [`RepositoryReader`] trait.

use std::{fmt, path::Path};

use async_channel::Receiver;

use crate::RepositoryReading;

/// Reads the state of repositories. [`crate::GitProgram`] does it with the installed Git.
pub trait RepositoryReader: fmt::Debug + Send + Sync {
    /// Starts reading the repository that `folder` is in and returns at once. Whoever calls it never has two reads running (GITBASE-013).
    fn start_read(&self, folder: &Path) -> RunningRead;
}

/// A read that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there. A closure or task that only uses [`RunningRead::result`] takes only that field with it, and the rest is
/// dropped where the closure is made, which ends the read at once.
pub struct RunningRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<RepositoryReading>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningRead").field("result", &self.result).finish_non_exhaustive()
    }
}
