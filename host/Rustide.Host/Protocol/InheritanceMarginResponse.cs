namespace Rustide.Host.Protocol;

/// <summary>Answers an <see cref="InheritanceMarginRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record InheritanceMarginResponse(ulong RequestId, InheritanceMarginOutcome Outcome) : IMessageFromHost;
