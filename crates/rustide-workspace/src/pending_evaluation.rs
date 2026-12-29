//! The [`PendingEvaluation`] type.

use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use rustide_host_protocol::{EvaluationCompletion, MessageFromHost, ProjectEvaluationOutcome};

use crate::{PendingResponse, WorkspaceError};

/// What evaluating one project produced, or why there is no answer, once the host has it. Dropping it before it is ready tells the host to cancel the request.
#[derive(Debug)]
pub struct PendingEvaluation(PendingResponse);

impl PendingEvaluation {
    /// Creates the pending result of `request`, which asks the host to evaluate one project.
    pub(crate) const fn new(request: PendingResponse) -> Self {
        Self(request)
    }
}

impl Future for PendingEvaluation {
    type Output = Result<ProjectEvaluationOutcome, WorkspaceError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(context).map(|answered| {
            let answer = answered?;
            if let MessageFromHost::ProjectEvaluatedNotification(notification) = answer {
                Ok(notification.outcome)
            } else if let MessageFromHost::EvaluateProjectsResponse(response) = answer {
                Err(WorkspaceError::HostFailed {
                    reason: match response.completion {
                        EvaluationCompletion::Failed { message } => message,
                        EvaluationCompletion::Completed | EvaluationCompletion::Cancelled => "it did not report the project".to_owned(),
                    },
                })
            } else {
                tracing::warn!(?answer, "the language host answered an evaluation with another message");
                Err(WorkspaceError::HostFailed { reason: "it gave an answer of another kind".to_owned() })
            }
        })
    }
}
