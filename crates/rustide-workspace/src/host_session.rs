//! Talking to a started language host: one evaluation request, and its notifications until the response.

use std::io::{BufRead, Write};

use async_channel::Sender;
use rustide_host_protocol::{
    EvaluateProjectsRequest, EvaluationCompletion, MessageFromHost, MessageToHost, PROTOCOL_VERSION, decode_message_from_host, encode_message_line,
};

use crate::{SolutionLoadEvent, WorkspaceError};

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
    match read_message(&mut reader)? {
        MessageFromHost::HostReadyNotification(ready) if ready.protocol_version == PROTOCOL_VERSION => {}
        MessageFromHost::HostReadyNotification(ready) => {
            return Err(host_failed(&format!("the host speaks protocol version {} instead of {PROTOCOL_VERSION}", ready.protocol_version)));
        }
        MessageFromHost::ProjectEvaluatedNotification(_)
        | MessageFromHost::EvaluateProjectsResponse(_)
        | MessageFromHost::OpenWorkspaceResponse(_)
        | MessageFromHost::ClassifyResponse(_)
        | MessageFromHost::CompletionResponse(_)
        | MessageFromHost::CompletionDescriptionResponse(_)
        | MessageFromHost::CompletionCommitResponse(_)
        | MessageFromHost::BuildStartedNotification(_)
        | MessageFromHost::ProjectBuildStartedNotification(_)
        | MessageFromHost::BuildOutputNotification(_)
        | MessageFromHost::ProjectBuildFinishedNotification(_)
        | MessageFromHost::BuildSolutionResponse(_) => {
            return Err(host_failed("the host did not start with its ready notification"));
        }
    }
    let request_id = request.request_id;
    let line = encode_message_line(&MessageToHost::EvaluateProjectsRequest(request)).map_err(|error| host_failed(&error.to_string()))?;
    writer.write_all(line.as_bytes()).and_then(|()| writer.flush()).map_err(|error| host_failed(&format!("cannot write to the host: {error}")))?;
    loop {
        match read_message(&mut reader)? {
            MessageFromHost::ProjectEvaluatedNotification(notification) if notification.request_id == request_id => {
                let event = SolutionLoadEvent::ProjectEvaluated { project_path: notification.project_path.into(), outcome: notification.outcome };
                if events.send_blocking(event).is_err() {
                    return Ok(());
                }
            }
            MessageFromHost::EvaluateProjectsResponse(response) if response.request_id == request_id => {
                return match response.completion {
                    EvaluationCompletion::Completed | EvaluationCompletion::Cancelled => Ok(()),
                    EvaluationCompletion::Failed { message } => Err(host_failed(&message)),
                };
            }
            other @ (MessageFromHost::HostReadyNotification(_)
            | MessageFromHost::ProjectEvaluatedNotification(_)
            | MessageFromHost::EvaluateProjectsResponse(_)
            | MessageFromHost::OpenWorkspaceResponse(_)
            | MessageFromHost::ClassifyResponse(_)
            | MessageFromHost::CompletionResponse(_)
            | MessageFromHost::CompletionDescriptionResponse(_)
            | MessageFromHost::CompletionCommitResponse(_)
            | MessageFromHost::BuildStartedNotification(_)
            | MessageFromHost::ProjectBuildStartedNotification(_)
            | MessageFromHost::BuildOutputNotification(_)
            | MessageFromHost::ProjectBuildFinishedNotification(_)
            | MessageFromHost::BuildSolutionResponse(_)) => {
                tracing::warn!(?other, "ignored a host message for another request");
            }
        }
    }
}

/// Reads the next message from the host.
fn read_message(reader: &mut impl BufRead) -> Result<MessageFromHost, WorkspaceError> {
    let mut line = String::new();
    let byte_count = reader.read_line(&mut line).map_err(|error| host_failed(&format!("cannot read from the host: {error}")))?;
    if byte_count == 0 {
        return Err(host_failed("the host exited before it finished"));
    }
    decode_message_from_host(&line).map_err(|error| host_failed(&error.to_string()))
}

/// Returns a [`WorkspaceError::HostFailed`] with `reason`.
fn host_failed(reason: &str) -> WorkspaceError {
    WorkspaceError::HostFailed { reason: reason.to_owned() }
}

#[cfg(test)]
#[path = "../tests/unit/host_session.rs"]
mod tests;
