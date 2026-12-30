namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="FindCallersRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record FindCallersResponse(ulong RequestId, FindCallersOutcome Outcome) : IMessageFromHost;
