namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="RenamePlacesRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record RenamePlacesResponse(ulong RequestId, RenamePlacesOutcome Outcome) : IMessageFromHost;
