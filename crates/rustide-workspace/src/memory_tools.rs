//! The [`MemoryTools`] and [`ProcessMemory`] types.

use std::{
    fmt, io,
    path::{Path, PathBuf},
    time::Duration,
};

use rustide_heap_snapshot::{MAXIMUM_OBJECT_COUNT, MAXIMUM_REFERENCE_COUNT};
use rustide_platform::{ProcessMeter, RuntimeProgram, end_process, free_memory, free_space, runtime_programs};
use rustide_process_diagnostics::{
    AllocationEvent, AllocationWatch, HeapSnapshotCapture, HeapSnapshotError, HeapSnapshotEvents, ProcessDiagnostics, ProcessDiagnosticsError,
    ProcessDiagnosticsEvents, SessionClock, SurvivalEvent, SurvivalWatch, collect_garbage, entry_assembly_file, write_heap_dump,
};

use crate::{HostConnection, HostLaunchOptions, ProfiledProgram, WorkspaceError};

/// Starts to take a heap snapshot of the process with a number, by a clock, into a new file.
type StartCapture = Box<dyn Fn(u32, &SessionClock, PathBuf) -> (HeapSnapshotCapture, HeapSnapshotEvents) + Send + Sync>;

/// Has the runtime of the process with a number write a dump to a path, by a clock, until it is written or somebody has canceled, and returns how long that has
/// taken.
type WriteDump = Box<dyn Fn(u32, &SessionClock, &Path, &dyn Fn() -> bool) -> Result<Option<Duration>, HeapSnapshotError> + Send + Sync>;

/// How long the reader of a dump may say nothing. It tells its progress four times in a second.
const DUMP_SILENCE_LIMIT: Duration = Duration::from_secs(60);

/// Where a watch tells what survives the collections of a program. It is called on another thread.
pub(crate) type TellSurvival = Box<dyn Fn(SurvivalEvent) + Send + Sync>;
/// Where a watch tells what a program allocates. It is called on other threads, and returns whether samples have calls whose methods are not known.
pub(crate) type TellAllocations = Box<dyn Fn(AllocationEvent) -> bool + Send + Sync>;
/// What listens to a program until it is dropped.
pub(crate) type RunningWatch = Box<dyn fmt::Debug + Send>;
/// Starts to listen to what survives the collections of the process with a number, by a clock.
type StartSurvivalWatch = Box<dyn Fn(u32, &SessionClock, TellSurvival) -> RunningWatch + Send + Sync>;

/// Starts to listen to what the process with a number allocates, by a clock.
type StartAllocationWatch = Box<dyn Fn(u32, &SessionClock, TellAllocations) -> RunningWatch + Send + Sync>;

/// How long the runtime has to tell the collection of a snapshot after that was taken (MEMPROF-124).
const SURVIVAL_LIMIT: Duration = Duration::from_secs(30);

/// Starts to measure the memory of the process with a number, by a clock.
type StartMeasuring = Box<dyn Fn(u32, &SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) + Send + Sync>;

/// Ends the process with a number unless the question whether it is another program now is answered with yes.
type EndProgram = Box<dyn Fn(u32, &dyn Fn() -> bool) -> io::Result<()> + Send + Sync>;

/// Returns how many bytes are free on the drive of a folder.
pub(crate) type FreeSpace = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

/// What the Memory Profiler asks the operating system and the runtimes of other programs, and how much it may keep. All of these calls but
/// [`Self::start_measuring`], [`Self::start_survival_watch`] and [`Self::start_allocation_watch`] block.
pub(crate) struct MemoryTools {
    /// Starts to take a heap snapshot.
    pub(crate) start_capture: StartCapture,
    /// Starts to measure the memory of a program while it runs, which returns at once (MEMPROF-023).
    pub(crate) start_measuring: StartMeasuring,
    /// Lets the program with a number collect its garbage (MEMPROF-024).
    pub(crate) collect_garbage: Box<dyn Fn(u32) -> Result<(), ProcessDiagnosticsError> + Send + Sync>,
    /// Ends a program (MEMPROF-020).
    pub(crate) end_program: EndProgram,
    /// Starts to listen to what survives collections (MEMPROF-044).
    pub(crate) start_survival_watch: StartSurvivalWatch,
    /// Starts to listen to what is allocated (MEMPROF-097).
    pub(crate) start_allocation_watch: StartAllocationWatch,
    /// How long the runtime has to tell the collection of a snapshot after that was taken.
    pub(crate) survival_limit: Duration,
    /// Has a program write a dump with its heap (MEMPROF-106).
    pub(crate) write_dump: WriteDump,
    /// Starts a process that reads one dump (MEMPROF-113).
    pub(crate) spawn_dump_reader: Box<dyn Fn() -> Result<HostConnection, WorkspaceError> + Send + Sync>,
    /// How long that process may say nothing.
    pub(crate) dump_silence_limit: Duration,
    /// Lists the running .NET programs of the user.
    pub(crate) running_programs: Box<dyn Fn() -> io::Result<Vec<RuntimeProgram>> + Send + Sync>,
    /// Returns the file with which the program with a number began.
    pub(crate) entry_assembly: Box<dyn Fn(u32) -> Option<String> + Send + Sync>,
    /// Returns how much memory the process with a number has.
    pub(crate) process_memory: Box<dyn Fn(u32) -> ProcessMemory + Send + Sync>,
    /// Returns how many bytes of memory are free.
    pub(crate) free_memory: Box<dyn Fn() -> io::Result<u64> + Send + Sync>,
    /// Returns how much is free on the drive on which snapshots are kept (MEMPROF-153).
    pub(crate) free_space: Box<FreeSpace>,
    /// How many objects all kept snapshots have at most (MEMPROF-124).
    pub(crate) maximum_objects: u64,
    /// How many references all kept snapshots have at most.
    pub(crate) maximum_references: u64,
}

