namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="ListDeclarationsRequest"/>. No <see cref="DeclarationsFoundNotification"/> comes after it.</summary>
/// <param name="RequestId">The request this answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ListDeclarationsResponse(ulong RequestId, ListDeclarationsOutcome Outcome) : IMessageFromHost;
