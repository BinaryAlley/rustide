//! The [`RuntimeStream`] type.

use std::{
    io,
    time::{Duration, Instant},
};

use crate::{measured_process::RuntimeConnection, runtime_access::RuntimeAccess, trace_end::TraceEnd};

/// What the runtime of a process sends over one connection.
#[derive(Debug)]
pub(crate) struct RuntimeStream<'watch> {
    /// The connection.
    connection: Box<dyn RuntimeConnection>,
    /// The way to the process, which can end without closing the connection when another one has inherited it.
    access: RuntimeAccess<'watch>,
}

impl<'watch> RuntimeStream<'watch> {
    /// Creates the stream of what arrives over `connection` from the runtime that `access` leads to.
    pub(crate) const fn new(connection: Box<dyn RuntimeConnection>, access: RuntimeAccess<'watch>) -> Self {
        Self { connection, access }
    }

    /// Writes `message` to the runtime.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Closed`] when the runtime does not take it, so that it has to be asked over another connection.
    pub(crate) fn send(&mut self, message: &[u8]) -> Result<(), TraceEnd> {
        self.connection.write_all(message, self.access.limits.longest_read).map_err(|error| {
            tracing::debug!(%error, "the .NET runtime did not take a message");
            TraceEnd::Closed
        })
    }

    /// Fills the beginning of `buffer` with what arrives next and returns how many bytes that are, at least one. Waits as long as nothing arrives and `is_late`
    /// does not hold.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unwanted`], [`TraceEnd::Late`] or [`TraceEnd::Closed`].
    pub(crate) fn read(&mut self, buffer: &mut [u8], is_late: impl Fn() -> bool) -> Result<usize, TraceEnd> {
        loop {
            if !self.access.is_wanted() {
                return Err(TraceEnd::Unwanted);
            }
            if is_late() {
                return Err(TraceEnd::Late);
            }
            match self.connection.read(buffer, self.access.limits.longest_read) {
                Ok(0) => return Err(TraceEnd::Closed),
                Ok(count) => return Ok(count),
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    if matches!(self.access.process.usage(), Ok(None)) {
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

    /// Reads exactly `count` bytes, as [`Self::read`] does, but does not wait after the session time `deadline`.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::read`] returns.
    pub(crate) fn read_exactly(&mut self, count: usize, deadline: Duration) -> Result<Vec<u8>, TraceEnd> {
        let clock = self.access.clock;
        let mut bytes = vec![0; count];
        let mut length = 0;
        while let Some(rest) = bytes.get_mut(length..).filter(|rest| !rest.is_empty()) {
            length += self.read(rest, || clock.session_time() > deadline)?;
        }
        Ok(bytes)
    }

    /// Reads what still arrives, without looking at it, until the runtime closes the connection or the limit for that is over.
    pub(crate) fn drain(&mut self) {
        let end = Instant::now() + self.access.limits.stopping_limit;
        let mut buffer = [0; 4_096];
        while Instant::now() < end {
            if !matches!(self.connection.read(&mut buffer, end.saturating_duration_since(Instant::now())), Ok(count) if count > 0) {
                break;
            }
        }
    }
}
