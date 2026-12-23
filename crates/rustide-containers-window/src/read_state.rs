//! The [`ReadState`] type.

use gpui::Task;

use crate::{error::EngineError, read_status::ReadStatus, running_client::EndOnDrop};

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
    /// What waits for the answer of that read.
    task: Option<Task<()>>,
    /// What ends the client of that read when it is dropped. It is kept here and not with what waits for the answer, which is dropped only when the
    /// application gets to it: at the exit of Rustide that is never (CONTAINERS-118).
    guard: Option<EndOnDrop>,
}

impl<Answer> Default for ReadState<Answer> {
    fn default() -> Self {
        Self { status: ReadStatus::NotRead, value: None, error: None, request: 0, task: None, guard: None }
    }
}

impl<Answer> ReadState<Answer> {
    /// Notes that a read starts now, gives up the one before it and so ends its client, and returns the number of the new one.
    pub(crate) fn begin(&mut self) -> u64 {
        self.give_up();
        self.request = self.request.wrapping_add(1);
        self.status = ReadStatus::Reading;
        self.error = None;
        self.request
    }

    /// Keeps `task`, which waits for the answer of the read that was begun last, and `guard`, which ends the client of that read when the read is given
    /// up.
    pub(crate) fn wait_with(&mut self, task: Task<()>, guard: Option<EndOnDrop>) {
        self.task = Some(task);
        self.guard = guard;
    }

    /// Takes `answer` as that of the read `request`, and returns whether it was taken: the answer of any read but the last one is dropped.
    pub(crate) fn finish(&mut self, request: u64, answer: Result<Answer, EngineError>) -> bool {
        if request != self.request || self.status != ReadStatus::Reading {
            return false;
        }
        // The client has answered, so nothing is left to end.
        self.guard = None;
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
        self.give_up();
        self.request = self.request.wrapping_add(1);
        self.status = ReadStatus::NotRead;
        self.value = None;
        self.error = None;
    }

    /// Gives up the read that runs, if one does: its client is ended at once, and its answer is dropped.
    fn give_up(&mut self) {
        self.guard = None;
        self.task = None;
    }

    /// Returns what the client wrote as its error when the last read failed, if it wrote something.
    pub(crate) fn client_error(&self) -> Option<&str> {
        self.error.as_ref().and_then(EngineError::client_error)
    }
}

#[cfg(test)]
#[path = "../tests/unit/read_state.rs"]
mod tests;
