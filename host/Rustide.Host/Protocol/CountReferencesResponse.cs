namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="CountReferencesRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record CountReferencesResponse(ulong RequestId, CountReferencesOutcome Outcome) : IMessageFromHost;
