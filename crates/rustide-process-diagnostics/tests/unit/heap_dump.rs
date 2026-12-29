//! Unit tests for [`write_heap_dump_of`].

use std::{
    collections::VecDeque,
    fs, io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use rustide_platform::ProcessUsage;

use super::{HeapDumpLimits, write_heap_dump_of};
use crate::{
    HeapSnapshotError, ProcessDiagnosticsError, SessionClock,
    measured_process::{MeasuredProcess, RuntimeConnection},
    runtime_access::AccessLimits,
};

/// The name of the protocol with which every message begins.
const MAGIC: &[u8] = b"DOTNET_IPC_V1\0";

/// What the runtime of a [`DumpingProcess`] does with a request.
#[derive(Debug, Clone)]
enum Answer {
    /// It writes the file and sends the bytes.
    Writes(Vec<u8>),
    /// It sends the bytes and writes nothing.
    Sends(Vec<u8>),
    /// It takes the request and never says anything.
    Nothing,
    /// It closes the connection.
    Closes,
}

/// A process whose runtime answers one request after the other as a test wants it. The last answer stays.
#[derive(Debug)]
struct DumpingProcess {
    /// The answers.
    answers: Mutex<VecDeque<Answer>>,
    /// Where the file goes.
    path: PathBuf,
    /// The requests that arrived.
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl MeasuredProcess for DumpingProcess {
    fn usage(&self) -> io::Result<Option<ProcessUsage>> {
        Ok(Some(ProcessUsage { private_bytes: 1_000, processor_time: Duration::ZERO }))
    }

    fn connect(&self) -> io::Result<Box<dyn RuntimeConnection>> {
        let mut answers = self.answers.lock();
        let answer = if answers.len() > 1 { answers.pop_front() } else { answers.front().cloned() };
        let answer = answer.ok_or(io::ErrorKind::NotFound)?;
        Ok(Box::new(DumpConnection { answer, path: self.path.clone(), requests: Arc::clone(&self.requests), rest: VecDeque::new() }))
    }
}

/// A connection to a [`DumpingProcess`].
#[derive(Debug)]
struct DumpConnection {
    /// What happens.
    answer: Answer,
    /// Where the file goes.
    path: PathBuf,
    /// Where the request goes.
    requests: Arc<Mutex<Vec<Vec<u8>>>>,
    /// What is still sent.
    rest: VecDeque<u8>,
}

impl RuntimeConnection for DumpConnection {
    fn read(&mut self, buffer: &mut [u8], wait: Duration) -> io::Result<usize> {
        // Uneven pieces, because a real connection cuts anywhere too.
        let count = self.rest.len().min(buffer.len()).min(7);
        if count == 0 && matches!(self.answer, Answer::Nothing) {
            thread::park_timeout(wait);
            return Err(io::ErrorKind::TimedOut.into());
        }
        for (place, byte) in buffer.iter_mut().zip(self.rest.drain(..count)) {
            *place = byte;
        }
        Ok(count)
    }

    fn write_all(&mut self, bytes: &[u8], _wait: Duration) -> io::Result<()> {
        self.requests.lock().push(bytes.to_vec());
        match &self.answer {
            Answer::Writes(sent) => {
                fs::write(&self.path, "a dump")?;
                self.rest.extend(sent);
            }
            Answer::Sends(sent) => self.rest.extend(sent),
            Answer::Nothing | Answer::Closes => {}
        }
        Ok(())
    }
}

/// Returns an answer with the number `kind` in the set of answers and with `code`.
fn answer(kind: u8, code: u32) -> Vec<u8> {
    [MAGIC, &24_u16.to_le_bytes(), &[0xFF, kind, 0, 0], &code.to_le_bytes()].concat()
}

/// Limits that a test does not wait for.
fn short_limits() -> HeapDumpLimits {
    let short = Duration::from_millis(5);
    HeapDumpLimits {
        access: AccessLimits { retry_interval: short, longest_read: short, stopping_limit: short },
        begin_limit: Duration::from_secs(60),
        silence_limit: Duration::from_secs(60),
        canceled_limit: short,
    }
}

/// Asks a runtime that gives `answers`, and returns what that came to with the requests that arrived.
fn ask(answers: Vec<Answer>, limits: HeapDumpLimits, is_canceled: &dyn Fn() -> bool) -> (Result<Option<Duration>, HeapSnapshotError>, Vec<Vec<u8>>, PathBuf) {
    let folder = tempfile::tempdir().expect("a folder can be created");
    let path = folder.path().join("program.dmp");
    let process = DumpingProcess { answers: Mutex::new(answers.into()), path: path.clone(), requests: Arc::default() };
    let result = write_heap_dump_of(&process, &SessionClock::start(), &path, limits, is_canceled);
    let requests = process.requests.lock().clone();
    (result, requests, path)
}

/// Covers MEMPROF-106: the runtime is asked, by the command of its protocol, for a dump with the heap at the path, again while it is not ready.
#[test]
fn write_heap_dump_of_when_the_runtime_is_ready_later_should_ask_again_until_it_is_written() {
    // Arrange
    let answers = vec![Answer::Sends(answer(0xFF, 0x8013_135B)), Answer::Writes(answer(0, 0))];

    // Act
    let (result, requests, path) = ask(answers, short_limits(), &|| false);

    // Assert
    assert!(matches!(result, Ok(Some(_))), "{result:?}");
    let name: Vec<u16> = path.to_str().expect("the path is text").encode_utf16().chain([0]).collect();
    let count = u32::try_from(name.len()).expect("the path is short");
    let units: Vec<u8> = name.into_iter().flat_map(u16::to_le_bytes).collect();
    // The kind of dump with the heap has the number 2, and nothing is logged.
    let payload = [&count.to_le_bytes()[..], &units, &2_u32.to_le_bytes(), &0_u32.to_le_bytes()].concat();
    let length = u16::try_from(payload.len() + 20).expect("the request is short");
    let expected = [MAGIC, &length.to_le_bytes(), &[1, 1, 0, 0], &payload].concat();
    assert_eq!(requests, [expected.clone(), expected]);
}

/// Covers MEMPROF-106 and MEMPROF-124: whatever the runtime does instead has its reason.
#[test]
fn write_heap_dump_of_when_the_runtime_does_not_write_it_should_say_why() {
    // Arrange
    let refused = |code| HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code } };
    let stopped = HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeStopped };
    let cases = [
        (Answer::Sends(answer(0xFF, 0x8013_1385)), Some(refused(0x8013_1385))),
        // The command was carried out and the dump has failed.
        (Answer::Sends(answer(0, 0x8000_4005)), Some(refused(0x8000_4005))),
        (Answer::Closes, Some(stopped)),
        (Answer::Sends(b"nonsense of twenty bytes".to_vec()), None),
        (Answer::Sends(answer(0, 0)), None),
    ];

    for (given, expected) in cases {
        // Act
        let (result, ..) = ask(vec![given.clone()], short_limits(), &|| false);

        // Assert
        match (expected, result) {
            (Some(expected), result) => assert_eq!(result, Err(expected), "{given:?}"),
            (None, result) => assert!(
                matches!(result, Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::Unreadable { .. } } | HeapSnapshotError::FileFailed { .. })),
                "{given:?}: {result:?}"
            ),
        }
    }
}

