namespace Rustide.Host.Protocol;

/// <summary>The names of why a version is deprecated, in a <see cref="PackageDeprecation"/>.</summary>
internal static class DeprecationReason
{
    /// <summary>Nobody works on it any more.</summary>
    public const string Legacy = "legacy";

    /// <summary>It has serious defects.</summary>
    public const string CriticalBugs = "criticalBugs";

    /// <summary>Something else, which the message may say.</summary>
    public const string Other = "other";
}
