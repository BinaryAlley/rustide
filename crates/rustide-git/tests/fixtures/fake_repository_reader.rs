//! The [`FakeRepositoryReader`] type.

use std::path::{Path, PathBuf};

use async_channel::{Receiver, Sender};

use crate::{RepositoryReader, RepositoryReading, RunningRead};

/// A repository reader whose reads the test ends: a read runs until the test answers it, and nothing is read from disk.
#[derive(Debug, Clone)]
pub struct FakeRepositoryReader {
    /// Where started reads go.
    started: Sender<FakeRead>,
    /// The reads that were started and that the test has not taken yet.
    reads: Receiver<FakeRead>,
}

impl Default for FakeRepositoryReader {
    fn default() -> Self {
        let (started, reads) = async_channel::unbounded();
        Self { started, reads }
    }
}

impl FakeRepositoryReader {
    /// Returns the next read that was started, or `None` when none was since the last call.
    pub fn next_read(&self) -> Option<FakeRead> {
        self.reads.try_recv().ok()
    }
}

impl RepositoryReader for FakeRepositoryReader {
    fn start_read(&self, folder: &Path) -> RunningRead {
        let (sender, result) = async_channel::bounded(1);
        // The receiver is kept above, so this cannot fail.
        let _is_sent = self.started.try_send(FakeRead { folder: folder.to_owned(), sender }).is_ok();
        RunningRead { result, guard: None }
    }
}

/// A read that runs until it is answered. Dropping it without an answer is a read that could not finish.
#[derive(Debug)]
pub struct FakeRead {
    /// The folder whose repository is read.
    folder: PathBuf,
    /// Where the answer goes.
    sender: Sender<RepositoryReading>,
}

impl FakeRead {
    /// Returns the folder whose repository is read.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Ends the read with `reading`, and returns whether anybody still wanted it.
    pub fn answer(self, reading: RepositoryReading) -> bool {
        self.sender.try_send(reading).is_ok()
    }

    /// Returns whether whoever started the read does not want its result any more.
    pub fn is_unwanted(&self) -> bool {
        self.sender.is_closed()
    }
}
