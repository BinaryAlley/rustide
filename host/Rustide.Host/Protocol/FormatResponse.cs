namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="FormatRequest"/> (FORMAT-020).</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record FormatResponse(ulong RequestId, FormatOutcome Outcome) : IMessageFromHost;
