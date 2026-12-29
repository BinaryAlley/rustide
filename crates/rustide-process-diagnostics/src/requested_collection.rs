//! Letting a running .NET program collect its garbage (MEMPROF-024).

use std::sync::atomic::AtomicBool;

use crate::{
    HeapFact, ProcessDiagnosticsError, SessionClock,
    collection_limits::CollectionLimits,
    diagnostics_message::full_collection_request,
    measured_process::{MeasuredProcess, RunningProcess},
    runtime_access::RuntimeAccess,
    trace_end::TraceEnd,
    trace_reader::TraceReader,
};

/// Lets the program with the number `process_id` run a full garbage collection of all generations, during which it stands still, and waits until that has
/// ended, for 30 seconds at most. This belongs on a background thread.
///
/// # Errors
///
/// Returns why the collection cannot be asked for, or [`ProcessDiagnosticsError::NoAnswer`] when its end was not told in time.
pub fn collect_garbage(process_id: u32) -> Result<(), ProcessDiagnosticsError> {
    let limits = CollectionLimits::default();
    let process = RunningProcess::find(process_id).ok_or(ProcessDiagnosticsError::NoRuntime { limit: limits.answer_limit })?;
    collect_garbage_of(&process, limits)
}

/// Lets the program of `process` collect its garbage as [`collect_garbage`] does, within `limits`.
pub(crate) fn collect_garbage_of(process: &dyn MeasuredProcess, limits: CollectionLimits) -> Result<(), ProcessDiagnosticsError> {
    let (is_wanted, clock, limit) = (AtomicBool::new(true), SessionClock::start(), limits.answer_limit);
    let access = RuntimeAccess { process, is_wanted: &is_wanted, clock: &clock, limits: limits.access() };
    let Some(mut runtime) = access.ask_until_answered(&full_collection_request(), limit, limit)? else {
        return Err(ProcessDiagnosticsError::RuntimeStopped);
    };
    let mut reader = TraceReader::new(|buffer: &mut [u8]| runtime.stream.read(buffer, || clock.session_time() > limit)).telling_heap();
    let end = loop {
        if let Err(end) = reader.next_object() {
            break Some(end);
        }
        // One in the background can have run before; the one that was asked for lets the program stand still.
        if reader.take_heap_facts().iter().any(|(_, fact)| matches!(fact, HeapFact::Ended(ended) if !ended.is_background)) {
            break None;
        }
    };
    drop(reader);
    let outcome = match end {
        None => Ok(()),
        Some(TraceEnd::Unreadable(problem)) => Err(ProcessDiagnosticsError::Unreadable { problem }),
        Some(TraceEnd::Late | TraceEnd::Unwanted) => Err(ProcessDiagnosticsError::NoAnswer { limit }),
        Some(TraceEnd::Finished | TraceEnd::Closed) => return Err(ProcessDiagnosticsError::RuntimeStopped),
    };
    access.stop(runtime);
    outcome
}
