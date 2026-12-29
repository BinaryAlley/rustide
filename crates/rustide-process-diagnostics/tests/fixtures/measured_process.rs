//! The [`FakeMeasuredProcess`] and [`FakeRuntimeAnswer`] types.

use std::{
    collections::VecDeque,
    io,
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use rustide_platform::ProcessUsage;

use crate::{
    ProcessDiagnostics, ProcessDiagnosticsError, ProcessDiagnosticsEvents, SessionClock,
    collection_limits::CollectionLimits,
    fixtures::FakeTrace,
    measured_process::{MeasuredProcess, RuntimeConnection},
    requested_collection::collect_garbage_of,
    runtime_topic::RuntimeTopic,
};

/// How long the threads of a fake process wait where those of a real one wait longer, so that tests are quick.
const SHORT_WAIT: Duration = Duration::from_millis(5);

/// What the runtime of a [`FakeMeasuredProcess`] does with one connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeRuntimeAnswer {
    /// Nobody listens, so there is no connection.
    NotListening,
    /// It takes the connection and never says anything.
    Silent,
    /// It sends the bytes and then nothing more, and leaves the connection open.
    Sends(Vec<u8>),
    /// It sends the bytes and then closes the connection.
    SendsAndCloses(Vec<u8>),
    /// It sends the first bytes, and then the second ones over and over as fast as they are read, without an end.
    SendsWithoutEnd(Vec<u8>, Vec<u8>),
}

/// What the operating system says of a [`FakeMeasuredProcess`].
#[derive(Debug, Clone, Copy)]
enum FakeUsage {
    /// What the process uses.
    Uses(ProcessUsage),
    /// It does not tell.
    Refused,
    /// The process has ended.
    Ended,
}

/// A process that a test controls. At first it runs, uses 1,000 bytes and no processor time, and has a runtime that tells of events when it is asked, of which
/// there are none. Clones are the same process.
#[derive(Debug, Clone)]
pub struct FakeMeasuredProcess {
    /// What the operating system says of it.
    usage: Arc<Mutex<FakeUsage>>,
    /// What its runtime does with the next connections. The last one is repeated.
    answers: Arc<Mutex<VecDeque<FakeRuntimeAnswer>>>,
    /// What was written to its runtime.
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    /// How many bytes were read from its runtime.
    read_byte_count: Arc<Mutex<usize>>,
}

impl Default for FakeMeasuredProcess {
    fn default() -> Self {
        Self::with_answers([FakeRuntimeAnswer::Sends(FakeTrace::new(0, 1_000).into_answer())])
    }
}

impl FakeMeasuredProcess {
    /// Creates a process whose runtime does `answers` with the connections to it, one after the other, and repeats the last one.
    pub fn with_answers(answers: impl IntoIterator<Item = FakeRuntimeAnswer>) -> Self {
        let usage = FakeUsage::Uses(ProcessUsage { private_bytes: 1_000, processor_time: Duration::ZERO });
        Self {
            usage: Arc::new(Mutex::new(usage)),
            answers: Arc::new(Mutex::new(answers.into_iter().collect())),
            requests: Arc::default(),
            read_byte_count: Arc::default(),
        }
    }

    /// Changes what the process uses.
    pub fn set_usage(&self, usage: ProcessUsage) {
        *self.usage.lock() = FakeUsage::Uses(usage);
    }

    /// Lets the operating system refuse to say what the process uses.
    pub fn refuse_usage(&self) {
        *self.usage.lock() = FakeUsage::Refused;
    }

    /// Ends the process.
    pub fn end(&self) {
        *self.usage.lock() = FakeUsage::Ended;
    }

    /// Returns how many hold the process: this one, its clones, and each thread that measures it. A test sees by this that no thread is left.
    pub fn user_count(&self) -> usize {
        Arc::strong_count(&self.usage)
    }

    /// Returns what was written to the runtime of the process so far, one entry for each request.
    pub fn requests(&self) -> Vec<Vec<u8>> {
        self.requests.lock().clone()
    }

    /// Returns how many bytes were read from the runtime of the process so far, over all connections.
    pub fn read_byte_count(&self) -> usize {
        *self.read_byte_count.lock()
    }

    /// Starts to collect the numbers of the process, on the same threads and with the same rules as for a real one, but with shorter waits. The runtime has an
    /// hour of session time to answer.
    pub fn start(&self, clock: &SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) {
        self.start_with_answer_limit(clock, Duration::from_secs(3_600))
    }

