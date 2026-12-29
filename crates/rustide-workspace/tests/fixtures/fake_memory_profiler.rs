//! The [`FakeMemoryProfiler`] type.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt, fs, io,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};

use parking_lot::{Condvar, Mutex};
use rustide_platform::RuntimeProgram;
use rustide_process_diagnostics::{
    AllocationEvent, HeapSnapshotError, ProcessDiagnosticsError, SurvivalEvent,
    fixtures::{FakeHeapRuntime, FakeMeasuredProcess},
};
use tempfile::TempDir;

use crate::{
    MemoryComparisonState, MemoryProfiler, MemorySession, MemorySnapshotState, ProfiledProgram, WorkspaceError,
    fixtures::FakeDump,
    memory_tools::{MemoryTools, ProcessMemory, TellAllocations, TellSurvival},
};

/// How many bytes each process has, unless a test says otherwise.
const PROCESS_BYTES: u64 = 50_000_000;

/// A computer with .NET programs whose runtimes tell what a test wants, for a [`MemoryProfiler`] that works with the same threads and files as the real one.
///
/// The profiler asks how much memory is free before it reads the objects, before it links them and before it works out what holds them, in this order. A test
/// can hold the answer back, to look at the session in the middle of the work.
#[derive(Debug)]
pub struct FakeMemoryProfiler {
    /// The folder for temporary files.
    folder: TempDir,
    /// The computer.
    computer: Arc<FakeComputer>,
}

/// What the threads of the profiler ask.
#[derive(Debug, Default)]
struct FakeComputer {
    /// What there is.
    content: Mutex<ComputerContent>,
    /// Wakes whoever waits for a change of it.
    changed: Condvar,
}

/// Where a watch of the survivors tells them.
struct SurvivalListener(TellSurvival);

impl fmt::Debug for SurvivalListener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SurvivalListener")
    }
}

/// Where a watch of the allocations tells them.
struct AllocationListener(TellAllocations);

impl fmt::Debug for AllocationListener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AllocationListener")
    }
}

/// A watch of the allocations. Nobody listens any more when it is dropped.
#[derive(Debug)]
struct FakeAllocationWatch(Arc<FakeComputer>);

impl Drop for FakeAllocationWatch {
    fn drop(&mut self) {
        self.0.content.lock().allocation_listener = None;
    }
}

/// What a [`FakeComputer`] has.
#[derive(Debug, Default)]
struct ComputerContent {
    /// The running programs.
    programs: Vec<RuntimeProgram>,
    /// The runtime of each.
    runtimes: BTreeMap<u32, FakeHeapRuntime>,
    /// The files with which programs began.
    entry_assemblies: BTreeMap<u32, String>,
    /// What measures the memory of each while it runs. One without has nothing to tell.
    measured: BTreeMap<u32, FakeMeasuredProcess>,
    /// The programs that were asked to collect their garbage, in this order.
    collected: Vec<u32>,
    /// The programs that were ended from the profiler, in this order.
    stopped: Vec<u32>,
    /// Whether the programs neither collect nor end when they are asked to.
    is_refusing: bool,
    /// The programs that have ended.
    ended: BTreeSet<u32>,
    /// The program whose number goes to another process as soon as the programs were listed once more, if there is one.
    replaced_after_listing: Option<u32>,
    /// How much memory is free each time that this is asked for. The last one stays; without any it is without end.
    free_memory: VecDeque<u64>,
    /// How much is free on the drive each time that this is asked for. The last one stays; without any it is without end.
    free_space: VecDeque<u64>,
    /// How many more questions about the memory are answered before one is held back, if one is.
    questions_until_hold: Option<usize>,
    /// Whether a question is held back now.
    is_holding: bool,
    /// Why the programs cannot be listed, if they cannot.
    listing_failure: Option<io::ErrorKind>,
    /// What each next snapshot lets the runtime tell of the collections before and for it.
    survival: VecDeque<Vec<SurvivalEvent>>,
    /// Where the present watch of the survivors tells them, if there is one.
    survival_listener: Option<SurvivalListener>,
    /// How often somebody has begun to listen to the survivors.
    survival_watch_count: usize,
    /// Where the present watch of the allocations tells them, if there is one.
    allocation_listener: Option<AllocationListener>,
    /// How long the runtime has to tell the collection of a snapshot, unless it has as long as a real one.
    survival_limit: Option<Duration>,
    /// How many objects and references all snapshots have at most.
    maximum: Option<(u64, u64)>,
    /// What a host reads from each dump. Without it no runtime writes one.
    dump: Option<FakeDump>,
    /// Whether a runtime has written a dump.
    has_written_dump: bool,
}

