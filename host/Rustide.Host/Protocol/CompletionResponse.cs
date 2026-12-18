namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="CompletionRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record CompletionResponse(ulong RequestId, CompletionOutcome Outcome) : IMessageFromHost;
