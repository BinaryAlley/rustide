namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="SearchPackagesRequest"/>: nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record SearchPackagesResponse(ulong RequestId, SearchPackagesOutcome Outcome) : IMessageFromHost;
