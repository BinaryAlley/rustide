//! The [`PendingAnswers`] type.

use std::fmt;

use async_channel::Receiver;
use rustide_host_protocol::{MessageFromHost, RequestId};

use crate::{WorkspaceError, pending_response::ResponseSender};

/// The answers to a request that the host answers with several messages: notifications with what it has so far, and the response behind them. Dropping it
/// before the response has arrived tells the host to cancel the request.
///
/// What arrives is kept until it is asked for. The host has to hold back by itself, as it does until it hears that a batch was taken (FINDREF-026).
pub struct PendingAnswers {
    /// The request's identifier.
    request_id: RequestId,
    /// Where the answers arrive. It ends behind the response.
    answers: Receiver<Result<MessageFromHost, WorkspaceError>>,
    /// Cancels the request unless the response has arrived; taken when it is called.
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

impl PendingAnswers {
    /// Creates the pending answers to the request `request_id`, which `cancel` cancels, and their sending side.
    pub(crate) fn new(request_id: RequestId, cancel: Box<dyn FnOnce() + Send>) -> (Self, ResponseSender) {
        let (sender, answers) = async_channel::unbounded();
        (Self { request_id, answers, cancel: Some(cancel) }, ResponseSender::Several(sender))
    }

    /// Returns the identifier the request was sent with.
    pub const fn request_id(&self) -> RequestId {
        self.request_id
    }

    /// Waits for the next answer. Giving up waiting loses none.
    ///
    /// # Errors
    ///
    /// Returns a [`WorkspaceError`] when the host cannot be started or stops before the response, behind all that arrived until then, and when the response was
    /// given already.
    pub async fn next(&mut self) -> Result<MessageFromHost, WorkspaceError> {
        self.answers.recv().await.unwrap_or_else(|_| Err(WorkspaceError::HostFailed { reason: "no more answers to the request come".to_owned() }))
    }
}

impl fmt::Debug for PendingAnswers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PendingAnswers").field("request_id", &self.request_id).finish_non_exhaustive()
    }
}

impl Drop for PendingAnswers {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/pending_answers.rs"]
mod tests;
