//! The [`FakeHeapRuntime`] and [`FakeHeapRequest`] types.
//!
//! The tests of heap snapshots were written before the code (AGENTS.md rule 48), and gave it its shape:
//!
//! - `HeapSnapshotCapture::start(process_id, &clock, path) -> (HeapSnapshotCapture, HeapSnapshotEvents)` returns at once. Dropping the capture cancels it: the
//!   runtime is told to stop, no event follows and no file stays. `start_with(&clock, HeapSnapshotLimits, path, free_space, find)` is the same for a process
//!   that `find` returns, and whose drive has as much room as `free_space`, called with the folder of `path`, says.
//! - `HeapSnapshotEvents::next().await` gives `Progressed(HeapSnapshotProgress { stage, object_count })`, of which a newer one takes the place of one that was
//!   not read, and at the end one `Finished(ToldHeap)` or `Failed(HeapSnapshotError)`.
//! - `ToldHeap` owns the file at `path` with the raw blocks and deletes it when it is dropped. `open()` gives `HeapBlocks`, whose `next_block()` gives each
//!   `HeapBlock`: `Types`, `Objects`, `References`, `Roots`, `StaticFields`, `WeakPairs` or `Generation`.
//! - `HeapSnapshotError` is `Runtime { error }` with a `ProcessDiagnosticsError`, `NotBegun { limit }`, `Silent { limit }`, `Incomplete { gap }` with a
//!   `HeapSnapshotGap`, `LimitExceeded { limit }` with a `HeapSnapshotLimit`, or `FileFailed { reason }`.
//!
//! What the signatures do not say:
//!
//! - The file is made first, never over another one. Then a short stream is opened and stopped, so that the runtime names all types again; it asks for no
//!   collection. Then the snapshot is asked for, in the form that lets the program wait when the buffer is full, and in the older form when the runtime does
//!   not know that one. No event of the provider is filtered out. A runtime that is not ready is asked again.
//! - The collection of the snapshot is the first full one that is not in the background, was asked for and tells objects. Those before it count for nothing.
//! - After its end, after every failure and after a cancellation the runtime is asked to stop.
//! - Local variables that hold nothing are left out. Generations count as told after the first objects; those before are from before the collection.
//! - The room on the drive is asked for before anything else, and again whenever `free_space_interval` more bytes were written. With less than
//!   `minimum_free_space` bytes it is `FileFailed` with a reason that speaks of free space (MEMPROF-107).
//! - A stretch of the heap in a part with a number that nobody knows is `HeapPart::Unknown` with that number, and no failure.
//! - A name with more characters than `ToldType::MAXIMUM_NAME_LENGTH`, of a type or a static field, is cut to that many, of which the last is `…`.
//! - A type without a name is no failure (MEMPROF-053). A failure leaves no file, which is gone when the failure is told, but a file that was there before
//!   stays.

use std::{
    collections::{BTreeSet, VecDeque},
    io,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use rustide_platform::ProcessUsage;

use crate::{
    AllocationEvent, AllocationWatch, HeapSnapshotCapture, HeapSnapshotEvents, HeapSnapshotLimit, SessionClock, SurvivalEvent, SurvivalWatch,
    allocation_limits::AllocationLimits,
    fixtures::{FakeAllocationTrace, FakeHeapStep, FakeHeapTrace, FakeTrace, FakeTraceEvent},
    heap_snapshot_limits::HeapSnapshotLimits,
    measured_process::{MeasuredProcess, RuntimeConnection},
    survival_limits::SurvivalLimits,
};

/// What every message begins with.
const MAGIC: &[u8] = b"DOTNET_IPC_V1\0";
/// How long a thread waits where that of a real process waits longer, so that tests are quick.
const SHORT_WAIT: Duration = Duration::from_millis(5);
/// How long is waited for what always comes in the end. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(60);
/// The keyword that makes a runtime collect at once.
const COLLECT_NOW: u64 = 0x80_0000;
/// The keyword that makes a runtime tell what survives a collection and is moved by it.
const SURVIVORS: u64 = 0x40_0000;
/// The keyword that makes a runtime tell of allocations that it chooses at random.
const ALLOCATIONS: u64 = 0x800_0000_0000;
/// The keywords that make a runtime name its modules and methods.
const METHODS: u64 = 0x38;
/// The code for a command that the runtime does not know.
const UNKNOWN_COMMAND: u32 = 0x8013_1385;
/// The code of a runtime that has not started far enough.
const NOT_READY: u32 = 0x8013_135B;

/// What a [`FakeHeapRuntime`] was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeHeapRequest {
    /// To send events.
    Collect {
        /// The number that it gave the stream, or `None` when it refused.
        session: Option<u64>,
        /// The number of the command: 3 for the form that .NET 5 knows, 7 for the one of .NET 11.
        command: u8,
        /// How much memory events may take that were not sent yet, in megabytes.
        buffer_megabytes: u32,
        /// Whether the program waits when that is full; otherwise events are lost.
        waits_for_room: bool,
        /// Whether all code is described at the end, which takes long.
        describes_code: bool,
        /// The provider of the events.
        provider: String,
        /// Which of its events.
        keywords: u64,
        /// Up to which level.
        level: u32,
    },
    /// To stop the stream with this number.
    Stop(u64),
    /// Something that makes no sense.
    Nonsense(Vec<u8>),
}

