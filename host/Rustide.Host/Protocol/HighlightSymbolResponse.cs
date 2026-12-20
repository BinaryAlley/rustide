namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="HighlightSymbolRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record HighlightSymbolResponse(ulong RequestId, HighlightSymbolOutcome Outcome) : IMessageFromHost;
