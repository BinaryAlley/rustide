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
// Both outcome kinds and completion kinds have a case named Failed; these give each one its own name in this context.
[JsonSerializable(typeof(ProjectEvaluationOutcome.Failed), TypeInfoPropertyName = "ProjectEvaluationFailed")]
[JsonSerializable(typeof(EvaluationCompletion.Failed), TypeInfoPropertyName = "EvaluationFailed")]
internal sealed partial class ProtocolJsonContext : JsonSerializerContext;