    /// Starts to collect as [`Self::start`] does, with `answer_limit` of session time for the runtime.
    pub fn start_with_answer_limit(&self, clock: &SessionClock, answer_limit: Duration) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) {
        self.start_with(clock, answer_limit, &[RuntimeTopic::GarbageCollections])
    }

    /// Starts to collect as [`Self::start`] does, but asks the runtime for exceptions and not for garbage collections. A real runtime is asked for both, over a
    /// connection each; here every connection takes the next answer, so a test looks at one of them.
    pub fn start_for_exceptions(&self, clock: &SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) {
        self.start_with(clock, Duration::from_secs(3_600), &[RuntimeTopic::Exceptions])
    }

    /// Starts to collect as [`Self::start`] does, but only the memory with what the runtime tells of its heap.
    pub fn start_for_memory(&self, clock: &SessionClock) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) {
        self.start_with(clock, Duration::from_secs(3_600), &[RuntimeTopic::Memory])
    }

    /// Lets the process collect its garbage as a real one is asked to, with `answer_limit` for the runtime.
    ///
    /// # Errors
    ///
    /// Returns what a real process returns.
    pub fn collect_garbage(&self, answer_limit: Duration) -> Result<(), ProcessDiagnosticsError> {
        collect_garbage_of(self, short_limits(answer_limit))
    }

    /// Starts to collect, with `answer_limit` of session time for the runtime, which is asked for `topics`.
    fn start_with(&self, clock: &SessionClock, answer_limit: Duration, topics: &'static [RuntimeTopic]) -> (ProcessDiagnostics, ProcessDiagnosticsEvents) {
        let process = self.clone();
        ProcessDiagnostics::start_with(clock, short_limits(answer_limit), topics, move || Some(Arc::new(process)))
    }
}

/// Returns the limits of a fake process whose runtime has `answer_limit` to answer.
const fn short_limits(answer_limit: Duration) -> CollectionLimits {
    CollectionLimits {
        measuring_interval: SHORT_WAIT,
        shortest_stretch: Duration::from_millis(1),
        retry_interval: SHORT_WAIT,
        answer_limit,
        longest_read: SHORT_WAIT,
        ending_limit: SHORT_WAIT,
        stopping_limit: SHORT_WAIT,
    }
}

impl MeasuredProcess for FakeMeasuredProcess {
    fn usage(&self) -> io::Result<Option<ProcessUsage>> {
        match *self.usage.lock() {
            FakeUsage::Uses(usage) => Ok(Some(usage)),
            FakeUsage::Refused => Err(io::ErrorKind::PermissionDenied.into()),
            FakeUsage::Ended => Ok(None),
        }
    }

    fn connect(&self) -> io::Result<Box<dyn RuntimeConnection>> {
        let mut answers = self.answers.lock();
        let answer = if answers.len() > 1 { answers.pop_front() } else { answers.front().cloned() };
        drop(answers);
        let (bytes, again, closes) = match answer {
            None | Some(FakeRuntimeAnswer::NotListening) => return Err(io::ErrorKind::NotFound.into()),
            Some(FakeRuntimeAnswer::Silent) => (Vec::new(), Vec::new(), false),
            Some(FakeRuntimeAnswer::Sends(bytes)) => (bytes, Vec::new(), false),
            Some(FakeRuntimeAnswer::SendsAndCloses(bytes)) => (bytes, Vec::new(), true),
            Some(FakeRuntimeAnswer::SendsWithoutEnd(bytes, again)) => (bytes, again, false),
        };
        let (requests, read_byte_count) = (Arc::clone(&self.requests), Arc::clone(&self.read_byte_count));
        Ok(Box::new(FakeRuntimeConnection { rest: bytes.into(), again, closes, requests, read_byte_count }))
    }
}

/// A connection to the runtime of a [`FakeMeasuredProcess`].
#[derive(Debug)]
struct FakeRuntimeConnection {
    /// What it still sends.
    rest: VecDeque<u8>,
    /// What it sends over and over after that, if there is anything.
    again: Vec<u8>,
    /// Whether it closes the connection after that.
    closes: bool,
    /// Where what is written to it is kept.
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    /// Where the bytes that are read from it are counted.
    read_byte_count: Arc<Mutex<usize>>,
}

impl RuntimeConnection for FakeRuntimeConnection {
    fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        while !self.again.is_empty() && self.rest.len() <= 4_096 {
            self.rest.extend(&self.again);
        }
        // Small and uneven pieces, because a real connection cuts the stream anywhere too.
        let count = self.rest.len().min(buffer.len()).min(if self.rest.len() > 4_096 { 4_093 } else { 7 });
        if count == 0 && !self.closes {
            let until = Instant::now() + wait;
            let (never, waiting) = (Condvar::new(), Mutex::new(()));
            let mut guard = waiting.lock();
            while !never.wait_until(&mut guard, until).timed_out() {}
            return Err(io::ErrorKind::TimedOut.into());
        }
        for (place, byte) in buffer.iter_mut().zip(self.rest.drain(..count)) {
            *place = byte;
        }
        *self.read_byte_count.lock() += count;
        Ok(count)
    }

    fn write_all(&mut self, bytes: &[u8], _wait: Duration) -> io::Result<()> {
        self.requests.lock().push(bytes.to_owned());
        Ok(())
    }
}
