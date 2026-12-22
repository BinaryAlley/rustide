namespace Rustide.Host.Protocol;

/// <summary>How one test of a run ended.</summary>
/// <param name="TestIdentifier">The <see cref="DiscoveredTest.Identifier"/> of the test.</param>
/// <param name="Outcome">How it ended, one of the names in <see cref="TestOutcome"/>.</param>
/// <param name="DurationMicroseconds">How long it ran, 0 when not known.</param>
/// <param name="Message">The message of a failed test or the reason of a skipped one, unchanged, or <see langword="null"/>.</param>
/// <param name="StackTrace">The stack trace of a failed test, unchanged, or <see langword="null"/>.</param>
/// <param name="StandardOutput">What the test wrote, unchanged, or <see langword="null"/>.</param>
/// <param name="IsTextCut">Whether the host cut one of the three texts because it was too long.</param>
internal sealed record TestResult(
    string TestIdentifier,
    string Outcome,
    ulong DurationMicroseconds,
    string? Message,
    string? StackTrace,
    string? StandardOutput,
    bool IsTextCut);
