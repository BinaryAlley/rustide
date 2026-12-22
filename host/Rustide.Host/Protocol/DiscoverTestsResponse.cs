namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="DiscoverTestsRequest"/>: nothing about it follows, and no process it started runs any more.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How it ended, one of the names in <see cref="TestRequestOutcome"/>.</param>
/// <param name="TestProjectCount">How many test projects were looked at.</param>
/// <param name="NotBuiltProjectPaths">The test projects among them that have no built files, so that their tests could not be found.</param>
/// <param name="DurationMilliseconds">How long it took.</param>
internal sealed record DiscoverTestsResponse(
    ulong RequestId,
    string Outcome,
    uint TestProjectCount,
    IReadOnlyList<string> NotBuiltProjectPaths,
    ulong DurationMilliseconds) : IMessageFromHost;
