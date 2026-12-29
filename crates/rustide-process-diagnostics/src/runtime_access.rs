//! The [`RuntimeAccess`], [`AccessLimits`] and [`TellingRuntime`] types.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use crate::{
    ProcessDiagnosticsError, SessionClock,
    diagnostics_message::{DiagnosticsAnswer, parse_answer, stop_request},
    measured_process::MeasuredProcess,
    runtime_stream::RuntimeStream,
    trace_end::TraceEnd,
};

/// How long the runtime of a process is waited for at a time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AccessLimits {
    /// The time from one attempt to reach the runtime to the next.
    pub(crate) retry_interval: Duration,
    /// How long one read from the runtime may last. This is also how long a thread goes on after it is no longer wanted.
    pub(crate) longest_read: Duration,
    /// How long the runtime may take to stop after it was asked to.
    pub(crate) stopping_limit: Duration,
}

/// Asks the .NET runtime of a process for events, and asks it to stop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RuntimeAccess<'watch> {
    /// The process.
    pub(crate) process: &'watch dyn MeasuredProcess,
    /// Whether the events are still wanted.
    pub(crate) is_wanted: &'watch AtomicBool,
    /// The clock of the session.
    pub(crate) clock: &'watch SessionClock,
    /// How long to wait at a time.
    pub(crate) limits: AccessLimits,
}

/// A runtime that tells about what it was asked for.
#[derive(Debug)]
pub(crate) struct TellingRuntime<'watch> {
    /// What it sends.
    pub(crate) stream: RuntimeStream<'watch>,
    /// The number by which it can be asked to stop.
    pub(crate) session: u64,
    /// When it had begun. The times that it tells count from a moment just before this one.
    pub(crate) begin: Instant,
}

impl<'watch> RuntimeAccess<'watch> {
    /// Sends `request`, which asks the runtime for events, again and again until it tells them, for `limit` of session time and at most until the session time
    /// `deadline`. Returns `None` when the process has ended or nobody wants to know any more.
    ///
    /// # Errors
    ///
    /// Returns [`ProcessDiagnosticsError::RuntimeRefused`] or [`ProcessDiagnosticsError::Unreadable`] at once, and [`ProcessDiagnosticsError::NoRuntime`] or
    /// [`ProcessDiagnosticsError::NoAnswer`] with `limit` when the time is over.
    pub(crate) fn ask_until_answered(
        self,
        request: &[u8],
        deadline: Duration,
        limit: Duration,
    ) -> Result<Option<TellingRuntime<'watch>>, ProcessDiagnosticsError> {
        while !self.is_over() {
            let mut was_there = false;
            match self.ask(request, deadline, &mut was_there) {
                Ok((DiagnosticsAnswer::Collecting { session }, stream)) => return Ok(Some(TellingRuntime { stream, session, begin: Instant::now() })),
                Ok((DiagnosticsAnswer::Refused { code }, _)) => return Err(ProcessDiagnosticsError::RuntimeRefused { code }),
                Err(TraceEnd::Unreadable(problem)) => return Err(ProcessDiagnosticsError::Unreadable { problem }),
                Err(TraceEnd::Unwanted) => return Ok(None),
                Ok((DiagnosticsAnswer::NotReady, _)) | Err(TraceEnd::Finished | TraceEnd::Closed | TraceEnd::Late) => {}
            }
            if self.clock.session_time() > deadline {
                return Err(if was_there { ProcessDiagnosticsError::NoAnswer { limit } } else { ProcessDiagnosticsError::NoRuntime { limit } });
            }
            self.wait();
        }
        Ok(None)
    }

    /// Asks `runtime` to stop, over a connection of its own as the protocol wants it, and gives it a moment to do so. A runtime that does not notices later
    /// that nobody listens.
    pub(crate) fn stop(self, mut runtime: TellingRuntime<'_>) {
        let request = self.ask_to_stop(runtime.session);
        if request.is_some() {
            runtime.stream.drain();
        }
    }

    /// Asks the runtime to stop the stream `session`, whose rest can still be read. Returns the connection over which it was asked, which has to stay open
    /// until the stream has ended, or `None` when the runtime did not take the request.
    pub(crate) fn ask_to_stop(self, session: u64) -> Option<RuntimeStream<'watch>> {
        let mut request = self.connect()?;
        request.send(&stop_request(session)).is_ok().then_some(request)
    }

    /// Returns whether the events are still wanted.
    pub(crate) fn is_wanted(self) -> bool {
        self.is_wanted.load(Ordering::Relaxed)
    }

    /// Returns whether the process has ended or nobody wants to know any more.
    pub(crate) fn is_over(self) -> bool {
        !self.is_wanted() || matches!(self.process.usage(), Ok(None))
    }

    /// Waits as long as is waited between two attempts, or less when the session pauses, goes on or ends.
    pub(crate) fn wait(self) {
        self.clock.wait_for_change(self.clock.change_count(), Instant::now() + self.limits.retry_interval);
    }

    /// Sends `request` once, and returns the runtime's answer with what it sends after that. Sets `was_there` when there was a runtime to ask.
    fn ask(self, request: &[u8], deadline: Duration, was_there: &mut bool) -> Result<(DiagnosticsAnswer, RuntimeStream<'watch>), TraceEnd> {
        let mut stream = self.connect().ok_or(TraceEnd::Closed)?;
        *was_there = true;
        stream.send(request)?;
        let answer = parse_answer(|count| stream.read_exactly(count, deadline))?;
        Ok((answer, stream))
    }

    /// Connects to the runtime, or returns `None` when it does not listen or has no room.
    pub(crate) fn connect(self) -> Option<RuntimeStream<'watch>> {
        match self.process.connect() {
            Ok(connection) => Some(RuntimeStream::new(connection, self)),
            Err(error) => {
                tracing::trace!(%error, "the .NET runtime of the program cannot be reached");
                None
            }
        }
    }
}
