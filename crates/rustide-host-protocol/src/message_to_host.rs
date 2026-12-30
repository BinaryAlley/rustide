//! The [`MessageToHost`] type.

use crate::{
    BuildOutputTakenNotification, BuildSolutionRequest, CancelRequestNotification, CheckPackagesRequest, ClassifyRequest, CompletionCommitRequest,
    CompletionDescriptionRequest, CompletionRequest, CountReferencesRequest, CreateProjectRequest, DeclarationsTakenNotification, DescribePackageRequest,
    DescribeSymbolRequest, DiagnosticsRequest, DiscoverTestsRequest, DocumentChangedNotification, DocumentClosedNotification, DocumentOpenedNotification,
    EvaluateProjectsRequest, FindCallersRequest, FindReferencesRequest, FormatRequest, HighlightSymbolRequest, InheritanceMarginRequest,
    ListDeclarationsRequest, ListInstalledPackagesRequest, ListPackageFilesRequest, ListPackageSourcesRequest, ListPackageVersionsRequest,
    ListProjectKindsRequest, OpenWorkspaceRequest, OrganizeUsingsRequest, ParameterInfoRequest, PreparePackageChangeRequest, ProjectPropertiesRequest,
    QuickActionChangesRequest, QuickActionsRequest, ReadDumpRequest, ReadExpressionRequest, ReadPackageIconRequest, ReadPackageTextRequest,
    ReferencesTakenNotification, RenamePlacesRequest, RenameRequest, RunTestsRequest, SearchPackagesRequest, SourceFilesAddedNotification,
    SourceFilesChangedNotification, SymbolLocationRequest, UnnecessaryCodeRequest, UseTestCollectorsNotification, WorkspaceClosedNotification,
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
    /// See [`FindCallersRequest`].
    FindCallersRequest(FindCallersRequest),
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
    /// See [`OrganizeUsingsRequest`].
    OrganizeUsingsRequest(OrganizeUsingsRequest),
    /// See [`BuildSolutionRequest`].
    BuildSolutionRequest(BuildSolutionRequest),
    /// See [`BuildOutputTakenNotification`].
    BuildOutputTakenNotification(BuildOutputTakenNotification),
    /// See [`DiscoverTestsRequest`].
    DiscoverTestsRequest(DiscoverTestsRequest),
    /// See [`RunTestsRequest`].
    RunTestsRequest(RunTestsRequest),
    /// See [`UseTestCollectorsNotification`].
    UseTestCollectorsNotification(UseTestCollectorsNotification),
    /// See [`ListProjectKindsRequest`].
    ListProjectKindsRequest(ListProjectKindsRequest),
    /// See [`CreateProjectRequest`].
    CreateProjectRequest(CreateProjectRequest),
    /// See [`ListPackageSourcesRequest`].
    ListPackageSourcesRequest(ListPackageSourcesRequest),
    /// See [`ListPackageFilesRequest`].
    ListPackageFilesRequest(ListPackageFilesRequest),
    /// See [`SearchPackagesRequest`].
    SearchPackagesRequest(SearchPackagesRequest),
    /// See [`ListInstalledPackagesRequest`].
    ListInstalledPackagesRequest(ListInstalledPackagesRequest),
    /// See [`CheckPackagesRequest`].
    CheckPackagesRequest(CheckPackagesRequest),
    /// See [`ListPackageVersionsRequest`].
    ListPackageVersionsRequest(ListPackageVersionsRequest),
    /// See [`DescribePackageRequest`].
    DescribePackageRequest(DescribePackageRequest),
    /// See [`ReadPackageTextRequest`].
    ReadPackageTextRequest(ReadPackageTextRequest),
    /// See [`ReadPackageIconRequest`].
    ReadPackageIconRequest(ReadPackageIconRequest),
    /// See [`PreparePackageChangeRequest`].
    PreparePackageChangeRequest(PreparePackageChangeRequest),
    /// See [`ReadDumpRequest`].
    ReadDumpRequest(ReadDumpRequest),
}

#[cfg(test)]
#[path = "../tests/unit/message_to_host.rs"]
mod tests;
