namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="SymbolLocationRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record SymbolLocationResponse(ulong RequestId, SymbolLocationOutcome Outcome) : IMessageFromHost;
