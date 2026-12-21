//! The [`MessageToHost`] type.

use crate::{
    BuildOutputTakenNotification, BuildSolutionRequest, CancelRequestNotification, ClassifyRequest, CompletionCommitRequest, CompletionDescriptionRequest,
    CompletionRequest, CountReferencesRequest, DescribeSymbolRequest, DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification,
    EvaluateProjectsRequest, HighlightSymbolRequest, InheritanceMarginRequest, OpenWorkspaceRequest, SourceFilesAddedNotification, SymbolLocationRequest,
    WorkspaceClosedNotification,
};

/// Any message the frontend sends to the host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageToHost {
    /// See [`EvaluateProjectsRequest`].
    EvaluateProjectsRequest(EvaluateProjectsRequest),
    /// See [`CancelRequestNotification`].
    CancelRequestNotification(CancelRequestNotification),
    /// See [`OpenWorkspaceRequest`].
    OpenWorkspaceRequest(OpenWorkspaceRequest),
    /// See [`DocumentOpenedNotification`].
    DocumentOpenedNotification(DocumentOpenedNotification),
    /// See [`DocumentChangedNotification`].
    DocumentChangedNotification(DocumentChangedNotification),
    /// See [`DocumentClosedNotification`].
    DocumentClosedNotification(DocumentClosedNotification),
    /// See [`WorkspaceClosedNotification`].
    WorkspaceClosedNotification(WorkspaceClosedNotification),
    /// See [`SourceFilesAddedNotification`].
    SourceFilesAddedNotification(SourceFilesAddedNotification),
    /// See [`ClassifyRequest`].
    ClassifyRequest(ClassifyRequest),
    /// See [`CompletionRequest`].
    CompletionRequest(CompletionRequest),
    /// See [`CompletionDescriptionRequest`].
    CompletionDescriptionRequest(CompletionDescriptionRequest),
    /// See [`CompletionCommitRequest`].
    CompletionCommitRequest(CompletionCommitRequest),
    /// See [`CountReferencesRequest`].
    CountReferencesRequest(CountReferencesRequest),
    /// See [`HighlightSymbolRequest`].
    HighlightSymbolRequest(HighlightSymbolRequest),
    /// See [`DescribeSymbolRequest`].
    DescribeSymbolRequest(DescribeSymbolRequest),
    /// See [`InheritanceMarginRequest`].
    InheritanceMarginRequest(InheritanceMarginRequest),
    /// See [`SymbolLocationRequest`].
    SymbolLocationRequest(SymbolLocationRequest),
    /// See [`BuildSolutionRequest`].
    BuildSolutionRequest(BuildSolutionRequest),
    /// See [`BuildOutputTakenNotification`].
    BuildOutputTakenNotification(BuildOutputTakenNotification),
}

#[cfg(test)]
#[path = "../tests/unit/message_to_host.rs"]
mod tests;
