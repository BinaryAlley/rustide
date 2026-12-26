namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="CreateProjectRequest"/> (NEWPROJ-085): nothing about it follows, and nothing is written any more.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record CreateProjectResponse(ulong RequestId, CreateProjectOutcome Outcome) : IMessageFromHost;