impl FakeHeapRequest {
    /// Returns whether this asks for a heap snapshot.
    pub const fn is_for_snapshot(&self) -> bool {
        matches!(self, Self::Collect { keywords, .. } if *keywords & COLLECT_NOW != 0)
    }

    /// Returns whether this asks only for what survives collections.
    pub const fn is_for_survivors(&self) -> bool {
        matches!(self, Self::Collect { keywords, .. } if *keywords & SURVIVORS != 0 && *keywords & COLLECT_NOW == 0)
    }

    /// Returns whether this asks for allocations.
    pub const fn is_for_allocations(&self) -> bool {
        matches!(self, Self::Collect { keywords, .. } if *keywords & ALLOCATIONS != 0)
    }

    /// Returns whether this asks for the names of methods.
    pub const fn is_for_methods(&self) -> bool {
        matches!(self, Self::Collect { keywords, .. } if *keywords == METHODS)
    }
}

/// What a [`FakeHeapRuntime`] does when it is asked for a heap snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SnapshotAnswer {
    /// It answers and sends the bytes. After that it closes the connection if this says so, and otherwise ends the stream when it is asked to stop.
    Sends(Vec<u8>, bool),
    /// It sends the bytes in the place of an answer and closes the connection.
    SendsWithoutAnswer(Vec<u8>),
    /// It does not do it, for the reason with this code.
    Refuses(u32),
}

/// The .NET runtime of a process, which tells of its heap what a test wants. It reads the requests, answers each as the protocol describes it, and ends a
/// stream when it is asked to stop. Clones are the same runtime.
#[derive(Debug, Clone)]
pub struct FakeHeapRuntime {
    /// What the clones and the connections share.
    state: Arc<Mutex<RuntimeState>>,
    /// What it does when it is asked for a snapshot.
    answer: SnapshotAnswer,
    /// What it sends when it is asked for the survivors of its collections, if it does.
    survivors: Option<Vec<u8>>,
    /// What it sends when it is asked for its allocations, if it does.
    allocations: Option<Vec<u8>>,
    /// What it sends when it is asked for its methods, and what then when it is asked to stop that.
    methods: (Vec<u8>, Vec<u8>),
    /// Whether anybody listens.
    is_listening: bool,
    /// Whether it ever answers.
    is_answering: bool,
    /// Whether it knows the form of the request that .NET 11 has brought.
    knows_newest_form: bool,
    /// How the time and the amounts are limited.
    limits: HeapSnapshotLimits,
}

/// What the clones of a [`FakeHeapRuntime`] and its connections share.
#[derive(Debug, Default)]
struct RuntimeState {
    /// What it was asked for so far.
    requests: Vec<FakeHeapRequest>,
    /// How many requests for events it still refuses because it is not ready.
    refusals_left: usize,
    /// The streams that it was asked to stop.
    stopped: BTreeSet<u64>,
    /// Whether the process has ended.
    has_ended: bool,
    /// How many bytes are free on the drive each time that this is asked for. The last one stays; without any the drive never fills up.
    free_space: VecDeque<u64>,
}

impl FakeHeapRuntime {
    /// Creates the runtime of .NET 11 in a program of 64 bits that tells `steps`, and ends the stream when it is asked to stop.
    pub fn telling(steps: &[FakeHeapStep]) -> Self {
        Self::sending(FakeHeapTrace::new(8).with_steps(steps).into_bytes())
    }

