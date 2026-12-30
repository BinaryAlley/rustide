namespace Rustide.Host.Protocol;

/// <summary>The names of what a <see cref="BuildSolutionRequest"/> asks to be done with its projects.</summary>
internal static class BuildTask
{
    /// <summary>Builds what is out of date.</summary>
    public const string Build = "build";

    /// <summary>Deletes what earlier builds produced, then builds.</summary>
    public const string Rebuild = "rebuild";

    /// <summary>Deletes what earlier builds produced.</summary>
    public const string Clean = "clean";

    /// <summary>Builds what is out of date, then makes a NuGet package of each project.</summary>
    public const string Pack = "pack";
}
