namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="FindReferencesRequest"/>. No <see cref="ReferencesFoundNotification"/> comes after it.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record FindReferencesResponse(ulong RequestId, FindReferencesOutcome Outcome) : IMessageFromHost;