    /// Creates a runtime that sends `stream` and ends it when it is asked to stop.
    pub fn sending(stream: Vec<u8>) -> Self {
        Self::with_answer(SnapshotAnswer::Sends(stream, false))
    }

    /// Creates a runtime that sends `stream` and closes the connection, as one does whose program ends.
    pub fn closing_after(stream: Vec<u8>) -> Self {
        Self::with_answer(SnapshotAnswer::Sends(stream, true))
    }

    /// Creates a runtime that sends `bytes` in the place of the answer to the request for a snapshot.
    pub fn answering_with(bytes: Vec<u8>) -> Self {
        Self::with_answer(SnapshotAnswer::SendsWithoutAnswer(bytes))
    }

    /// Creates a runtime that refuses every form of the request for a snapshot with `code`.
    pub fn refusing(code: u32) -> Self {
        Self::with_answer(SnapshotAnswer::Refuses(code))
    }

    /// Creates a process in which nobody listens.
    pub fn not_listening() -> Self {
        Self { is_listening: false, ..Self::telling(&[]) }
    }

    /// Creates a runtime that takes every connection and never says anything.
    pub fn silent() -> Self {
        Self { is_answering: false, ..Self::telling(&[]) }
    }

    /// Lets it tell `steps` about its collections when it is asked what survives them, after which it is quiet.
    #[must_use]
    pub fn with_survivors(self, steps: &[FakeHeapStep]) -> Self {
        Self { survivors: Some(FakeHeapTrace::new(8).with_steps(steps).into_bytes()), ..self }
    }

    /// Starts to listen to what survives its collections, with short waits. Returns what ends it and what it tells.
    pub fn watch_survivors(&self, clock: &SessionClock) -> (SurvivalWatch, Receiver<SurvivalEvent>) {
        let (sender, receiver) = mpsc::channel();
        let limits = SurvivalLimits { access: self.limits.access(), begin_limit: self.limits.begin_limit, quiet_time: SHORT_WAIT, ..SurvivalLimits::default() };
        let runtime = self.clone();
        let tell = move |event| {
            // A test that has seen enough does not listen any more.
            let _is_heard: bool = sender.send(event).is_ok();
        };
        (SurvivalWatch::start_with(clock, limits, tell, move || Some(Arc::new(runtime))), receiver)
    }

    /// Lets it send `trace` when it is asked for its allocations, after which it is quiet.
    #[must_use]
    pub fn with_allocations(self, trace: FakeTrace) -> Self {
        Self { allocations: Some(trace.into_bytes()), ..self }
    }

    /// Lets it tell `present` whenever it is asked for its methods, and `end` when it is asked to stop that.
    #[must_use]
    pub fn with_methods(self, present: &[FakeTraceEvent], end: &[FakeTraceEvent]) -> Self {
        let begun = FakeAllocationTrace::begin().with_events(present);
        let length = begun.clone().into_bytes().len();
        let mut told_first = begun.with_events(end).into_bytes();
        let told_last = told_first.split_off(length);
        Self { methods: (told_first, told_last), ..self }
    }

    /// Starts to listen to its allocations, with short waits. Each event is answered with `has_unknown_methods`. Returns what ends it and what it tells.
    pub fn watch_allocations(&self, clock: &SessionClock, has_unknown_methods: bool) -> (AllocationWatch, Receiver<AllocationEvent>) {
        let (sender, receiver) = mpsc::channel();
        let limits = AllocationLimits {
            access: self.limits.access(),
            begin_limit: self.limits.begin_limit,
            first_pause: SHORT_WAIT,
            longest_pause: SHORT_WAIT,
            ..AllocationLimits::default()
        };
        let runtime = self.clone();
        let tell = move |event| {
            // A test that has seen enough does not listen any more.
            let _is_heard: bool = sender.send(event).is_ok();
            has_unknown_methods
        };
        (AllocationWatch::start_with(clock, limits, tell, move || Some(Arc::new(runtime))), receiver)
    }

    /// Makes it a runtime from before .NET 11.
    #[must_use]
    pub fn of_older_version(self) -> Self {
        Self { knows_newest_form: false, ..self }
    }

    /// Lets it refuse the first `count` requests for events because it is not ready.
    #[must_use]
    pub fn not_ready_for(self, count: usize) -> Self {
        self.state.lock().refusals_left = count;
        self
    }

    /// Gives it `limit` of session time to begin.
    #[must_use]
    pub const fn with_begin_limit(mut self, limit: Duration) -> Self {
        self.limits.begin_limit = limit;
        self
    }

