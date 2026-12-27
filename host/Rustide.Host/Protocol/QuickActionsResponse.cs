namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="QuickActionsRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record QuickActionsResponse(ulong RequestId, QuickActionsOutcome Outcome) : IMessageFromHost;
