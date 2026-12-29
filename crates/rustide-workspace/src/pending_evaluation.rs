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
        Pin::new(&mut self.0).poll(context).map(|answer| match answer? {
            MessageFromHost::ProjectEvaluatedNotification(notification) => Ok(notification.outcome),
            MessageFromHost::EvaluateProjectsResponse(response) => Err(WorkspaceError::HostFailed {
                reason: match response.completion {
                    EvaluationCompletion::Failed { message } => message,
                    EvaluationCompletion::Completed | EvaluationCompletion::Cancelled => "it did not report the project".to_owned(),
                },
            }),
            other @ (MessageFromHost::HostReadyNotification(_)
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
            | MessageFromHost::ListPackageSourcesResponse(_)
            | MessageFromHost::SearchPackagesResponse(_)
            | MessageFromHost::ListInstalledPackagesResponse(_)
            | MessageFromHost::CheckPackagesResponse(_)
            | MessageFromHost::ListPackageVersionsResponse(_)
            | MessageFromHost::DescribePackageResponse(_)
            | MessageFromHost::ReadPackageTextResponse(_)
            | MessageFromHost::ReadPackageIconResponse(_)
            | MessageFromHost::PreparePackageChangeResponse(_)
            | MessageFromHost::CreateProjectResponse(_)) => {
                tracing::warn!(?other, "the language host answered an evaluation with another message");
                Err(WorkspaceError::HostFailed { reason: "it gave an answer of another kind".to_owned() })
            }
        })
    }
}
