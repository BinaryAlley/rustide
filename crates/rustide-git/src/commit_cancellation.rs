//! The [`CommitCancellation`] type.

use std::{
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crate::running_program::RunningProgram;

/// How long Git gets to let go of its lock before it is ended all the same.
const LOCK_PATIENCE: Duration = Duration::from_secs(10);

/// How long to wait before looking for the lock again.
const LOCK_PAUSE: Duration = Duration::from_millis(20);

/// What stops a commit while it runs (GITBASE-032): the program that makes it, and where it has its lock file.
#[derive(Debug, Default)]
pub(crate) struct CommitCancellation {
    /// The program, which is Git with the user's hooks.
    program: RunningProgram,
    /// Whether the commit is to stop.
    is_requested: AtomicBool,
    /// The lock file of the repository's index, once it is known.
    index_lock: OnceLock<PathBuf>,
}

impl CommitCancellation {
    /// Returns the program that makes the commit, which can be ended.
    pub(crate) const fn program(&self) -> &RunningProgram {
        &self.program
    }

    /// Returns whether the commit is to stop.
    pub(crate) fn is_requested(&self) -> bool {
        self.is_requested.load(Ordering::SeqCst)
    }

    /// Notes where Git has its lock file while it writes what is staged.
    pub(crate) fn set_index_lock(&self, path: PathBuf) {
        // A commit finds it out once.
        let _is_new: bool = self.index_lock.set(path).is_ok();
    }

    /// Returns whether Git, in whatever program, has its lock right now.
    pub(crate) fn is_locked(&self) -> bool {
        self.index_lock.get().is_some_and(|lock| lock.exists())
    }

    /// Stops the commit and returns at once.
    pub(crate) fn cancel(self: Arc<Self>) {
        self.is_requested.store(true, Ordering::SeqCst);
        let waiting = Arc::clone(&self);
        if let Err(error) = thread::Builder::new().name("git cancel".to_owned()).spawn(move || waiting.end_program()) {
            tracing::warn!(%error, "a commit is ended without waiting for its lock");
            self.program.end();
        }
    }

    /// Ends the program as soon as there is no lock: on Windows, Git cannot remove its lock when it is ended, and the lock would keep the user out of the
    /// repository. Git has it only for moments, and not while hooks run.
    fn end_program(&self) {
        let deadline = Instant::now() + LOCK_PATIENCE;
        while self.is_locked() && Instant::now() < deadline {
            thread::park_timeout(LOCK_PAUSE);
        }
        self.program.end();
    }
}
