namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="ListPackageFilesRequest"/>: nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ListPackageFilesResponse(ulong RequestId, ListPackageFilesOutcome Outcome) : IMessageFromHost;
