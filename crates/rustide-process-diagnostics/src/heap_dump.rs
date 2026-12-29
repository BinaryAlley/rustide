//! The function [`write_heap_dump`]: a dump of a program with its heap, written by the program's own runtime (MEMPROF-106).

use std::{
    cell::Cell,
    fs, io,
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use crate::{
    HeapSnapshotError, ProcessDiagnosticsError, SessionClock,
    diagnostics_message::{DumpAnswer, dump_request, parse_dump_answer},
    measured_process::{MeasuredProcess, RunningProcess},
    runtime_access::{AccessLimits, RuntimeAccess},
    runtime_stream::RuntimeStream,
    trace_end::TraceEnd,
};

/// How long is waited for what when a runtime writes a dump.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapDumpLimits {
    /// How long to wait at a time.
    pub(crate) access: AccessLimits,
    /// How much session time there is to find a runtime that takes the request.
    pub(crate) begin_limit: Duration,
    /// How much session time may pass while the file does not grow and no answer comes.
    pub(crate) silence_limit: Duration,
    /// How long the runtime is waited for after somebody has canceled. It cannot be told to stop, and the file cannot be deleted while it is written.
    pub(crate) canceled_limit: Duration,
}

impl Default for HeapDumpLimits {
    fn default() -> Self {
        Self {
            access: AccessLimits {
                retry_interval: Duration::from_millis(100),
                longest_read: Duration::from_millis(200),
                stopping_limit: Duration::from_secs(1),
            },
            begin_limit: Duration::from_secs(30),
            silence_limit: Duration::from_secs(300),
            canceled_limit: Duration::from_secs(30),
        }
    }
}

/// Has the .NET runtime of the process with the number `process_id` write a dump with its heap to a new file at `path`, and returns how long that has taken, in
/// which the program stood still. Returns `None` when `is_canceled` held before it was finished; it is asked now and then, also while the runtime writes.
///
/// This blocks, for minutes with a large program, so it belongs on a background thread. The file has all of the program's memory, secrets too, so its folder
/// must be one that only the user can look into. Whoever calls this deletes the file, also after an error. When a runtime does not finish soon after a
/// cancellation, it still writes the file when this returns.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::Runtime`] when there is no runtime, it refuses or it ends, [`HeapSnapshotError::Silent`] when it does not go on, and
/// [`HeapSnapshotError::FileFailed`] when the runtime cannot be told the path or has written no file there.
pub fn write_heap_dump(process_id: u32, clock: &SessionClock, path: &Path, is_canceled: &dyn Fn() -> bool) -> Result<Option<Duration>, HeapSnapshotError> {
    let process = RunningProcess::find(process_id).ok_or_else(runtime_stopped)?;
    write_heap_dump_of(&process, clock, path, HeapDumpLimits::default(), is_canceled)
}

/// Does what [`write_heap_dump`] does for `process`, within `limits`.
///
/// # Errors
///
/// Returns the errors of [`write_heap_dump`].
pub(crate) fn write_heap_dump_of(
    process: &dyn MeasuredProcess,
    clock: &SessionClock,
    path: &Path,
    limits: HeapDumpLimits,
    is_canceled: &dyn Fn() -> bool,
) -> Result<Option<Duration>, HeapSnapshotError> {
    let request = path.to_str().and_then(dump_request);
    let request = request.ok_or_else(|| HeapSnapshotError::FileFailed { reason: "the runtime cannot be told where it is".to_owned() })?;
    // The connection goes on after a cancellation, because the runtime does too.
    let is_wanted = AtomicBool::new(true);
    let access = RuntimeAccess { process, is_wanted: &is_wanted, clock, limits: limits.access };
    let deadline = clock.session_time().saturating_add(limits.begin_limit);
    loop {
        if is_canceled() {
            return Ok(None);
        }
        if access.is_over() {
            return Err(runtime_stopped());
        }
        if let Some(mut stream) = access.connect()
            && stream.send(&request).is_ok()
        {
            let begin = Instant::now();
            let answer = answer_to_dump(&mut stream, clock, path, limits, is_canceled);
            if is_canceled() {
                return Ok(None);
            }
            match answer {
                Ok(DumpAnswer::Written) => return finished_file(path).map(|()| Some(begin.elapsed())),
                Ok(DumpAnswer::NotReady) => {}
                Ok(DumpAnswer::Refused { code }) => return Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code } }),
                Err(TraceEnd::Unreadable(problem)) => return Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::Unreadable { problem } }),
                Err(TraceEnd::Late) => return Err(HeapSnapshotError::Silent { limit: limits.silence_limit }),
                Err(TraceEnd::Closed | TraceEnd::Finished | TraceEnd::Unwanted) => return Err(runtime_stopped()),
            }
        }
        if clock.session_time() > deadline {
            return Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::NoRuntime { limit: limits.begin_limit } });
        }
        access.wait();
    }
}

/// Waits for the answer of a runtime that was asked over `stream` to write the file at `path`. It is late when the file does not grow for too long, or when it
/// goes on for too long after somebody has canceled.
fn answer_to_dump(
    stream: &mut RuntimeStream<'_>,
    clock: &SessionClock,
    path: &Path,
    limits: HeapDumpLimits,
    is_canceled: &dyn Fn() -> bool,
) -> Result<DumpAnswer, TraceEnd> {
    let (length, grown_at) = (Cell::new(0), Cell::new(clock.session_time()));
    let canceled_at = Cell::new(None);
    let is_late = || {
        if is_canceled() {
            let begin = canceled_at.get().unwrap_or_else(Instant::now);
            canceled_at.set(Some(begin));
            return begin.elapsed() > limits.canceled_limit;
        }
        let now = clock.session_time();
        let present = fs::metadata(path).map_or(0, |file| file.len());
        if present != length.replace(present) {
            grown_at.set(now);
        }
        now.saturating_sub(grown_at.get()) > limits.silence_limit
    };
    parse_dump_answer(|count| {
        let mut bytes = vec![0; count];
        let mut filled = 0;
        while let Some(rest) = bytes.get_mut(filled..).filter(|rest| !rest.is_empty()) {
            filled += stream.read(rest, is_late)?;
        }
        Ok(bytes)
    })
}

/// Checks that there is a file at `path`. A program that sees another file system than Rustide, as in a container, writes it elsewhere.
fn finished_file(path: &Path) -> Result<(), HeapSnapshotError> {
    match fs::metadata(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Err(HeapSnapshotError::FileFailed { reason: "the runtime has written it somewhere else".to_owned() })
        }
        Err(error) => Err(error.into()),
    }
}

/// Returns the error for a runtime that ended before it had answered.
const fn runtime_stopped() -> HeapSnapshotError {
    HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeStopped }
}

#[cfg(test)]
#[path = "../tests/unit/heap_dump.rs"]
mod tests;