impl FakeMemoryProfiler {
    /// Creates a computer without programs.
    ///
    /// # Panics
    ///
    /// Panics when no temporary folder can be created.
    #[expect(clippy::expect_used, reason = "A test cannot go on without its folder.")]
    pub fn new() -> Self {
        Self { folder: TempDir::new().expect("a temporary folder can be created"), computer: Arc::default() }
    }

    /// Adds the running program `name` with the number `process_id`, whose runtime is `runtime`, or gives it another runtime.
    pub fn add_program(&self, process_id: u32, name: &str, runtime: FakeHeapRuntime) -> ProfiledProgram {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(process_id));
        let mut content = self.computer.content.lock();
        content.programs.retain(|program| program.process_id != process_id);
        content.programs.push(RuntimeProgram { process_id, name: name.to_owned(), start });
        content.runtimes.insert(process_id, runtime);
        ProfiledProgram { process_id, name: name.to_owned(), start: Some(start) }
    }

    /// Lets the runtime of the program `process_id` say that it began with the file at `path`.
    pub fn set_entry_assembly(&self, process_id: u32, path: &str) {
        self.computer.content.lock().entry_assemblies.insert(process_id, path.to_owned());
    }

    /// Lets the memory of the program `process_id` be measured by `process`, for sessions that begin after this. Without it nothing is measured.
    pub fn set_measured(&self, process_id: u32, process: FakeMeasuredProcess) {
        self.computer.content.lock().measured.insert(process_id, process);
    }

    /// Lets every program refuse to collect its garbage and to end.
    pub fn refuse_requests(&self) {
        self.computer.content.lock().is_refusing = true;
    }

    /// Returns the programs that were asked to collect their garbage, in this order.
    pub fn collected(&self) -> Vec<u32> {
        self.computer.content.lock().collected.clone()
    }

    /// Returns the programs that a profiler has ended, in this order.
    pub fn stopped(&self) -> Vec<u32> {
        self.computer.content.lock().stopped.clone()
    }

    /// Ends the program `process_id`.
    pub fn end_program(&self, process_id: u32) {
        self.computer.content.lock().ended.insert(process_id);
    }

    /// Lets the program `process_id` end right after somebody has listed the programs the next time, and another one get its number.
    pub fn replace_program_after_listing(&self, process_id: u32) {
        self.computer.content.lock().replaced_after_listing = Some(process_id);
    }

    /// Makes it impossible to list the programs, for the reason `kind`.
    pub fn fail_listing(&self, kind: io::ErrorKind) {
        self.computer.content.lock().listing_failure = Some(kind);
    }

    /// Lets as many bytes of memory be free as `answers` say, one each time that it is asked for. The last one stays.
    pub fn set_free_memory(&self, answers: impl IntoIterator<Item = u64>) {
        self.computer.content.lock().free_memory = answers.into_iter().collect();
    }

    /// Lets as many bytes be free on the drive for kept snapshots as `answers` say, one each time that it is asked for. The last one stays.
    pub fn set_free_space(&self, answers: impl IntoIterator<Item = u64>) {
        self.computer.content.lock().free_space = answers.into_iter().collect();
    }

    /// Lets all snapshots together have at most `objects` objects and `references` references, in a profiler that is started after this.
    pub fn set_maximum(&self, objects: u64, references: u64) {
        self.computer.content.lock().maximum = Some((objects, references));
    }

    /// Lets every runtime write a dump when it is asked for one, from which a host reads `dump`.
    pub fn set_dump(&self, dump: FakeDump) {
        self.computer.content.lock().dump = Some(dump);
    }

    /// Returns whether a runtime has written a dump.
    pub fn has_written_dump(&self) -> bool {
        self.computer.content.lock().has_written_dump
    }

    /// Holds back the answer to the question about the memory that is the `number`th from now on, counted from one.
    pub fn hold_memory_question(&self, number: usize) {
        self.computer.content.lock().questions_until_hold = Some(number.saturating_sub(1));
    }

    /// Waits until the question is asked whose answer is held back.
    pub fn wait_until_held(&self) {
        let mut content = self.computer.content.lock();
        while !content.is_holding {
            self.computer.changed.wait(&mut content);
        }
    }

    /// Gives the answer that is held back, or that would be: a question that comes only after this is answered at once.
    pub fn answer_memory_question(&self) {
        let mut content = self.computer.content.lock();
        (content.questions_until_hold, content.is_holding) = (None, false);
        drop(content);
        self.computer.changed.notify_all();
    }

    /// Lets the runtime tell `events` about its collections while the next snapshot for which none were given yet is taken, if somebody listens then.
    pub fn tell_survival_at_next_snapshot(&self, events: Vec<SurvivalEvent>) {
        self.computer.content.lock().survival.push_back(events);
    }

    /// Returns how often somebody has begun to listen to what survives collections.
    pub fn survival_watch_count(&self) -> usize {
        self.computer.content.lock().survival_watch_count
    }

    /// Lets the runtime tell `events` about its allocations now, and returns for each whether somebody wants to know the methods of calls after it. Returns
    /// nothing when nobody listens.
    pub fn tell_allocations(&self, events: Vec<AllocationEvent>) -> Vec<bool> {
        let content = self.computer.content.lock();
        content.allocation_listener.as_ref().map_or_default(|listener| events.into_iter().map(|event| (listener.0)(event)).collect())
    }

    /// Returns whether somebody listens to what is allocated.
    pub fn is_watching_allocations(&self) -> bool {
        self.computer.content.lock().allocation_listener.is_some()
    }

    /// Gives the runtime only `limit` to tell the collection of a snapshot, in a profiler that is started after this.
    pub fn set_survival_limit(&self, limit: Duration) {
        self.computer.content.lock().survival_limit = Some(limit);
    }

    /// Returns the folder for temporary files.
    pub fn temporary_folder(&self) -> &Path {
        self.folder.path()
    }

    /// Starts a profiler on this computer.
    pub fn start(&self) -> MemoryProfiler {
        let of = || Arc::clone(&self.computer);
        let (runtimes, programs, files, processes, memory) = (of(), of(), of(), of(), of());
        let (dumps, hosts, allocating) = (of(), of(), of());
        let (measured, collecting, ending, listeners, drive) = (of(), of(), of(), of(), of());
        let standard = MemoryTools::default();
        let mut tools = MemoryTools {
            start_capture: Box::new(move |process_id, clock, path| {
                runtimes.tell_survival();
                runtimes.runtime_of(process_id).start(clock, path)
            }),
            start_survival_watch: Box::new(move |_, _, tell| {
                let mut content = listeners.content.lock();
                content.survival_watch_count += 1;
                let listener = content.survival_listener.insert(SurvivalListener(tell));
                (listener.0)(SurvivalEvent::Listening);
                Box::new(())
            }),
            start_allocation_watch: Box::new(move |_, _, tell| {
                let mut content = allocating.content.lock();
                let listener = content.allocation_listener.insert(AllocationListener(tell));
                (listener.0)(AllocationEvent::Listening);
                Box::new(FakeAllocationWatch(Arc::clone(&allocating)))
            }),
            start_measuring: Box::new(move |process_id, clock| measured.measured(process_id).start_for_memory(clock)),
            collect_garbage: Box::new(move |process_id| collecting.collect_garbage(process_id)),
            end_program: Box::new(move |process_id, is_replaced| ending.stop_program(process_id, is_replaced)),
            write_dump: Box::new(move |_, _, path, is_canceled| dumps.write_dump(path, is_canceled)),
            spawn_dump_reader: Box::new(move || {
                let dump = hosts.content.lock().dump.clone();
                dump.ok_or_else(|| WorkspaceError::HostStartFailed { reason: "there is no host for dumps".to_owned() })?.start_host()
            }),
            dump_silence_limit: standard.dump_silence_limit,
            running_programs: Box::new(move || programs.running_programs()),
            entry_assembly: Box::new(move |process_id| files.content.lock().entry_assemblies.get(&process_id).cloned()),
            process_memory: Box::new(move |process_id| {
                if processes.content.lock().ended.contains(&process_id) { ProcessMemory::Ended } else { ProcessMemory::Known(PROCESS_BYTES) }
            }),
            free_memory: Box::new(move || Ok(memory.next_free_memory())),
            free_space: Box::new(move |_| Ok(drive.next_free_space())),
            survival_limit: standard.survival_limit,
            maximum_objects: standard.maximum_objects,
            maximum_references: standard.maximum_references,
        };
        if let Some((objects, references)) = self.computer.content.lock().maximum {
            (tools.maximum_objects, tools.maximum_references) = (objects, references);
        }
        if let Some(limit) = self.computer.content.lock().survival_limit {
            tools.survival_limit = limit;
        }
        MemoryProfiler::start_with(tools, self.folder.path().to_owned())
    }

    /// Gives `session` its news until nothing goes on in it any more. It has to be the only session of `profiler` that does anything.
    pub fn settle(profiler: &MemoryProfiler, session: &mut MemorySession) {
        Self::take_news_until(session, |session| {
            let is_working = session.snapshots().iter().any(|snapshot| snapshot.state == MemorySnapshotState::Working);
            let is_comparing = session.comparison().is_some_and(|comparison| comparison.state == MemoryComparisonState::Working);
            !(profiler.is_busy() || is_working || is_comparing)
        });
    }

    /// Gives `session` its news until it is as `is_reached` wants it.
    pub fn take_news_until(session: &mut MemorySession, is_reached: impl Fn(&MemorySession) -> bool) {
        let news = session.news();
        while !is_reached(session) {
            let Ok(next) = news.recv_blocking() else { return };
            session.take_news(next);
        }
    }
}

