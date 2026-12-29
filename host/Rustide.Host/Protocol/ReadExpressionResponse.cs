namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="ReadExpressionRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ReadExpressionResponse(ulong RequestId, ReadExpressionOutcome Outcome) : IMessageFromHost;
