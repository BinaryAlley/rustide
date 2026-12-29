namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="DescribePackageRequest"/>: nothing about it follows.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record DescribePackageResponse(ulong RequestId, DescribePackageOutcome Outcome) : IMessageFromHost;
