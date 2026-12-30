//! The [`MessageFromHost`] type.

use crate::{
    BuildOutputNotification, BuildSolutionResponse, BuildStartedNotification, CheckPackagesResponse, ClassifyResponse, CompletionCommitResponse,
    CompletionDescriptionResponse, CompletionResponse, CountReferencesResponse, CreateProjectResponse, DeclarationsFoundNotification, DescribePackageResponse,
    DescribeSymbolResponse, DiagnosticsResponse, DiscoverTestsResponse, DumpReadProgressNotification, EvaluateProjectsResponse, FindCallersResponse,
    FindReferencesResponse, FormatResponse, HighlightSymbolResponse, HostReadyNotification, InheritanceMarginResponse, LanguageKnowledgeChangedNotification,
    ListDeclarationsResponse, ListInstalledPackagesResponse, ListPackageFilesResponse, ListPackageSourcesResponse, ListPackageVersionsResponse,
    ListProjectKindsResponse, OpenWorkspaceResponse, OrganizeUsingsResponse, ParameterInfoResponse, PreparePackageChangeResponse,
    ProjectBuildFinishedNotification, ProjectBuildStartedNotification, ProjectCreationPlannedNotification, ProjectEvaluatedNotification,
    ProjectPropertiesResponse, QuickActionChangesResponse, QuickActionsResponse, ReadDumpResponse, ReadExpressionResponse, ReadPackageIconResponse,
    ReadPackageTextResponse, ReferencesFoundNotification, RenamePlacesResponse, RenameResponse, RequestId, RunTestsResponse, SearchPackagesResponse,
    SymbolLocationResponse, TestOutputNotification, TestResultsNotification, TestRunStartedNotification, TestsCollectedNotification,
    TestsDiscoveredNotification, UnnecessaryCodeResponse,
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
    /// See [`FindCallersResponse`].
    FindCallersResponse(FindCallersResponse),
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
    /// See [`OrganizeUsingsResponse`].
    OrganizeUsingsResponse(OrganizeUsingsResponse),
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
    /// See [`TestsCollectedNotification`].
    TestsCollectedNotification(TestsCollectedNotification),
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
    /// See [`ListPackageSourcesResponse`].
    ListPackageSourcesResponse(ListPackageSourcesResponse),
    /// See [`ListPackageFilesResponse`].
    ListPackageFilesResponse(ListPackageFilesResponse),
    /// See [`SearchPackagesResponse`].
    SearchPackagesResponse(SearchPackagesResponse),
    /// See [`ListInstalledPackagesResponse`].
    ListInstalledPackagesResponse(ListInstalledPackagesResponse),
    /// See [`CheckPackagesResponse`].
    CheckPackagesResponse(CheckPackagesResponse),
    /// See [`ListPackageVersionsResponse`].
    ListPackageVersionsResponse(ListPackageVersionsResponse),
    /// See [`DescribePackageResponse`].
    DescribePackageResponse(DescribePackageResponse),
    /// See [`ReadPackageTextResponse`].
    ReadPackageTextResponse(ReadPackageTextResponse),
    /// See [`ReadPackageIconResponse`].
    ReadPackageIconResponse(ReadPackageIconResponse),
    /// See [`PreparePackageChangeResponse`].
    PreparePackageChangeResponse(PreparePackageChangeResponse),
    /// See [`DumpReadProgressNotification`].
    DumpReadProgressNotification(DumpReadProgressNotification),
    /// See [`ReadDumpResponse`].
    ReadDumpResponse(ReadDumpResponse),
}