    /// Lets it be silent for `limit` of session time after it has begun.
    #[must_use]
    pub const fn with_silence_limit(mut self, limit: Duration) -> Self {
        self.limits.silence_limit = limit;
        self
    }

    /// Lets the heap have no more than `maximum` of what `limit` limits, so that a test needs no thousand million objects. The size of a block stays as it is.
    #[must_use]
    pub const fn with_maximum(mut self, limit: HeapSnapshotLimit, maximum: u64) -> Self {
        match limit {
            HeapSnapshotLimit::Objects => self.limits.maximum_objects = maximum,
            HeapSnapshotLimit::References => self.limits.maximum_references = maximum,
            HeapSnapshotLimit::Types => self.limits.maximum_types = maximum,
            HeapSnapshotLimit::BlockSize => {}
        }
        self
    }

    /// Lets the drive have as many free bytes as `answers` say, one each time that it is asked for. The last one stays.
    #[must_use]
    pub fn with_free_space(self, answers: impl IntoIterator<Item = u64>) -> Self {
        self.state.lock().free_space = answers.into_iter().collect();
        self
    }

    /// Lets the free space be asked for again whenever `interval` more bytes were written.
    #[must_use]
    pub const fn with_free_space_interval(mut self, interval: u64) -> Self {
        self.limits.free_space_interval = interval;
        self
    }

    /// Starts to take a snapshot into a file at `path`, on the same threads and with the same rules as for a real process, but with shorter waits. Unless the
    /// test says otherwise, the runtime has an hour for everything.
    pub fn start(&self, clock: &SessionClock, path: PathBuf) -> (HeapSnapshotCapture, HeapSnapshotEvents) {
        let (runtime, drive) = (self.clone(), self.clone());
        HeapSnapshotCapture::start_with(clock, self.limits, path, move |_| Ok(drive.next_free_space()), move || Some(Arc::new(runtime)))
    }

    /// Ends the process.
    pub fn end(&self) {
        self.state.lock().has_ended = true;
    }

    /// Returns what it was asked for so far.
    pub fn requests(&self) -> Vec<FakeHeapRequest> {
        self.state.lock().requests.clone()
    }

    /// Waits until its requests are as `is_expected` wants them, and returns them. Gives up after a very long time.
    pub fn requests_when(&self, is_expected: impl Fn(&[FakeHeapRequest]) -> bool) -> Vec<FakeHeapRequest> {
        let begin = Instant::now();
        while !is_expected(&self.requests()) && begin.elapsed() < PATIENCE {
            wait(SHORT_WAIT);
        }
        self.requests()
    }

    /// Returns the number of the stream with the snapshot, if there is one, and whether it was asked to stop that.
    pub fn snapshot_session(&self) -> Option<(u64, bool)> {
        let requests = self.requests();
        let session = requests.iter().rev().find_map(|request| match request {
            FakeHeapRequest::Collect { session, .. } if request.is_for_snapshot() => *session,
            FakeHeapRequest::Collect { .. } | FakeHeapRequest::Stop(_) | FakeHeapRequest::Nonsense(_) => None,
        })?;
        Some((session, requests.contains(&FakeHeapRequest::Stop(session))))
    }

    /// Waits until only this runtime itself holds what it shares, so that no thread of a snapshot is left. Returns whether that came within a very long time.
    pub fn is_left_alone(&self) -> bool {
        let begin = Instant::now();
        while Arc::strong_count(&self.state) > 1 && begin.elapsed() < PATIENCE {
            wait(SHORT_WAIT);
        }
        Arc::strong_count(&self.state) == 1
    }

    /// Returns how many bytes are free on the drive now.
    fn next_free_space(&self) -> u64 {
        let free_space = &mut self.state.lock().free_space;
        let next = if free_space.len() > 1 { free_space.pop_front() } else { free_space.front().copied() };
        next.unwrap_or(u64::MAX)
    }

    /// Creates a runtime of .NET 11 that does `answer`.
    fn with_answer(answer: SnapshotAnswer) -> Self {
        let hour = Duration::from_secs(3_600);
        let limits = HeapSnapshotLimits {
            retry_interval: SHORT_WAIT,
            longest_read: SHORT_WAIT,
            begin_limit: hour,
            silence_limit: hour,
            ..HeapSnapshotLimits::default()
        };
        let methods = (FakeAllocationTrace::begin().into_bytes(), Vec::new());
        Self {
            state: Arc::default(),
            answer,
            survivors: None,
            allocations: None,
            methods,
            is_listening: true,
            is_answering: true,
            knows_newest_form: true,
            limits,
        }
    }
}

