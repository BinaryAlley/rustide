//! The [`PendingResponse`] type.

use std::{
    fmt,
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use futures_channel::oneshot;
use rustide_host_protocol::{MessageFromHost, RequestId};

use crate::WorkspaceError;

/// The answer to a request sent through a [`crate::LanguageHostClient`]: the host's response, or why there is none.
/// Dropping it before it is ready tells the host to cancel the request.
pub struct PendingResponse {
    /// The request's identifier.
    request_id: RequestId,
    /// Where the answer arrives.
    answer: oneshot::Receiver<Result<MessageFromHost, WorkspaceError>>,
    /// Cancels the request; taken once the answer arrived.
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

/// The sending side of a [`PendingResponse`], kept by the client until the answer is known.
pub(crate) struct ResponseSender(oneshot::Sender<Result<MessageFromHost, WorkspaceError>>);

impl PendingResponse {
    /// Creates the pending response of the request `request_id`, which `cancel` cancels, and its sending side.
    pub(crate) fn new(request_id: RequestId, cancel: Box<dyn FnOnce() + Send>) -> (Self, ResponseSender) {
        let (sender, answer) = oneshot::channel();
        (Self { request_id, answer, cancel: Some(cancel) }, ResponseSender(sender))
    }

    /// Returns the identifier the request was sent with.
    pub const fn request_id(&self) -> RequestId {
        self.request_id
    }
}

impl fmt::Debug for PendingResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PendingResponse").field("request_id", &self.request_id).finish_non_exhaustive()
    }
}

impl Future for PendingResponse {
    type Output = Result<MessageFromHost, WorkspaceError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let answer = Pin::new(&mut self.answer).poll(context);
        let Poll::Ready(answer) = answer else { return Poll::Pending };
        self.cancel = None;
        Poll::Ready(answer.unwrap_or_else(|_| Err(WorkspaceError::HostFailed { reason: "the language host client stopped".to_owned() })))
    }
}

impl Drop for PendingResponse {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

impl ResponseSender {
    /// Answers the request with the host's `response`.
    pub(crate) fn succeed(self, response: MessageFromHost) {
        if self.0.send(Ok(response)).is_err() {
            tracing::debug!("a response arrived after its request was dropped");
        }
    }

    /// Answers the request with `error`.
    pub(crate) fn fail(self, error: WorkspaceError) {
        if self.0.send(Err(error)).is_err() {
            tracing::debug!("a request failed after it was dropped");
        }
    }
}

impl fmt::Debug for ResponseSender {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ResponseSender").finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/pending_response.rs"]
mod tests;
