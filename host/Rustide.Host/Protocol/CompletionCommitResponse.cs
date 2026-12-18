namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="CompletionCommitRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record CompletionCommitResponse(ulong RequestId, CompletionCommitOutcome Outcome) : IMessageFromHost;