impl MeasuredProcess for FakeHeapRuntime {
    fn usage(&self) -> io::Result<Option<ProcessUsage>> {
        let usage = ProcessUsage { private_bytes: 1_000, processor_time: Duration::ZERO };
        Ok((!self.state.lock().has_ended).then_some(usage))
    }

    fn connect(&self) -> io::Result<Box<dyn RuntimeConnection>> {
        if !self.is_listening || self.state.lock().has_ended {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Box::new(FakeHeapConnection {
            runtime: self.clone(),
            rest: VecDeque::new(),
            session: None,
            end: Vec::new(),
            closes: false,
            has_ended_stream: false,
        }))
    }
}

/// A connection to a [`FakeHeapRuntime`].
#[derive(Debug)]
struct FakeHeapConnection {
    /// The runtime.
    runtime: FakeHeapRuntime,
    /// What it still sends.
    rest: VecDeque<u8>,
    /// The stream that it sends, if that ends when the runtime is asked to stop it.
    session: Option<u64>,
    /// What it sends when the runtime is asked to stop that.
    end: Vec<u8>,
    /// Whether it closes the connection when everything was sent.
    closes: bool,
    /// Whether it has sent the end of the stream.
    has_ended_stream: bool,
}

impl FakeHeapConnection {
    /// Answers `request`.
    fn answer(&mut self, request: &[u8]) {
        let mut parsed = parse(request);
        let mut state = self.runtime.state.lock();
        let number = 100 + u64::try_from(state.requests.len()).unwrap_or(u64::MAX);
        let is_for_snapshot = parsed.is_for_snapshot();
        let told = if parsed.is_for_survivors() {
            self.runtime.survivors.as_ref()
        } else if parsed.is_for_allocations() {
            self.runtime.allocations.as_ref()
        } else if parsed.is_for_methods() {
            self.end.clone_from(&self.runtime.methods.1);
            Some(&self.runtime.methods.0)
        } else {
            None
        };
        let (bytes, given_session) = match &mut parsed {
            FakeHeapRequest::Nonsense(_) => (refusal(0x8013_1384), None),
            FakeHeapRequest::Stop(stopped) => {
                state.stopped.insert(*stopped);
                (success(*stopped), None)
            }
            FakeHeapRequest::Collect { .. } if state.refusals_left > 0 => {
                state.refusals_left -= 1;
                (refusal(NOT_READY), None)
            }
            FakeHeapRequest::Collect { command: 7, .. } if !self.runtime.knows_newest_form => (refusal(UNKNOWN_COMMAND), None),
            FakeHeapRequest::Collect { session, .. } if !is_for_snapshot => {
                *session = Some(number);
                ([success(number), told.cloned().unwrap_or_else(short_stream)].concat(), Some(number))
            }
            FakeHeapRequest::Collect { session, .. } => match &self.runtime.answer {
                SnapshotAnswer::Refuses(code) => (refusal(*code), None),
                SnapshotAnswer::SendsWithoutAnswer(bytes) => (bytes.clone(), None),
                SnapshotAnswer::Sends(stream, closes) => {
                    *session = Some(number);
                    ([success(number), stream.clone()].concat(), (!closes).then_some(number))
                }
            },
        };
        state.requests.push(parsed);
        drop(state);
        self.closes = given_session.is_none();
        self.session = given_session;
        self.rest.extend(bytes);
    }

    /// Ends the stream if the runtime was asked to.
    fn end_if_stopped(&mut self) {
        if !self.has_ended_stream && self.session.is_some_and(|session| self.runtime.state.lock().stopped.contains(&session)) {
            self.has_ended_stream = true;
            self.closes = true;
            self.rest.extend(self.end.drain(..));
            self.rest.push_back(1);
        }
    }
}

impl RuntimeConnection for FakeHeapConnection {
    fn read(&mut self, buffer: &mut [u8], wait_limit: Duration) -> io::Result<usize> {
        self.end_if_stopped();
        // Uneven pieces, because a real connection cuts the stream anywhere too.
        let count = self.rest.len().min(buffer.len()).min(if self.rest.len() > 4_096 { 4_093 } else { 61 });
        if count == 0 && !self.closes {
            wait(wait_limit);
            return Err(io::ErrorKind::TimedOut.into());
        }
        for (place, byte) in buffer.iter_mut().zip(self.rest.drain(..count)) {
            *place = byte;
        }
        Ok(count)
    }

