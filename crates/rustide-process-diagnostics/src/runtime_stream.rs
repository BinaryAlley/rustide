//! The [`RuntimeStream`] type.

use std::{
    io,
    time::{Duration, Instant},
};

use crate::{
    SessionClock,
    collection_limits::CollectionLimits,
    event_reporter::EventReporter,
    measured_process::{MeasuredProcess, RuntimeConnection},
    trace_end::TraceEnd,
};

/// What the runtime of a process sends over one connection.
#[derive(Debug)]
pub(crate) struct RuntimeStream<'watch> {
    /// The connection.
    connection: Box<dyn RuntimeConnection>,
    /// The process, which can end without closing the connection when another one has inherited it.
    process: &'watch dyn MeasuredProcess,
    /// Tells whether the numbers are still wanted.
    reporter: &'watch EventReporter,
    /// The clock of the session.
    clock: &'watch SessionClock,
    /// How long one read may last.
    limits: CollectionLimits,
}

impl<'watch> RuntimeStream<'watch> {
    /// Creates the stream of what arrives over `connection` from the runtime of `process`.
    pub(crate) const fn new(
        connection: Box<dyn RuntimeConnection>,
        process: &'watch dyn MeasuredProcess,
        reporter: &'watch EventReporter,
        clock: &'watch SessionClock,
        limits: CollectionLimits,
    ) -> Self {
        Self { connection, process, reporter, clock, limits }
    }

    /// Writes `message` to the runtime.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Closed`] when the runtime does not take it, so that it has to be asked over another connection.
    pub(crate) fn send(&mut self, message: &[u8]) -> Result<(), TraceEnd> {
        self.connection.write_all(message, self.limits.longest_read).map_err(|error| {
            tracing::debug!(%error, "the .NET runtime did not take a message");
            TraceEnd::Closed
        })
    }

    /// Fills the beginning of `buffer` with what arrives next and returns how many bytes that are, at least one. Waits as long as nothing arrives, but not
    /// after the session time `deadline`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unwanted`], [`TraceEnd::Late`] or [`TraceEnd::Closed`].
    pub(crate) fn read(&mut self, buffer: &mut [u8], deadline: Option<Duration>) -> Result<usize, TraceEnd> {
        loop {
            if !self.reporter.is_wanted() {
                return Err(TraceEnd::Unwanted);
            }
            if deadline.is_some_and(|deadline| self.clock.session_time() > deadline) {
                return Err(TraceEnd::Late);
            }
            match self.connection.read(buffer, self.limits.longest_read) {
                Ok(0) => return Err(TraceEnd::Closed),
                Ok(count) => return Ok(count),
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    if matches!(self.process.usage(), Ok(None)) {
                        return Err(TraceEnd::Closed);
                    }
                }
                Err(error) => {
                    tracing::debug!(%error, "the connection to the .NET runtime broke");
                    return Err(TraceEnd::Closed);
                }
            }
        }
    }

    /// Reads exactly `count` bytes, as [`Self::read`] does.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub(crate) fn read_exactly(&mut self, count: usize, deadline: Duration) -> Result<Vec<u8>, TraceEnd> {
        let mut bytes = vec![0; count];
        let mut length = 0;
        while let Some(rest) = bytes.get_mut(length..).filter(|rest| !rest.is_empty()) {
            length += self.read(rest, Some(deadline))?;
        }
        Ok(bytes)
    }

    /// Reads what still arrives, without looking at it, until the runtime closes the connection or the limit for that is over.
    pub(crate) fn drain(&mut self) {
        let end = Instant::now() + self.limits.stopping_limit;
        let mut buffer = [0; 4_096];
        while Instant::now() < end {
            if !matches!(self.connection.read(&mut buffer, end.saturating_duration_since(Instant::now())), Ok(count) if count > 0) {
                break;
            }
        }
    }
}