impl Default for FakeMemoryProfiler {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeComputer {
    /// Returns the runtime of the program `process_id`, or one that refuses everything.
    fn runtime_of(&self, process_id: u32) -> FakeHeapRuntime {
        self.content.lock().runtimes.get(&process_id).cloned().unwrap_or_else(|| FakeHeapRuntime::refusing(1))
    }

    /// Returns what measures the memory of the program `process_id`: without any a process that has nothing to tell.
    fn measured(&self, process_id: u32) -> FakeMeasuredProcess {
        self.content.lock().measured.get(&process_id).cloned().unwrap_or_else(|| {
            let ended = FakeMeasuredProcess::default();
            ended.end();
            ended
        })
    }

    /// Takes note that the program `process_id` was asked to collect its garbage.
    fn collect_garbage(&self, process_id: u32) -> Result<(), ProcessDiagnosticsError> {
        let mut content = self.content.lock();
        content.collected.push(process_id);
        if content.is_refusing { Err(ProcessDiagnosticsError::NoAnswer { limit: Duration::from_secs(30) }) } else { Ok(()) }
    }

    /// Ends the program `process_id` unless `is_replaced` holds. No real process is touched.
    fn stop_program(&self, process_id: u32, is_replaced: &dyn Fn() -> bool) -> io::Result<()> {
        if is_replaced() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut content = self.content.lock();
        if content.is_refusing {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        content.stopped.push(process_id);
        content.ended.insert(process_id);
        Ok(())
    }

    /// Tells whoever listens what was meant for the next snapshot.
    fn tell_survival(&self) {
        let mut content = self.content.lock();
        for event in content.survival.pop_front().unwrap_or_default() {
            if let Some(listener) = &content.survival_listener {
                (listener.0)(event);
            }
        }
    }

    /// Returns how much is free on the drive now.
    fn next_free_space(&self) -> u64 {
        let answers = &mut self.content.lock().free_space;
        let next = if answers.len() > 1 { answers.pop_front() } else { answers.front().copied() };
        next.unwrap_or(u64::MAX)
    }

    /// Writes a dump to `path`, if the runtimes do that, and returns how long that has taken.
    fn write_dump(&self, path: &Path, is_canceled: &dyn Fn() -> bool) -> Result<Option<Duration>, HeapSnapshotError> {
        let mut content = self.content.lock();
        if content.dump.is_none() {
            return Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code: 1 } });
        }
        fs::write(path, FakeDump::DUMP_BYTES)?;
        content.has_written_dump = true;
        Ok((!is_canceled()).then_some(Duration::from_millis(5)))
    }

    /// Returns the running programs.
    fn running_programs(&self) -> io::Result<Vec<RuntimeProgram>> {
        let mut content = self.content.lock();
        if let Some(kind) = content.listing_failure {
            return Err(kind.into());
        }
        let running = content.programs.iter().filter(|program| !content.ended.contains(&program.process_id)).cloned().collect();
        let replaced = content.replaced_after_listing.take();
        for program in content.programs.iter_mut().filter(|program| Some(program.process_id) == replaced) {
            program.start += Duration::from_secs(1);
        }
        Ok(running)
    }

    /// Returns how much memory is free, after it was allowed to.
    fn next_free_memory(&self) -> u64 {
        let mut content = self.content.lock();
        match content.questions_until_hold {
            Some(0) => {
                (content.questions_until_hold, content.is_holding) = (None, true);
                self.changed.notify_all();
            }
            Some(count) => content.questions_until_hold = Some(count.saturating_sub(1)),
            None => {}
        }
        while content.is_holding {
            self.changed.wait(&mut content);
        }
        let next = if content.free_memory.len() > 1 { content.free_memory.pop_front() } else { content.free_memory.front().copied() };
        next.unwrap_or(u64::MAX)
    }
}
