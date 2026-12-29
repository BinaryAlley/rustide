//! The [`MessageFromHost`] type.

use crate::{
    BuildOutputNotification, BuildSolutionResponse, BuildStartedNotification, ClassifyResponse, CompletionCommitResponse, CompletionDescriptionResponse,
    CompletionResponse, CountReferencesResponse, CreateProjectResponse, DeclarationsFoundNotification, DescribeSymbolResponse, DiagnosticsResponse, DiscoverTestsResponse, EvaluateProjectsResponse, FindReferencesResponse, FormatResponse, HighlightSymbolResponse, HostReadyNotification, InheritanceMarginResponse, LanguageKnowledgeChangedNotification, ListDeclarationsResponse, ListProjectKindsResponse, OpenWorkspaceResponse, ParameterInfoResponse, ProjectBuildFinishedNotification, ProjectBuildStartedNotification, ProjectCreationPlannedNotification, ProjectEvaluatedNotification, ProjectPropertiesResponse, QuickActionChangesResponse, QuickActionsResponse, ReadExpressionResponse, ReferencesFoundNotification, RenamePlacesResponse, RenameResponse, RunTestsResponse, SymbolLocationResponse, TestOutputNotification, TestResultsNotification, TestRunStartedNotification, TestsDiscoveredNotification, UnnecessaryCodeResponse,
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
    /// See [`ProjectPropertiesResponse`].
    ProjectPropertiesResponse(ProjectPropertiesResponse),
    /// See [`OpenWorkspaceResponse`].
    OpenWorkspaceResponse(OpenWorkspaceResponse),
    /// See [`LanguageKnowledgeChangedNotification`].
    LanguageKnowledgeChangedNotification(LanguageKnowledgeChangedNotification),
    /// See [`ClassifyResponse`].
    ClassifyResponse(ClassifyResponse),
    /// See [`CompletionResponse`].
    CompletionResponse(CompletionResponse),
    /// See [`CompletionDescriptionResponse`].
    CompletionDescriptionResponse(CompletionDescriptionResponse),
    /// See [`CompletionCommitResponse`].
    CompletionCommitResponse(CompletionCommitResponse),
    /// See [`CountReferencesResponse`].
    CountReferencesResponse(CountReferencesResponse),
    /// See [`HighlightSymbolResponse`].
    HighlightSymbolResponse(HighlightSymbolResponse),
    /// See [`DescribeSymbolResponse`].
    DescribeSymbolResponse(DescribeSymbolResponse),
    /// See [`ParameterInfoResponse`].
    ParameterInfoResponse(ParameterInfoResponse),
    /// See [`InheritanceMarginResponse`].
    InheritanceMarginResponse(InheritanceMarginResponse),
    /// See [`SymbolLocationResponse`].
    SymbolLocationResponse(SymbolLocationResponse),
    /// See [`ReferencesFoundNotification`].
    ReferencesFoundNotification(ReferencesFoundNotification),
    /// See [`FindReferencesResponse`].
    FindReferencesResponse(FindReferencesResponse),
    /// See [`DeclarationsFoundNotification`].
    DeclarationsFoundNotification(DeclarationsFoundNotification),
    /// See [`ListDeclarationsResponse`].
    ListDeclarationsResponse(ListDeclarationsResponse),
    /// See [`UnnecessaryCodeResponse`].
    UnnecessaryCodeResponse(UnnecessaryCodeResponse),
    /// See [`DiagnosticsResponse`].
    DiagnosticsResponse(DiagnosticsResponse),
    /// See [`QuickActionsResponse`].
    QuickActionsResponse(QuickActionsResponse),
    /// See [`QuickActionChangesResponse`].
    QuickActionChangesResponse(QuickActionChangesResponse),
    /// See [`RenamePlacesResponse`].
    RenamePlacesResponse(RenamePlacesResponse),
    /// See [`RenameResponse`].
    RenameResponse(RenameResponse),
    /// See [`ReadExpressionResponse`].
    ReadExpressionResponse(ReadExpressionResponse),
    /// See [`FormatResponse`].
    FormatResponse(FormatResponse),
    /// See [`BuildStartedNotification`].
    BuildStartedNotification(BuildStartedNotification),
    /// See [`ProjectBuildStartedNotification`].
    ProjectBuildStartedNotification(ProjectBuildStartedNotification),
    /// See [`BuildOutputNotification`].
    BuildOutputNotification(BuildOutputNotification),
    /// See [`ProjectBuildFinishedNotification`].
    ProjectBuildFinishedNotification(ProjectBuildFinishedNotification),
    /// See [`BuildSolutionResponse`].
    BuildSolutionResponse(BuildSolutionResponse),
    /// See [`TestsDiscoveredNotification`].
    TestsDiscoveredNotification(TestsDiscoveredNotification),
    /// See [`TestRunStartedNotification`].
    TestRunStartedNotification(TestRunStartedNotification),
    /// See [`TestResultsNotification`].
    TestResultsNotification(TestResultsNotification),
    /// See [`TestOutputNotification`].
    TestOutputNotification(TestOutputNotification),
    /// See [`DiscoverTestsResponse`].
    DiscoverTestsResponse(DiscoverTestsResponse),
    /// See [`RunTestsResponse`].
    RunTestsResponse(RunTestsResponse),
    /// See [`ListProjectKindsResponse`].
    ListProjectKindsResponse(ListProjectKindsResponse),
    /// See [`ProjectCreationPlannedNotification`].
    ProjectCreationPlannedNotification(ProjectCreationPlannedNotification),
    /// See [`CreateProjectResponse`].
    CreateProjectResponse(CreateProjectResponse),
}

#[cfg(test)]
#[path = "../tests/unit/message_from_host.rs"]
mod tests;
