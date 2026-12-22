//! The [`ReadState`] type.

use gpui::Task;

use crate::{error::EngineError, read_status::ReadStatus};

/// What is known of one thing that is read from the container engine: a list, a description, a history or a log. Every read has a number, and only the answer
/// of the last one that was started is taken (CONTAINERS-014).
#[derive(Debug)]
pub(crate) struct ReadState<Answer> {
    /// How far the last read is.
    pub(crate) status: ReadStatus,
    /// What was read last. It stays while it is read again, and goes when a read fails (CONTAINERS-016).
    pub(crate) value: Option<Answer>,
    /// Why the last read failed.
    pub(crate) error: Option<EngineError>,
    /// The number of the last read that was started.
    request: u64,
    /// What waits for the answer of that read. Dropping it ends the client.
    task: Option<Task<()>>,
}

impl<Answer> Default for ReadState<Answer> {
    fn default() -> Self {
        Self { status: ReadStatus::NotRead, value: None, error: None, request: 0, task: None }
    }
}

impl<Answer> ReadState<Answer> {
    /// Notes that a read starts now, gives up the one before it and so ends its client, and returns the number of the new one.
    pub(crate) fn begin(&mut self) -> u64 {
        self.task = None;
        self.request = self.request.wrapping_add(1);
        self.status = ReadStatus::Reading;
        self.error = None;
        self.request
    }

    /// Keeps `task`, which waits for the answer of the read that was begun last.
    pub(crate) fn wait_with(&mut self, task: Task<()>) {
        self.task = Some(task);
    }

    /// Takes `answer` as that of the read `request`, and returns whether it was taken: the answer of any read but the last one is dropped.
    pub(crate) fn finish(&mut self, request: u64, answer: Result<Answer, EngineError>) -> bool {
        if request != self.request || self.status != ReadStatus::Reading {
            return false;
        }
        match answer {
            Ok(value) => {
                self.value = Some(value);
                self.status = ReadStatus::Read;
            }
            Err(error) => {
                self.value = None;
                self.error = Some(error);
                self.status = ReadStatus::Failed;
            }
        }
        true
    }

    /// Shows `value` as if it had been read now, and gives up a read that runs.
    pub(crate) fn show(&mut self, value: Answer) {
        self.forget();
        self.value = Some(value);
        self.status = ReadStatus::Read;
    }

    /// Forgets what was read and gives up a read that runs, so that its client is ended and its answer is dropped.
    pub(crate) fn forget(&mut self) {
        self.task = None;
        self.request = self.request.wrapping_add(1);
        self.status = ReadStatus::NotRead;
        self.value = None;
        self.error = None;
    }

    /// Returns what the client wrote as its error when the last read failed, if it wrote something.
    pub(crate) fn client_error(&self) -> Option<&str> {
        self.error.as_ref().and_then(EngineError::client_error)
    }
}

#[cfg(test)]
#[path = "../tests/unit/read_state.rs"]
mod tests;
