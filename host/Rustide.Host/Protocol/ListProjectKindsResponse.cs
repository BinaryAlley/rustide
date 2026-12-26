namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="ListProjectKindsRequest"/> (NEWPROJ-082): nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ListProjectKindsResponse(ulong RequestId, ListProjectKindsOutcome Outcome) : IMessageFromHost;
