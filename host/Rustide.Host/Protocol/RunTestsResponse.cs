namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="RunTestsRequest"/>: nothing about it follows, and no process it started runs any more.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How it ended, one of the names in <see cref="TestRequestOutcome"/>.</param>
/// <param name="MissingTestCount">The number of chosen identifiers that named no test any more.</param>
/// <param name="NotBuiltProjectPaths">The chosen test projects that have no built files, so that their tests could not be run.</param>
/// <param name="DurationMilliseconds">How long it took.</param>
internal sealed record RunTestsResponse(
    ulong RequestId,
    string Outcome,
    uint MissingTestCount,
    IReadOnlyList<string> NotBuiltProjectPaths,
    ulong DurationMilliseconds) : IMessageFromHost;
