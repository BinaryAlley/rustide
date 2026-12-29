namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="ProjectPropertiesRequest"/>: nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ProjectPropertiesResponse(ulong RequestId, ProjectPropertiesOutcome Outcome) : IMessageFromHost;