/// How much memory a process has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProcessMemory {
    /// It has this many private bytes.
    Known(u64),
    /// The operating system does not tell.
    Unknown,
    /// There is no such process any more.
    Ended,
}

impl MemoryTools {
    /// Returns how much memory the process of `program` has, which has ended when another one has its number.
    pub(crate) fn memory_of(&self, program: &ProfiledProgram) -> ProcessMemory {
        if self.is_replaced(program) { ProcessMemory::Ended } else { (self.process_memory)(program.process_id) }
    }

    /// Returns whether another process has the number of `program` now, as far as the operating system tells (MEMPROF-039). One whose start nobody knows is
    /// held by the debugger, so that its number goes to no other.
    pub(crate) fn is_replaced(&self, program: &ProfiledProgram) -> bool {
        program.start.is_some_and(|start| match (self.running_programs)() {
            Ok(programs) => programs.iter().any(|running| running.process_id == program.process_id && running.start != start),
            Err(error) => {
                tracing::warn!(%error, "it is not known whether a program still has its process");
                false
            }
        })
    }
}

impl Default for MemoryTools {
    fn default() -> Self {
        Self {
            start_capture: Box::new(HeapSnapshotCapture::start),
            start_measuring: Box::new(ProcessDiagnostics::start_for_memory),
            collect_garbage: Box::new(collect_garbage),
            end_program: Box::new(end_process),
            start_survival_watch: Box::new(|process_id, clock, tell| Box::new(SurvivalWatch::start(process_id, clock, tell))),
            start_allocation_watch: Box::new(|process_id, clock, tell| Box::new(AllocationWatch::start(process_id, clock, tell))),
            survival_limit: SURVIVAL_LIMIT,
            write_dump: Box::new(write_heap_dump),
            spawn_dump_reader: Box::new(|| HostLaunchOptions::from_environment().for_dumps().spawn()),
            dump_silence_limit: DUMP_SILENCE_LIMIT,
            running_programs: Box::new(runtime_programs),
            entry_assembly: Box::new(entry_assembly_file),
            process_memory: Box::new(memory_of_process),
            free_memory: Box::new(free_memory),
            free_space: Box::new(free_space),
            maximum_objects: u64::try_from(MAXIMUM_OBJECT_COUNT).unwrap_or(u64::MAX),
            maximum_references: u64::try_from(MAXIMUM_REFERENCE_COUNT).unwrap_or(u64::MAX),
        }
    }
}

impl fmt::Debug for MemoryTools {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut tools = formatter.debug_struct("MemoryTools");
        tools.field("maximum_objects", &self.maximum_objects).field("maximum_references", &self.maximum_references).finish_non_exhaustive()
    }
}

/// Returns how much memory the process with the number `process_id` has, as the operating system tells it.
fn memory_of_process(process_id: u32) -> ProcessMemory {
    match ProcessMeter::open(process_id).and_then(|meter| meter.read()) {
        Ok(Some(usage)) => ProcessMemory::Known(usage.private_bytes),
        Ok(None) => ProcessMemory::Ended,
        Err(error) if error.kind() == io::ErrorKind::NotFound => ProcessMemory::Ended,
        Err(error) => {
            tracing::debug!(%error, "the operating system does not tell how much memory a program has");
            ProcessMemory::Unknown
        }
    }
}
