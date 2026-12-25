//! The [`MemoryProfiler`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};

use parking_lot::Mutex;
use rustide_process_diagnostics::SessionClock;

use crate::{
    MemorySession, ProfiledProgram, ProgramListing,
    memory_tools::{MemoryTools, ProcessMemory},
    snapshot_budget::SnapshotBudget,
    snapshot_folder::delete_leftovers,
};

/// The Memory Profiler: lists the running .NET programs and begins a session for one. Clones are the same profiler, and there is one for each running Rustide,
/// because all sessions share the limits and take one snapshot at a time (MEMPROF-039, MEMPROF-124).
///
/// Nothing here waits, except for [`Self::has_ended`] and [`Self::wait_until_idle`]: whatever else takes time happens on background threads.
#[derive(Debug, Clone)]
pub struct MemoryProfiler {
    /// What the sessions share.
    core: Arc<ProfilerCore>,
}

/// What all sessions of a [`MemoryProfiler`] share.
#[derive(Debug)]
pub(crate) struct ProfilerCore {
    /// What asks the operating system and the runtimes.
    pub(crate) tools: MemoryTools,
    /// What the sessions may keep and do together.
    pub(crate) budget: Arc<SnapshotBudget>,
    /// The folder for temporary files.
    temporary_folder: PathBuf,
    /// The thread that deletes what a crash has left, until somebody has waited for it.
    cleaning: Mutex<Option<JoinHandle<()>>>,
}

impl MemoryProfiler {
    /// Starts the profiler, which puts what runtimes tell into new folders in `temporary_folder`, that of the operating system. What a Rustide that crashed has
    /// left there is deleted in the background (MEMPROF-100).
    pub fn start(temporary_folder: PathBuf) -> Self {
        Self::start_with(MemoryTools::default(), temporary_folder)
    }

    /// Starts the profiler with `tools`.
    pub(crate) fn start_with(tools: MemoryTools, temporary_folder: PathBuf) -> Self {
        let budget = Arc::new(SnapshotBudget::new(tools.maximum_objects, tools.maximum_references));
        let folder = temporary_folder.clone();
        let cleaning = thread::Builder::new().name("snapshot leftovers".to_owned()).spawn(move || delete_leftovers(&folder));
        let cleaning = cleaning.inspect_err(|error| tracing::warn!(%error, "leftovers of heap snapshots stay")).ok();
        Self { core: Arc::new(ProfilerCore { tools, budget, temporary_folder, cleaning: Mutex::new(cleaning) }) }
    }

    /// Starts to list the running .NET programs of the user. This Rustide is not among them, and neither are the processes for whose numbers `is_left_out`
    /// holds, which are the others of Rustide, such as the language host. It is asked on a background thread, so it may wait.
    pub fn list_programs(&self, is_left_out: impl Fn(u32) -> bool + Send + 'static) -> ProgramListing {
        ProgramListing::start(Arc::clone(&self.core), is_left_out)
    }

    /// Begins a session for `program`. Whoever controls the program pauses `clock` when the program pauses; one that nobody debugs has a clock that always
    /// goes.
    pub fn begin_session(&self, program: ProfiledProgram, clock: &SessionClock) -> MemorySession {
        MemorySession::new(Arc::clone(&self.core), program, clock.clone())
    }

    /// Returns whether `program` has ended, also when another program has got its number since. This asks the operating system, so it belongs on a background
    /// thread. A program of which the system tells nothing is taken to run on.
    pub fn has_ended(&self, program: &ProfiledProgram) -> bool {
        self.core.tools.memory_of(program) == ProcessMemory::Ended
    }

    /// Returns whether a snapshot of any session is being worked on, so that no other can be taken (MEMPROF-039).
    pub fn is_busy(&self) -> bool {
        self.core.budget.is_working()
    }

    /// Waits until no snapshot is being worked on any more, but not longer than `limit`, and returns whether that is so. Then no thread, connection or file of
    /// one is left. The work has to be canceled before, and this belongs on a background thread.
    pub fn wait_until_idle(&self, limit: Duration) -> bool {
        self.core.budget.wait_until_idle(limit)
    }
}

impl ProfilerCore {
    /// Returns the folder for temporary files, after what a crash has left there is gone. This waits for that.
    pub(crate) fn clean_temporary_folder(&self) -> &Path {
        let cleaning = self.cleaning.lock().take();
        if cleaning.is_some_and(|cleaning| cleaning.join().is_err()) {
            tracing::warn!("leftovers of heap snapshots may be left");
        }
        &self.temporary_folder
    }
}
