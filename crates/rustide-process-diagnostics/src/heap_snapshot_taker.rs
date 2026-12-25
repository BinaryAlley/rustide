//! The [`HeapSnapshotTaker`] type.

use std::{
    cell::Cell,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    HeapSnapshotError, HeapSnapshotGap, ProcessDiagnosticsError, SessionClock, ToldHeap,
    diagnostics_message::{UNKNOWN_COMMAND, collect_request, older_snapshot_request, snapshot_request},
    drive_space::DriveSpace,
    heap_end::HeapEnd,
    heap_file_writer::HeapFileWriter,
    heap_snapshot_limits::HeapSnapshotLimits,
    heap_snapshot_reporter::HeapSnapshotReporter,
    heap_telling::HeapTelling,
    measured_process::MeasuredProcess,
    runtime_access::{RuntimeAccess, TellingRuntime},
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// Takes a heap snapshot on its thread.
#[derive(Debug)]
pub(crate) struct HeapSnapshotTaker {
    /// Where goes how it goes on.
    pub(crate) reporter: HeapSnapshotReporter,
    /// The clock of the session.
    pub(crate) clock: SessionClock,
    /// How long to wait for what, and how much there can be.
    pub(crate) limits: HeapSnapshotLimits,
}

/// How far the runtime is, which decides what is waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The collection of the snapshot has to begin until this session time.
    Asked(Duration),
    /// The collection has begun, and the runtime has to go on telling.
    Begun,
    /// Everything was told. Until this instant the threads of the program can go on, which those of a paused program do not.
    Told(Instant),
}

impl HeapSnapshotTaker {
    /// Takes a snapshot of the process that `find` returns into a file at `path`, whose drive `space` watches, and reports what it has come to.
    pub(crate) fn run(self, path: PathBuf, space: DriveSpace, find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>>) {
        // The process is let go last, when a file that nobody wants is gone.
        let mut process = None;
        let outcome = self.take(path, space, || {
            process = find();
            process.clone()
        });
        match outcome {
            Ok(heap) => self.reporter.report_outcome(Ok(heap)),
            Err(end) => {
                if let Some(error) = end.into_error() {
                    self.reporter.report_outcome(Err(error));
                }
            }
        }
        drop(self);
        drop(process);
    }

    /// Takes the snapshot. The runtime is asked for nothing before there is a place for the file.
    fn take(&self, path: PathBuf, space: DriveSpace, find: impl FnOnce() -> Option<Arc<dyn MeasuredProcess>>) -> Result<ToldHeap, HeapEnd> {
        let file = HeapFileWriter::create(path, space)?;
        let process = find().ok_or(HeapEnd::incomplete(HeapSnapshotGap::CollectionEnd))?;
        let access = RuntimeAccess { process: process.as_ref(), is_wanted: self.reporter.is_wanted(), clock: &self.clock, limits: self.limits.access() };
        let deadline = self.clock.session_time().saturating_add(self.limits.begin_limit);
        // A runtime names each type only once for all that listen. It begins anew when a stream was opened that does not ask for types (MEMPROF-053).
        access.stop(self.ask(access, &collect_request(), deadline)?);
        let mut runtime = match self.ask(access, &snapshot_request(), deadline) {
            // A runtime before .NET 11 cannot let the program wait when there is no room for more events.
            Err(HeapEnd::Failed(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::RuntimeRefused { code: UNKNOWN_COMMAND } })) => {
                self.ask(access, &older_snapshot_request(), deadline)?
            }
            answer => answer?,
        };
        // When this fails, the file is gone before the runtime is asked to stop.
        let result = self.read(&mut runtime, HeapTelling::new(self.limits, file), deadline);
        access.stop(runtime);
        result
    }

    /// Sends `request` to the runtime until it tells what it was asked for, at most until the session time `deadline`.
    fn ask<'watch>(&self, access: RuntimeAccess<'watch>, request: &[u8], deadline: Duration) -> Result<TellingRuntime<'watch>, HeapEnd> {
        match access.ask_until_answered(request, deadline, self.limits.begin_limit) {
            Ok(Some(runtime)) => Ok(runtime),
            Ok(None) if access.is_wanted() => Err(HeapEnd::incomplete(HeapSnapshotGap::CollectionEnd)),
            Ok(None) => Err(TraceEnd::Unwanted.into()),
            Err(error) => Err(HeapSnapshotError::Runtime { error }.into()),
        }
    }

    /// Lets `telling` take in what `runtime` tells until the heap was told completely. Its collection has to begin before the session time `deadline`.
    fn read(&self, runtime: &mut TellingRuntime<'_>, mut telling: HeapTelling, deadline: Duration) -> Result<ToldHeap, HeapEnd> {
        let phase = Cell::new(Phase::Asked(deadline));
        let mut reader = TraceObjectReader::new(|buffer: &mut [u8]| {
            let silence_end = self.clock.session_time().saturating_add(self.limits.silence_limit);
            runtime.stream.read(buffer, || match phase.get() {
                Phase::Asked(end) => self.clock.session_time() > end,
                Phase::Begun => self.clock.session_time() > silence_end,
                Phase::Told(end) => Instant::now() > end,
            })
        });
        let mut last_progress = None;
        while !telling.has_resumed() {
            let object = match (reader.next_object(), phase.get()) {
                (Ok(object), _) => object,
                (Err(TraceEnd::Unwanted), _) => return Err(TraceEnd::Unwanted.into()),
                // Everything was told, and only how long the program stood still is a little less exact.
                (Err(_), Phase::Told(_)) => break,
                (Err(TraceEnd::Late), Phase::Asked(_)) => return Err(HeapSnapshotError::NotBegun { limit: self.limits.begin_limit }.into()),
                (Err(TraceEnd::Late), Phase::Begun) => return Err(HeapSnapshotError::Silent { limit: self.limits.silence_limit }.into()),
                (Err(end), _) => return Err(end.into()),
            };
            telling.take(&object)?;
            let progress = telling.progress();
            if let Some(news) = progress.filter(|_| progress != last_progress) {
                self.reporter.report_progress(news);
            }
            last_progress = progress;
            phase.set(match (telling.has_ended(), phase.get()) {
                (true, Phase::Told(end)) => Phase::Told(end),
                (true, _) => Phase::Told(Instant::now() + self.limits.stopping_limit),
                (false, _) if progress.is_some() => Phase::Begun,
                (false, _) => Phase::Asked(deadline),
            });
        }
        Ok(telling.finish()?)
    }
}
