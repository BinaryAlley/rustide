//! The [`RunningProgram`] type.

use std::{io, process::Command, sync::Arc};

use parking_lot::Mutex;
use rustide_platform::{ProcessStreams, ProcessTree};

/// The program that a read or a commit is running, which is one after the other, so that another thread can end it and keep further ones from being started.
#[derive(Debug, Default)]
pub(crate) struct RunningProgram {
    /// What runs, and whether it may.
    state: Mutex<RunningState>,
}

/// What a [`RunningProgram`] knows.
#[derive(Debug, Default)]
struct RunningState {
    /// The program that was started last. It may have ended.
    program: Option<Arc<ProcessTree>>,
    /// Whether the read or the commit was ended.
    is_ended: bool,
}

impl RunningProgram {
    /// Starts `command` in place of the program before it.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started, and one of the kind [`io::ErrorKind::Interrupted`] when [`Self::end`] was
    /// called.
    pub(crate) fn start(&self, command: &mut Command) -> io::Result<(Arc<ProcessTree>, ProcessStreams)> {
        if self.is_ended() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        // Starting a program takes a while, and whoever ends it does not wait for it, so the lock is not held.
        let (program, streams) = ProcessTree::spawn(command)?;
        let program = Arc::new(program);
        let mut state = self.state.lock();
        state.program = Some(Arc::clone(&program));
        let is_ended = state.is_ended;
        drop(state);
        if is_ended {
            end(&program);
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok((program, streams))
    }

    /// Returns whether [`Self::end`] was called.
    pub(crate) fn is_ended(&self) -> bool {
        self.state.lock().is_ended
    }

    /// Ends the program that runs, if any, with everything it started, and lets no other start.
    pub(crate) fn end(&self) {
        let mut state = self.state.lock();
        state.is_ended = true;
        let program = state.program.take();
        drop(state);
        if let Some(program) = program {
            end(&program);
        }
    }
}

/// Ends the read of a [`RunningProgram`] when it is dropped.
#[derive(Debug)]
pub(crate) struct EndOnDrop(Arc<RunningProgram>);

impl EndOnDrop {
    /// Creates what ends the read of `running`.
    pub(crate) const fn new(running: Arc<RunningProgram>) -> Self {
        Self(running)
    }
}

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Ends `program`, unless it has ended already.
fn end(program: &ProcessTree) {
    if let Err(error) = program.end() {
        tracing::warn!(%error, "git could not be ended and runs on until it has finished");
    }
}
