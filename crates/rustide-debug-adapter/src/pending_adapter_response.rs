//! The [`PendingAdapterResponse`] type.

use std::{
    fmt,
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use futures_channel::oneshot;

use crate::{AdapterResponse, DebugAdapterError};

/// The answer to a request sent through a [`crate::DebugAdapterClient`]: the debugger's response, or why there is none.
/// Dropping it before it is ready tells the debugger to cancel the request (DEBUGRUN-027).
pub struct PendingAdapterResponse {
    /// The sequence number the request was sent with.
    sequence: u64,
    /// Where the answer arrives.
    answer: oneshot::Receiver<Result<AdapterResponse, DebugAdapterError>>,
    /// Cancels the request; taken once the answer arrived.
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

/// The sending side of a [`PendingAdapterResponse`], kept by the client until the answer is known.
pub(crate) struct AdapterResponseSender(oneshot::Sender<Result<AdapterResponse, DebugAdapterError>>);

impl PendingAdapterResponse {
    /// Creates the pending response of the request sent as `sequence`, which `cancel` cancels, and its sending side.
    pub(crate) fn new(sequence: u64, cancel: Box<dyn FnOnce() + Send>) -> (Self, AdapterResponseSender) {
        let (sender, answer) = oneshot::channel();
        (Self { sequence, answer, cancel: Some(cancel) }, AdapterResponseSender(sender))
    }

    /// Returns the sequence number the request was sent with.
    pub const fn sequence(&self) -> u64 {
        self.sequence
    }
}

impl fmt::Debug for PendingAdapterResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PendingAdapterResponse").field("sequence", &self.sequence).finish_non_exhaustive()
    }
}

impl Future for PendingAdapterResponse {
    type Output = Result<AdapterResponse, DebugAdapterError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let answer = Pin::new(&mut self.answer).poll(context);
        let Poll::Ready(answer) = answer else { return Poll::Pending };
        self.cancel = None;
        Poll::Ready(answer.unwrap_or_else(|_| Err(DebugAdapterError::AdapterStopped { reason: "the debugger's client stopped".to_owned() })))
    }
}

impl Drop for PendingAdapterResponse {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

impl AdapterResponseSender {
    /// Answers the request with the debugger's `response`.
    pub(crate) fn succeed(self, response: AdapterResponse) {
        if self.0.send(Ok(response)).is_err() {
            tracing::debug!("a response arrived after its request was dropped");
        }
    }

    /// Answers the request with `error`.
    pub(crate) fn fail(self, error: DebugAdapterError) {
        if self.0.send(Err(error)).is_err() {
            tracing::debug!("a request failed after it was dropped");
        }
    }
}

impl fmt::Debug for AdapterResponseSender {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("AdapterResponseSender").finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/pending_adapter_response.rs"]
mod tests;
