//! The [`FakeStarter`] test double: what the tests give to Rustide in place of the operating system, so that a start starts nothing real.

use std::sync::Arc;

use parking_lot::Mutex;
use rustide_build::{BuildOptions, ProgramStart, StartedProgram};

/// The process identifier of every program that a [`FakeStarter`] starts.
pub(crate) const PROCESS_ID: u32 = 4242;

/// Takes the programs that Rustide starts, and ends each of them when the test says so.
#[derive(Clone)]
pub(crate) struct FakeStarter {
    /// What Rustide asked to start, in order.
    asked: Arc<Mutex<Vec<ProgramStart>>>,
    /// Where the test sends the exit code with which the next program ends.
    endings: async_channel::Sender<Option<i32>>,
    /// Where each program waits for its end.
    ended: async_channel::Receiver<Option<i32>>,
}

impl FakeStarter {
    /// Creates a starter whose programs run until the test ends them.
    pub(crate) fn new() -> Self {
        let (endings, ended) = async_channel::unbounded();
        Self { asked: Arc::default(), endings, ended }
    }

    /// Returns `options` with this starter in place of the operating system.
    pub(crate) fn configure(&self, options: BuildOptions) -> BuildOptions {
        let starter = self.clone();
        options.with_program_starter(move |program| Ok(starter.start(program)))
    }

    /// Returns what Rustide asked to start so far, in order.
    pub(crate) fn asked(&self) -> Vec<ProgramStart> {
        self.asked.lock().clone()
    }

    /// Ends the program that waits longest, with `exit_code`.
    ///
    /// # Errors
    ///
    /// Returns that no program can be ended any more, which does not happen while this starter lives.
    pub(crate) fn end_program(&self, exit_code: Option<i32>) -> Result<(), String> {
        self.endings.send_blocking(exit_code).map_err(|error| error.to_string())
    }

    /// Takes `program` as started, and returns it as a program that runs until the test ends it.
    fn start(&self, program: &ProgramStart) -> StartedProgram {
        self.asked.lock().push(program.clone());
        let ended = self.ended.clone();
        StartedProgram { process_id: PROCESS_ID, wait: Box::new(move || ended.recv_blocking().ok().flatten()) }
    }
}
