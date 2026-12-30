namespace Rustide.Host.Protocol;

/// <summary>Answers an <see cref="OrganizeUsingsRequest"/> (USINGS-041).</summary>
/// <param name="RequestId">The request this response answers.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record OrganizeUsingsResponse(ulong RequestId, OrganizeUsingsOutcome Outcome) : IMessageFromHost;
