namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="QuickActionChangesRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record QuickActionChangesResponse(ulong RequestId, QuickActionChangesOutcome Outcome) : IMessageFromHost;
