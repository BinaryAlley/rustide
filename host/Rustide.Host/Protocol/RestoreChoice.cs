namespace Rustide.Host.Protocol;

/// <summary>The names of what a build does about the packages.</summary>
internal static class RestoreChoice
{
    /// <summary>Restores the packages, then builds.</summary>
    public const string Run = "run";

    /// <summary>Builds with the packages that are there.</summary>
    public const string LeaveOut = "leaveOut";

    /// <summary>Restores the packages and builds nothing.</summary>
    public const string Only = "only";
}
