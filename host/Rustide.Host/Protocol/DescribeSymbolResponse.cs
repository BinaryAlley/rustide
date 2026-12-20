namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="DescribeSymbolRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record DescribeSymbolResponse(ulong RequestId, DescribeSymbolOutcome Outcome) : IMessageFromHost;