impl MessageFromHost {
    /// Returns the request that this message is about, or `None` when it is about none.
    pub const fn request_id(&self) -> Option<RequestId> {
        match self {
            Self::ProjectEvaluatedNotification(message) => Some(message.request_id),
            Self::EvaluateProjectsResponse(message) => Some(message.request_id),
            Self::ProjectPropertiesResponse(message) => Some(message.request_id),
            Self::OpenWorkspaceResponse(message) => Some(message.request_id),
            Self::ClassifyResponse(message) => Some(message.request_id),
            Self::CompletionResponse(message) => Some(message.request_id),
            Self::CompletionDescriptionResponse(message) => Some(message.request_id),
            Self::CompletionCommitResponse(message) => Some(message.request_id),
            Self::CountReferencesResponse(message) => Some(message.request_id),
            Self::FindCallersResponse(message) => Some(message.request_id),
            Self::HighlightSymbolResponse(message) => Some(message.request_id),
            Self::DescribeSymbolResponse(message) => Some(message.request_id),
            Self::ParameterInfoResponse(message) => Some(message.request_id),
            Self::InheritanceMarginResponse(message) => Some(message.request_id),
            Self::SymbolLocationResponse(message) => Some(message.request_id),
            Self::ReferencesFoundNotification(message) => Some(message.request_id),
            Self::FindReferencesResponse(message) => Some(message.request_id),
            Self::DeclarationsFoundNotification(message) => Some(message.request_id),
            Self::ListDeclarationsResponse(message) => Some(message.request_id),
            Self::UnnecessaryCodeResponse(message) => Some(message.request_id),
            Self::DiagnosticsResponse(message) => Some(message.request_id),
            Self::QuickActionsResponse(message) => Some(message.request_id),
            Self::QuickActionChangesResponse(message) => Some(message.request_id),
            Self::RenamePlacesResponse(message) => Some(message.request_id),
            Self::RenameResponse(message) => Some(message.request_id),
            Self::ReadExpressionResponse(message) => Some(message.request_id),
            Self::FormatResponse(message) => Some(message.request_id),
            Self::OrganizeUsingsResponse(message) => Some(message.request_id),
            Self::BuildStartedNotification(message) => Some(message.request_id),
            Self::ProjectBuildStartedNotification(message) => Some(message.request_id),
            Self::BuildOutputNotification(message) => Some(message.request_id),
            Self::ProjectBuildFinishedNotification(message) => Some(message.request_id),
            Self::BuildSolutionResponse(message) => Some(message.request_id),
            Self::TestsDiscoveredNotification(message) => Some(message.request_id),
            Self::TestRunStartedNotification(message) => Some(message.request_id),
            Self::TestResultsNotification(message) => Some(message.request_id),
            Self::TestOutputNotification(message) => Some(message.request_id),
            Self::TestsCollectedNotification(message) => Some(message.request_id),
            Self::DiscoverTestsResponse(message) => Some(message.request_id),
            Self::RunTestsResponse(message) => Some(message.request_id),
            Self::ListProjectKindsResponse(message) => Some(message.request_id),
            Self::ProjectCreationPlannedNotification(message) => Some(message.request_id),
            Self::CreateProjectResponse(message) => Some(message.request_id),
            Self::ListPackageSourcesResponse(message) => Some(message.request_id),
            Self::ListPackageFilesResponse(message) => Some(message.request_id),
            Self::SearchPackagesResponse(message) => Some(message.request_id),
            Self::ListInstalledPackagesResponse(message) => Some(message.request_id),
            Self::CheckPackagesResponse(message) => Some(message.request_id),
            Self::ListPackageVersionsResponse(message) => Some(message.request_id),
            Self::DescribePackageResponse(message) => Some(message.request_id),
            Self::ReadPackageTextResponse(message) => Some(message.request_id),
            Self::ReadPackageIconResponse(message) => Some(message.request_id),
            Self::PreparePackageChangeResponse(message) => Some(message.request_id),
            Self::DumpReadProgressNotification(message) => Some(message.request_id),
            Self::ReadDumpResponse(message) => Some(message.request_id),
            Self::HostReadyNotification(_) | Self::LanguageKnowledgeChangedNotification(_) => None,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/message_from_host.rs"]
mod tests;
