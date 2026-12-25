//! The [`CollectionWatch`] type.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    DiagnosticSource, GarbageCollection, ProcessDiagnosticsError, ProcessDiagnosticsEvent, SessionClock,
    collection_limits::CollectionLimits,
    diagnostics_message::{DiagnosticsAnswer, collect_request, parse_answer, stop_request},
    event_reporter::EventReporter,
    measured_process::MeasuredProcess,
    runtime_stream::RuntimeStream,
    trace_end::TraceEnd,
    trace_reader::{StartedCollection, TraceReader},
};

/// Lets the .NET runtime of a process tell about its garbage collections (DIAGTOOLS-043).
#[derive(Debug)]
pub(crate) struct CollectionWatch {
    /// The process.
    pub(crate) process: Arc<dyn MeasuredProcess>,
    /// The clock of the session.
    pub(crate) clock: SessionClock,
    /// How long to wait for what.
    pub(crate) limits: CollectionLimits,
    /// Where the garbage collections go.
    pub(crate) reporter: EventReporter,
}

/// A runtime that tells about garbage collections.
#[derive(Debug)]
struct TellingRuntime<'watch> {
    /// What it sends.
    stream: RuntimeStream<'watch>,
    /// The number by which it can be asked to stop.
    session: u64,
    /// When it had begun. The times that it tells count from a moment just before this one.
    begin: Instant,
}

impl CollectionWatch {
    /// Reports garbage collections until the process has ended, the runtime tells no more, or nobody wants to know any more.
    pub(crate) fn run(&self) {
        let mut runtime = match self.ask_until_answered() {
            Ok(Some(runtime)) => runtime,
            Ok(None) => return,
            Err(error) => return self.fail(error),
        };
        match self.report_collections(&mut runtime) {
            TraceEnd::Unwanted | TraceEnd::Late => self.stop(&mut runtime),
            TraceEnd::Unreadable(problem) => {
                self.fail(ProcessDiagnosticsError::Unreadable { problem });
                self.stop(&mut runtime);
            }
            TraceEnd::Finished | TraceEnd::Closed => {
                // Nothing of ours may stand in the way of a program that ends.
                drop(runtime);
                if !self.ends_soon() {
                    self.fail(ProcessDiagnosticsError::RuntimeStopped);
                }
            }
        }
    }

    /// Asks the runtime to tell about garbage collections, again and again until it does. Returns `None` when the process has ended or nobody wants to know any
    /// more.
    fn ask_until_answered(&self) -> Result<Option<TellingRuntime<'_>>, ProcessDiagnosticsError> {
        let limit = self.limits.answer_limit;
        let deadline = self.clock.session_time().saturating_add(limit);
        while !self.is_over() {
            let mut was_there = false;
            match self.ask(deadline, &mut was_there) {
                Ok((DiagnosticsAnswer::Collecting { session }, stream)) => return Ok(Some(TellingRuntime { stream, session, begin: Instant::now() })),
                Ok((DiagnosticsAnswer::Refused { code }, _)) => return Err(ProcessDiagnosticsError::RuntimeRefused { code }),
                Err(TraceEnd::Unreadable(problem)) => return Err(ProcessDiagnosticsError::Unreadable { problem }),
                Err(TraceEnd::Unwanted) => return Ok(None),
                Ok((DiagnosticsAnswer::NotReady, _)) | Err(TraceEnd::Finished | TraceEnd::Closed | TraceEnd::Late) => {}
            }
            if self.clock.session_time() > deadline {
                return Err(if was_there { ProcessDiagnosticsError::NoAnswer { limit } } else { ProcessDiagnosticsError::NoRuntime { limit } });
            }
            self.wait(self.limits.retry_interval);
        }
        Ok(None)
    }

    /// Asks the runtime once, and returns its answer with what it sends after that. Sets `was_there` when there was a runtime to ask.
    fn ask(&self, deadline: Duration, was_there: &mut bool) -> Result<(DiagnosticsAnswer, RuntimeStream<'_>), TraceEnd> {
        let mut stream = self.connect().ok_or(TraceEnd::Closed)?;
        *was_there = true;
        stream.send(&collect_request())?;
        let answer = parse_answer(|count| stream.read_exactly(count, deadline))?;
        Ok((answer, stream))
    }

    /// Connects to the runtime, or returns `None` when it does not listen or has no room.
    fn connect(&self) -> Option<RuntimeStream<'_>> {
        match self.process.connect() {
            Ok(connection) => Some(RuntimeStream::new(connection, self.process.as_ref(), &self.reporter, &self.clock, self.limits)),
            Err(error) => {
                tracing::trace!(%error, "the .NET runtime of the debugged program cannot be reached");
                None
            }
        }
    }

    /// Reports the garbage collections that `runtime` tells about, and returns why there are no more.
    fn report_collections(&self, runtime: &mut TellingRuntime<'_>) -> TraceEnd {
        let begin = runtime.begin;
        let mut reader = TraceReader::new(|buffer: &mut [u8]| runtime.stream.read(buffer, None));
        loop {
            match reader.next_object() {
                Ok(collections) if collections.is_empty() => {}
                Ok(collections) => {
                    let now = Instant::now();
                    self.reporter.report(collections.into_iter().map(|started| ProcessDiagnosticsEvent::GarbageCollected(self.placed(started, begin, now))));
                }
                Err(end) => return end,
            }
        }
    }

    /// Returns the garbage collection `started` with its session time. The runtime's times count from `begin`, and nothing happens after `now`.
    fn placed(&self, started: StartedCollection, begin: Instant, now: Instant) -> GarbageCollection {
        let instant = begin.checked_add(started.since_start).map_or(now, |instant| instant.min(now));
        GarbageCollection { time: self.clock.moment_at(instant).session_time, number: started.number, generation: started.generation }
    }

    /// Asks `runtime` to stop, over a connection of its own as the protocol wants it, and gives it a moment to do so. A runtime that does not notices later
    /// that nobody listens.
    fn stop(&self, runtime: &mut TellingRuntime<'_>) {
        let Some(mut request) = self.connect() else { return };
        if request.send(&stop_request(runtime.session)).is_ok() {
            runtime.stream.drain();
        }
    }

    /// Returns whether the process ends within the limit for that.
    fn ends_soon(&self) -> bool {
        let deadline = self.clock.session_time().saturating_add(self.limits.ending_limit);
        while !self.is_over() {
            if self.clock.session_time() > deadline {
                return false;
            }
            self.wait(self.limits.retry_interval);
        }
        true
    }

    /// Returns whether the process has ended or nobody wants to know any more.
    fn is_over(&self) -> bool {
        !self.reporter.is_wanted() || matches!(self.process.usage(), Ok(None))
    }

    /// Waits for `time`, or less when the session pauses, goes on or ends.
    fn wait(&self, time: Duration) {
        self.clock.wait_for_change(self.clock.change_count(), Instant::now() + time);
    }

    /// Reports that garbage collections are not collected because of `error`.
    fn fail(&self, error: ProcessDiagnosticsError) {
        self.reporter.report_failure(DiagnosticSource::GarbageCollections, error);
    }
}
