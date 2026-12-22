//! The [`StartedProgram`] type.

use std::fmt;

/// A program that was started and runs on by itself.
pub struct StartedProgram {
    /// The identifier of the process that was started: the program, or the console host that runs it.
    pub process_id: u32,
    /// Waits until the process has ended, and returns its exit code when the system tells one. It is called once, on a thread of its own.
    pub wait: Box<dyn FnOnce() -> Option<i32> + Send>,
}

impl fmt::Debug for StartedProgram {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StartedProgram").field("process_id", &self.process_id).finish_non_exhaustive()
    }
}
