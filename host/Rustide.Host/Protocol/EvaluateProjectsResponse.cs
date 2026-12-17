namespace Rustide.Host.Protocol;

/// <summary>Ends an <see cref="EvaluateProjectsRequest"/>: no notification for it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Completion">How the request ended.</param>
internal sealed record EvaluateProjectsResponse(ulong RequestId, EvaluationCompletion Completion) : IMessageFromHost;
