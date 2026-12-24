using System.Text.Json;
using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>
/// The JSON shape of every message body, matching <c>rustide-host-protocol</c>: camelCase names, absent values written as
/// <c>null</c>, and incoming bodies rejected when they have unknown, missing, duplicate or <c>null</c> fields.
/// </summary>
[JsonSourceGenerationOptions(
    PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase,
    DefaultIgnoreCondition = JsonIgnoreCondition.Never,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
    RespectNullableAnnotations = true,
    RespectRequiredConstructorParameters = true,
    AllowOutOfOrderMetadataProperties = true,
    AllowDuplicateProperties = false,
    NumberHandling = JsonNumberHandling.Strict)]
[JsonSerializable(typeof(HostReadyNotification))]
[JsonSerializable(typeof(ProjectEvaluatedNotification))]
[JsonSerializable(typeof(EvaluateProjectsResponse))]
[JsonSerializable(typeof(EvaluateProjectsRequest))]
[JsonSerializable(typeof(CancelRequestNotification))]
[JsonSerializable(typeof(OpenWorkspaceRequest))]
[JsonSerializable(typeof(OpenWorkspaceResponse))]
[JsonSerializable(typeof(LanguageKnowledgeChangedNotification))]
[JsonSerializable(typeof(WorkspaceClosedNotification))]
[JsonSerializable(typeof(DocumentOpenedNotification))]
[JsonSerializable(typeof(DocumentChangedNotification))]
[JsonSerializable(typeof(DocumentClosedNotification))]
[JsonSerializable(typeof(SourceFilesAddedNotification))]
[JsonSerializable(typeof(ClassifyRequest))]
[JsonSerializable(typeof(ClassifyResponse))]
[JsonSerializable(typeof(CompletionRequest))]
[JsonSerializable(typeof(CompletionResponse))]
[JsonSerializable(typeof(CompletionDescriptionRequest))]
[JsonSerializable(typeof(CompletionDescriptionResponse))]
[JsonSerializable(typeof(CompletionCommitRequest))]
[JsonSerializable(typeof(CompletionCommitResponse))]
[JsonSerializable(typeof(CountReferencesRequest))]
[JsonSerializable(typeof(CountReferencesResponse))]
[JsonSerializable(typeof(HighlightSymbolRequest))]
[JsonSerializable(typeof(HighlightSymbolResponse))]
[JsonSerializable(typeof(DescribeSymbolRequest))]
[JsonSerializable(typeof(DescribeSymbolResponse))]
    [JsonSerializable(typeof(InheritanceMarginRequest))]
    [JsonSerializable(typeof(InheritanceMarginResponse))]
    [JsonSerializable(typeof(SymbolLocationRequest))]
    [JsonSerializable(typeof(SymbolLocationResponse))]