    fn write_all(&mut self, bytes: &[u8], _wait: Duration) -> io::Result<()> {
        if self.runtime.is_answering {
            self.answer(bytes);
        }
        Ok(())
    }
}

/// Lets the thread wait for `time`.
fn wait(time: Duration) {
    let (never, waiting) = (Condvar::new(), Mutex::new(()));
    let until = Instant::now() + time;
    let mut guard = waiting.lock();
    while !never.wait_until(&mut guard, until).timed_out() {}
}

/// Returns a stream with one event that has nothing to do with the heap.
fn short_stream() -> Vec<u8> {
    let event = FakeTraceEvent { kind: 1, ticks: 1, payload: Vec::new() };
    FakeTrace::new(0, 1_000).with_kind(1, "Some-Provider", 1, 0).with_events(&[event]).into_bytes()
}

/// Returns the answer that a command was carried out for the stream `session`.
fn success(session: u64) -> Vec<u8> {
    [MAGIC, &28_u16.to_le_bytes(), &[0xFF, 0, 0, 0], &session.to_le_bytes()].concat()
}

/// Returns the answer that a command was not carried out, for the reason `code`.
fn refusal(code: u32) -> Vec<u8> {
    [MAGIC, &24_u16.to_le_bytes(), &[0xFF, 0xFF, 0, 0], &code.to_le_bytes()].concat()
}

/// Reads a request as a runtime does.
fn parse(message: &[u8]) -> FakeHeapRequest {
    let mut fields = RequestFields(message.strip_prefix(MAGIC).unwrap_or_default());
    let size = fields.bytes().map(u16::from_le_bytes);
    // The set of commands for streams of events, the command, and two bytes for later.
    let request = match fields.bytes() {
        Some([2, 1, 0, 0]) => fields.long().map(FakeHeapRequest::Stop),
        Some([2, command @ (3 | 7), 0, 0]) => fields.collect(command),
        _ => None,
    };
    let is_whole = size.map(usize::from) == Some(message.len()) && fields.0.is_empty();
    request.filter(|_| is_whole).unwrap_or_else(|| FakeHeapRequest::Nonsense(message.to_owned()))
}

/// The fields of a request that were not read yet.
struct RequestFields<'message>(&'message [u8]);

impl RequestFields<'_> {
    /// Reads the request for events with the number `command`.
    fn collect(&mut self, command: u8) -> Option<FakeHeapRequest> {
        let is_newest = command == 7;
        // Events are sent over the connection.
        if is_newest && self.number()? != 0 {
            return None;
        }
        let buffer_megabytes = self.number()?;
        // The format, of which there is one, and one provider.
        let format = self.number()?;
        let describes_code = if is_newest { self.long()? != 0 } else { self.bytes::<1>()? != [0] };
        if is_newest {
            // Whether each event has the calls that led to it.
            self.bytes::<1>()?;
        }
        if format != 1 || self.number()? != 1 {
            return None;
        }
        let (keywords, level) = (self.long()?, self.number()?);
        let provider = self.text()?;
        self.text()?;
        // The provider leaves out none of its events, of which the numbers would show a gap.
        if is_newest && (self.bytes()? != [0] || self.number()? != 0) {
            return None;
        }
        let waits_for_room = is_newest && self.number()? == 1;
        Some(FakeHeapRequest::Collect { session: None, command, buffer_megabytes, waits_for_room, describes_code, provider, keywords, level })
    }

    /// Reads a text that begins with its length.
    fn text(&mut self) -> Option<String> {
        let length = usize::try_from(self.number()?).ok()?;
        let units = (0..length).map(|_| self.bytes().map(u16::from_le_bytes)).collect::<Option<Vec<u16>>>()?;
        Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned())
    }

    /// Reads a number of four bytes.
    fn number(&mut self) -> Option<u32> {
        self.bytes().map(u32::from_le_bytes)
    }

    /// Reads a number of eight bytes.
    fn long(&mut self) -> Option<u64> {
        self.bytes().map(u64::from_le_bytes)
    }

    /// Reads `COUNT` bytes.
    fn bytes<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        let (now, later) = self.0.split_first_chunk()?;
        self.0 = later;
        Some(*now)
    }
}
