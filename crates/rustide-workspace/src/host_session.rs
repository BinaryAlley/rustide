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
        match read_host_message(&mut reader)? {
            MessageFromHost::ProjectEvaluatedNotification(notification) if notification.request_id == request_id => {
                let event = SolutionLoadEvent::ProjectEvaluated { project_path: notification.project_path.into(), outcome: notification.outcome };
                if events.send_blocking(event).is_err() {
                    return Ok(());
                }
            }
            MessageFromHost::EvaluateProjectsResponse(response) if response.request_id == request_id => {
                return match response.completion {
                    EvaluationCompletion::Completed | EvaluationCompletion::Cancelled => Ok(()),
                    EvaluationCompletion::Failed { message } => Err(WorkspaceError::HostFailed { reason: message }),
                };
            }
            other @ (MessageFromHost::HostReadyNotification(_)
            | MessageFromHost::ProjectEvaluatedNotification(_)
            | MessageFromHost::EvaluateProjectsResponse(_)
            | MessageFromHost::ProjectPropertiesResponse(_)
            | MessageFromHost::OpenWorkspaceResponse(_)
            | MessageFromHost::LanguageKnowledgeChangedNotification(_)
            | MessageFromHost::ClassifyResponse(_)
            | MessageFromHost::CompletionResponse(_)
            | MessageFromHost::CompletionDescriptionResponse(_)
            | MessageFromHost::CompletionCommitResponse(_)
            | MessageFromHost::CountReferencesResponse(_)
            | MessageFromHost::HighlightSymbolResponse(_)
            | MessageFromHost::DescribeSymbolResponse(_)
            | MessageFromHost::ParameterInfoResponse(_)
            | MessageFromHost::InheritanceMarginResponse(_)
            | MessageFromHost::SymbolLocationResponse(_)
            | MessageFromHost::ReferencesFoundNotification(_)
            | MessageFromHost::FindReferencesResponse(_)
            | MessageFromHost::DeclarationsFoundNotification(_)
            | MessageFromHost::ListDeclarationsResponse(_)
            | MessageFromHost::UnnecessaryCodeResponse(_)
            | MessageFromHost::DiagnosticsResponse(_)
            | MessageFromHost::QuickActionsResponse(_)
            | MessageFromHost::QuickActionChangesResponse(_)
            | MessageFromHost::RenamePlacesResponse(_)
            | MessageFromHost::RenameResponse(_)
            | MessageFromHost::ReadExpressionResponse(_)
            | MessageFromHost::FormatResponse(_)
            | MessageFromHost::BuildStartedNotification(_)
            | MessageFromHost::ProjectBuildStartedNotification(_)
            | MessageFromHost::BuildOutputNotification(_)
            | MessageFromHost::ProjectBuildFinishedNotification(_)
            | MessageFromHost::BuildSolutionResponse(_)
            | MessageFromHost::TestsDiscoveredNotification(_)
            | MessageFromHost::TestRunStartedNotification(_)
            | MessageFromHost::TestResultsNotification(_)
            | MessageFromHost::TestOutputNotification(_)
            | MessageFromHost::DiscoverTestsResponse(_)
            | MessageFromHost::RunTestsResponse(_)
            | MessageFromHost::ListProjectKindsResponse(_)
            | MessageFromHost::ProjectCreationPlannedNotification(_)
            | MessageFromHost::CreateProjectResponse(_)) => {
                tracing::warn!(?other, "ignored a host message for another request");
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/host_session.rs"]
mod tests;
