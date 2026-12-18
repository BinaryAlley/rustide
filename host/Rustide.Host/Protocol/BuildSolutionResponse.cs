namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="BuildSolutionRequest"/>: nothing about the build follows, and no program it started runs any more.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the build ended, one of the names in <see cref="BuildOutcome"/>.</param>
/// <param name="SucceededCount">The number of projects that were built.</param>
/// <param name="FailedCount">The number of projects that could not be built.</param>
/// <param name="UpToDateCount">The number of projects that needed no building.</param>
/// <param name="SkippedCount">The number of projects that were not built, for whatever reason.</param>
/// <param name="ErrorCount">The number of errors the host sent.</param>
/// <param name="WarningCount">The number of warnings the host sent.</param>
/// <param name="DurationMilliseconds">How long the build took, restoring packages included.</param>
internal sealed record BuildSolutionResponse(
    ulong RequestId,
    string Outcome,
    uint SucceededCount,
    uint FailedCount,
    uint UpToDateCount,
    uint SkippedCount,
    uint ErrorCount,
    uint WarningCount,
    ulong DurationMilliseconds) : IMessageFromHost;
