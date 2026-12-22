namespace Rustide.Host.Protocol;

/// <summary>The names of the ways a <see cref="DiscoverTestsRequest"/> or a <see cref="RunTestsRequest"/> ends.</summary>
internal static class TestRequestOutcome
{
    /// <summary>The tests were looked for, and run when that was asked for.</summary>
    public const string Completed = "completed";

    /// <summary>The frontend cancelled the request before everything had ended.</summary>
    public const string Cancelled = "cancelled";

    /// <summary>The tests could not be looked for or run at all; an output of the severity error says why.</summary>
    public const string Failed = "failed";
}