/// Covers MEMPROF-124: a runtime that never answers, or that nobody finds, ends the waiting.
#[test]
fn write_heap_dump_of_when_nothing_comes_should_give_up() {
    // Arrange
    let none = Duration::ZERO;

    // Act
    let (silent, ..) = ask(vec![Answer::Nothing], HeapDumpLimits { silence_limit: none, ..short_limits() }, &|| false);
    let (missing, ..) = ask(Vec::new(), HeapDumpLimits { begin_limit: none, ..short_limits() }, &|| false);

    // Assert
    assert_eq!(silent, Err(HeapSnapshotError::Silent { limit: none }));
    assert_eq!(missing, Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::NoRuntime { limit: none } }));
}

/// Covers MEMPROF-106: a cancellation before the request asks for nothing, and one after it does not wait for the runtime for long.
#[test]
fn write_heap_dump_of_when_canceled_should_return_nothing() {
    // Arrange
    let questions = AtomicUsize::new(0);

    // Act
    let (before, requests, _) = ask(vec![Answer::Nothing], short_limits(), &|| true);
    let (while_writing, later_requests, _) = ask(vec![Answer::Nothing], short_limits(), &|| questions.fetch_add(1, Ordering::Relaxed) > 0);

    // Assert
    assert_eq!((before, requests.len()), (Ok(None), 0));
    assert_eq!((while_writing, later_requests.len()), (Ok(None), 1));
}
