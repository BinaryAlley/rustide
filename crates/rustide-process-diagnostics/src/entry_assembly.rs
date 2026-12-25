//! The function [`entry_assembly_file`].

use std::{sync::atomic::AtomicBool, time::Duration};

use crate::{
    SessionClock,
    diagnostics_message::{parse_entry_assembly, process_request},
    heap_snapshot_limits::HeapSnapshotLimits,
    measured_process::{MeasuredProcess, RunningProcess},
    runtime_access::{AccessLimits, RuntimeAccess},
    told_type::cut_name,
};

/// How long a runtime has to answer. A program that is paused does not answer at all.
const ANSWER_LIMIT: Duration = Duration::from_secs(1);

/// Returns the name of the file with which the .NET program with the process number `process_id` began, such as `app.dll` for one that was started with
/// `dotnet app.dll` (MEMPROF-011). Its runtime tells the name of the assembly, which its file has too unless somebody has renamed it.
///
/// Returns `None` when the runtime does not tell within a second, is older than .NET 6, or sends something that makes no sense. This waits for the runtime, so
/// it is not for the UI thread.
pub fn entry_assembly_file(process_id: u32) -> Option<String> {
    file_of(&RunningProcess::find(process_id)?, HeapSnapshotLimits::default().access(), ANSWER_LIMIT)
}

/// Returns what [`entry_assembly_file`] does for `process`, whose runtime has `answer_limit` to answer and is accessed within `limits`.
pub(crate) fn file_of(process: &dyn MeasuredProcess, limits: AccessLimits, answer_limit: Duration) -> Option<String> {
    let (is_wanted, clock) = (AtomicBool::new(true), SessionClock::start());
    let access = RuntimeAccess { process, is_wanted: &is_wanted, clock: &clock, limits };
    let mut stream = access.connect()?;
    stream.send(&process_request()).ok()?;
    let name = parse_entry_assembly(|count| stream.read_exactly(count, answer_limit)).ok()?;
    // The program chooses the name, and it is shown as one line.
    let shown = cut_name(name.replace(char::is_control, "\u{FFFD}"));
    if shown.is_empty() { None } else { Some(shown + ".dll") }
}

#[cfg(test)]
#[path = "../tests/unit/entry_assembly.rs"]
mod tests;
