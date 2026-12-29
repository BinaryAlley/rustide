namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="ListPackageVersionsRequest"/>: nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ListPackageVersionsResponse(ulong RequestId, ListPackageVersionsOutcome Outcome) : IMessageFromHost;
