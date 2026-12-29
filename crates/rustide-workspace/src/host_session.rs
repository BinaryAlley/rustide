//! Talking to a started language host: one evaluation request, and its notifications until the response.

use std::io::{BufRead, Write};

use async_channel::Sender;
use rustide_host_protocol::{EvaluateProjectsRequest, EvaluationCompletion, MessageFromHost, MessageToHost};

use crate::{SolutionLoadEvent, WorkspaceError, read_host_message, read_host_ready, write_host_message};

/// Waits for the host's ready notification on `reader`, sends `request` on `writer`, then forwards each project the
/// host reports to `events`, until the host's response ends the request.
///
/// Returns early, without an error, when nobody listens to `events` any more.
pub(crate) fn run_host_session(
    mut reader: impl BufRead,
    mut writer: impl Write,
    request: EvaluateProjectsRequest,
    events: &Sender<SolutionLoadEvent>,
) -> Result<(), WorkspaceError> {
    read_host_ready(&mut reader)?;
    let request_id = request.request_id;
    write_host_message(&mut writer, &MessageToHost::EvaluateProjectsRequest(request))?;
    loop {
        let received = read_host_message(&mut reader)?;
        if received.request_id() != Some(request_id) {
            tracing::warn!(?received, "ignored a host message for another request");
        } else if let MessageFromHost::ProjectEvaluatedNotification(notification) = received {
            let event = SolutionLoadEvent::ProjectEvaluated { project_path: notification.project_path.into(), outcome: notification.outcome };
            if events.send_blocking(event).is_err() {
                return Ok(());
            }
        } else if let MessageFromHost::EvaluateProjectsResponse(response) = received {
            return match response.completion {
                EvaluationCompletion::Completed | EvaluationCompletion::Cancelled => Ok(()),
                EvaluationCompletion::Failed { message } => Err(WorkspaceError::HostFailed { reason: message }),
            };
        } else {
            tracing::warn!(?received, "ignored a host message of another kind");
        }
    }
}
#[cfg(test)]
#[path = "../tests/unit/host_session.rs"]
mod tests;
