using Rustide.Host.Protocol;

namespace Rustide.Host.Building;

/// <summary>A project while it is built, and what its build has done so far.</summary>
/// <param name="project">The project as the frontend knows it.</param>
/// <param name="targetFramework">The target framework of a project that has just one.</param>
internal sealed class RunningProject(BuildProject project, string? targetFramework)
{
    private readonly long _startTimestamp = TimeProvider.System.GetTimestamp();

    /// <summary>The project as the frontend knows it.</summary>
    public BuildProject Project => project;

    /// <summary>The target framework of a project that has just one.</summary>
    public string? TargetFramework => targetFramework;

    /// <summary>How long the project has been running.</summary>
    public TimeSpan Duration => TimeProvider.System.GetElapsedTime(_startTimestamp);

    /// <summary>Whether something ran that writes a file.</summary>
    public bool HasWritten { get; set; }

    /// <summary>Whether a compiler ran.</summary>
    public bool IsCompiled { get; set; }

    /// <summary>Whether an error was reported for the project.</summary>
    public bool HasError { get; set; }
}
