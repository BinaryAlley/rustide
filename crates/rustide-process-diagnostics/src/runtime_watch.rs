//! The [`RuntimeWatch`] type.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    GarbageCollection, ProcessDiagnosticsError, ProcessDiagnosticsEvent, SessionClock, ThrownException,
    collection_limits::CollectionLimits,
    event_reporter::EventReporter,
    measured_process::MeasuredProcess,
    runtime_access::{RuntimeAccess, TellingRuntime},
    runtime_topic::RuntimeTopic,
    trace_end::TraceEnd,
    trace_reader::TraceReader,
};

/// Lets the .NET runtime of a process tell about its garbage collections (DIAGTOOLS-043) or about the exceptions that the program throws (DIAGTOOLS-144).
#[derive(Debug)]
pub(crate) struct RuntimeWatch {
    /// What the runtime is asked for.
    pub(crate) topic: RuntimeTopic,
    /// The process.
    pub(crate) process: Arc<dyn MeasuredProcess>,
    /// The clock of the session.
    pub(crate) clock: SessionClock,
    /// How long to wait for what.
    pub(crate) limits: CollectionLimits,
    /// Where what the runtime tells goes.
    pub(crate) reporter: EventReporter,
}

impl RuntimeWatch {
    /// Reports what the runtime tells until the process has ended, the runtime tells no more, or nobody wants to know any more.
    pub(crate) fn run(&self) {
        let access = self.access();
        let limit = self.limits.answer_limit;
        let deadline = self.clock.session_time().saturating_add(limit);
        let mut runtime = match access.ask_until_answered(&self.topic.request(), deadline, limit) {
            Ok(Some(runtime)) => runtime,
            Ok(None) => return,
            Err(error) => return self.fail(error),
        };
        match self.report_events(&mut runtime) {
            TraceEnd::Unwanted | TraceEnd::Late => access.stop(runtime),
            TraceEnd::Unreadable(problem) => {
                self.fail(ProcessDiagnosticsError::Unreadable { problem });
                access.stop(runtime);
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

    /// Reports the garbage collections and the exceptions that `runtime` tells about, and returns why there are no more.
    fn report_events(&self, runtime: &mut TellingRuntime<'_>) -> TraceEnd {
        let begin = runtime.begin;
        let mut reader = TraceReader::new(|buffer: &mut [u8]| runtime.stream.read(buffer, || false));
        if self.topic == RuntimeTopic::Memory {
            reader = reader.telling_heap();
        }
        loop {
            let collections = match reader.next_object() {
                Ok(collections) => collections,
                Err(end) => return end,
            };
            let exceptions = reader.take_exceptions();
            let heap = reader.take_heap_facts();
            if collections.is_empty() && exceptions.is_empty() && heap.is_empty() {
                continue;
            }
            let now = Instant::now();
            let session_time = |since_start| self.session_time(since_start, begin, now);
            let collected = collections.into_iter().map(|started| {
                let collection = GarbageCollection { time: session_time(started.since_start), number: started.number, generation: started.generation };
                ProcessDiagnosticsEvent::GarbageCollected(collection)
            });
            let thrown = exceptions.into_iter().map(|raised| {
                let time = session_time(raised.since_start);
                ProcessDiagnosticsEvent::ExceptionThrown(ThrownException {
                    time,
                    thread_id: raised.thread_id,
                    type_name: raised.type_name,
                    message: raised.message,
                })
            });
            let told = heap.into_iter().map(|(since_start, fact)| ProcessDiagnosticsEvent::HeapTold { time: session_time(since_start), fact });
            self.reporter.report(collected.chain(thrown).chain(told));
        }
    }

    /// Returns the session time of what the runtime places `since_start` after `begin`, from which its times count. Nothing happens after `now`.
    fn session_time(&self, since_start: Duration, begin: Instant, now: Instant) -> Duration {
        let instant = begin.checked_add(since_start).map_or(now, |instant| instant.min(now));
        self.clock.moment_at(instant).session_time
    }

    /// Returns whether the process ends within the limit for that.
    fn ends_soon(&self) -> bool {
        let deadline = self.clock.session_time().saturating_add(self.limits.ending_limit);
        while !self.access().is_over() {
            if self.clock.session_time() > deadline {
                return false;
            }
            self.access().wait();
        }
        true
    }

    /// Returns the way to the runtime.
    fn access(&self) -> RuntimeAccess<'_> {
        RuntimeAccess { process: self.process.as_ref(), is_wanted: self.reporter.wanted_mark(), clock: &self.clock, limits: self.limits.access() }
    }

    /// Reports that nothing is told about the topic because of `error`.
    fn fail(&self, error: ProcessDiagnosticsError) {
        self.reporter.report_failure(self.topic.source(), error);
    }
}