[JsonSerializable(typeof(UnnecessaryCodeRequest))]
[JsonSerializable(typeof(UnnecessaryCodeResponse))]
[JsonSerializable(typeof(BuildSolutionRequest))]
[JsonSerializable(typeof(BuildOutputTakenNotification))]
[JsonSerializable(typeof(BuildStartedNotification))]
[JsonSerializable(typeof(ProjectBuildStartedNotification))]
[JsonSerializable(typeof(BuildOutputNotification))]
[JsonSerializable(typeof(ProjectBuildFinishedNotification))]
[JsonSerializable(typeof(BuildSolutionResponse))]
[JsonSerializable(typeof(DiscoverTestsRequest))]
[JsonSerializable(typeof(RunTestsRequest))]
[JsonSerializable(typeof(TestsDiscoveredNotification))]
[JsonSerializable(typeof(TestRunStartedNotification))]
[JsonSerializable(typeof(TestResultsNotification))]
[JsonSerializable(typeof(TestOutputNotification))]
[JsonSerializable(typeof(DiscoverTestsResponse))]
[JsonSerializable(typeof(RunTestsResponse))]
// Both outcome kinds and completion kinds have a case named Failed; these give each one its own name in this context.
[JsonSerializable(typeof(ProjectEvaluationOutcome.Failed), TypeInfoPropertyName = "ProjectEvaluationFailed")]
[JsonSerializable(typeof(EvaluationCompletion.Failed), TypeInfoPropertyName = "EvaluationFailed")]
[JsonSerializable(typeof(ClassifyOutcome.Failed), TypeInfoPropertyName = "ClassifyFailed")]
[JsonSerializable(typeof(ClassifyOutcome.Cancelled), TypeInfoPropertyName = "ClassifyCancelled")]
[JsonSerializable(typeof(CompletionOutcome.Completed), TypeInfoPropertyName = "CompletionCompleted")]
[JsonSerializable(typeof(CompletionOutcome.Failed), TypeInfoPropertyName = "CompletionFailed")]
[JsonSerializable(typeof(CompletionOutcome.Cancelled), TypeInfoPropertyName = "CompletionCancelled")]
[JsonSerializable(typeof(CompletionDescriptionOutcome.Failed), TypeInfoPropertyName = "CompletionDescriptionFailed")]
[JsonSerializable(typeof(CompletionDescriptionOutcome.Cancelled), TypeInfoPropertyName = "CompletionDescriptionCancelled")]
[JsonSerializable(typeof(CompletionCommitOutcome.Failed), TypeInfoPropertyName = "CompletionCommitFailed")]
[JsonSerializable(typeof(CompletionCommitOutcome.Cancelled), TypeInfoPropertyName = "CompletionCommitCancelled")]
[JsonSerializable(typeof(CountReferencesOutcome.Completed), TypeInfoPropertyName = "CountReferencesCompleted")]
[JsonSerializable(typeof(CountReferencesOutcome.Failed), TypeInfoPropertyName = "CountReferencesFailed")]
[JsonSerializable(typeof(CountReferencesOutcome.Cancelled), TypeInfoPropertyName = "CountReferencesCancelled")]
[JsonSerializable(typeof(HighlightSymbolOutcome.Completed), TypeInfoPropertyName = "HighlightSymbolCompleted")]
[JsonSerializable(typeof(HighlightSymbolOutcome.Failed), TypeInfoPropertyName = "HighlightSymbolFailed")]
[JsonSerializable(typeof(HighlightSymbolOutcome.Cancelled), TypeInfoPropertyName = "HighlightSymbolCancelled")]
[JsonSerializable(typeof(DescribeSymbolOutcome.Described), TypeInfoPropertyName = "DescribeSymbolDescribed")]
[JsonSerializable(typeof(DescribeSymbolOutcome.Failed), TypeInfoPropertyName = "DescribeSymbolFailed")]
[JsonSerializable(typeof(DescribeSymbolOutcome.Cancelled), TypeInfoPropertyName = "DescribeSymbolCancelled")]
    [JsonSerializable(typeof(InheritanceMarginOutcome.Completed), TypeInfoPropertyName = "InheritanceMarginCompleted")]
    [JsonSerializable(typeof(InheritanceMarginOutcome.Failed), TypeInfoPropertyName = "InheritanceMarginFailed")]
    [JsonSerializable(typeof(InheritanceMarginOutcome.Cancelled), TypeInfoPropertyName = "InheritanceMarginCancelled")]
    [JsonSerializable(typeof(SymbolLocationOutcome.Completed), TypeInfoPropertyName = "SymbolLocationCompleted")]
    [JsonSerializable(typeof(SymbolLocationOutcome.Failed), TypeInfoPropertyName = "SymbolLocationFailed")]
    [JsonSerializable(typeof(SymbolLocationOutcome.Cancelled), TypeInfoPropertyName = "SymbolLocationCancelled")]
[JsonSerializable(typeof(UnnecessaryCodeOutcome.Completed), TypeInfoPropertyName = "UnnecessaryCodeCompleted")]
[JsonSerializable(typeof(UnnecessaryCodeOutcome.Failed), TypeInfoPropertyName = "UnnecessaryCodeFailed")]
[JsonSerializable(typeof(UnnecessaryCodeOutcome.Cancelled), TypeInfoPropertyName = "UnnecessaryCodeCancelled")]
[JsonSerializable(typeof(ProjectBuildOutcome.Failed), TypeInfoPropertyName = "ProjectBuildFailed")]
[JsonSerializable(typeof(CompletionTrigger.Invoked), TypeInfoPropertyName = "CompletionTriggerInvoked")]
internal sealed partial class ProtocolJsonContext : JsonSerializerContext;
