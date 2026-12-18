namespace Rustide.Host.Protocol;

/// <summary>The names of the ways a build ends.</summary>
internal static class BuildOutcome
{
    /// <summary>Nothing failed.</summary>
    public const string Succeeded = "succeeded";

    /// <summary>A project failed, or the build as a whole.</summary>
    public const string Failed = "failed";

    /// <summary>The frontend cancelled the request before everything had ended.</summary>
    public const string Cancelled = "cancelled";
}
