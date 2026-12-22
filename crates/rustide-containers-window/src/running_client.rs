//! The [`RunningClient`] type.

use std::{io, process::Command, sync::Arc};

use parking_lot::Mutex;
use rustide_platform::{ProcessStreams, ProcessTree};

/// The client program that a read or an action is running, so that another thread can end it and keep it from being started.
#[derive(Debug, Default)]
pub(crate) struct RunningClient {
    /// What runs, and whether it may.
    state: Mutex<RunningState>,
}

/// What a [`RunningClient`] knows.
#[derive(Debug, Default)]
struct RunningState {
    /// The program that was started. It may have ended.
    program: Option<Arc<ProcessTree>>,
    /// Whether the read was ended.
    is_ended: bool,
}

impl RunningClient {
    /// Starts `command`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the program cannot be started, and one of the kind [`io::ErrorKind::Interrupted`] when [`Self::end`] was
    /// called.
    pub(crate) fn start(&self, command: &mut Command) -> io::Result<(Arc<ProcessTree>, ProcessStreams)> {
        if self.state.lock().is_ended {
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

    /// Ends the program that runs, if any, by force and with everything it started, and lets no other start (CONTAINERS-014, CONTAINERS-118).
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

/// Ends the read of a [`RunningClient`] when it is dropped.
#[derive(Debug)]
pub(crate) struct EndOnDrop(Arc<RunningClient>);

impl EndOnDrop {
    /// Creates what ends the read of `running`.
    pub(crate) const fn new(running: Arc<RunningClient>) -> Self {
        Self(running)
    }
}

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.end();
    }
}

/// Ends `program` by force, unless it has ended already.
pub(crate) fn end(program: &ProcessTree) {
    if let Err(error) = program.end_by_force() {
        tracing::warn!(%error, "the container engine's client could not be ended and runs on until it has finished");
    }
}
