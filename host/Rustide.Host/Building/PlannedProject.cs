namespace Rustide.Host.Building;

/// <summary>A project that a build covers, as read before the build starts.</summary>
/// <param name="Path">The absolute path of the project file.</param>
/// <param name="Configuration">The project's own configuration, if there is one for it.</param>
/// <param name="Platform">The project's own platform, if there is one for it.</param>
internal sealed record PlannedProject(string Path, string? Configuration, string? Platform)
{
    /// <summary>Whether MSBuild can read the project. If not, building it says why.</summary>
    public bool IsReadable { get; init; }

    /// <summary>Whether the build was asked for the project, by itself or with the whole solution. Otherwise a chosen project needs it.</summary>
    public bool IsChosen { get; init; }

    /// <summary>Whether a NuGet package can be made of the project.</summary>
    public bool IsPackable { get; init; }

    /// <summary>The target framework of a project that has just one, which MSBuild's events do not name.</summary>
    public string? TargetFramework { get; init; }

    /// <summary>Whether the project says that it holds tests, for one of its target frameworks at least.</summary>
    public bool IsTestProject { get; init; }

    /// <summary>The absolute path of the folder that a restore of the packages writes to, if the project could be read and says so.</summary>
    public string? RestoreFolder { get; init; }
}
