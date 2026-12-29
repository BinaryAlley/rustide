//! The [`MessageToHost`] type.

use crate::{
    BuildOutputTakenNotification, BuildSolutionRequest, CancelRequestNotification, ClassifyRequest, CompletionCommitRequest, CompletionDescriptionRequest,
    CompletionRequest, CountReferencesRequest, CreateProjectRequest, DeclarationsTakenNotification, DescribeSymbolRequest, DiagnosticsRequest, DiscoverTestsRequest, DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification, EvaluateProjectsRequest, FindReferencesRequest, FormatRequest, HighlightSymbolRequest, InheritanceMarginRequest, ListDeclarationsRequest, ListProjectKindsRequest, OpenWorkspaceRequest, ParameterInfoRequest, ProjectPropertiesRequest, QuickActionChangesRequest, QuickActionsRequest, ReadExpressionRequest, ReferencesTakenNotification, RenamePlacesRequest, RenameRequest, RunTestsRequest, SourceFilesAddedNotification, SourceFilesChangedNotification, SymbolLocationRequest, UnnecessaryCodeRequest, WorkspaceClosedNotification,
};

/// Any message the frontend sends to the host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", content = "body", rename_all = "camelCase", deny_unknown_fields)]
pub enum MessageToHost {
    /// See [`EvaluateProjectsRequest`].
    EvaluateProjectsRequest(EvaluateProjectsRequest),
    /// See [`ProjectPropertiesRequest`].
    ProjectPropertiesRequest(ProjectPropertiesRequest),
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
    /// See [`SourceFilesChangedNotification`].
    SourceFilesChangedNotification(SourceFilesChangedNotification),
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
    /// See [`ParameterInfoRequest`].
    ParameterInfoRequest(ParameterInfoRequest),
    /// See [`InheritanceMarginRequest`].
    InheritanceMarginRequest(InheritanceMarginRequest),
    /// See [`SymbolLocationRequest`].
    SymbolLocationRequest(SymbolLocationRequest),
    /// See [`FindReferencesRequest`].
    FindReferencesRequest(FindReferencesRequest),
    /// See [`ReferencesTakenNotification`].
    ReferencesTakenNotification(ReferencesTakenNotification),
    /// See [`ListDeclarationsRequest`].
    ListDeclarationsRequest(ListDeclarationsRequest),
    /// See [`DeclarationsTakenNotification`].
    DeclarationsTakenNotification(DeclarationsTakenNotification),
    /// See [`UnnecessaryCodeRequest`].
    UnnecessaryCodeRequest(UnnecessaryCodeRequest),
    /// See [`DiagnosticsRequest`].
    DiagnosticsRequest(DiagnosticsRequest),
    /// See [`QuickActionsRequest`].
    QuickActionsRequest(QuickActionsRequest),
    /// See [`QuickActionChangesRequest`].
    QuickActionChangesRequest(QuickActionChangesRequest),
    /// See [`RenamePlacesRequest`].
    RenamePlacesRequest(RenamePlacesRequest),
    /// See [`RenameRequest`].
    RenameRequest(RenameRequest),
    /// See [`ReadExpressionRequest`].
    ReadExpressionRequest(ReadExpressionRequest),
    /// See [`FormatRequest`].
    FormatRequest(FormatRequest),
    /// See [`BuildSolutionRequest`].
    BuildSolutionRequest(BuildSolutionRequest),
    /// See [`BuildOutputTakenNotification`].
    BuildOutputTakenNotification(BuildOutputTakenNotification),
    /// See [`DiscoverTestsRequest`].
    DiscoverTestsRequest(DiscoverTestsRequest),
    /// See [`RunTestsRequest`].
    RunTestsRequest(RunTestsRequest),
    /// See [`ListProjectKindsRequest`].
    ListProjectKindsRequest(ListProjectKindsRequest),
    /// See [`CreateProjectRequest`].
    CreateProjectRequest(CreateProjectRequest),
}

#[cfg(test)]
#[path = "../tests/unit/message_to_host.rs"]
mod tests;
