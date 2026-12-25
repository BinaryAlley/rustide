namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="DiagnosticsRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record DiagnosticsResponse(ulong RequestId, DiagnosticsOutcome Outcome) : IMessageFromHost;
