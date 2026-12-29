//! The [`MemoryProfiler`] type.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use parking_lot::Mutex;
use rustide_heap_snapshot::AnalysisProgress;
use rustide_platform::{CheckedSave, ExpectedFile, write_whole_file_if_allowed};
use rustide_process_diagnostics::SessionClock;

use crate::{
    HostLaunchOptions, MemorySession, MemorySessionError, MemorySnapshotError, OpenedSnapshot, ProfiledProgram, ProgramListing, SnapshotCopy,
    SnapshotFileError, SnapshotStorageLimits, StoredSnapshot,
    memory_tools::{MemoryTools, ProcessMemory},
    read_snapshot::read_snapshot,
    shown_program_name,
    snapshot_budget::SnapshotBudget,
    snapshot_file::SnapshotFile,
    snapshot_folder::delete_leftovers,
    snapshot_storage::SnapshotStorage,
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
    /// Where snapshots are kept.
    pub(crate) storage: SnapshotStorage,
    /// Whether the objects of the next snapshots are followed through the collections (MEMPROF-044).
    follows_objects: AtomicBool,
    /// Whether the allocations of the next sessions are recorded from their beginning on (MEMPROF-097).
    records_allocations: AtomicBool,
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

    /// Starts the profiler as [`Self::start`] does, with the processes that read dumps started as `host` says and not as the environment of this process does
    /// (MEMPROF-113).
    pub fn start_with_host(temporary_folder: PathBuf, host: HostLaunchOptions) -> Self {
        let host = host.for_dumps();
        Self::start_with(MemoryTools { spawn_dump_reader: Box::new(move || host.spawn()), ..MemoryTools::default() }, temporary_folder)
    }

    /// Starts the profiler with `tools`.
    pub(crate) fn start_with(tools: MemoryTools, temporary_folder: PathBuf) -> Self {
        let budget = Arc::new(SnapshotBudget::new(tools.maximum_objects, tools.maximum_references));
        let folder = temporary_folder.clone();
        let cleaning = thread::Builder::new().name("snapshot leftovers".to_owned()).spawn(move || delete_leftovers(&folder));
        let cleaning = cleaning.inspect_err(|error| tracing::warn!(%error, "leftovers of heap snapshots stay")).ok();
        let (storage, follows_objects, cleaning) = (SnapshotStorage::default(), AtomicBool::new(false), Mutex::new(cleaning));
        let records_allocations = AtomicBool::new(false);
        Self { core: Arc::new(ProfilerCore { tools, budget, storage, follows_objects, records_allocations, temporary_folder, cleaning }) }
    }

    /// Starts to list the running .NET programs of the user. This Rustide is not among them, and neither are the processes for whose numbers `is_left_out`
    /// holds, which are the others of Rustide, such as the language host. It is asked on a background thread, so it may wait.
    pub fn list_programs(&self, is_left_out: impl Fn(u32) -> bool + Send + 'static) -> ProgramListing {
        ProgramListing::start(Arc::clone(&self.core), is_left_out)
    }

    /// Begins a session for `program`. Whoever controls the program pauses `clock` when the program pauses; one that nobody debugs has a clock that always
    /// goes.
    pub fn begin_session(&self, program: ProfiledProgram, clock: &SessionClock) -> MemorySession {
        let mut session = MemorySession::new(Arc::clone(&self.core), program, clock.clone());
        if self.core.records_allocations.load(Ordering::Relaxed)
            && let Err(error) = session.record_allocations()
        {
            tracing::warn!(%error, "the allocations are not recorded");
        }
        session
    }

    /// Tells where snapshots are kept when the user chose no other folder. Without this and without a choice none is kept.
    pub fn set_default_storage_folder(&self, folder: PathBuf) {
        self.core.storage.set_default_folder(folder);
    }

    /// Returns where snapshots are kept when the user chose no other folder.
    pub fn default_storage_folder(&self) -> Option<PathBuf> {
        self.core.storage.default_folder()
    }

    /// Writes `copy` to the file at `path` as a whole, or not at all (MEMPROF-102). Right before the file takes its place, `check` tells whether it still may.
    /// This belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the file cannot be written, `check` has a reason against it, or `progress` is canceled.
    pub fn save_snapshot(
        &self,
        copy: &SnapshotCopy,
        path: &Path,
        check: &dyn Fn() -> Result<(), String>,
        progress: &AnalysisProgress,
    ) -> Result<(), MemorySnapshotError> {
        let unwritable = |reason: String| MemorySnapshotError::from(SnapshotFileError::Unwritable { reason });
        check().map_err(unwritable)?;
        let content = copy.write_in(self.core.clean_temporary_folder(), progress)?;
        let saved = write_whole_file_if_allowed(None, path, content.bytes(), ExpectedFile::Anything, check);
        match saved.map_err(|error| unwritable(error.to_string()))? {
            CheckedSave::InPlace => Ok(()),
            CheckedSave::Unexpected | CheckedSave::Refused(_) => Err(unwritable(check().err().unwrap_or_else(|| "it was not allowed any more".to_owned()))),
        }
    }

    /// Keeps snapshots as `limits` say from now on (MEMPROF-101). Nothing is deleted before [`Self::clean_storage`] or the next snapshot.
    pub fn set_storage(&self, limits: SnapshotStorageLimits) {
        self.core.storage.set_limits(limits);
    }

    /// Follows the objects of every snapshot that is taken from now on through the later collections, or no longer (MEMPROF-044). It is off at first. That
    /// costs the program time at each collection.
    pub fn set_follows_objects(&self, follows_objects: bool) {
        self.core.follows_objects.store(follows_objects, Ordering::Relaxed);
    }

    /// Records the allocations of every session that begins from now on, or no longer (MEMPROF-097). It is off at first. That costs the program time at some
    /// of its allocations.
    pub fn set_records_allocations(&self, records_allocations: bool) {
        self.core.records_allocations.store(records_allocations, Ordering::Relaxed);
    }

    /// Deletes the kept snapshots that the limits do not allow. This belongs on a background thread.
    pub fn clean_storage(&self) {
        self.core.storage.clean();
    }

    /// Returns the kept snapshots, the one that was taken last at the beginning (MEMPROF-101). This belongs on a background thread.
    pub fn stored_snapshots(&self) -> Vec<StoredSnapshot> {
        self.core.storage.list()
    }

    /// Opens the snapshot in the file at `path` (MEMPROF-102). This reads all of it once to check it, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when there is no snapshot in it, it is damaged or too large, or `progress` is canceled (MEMPROF-124).
    pub fn open_snapshot(&self, path: &Path, progress: &AnalysisProgress) -> Result<OpenedSnapshot, MemorySnapshotError> {
        let file = self.core.storage.open(path)?;
        let budget = &self.core.budget;
        let (heap, mut description) = read_snapshot(&file, |objects, references| budget.reserve(objects, references).map(Arc::new), progress)?;
        if let Some(name) = SnapshotFile::later_name(path).filter(|_| file.is_kept()) {
            description.name = name;
        }
        Ok(OpenedSnapshot { heap, description, file })
    }

    /// Begins a session with the snapshot `opened` and without a program that could be asked (MEMPROF-102).
    pub fn begin_session_with(&self, opened: OpenedSnapshot) -> MemorySession {
        let mut session = MemorySession::new(Arc::clone(&self.core), opened.description.profiled_program(), SessionClock::start());
        session.leave_program();
        session.add_opened(opened);
        session
    }

    /// Begins a session without a program that could be asked, and starts to read the dump of a process at `path` as its first snapshot (MEMPROF-104). The dump
    /// stays as it is. What is wrong with it is told as the failure of that snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySessionError::Busy`] while another snapshot is being worked on, or [`MemorySessionError::NoThread`].
    pub fn begin_session_with_dump(&self, path: PathBuf) -> Result<MemorySession, MemorySessionError> {
        let name = path.file_name().map_or_default(|name| shown_program_name(&name.to_string_lossy()));
        let program = ProfiledProgram { process_id: 0, name, start: None };
        let mut session = MemorySession::new(Arc::clone(&self.core), program, SessionClock::start());
        session.leave_program();
        session.read_dump(path)?;
        Ok(session)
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
    /// Returns whether the objects of a snapshot that is taken now are followed.
    pub(crate) fn follows_objects(&self) -> bool {
        self.follows_objects.load(Ordering::Relaxed)
    }

    /// Returns the folder for temporary files, after what a crash has left there is gone. This waits for that.
    pub(crate) fn clean_temporary_folder(&self) -> &Path {
        let cleaning = self.cleaning.lock().take();
        if cleaning.is_some_and(|cleaning| cleaning.join().is_err()) {
            tracing::warn!("leftovers of heap snapshots may be left");
        }
        &self.temporary_folder
    }
}
