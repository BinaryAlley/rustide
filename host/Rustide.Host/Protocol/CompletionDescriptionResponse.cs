namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="CompletionDescriptionRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record CompletionDescriptionResponse(ulong RequestId, CompletionDescriptionOutcome Outcome) : IMessageFromHost;
