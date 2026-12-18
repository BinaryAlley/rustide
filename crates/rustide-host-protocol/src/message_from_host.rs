//! The [`MessageFromHost`] type.

use crate::{
    ClassifyResponse, CompletionCommitResponse, CompletionDescriptionResponse, CompletionResponse, EvaluateProjectsResponse, HostReadyNotification,
    OpenWorkspaceResponse, ProjectEvaluatedNotification,
};

/// Any message the host sends to the frontend.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageFromHost {
    /// See [`HostReadyNotification`].
    HostReadyNotification(HostReadyNotification),
    /// See [`ProjectEvaluatedNotification`].
    ProjectEvaluatedNotification(ProjectEvaluatedNotification),
    /// See [`EvaluateProjectsResponse`].
    EvaluateProjectsResponse(EvaluateProjectsResponse),
    /// See [`OpenWorkspaceResponse`].
    OpenWorkspaceResponse(OpenWorkspaceResponse),
    /// See [`ClassifyResponse`].
    ClassifyResponse(ClassifyResponse),
    /// See [`CompletionResponse`].
    CompletionResponse(CompletionResponse),
    /// See [`CompletionDescriptionResponse`].
    CompletionDescriptionResponse(CompletionDescriptionResponse),
    /// See [`CompletionCommitResponse`].
    CompletionCommitResponse(CompletionCommitResponse),
}

#[cfg(test)]
#[path = "../tests/unit/message_from_host.rs"]
mod tests;
