namespace Rustide.Host.Protocol;

/// <summary>The names of the ways a test ends.</summary>
internal static class TestOutcome
{
    /// <summary>The test passed.</summary>
    public const string Passed = "passed";

    /// <summary>The test failed.</summary>
    public const string Failed = "failed";

    /// <summary>The test was not run, because it or the run says so.</summary>
    public const string Skipped = "skipped";

    /// <summary>Its test process ended, or was ended, before the test had finished.</summary>
    public const string ProcessEnded = "processEnded";
}
