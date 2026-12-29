namespace Rustide.Host.Protocol;

/// <summary>Answers a <see cref="ParameterInfoRequest"/>.</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ParameterInfoResponse(ulong RequestId, ParameterInfoOutcome Outcome) : IMessageFromHost;
