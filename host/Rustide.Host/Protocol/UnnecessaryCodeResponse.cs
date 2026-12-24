namespace Rustide.Host.Protocol;

/// <summary>Answers an <see cref="UnnecessaryCodeRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record UnnecessaryCodeResponse(ulong RequestId, UnnecessaryCodeOutcome Outcome) : IMessageFromHost;
