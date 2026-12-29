using NuGet.Common;
using NuGet.Frameworks;
using NuGet.LibraryModel;
using NuGet.ProjectModel;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>What the last restore wrote about a project: the packages it found, and what the project asked for.</summary>
/// <param name="assets">The packages.</param>
internal sealed class ProjectNotes(LockFile assets)
{
    /// <summary>What the project asked for.</summary>
    public PackageSpec Project => assets.PackageSpec;

    /// <summary>Reads the notes about the project at <paramref name="projectPath"/>.</summary>
    /// <param name="projectPath">The absolute path of the project file.</param>
    /// <param name="restoreFolder">The absolute path of the folder with the notes.</param>
    /// <returns>The notes, or <see langword="null"/> when they are not there, are broken, or are about another project or one without package references.</returns>
    /// <exception cref="ArgumentException">Thrown when a path is not absolute.</exception>
    public static ProjectNotes? Read(string projectPath, string restoreFolder)
    {
        Evaluation.FolderSdk.CheckAbsolute(projectPath);
        Evaluation.FolderSdk.CheckAbsolute(restoreFolder);
        string path = Path.Combine(restoreFolder, LockFileFormat.AssetsFileName);
        if (!File.Exists(path))
        {
            return null;
        }
        LockFile? assets;
        try
        {
            assets = new LockFileFormat().Read(path, NullLogger.Instance);
        }
        catch (Exception exception) when (exception is not (OutOfMemoryException or FileNotFoundException { FileName: not null }))
        {
            return null;
        }
        return assets?.PackageSpec is { } project && IsAbout(project, projectPath) ? new ProjectNotes(assets) : null;
    }

    /// <summary>Returns whether <paramref name="project"/> is what the project at <paramref name="projectPath"/> asked for, and it has package references.</summary>
    public static bool IsAbout(PackageSpec project, string projectPath) =>
        project.RestoreMetadata is { ProjectStyle: ProjectStyle.PackageReference, ProjectPath: { Length: > 0 } noted }
        && Path.IsPathFullyQualified(noted) && PathUtility.GetStringComparerBasedOnOS().Equals(Path.GetFullPath(noted), Path.GetFullPath(projectPath));

    /// <summary>Returns the folders in which packages lie by <paramref name="assets"/>, also those that a project names. A place on another computer is left out, because it is not opened only since a file names it.</summary>
    public static string[] FoldersOf(LockFile assets) =>
        [.. assets.PackageFolders.Select(folder => folder.Path).Where(folder => Path.IsPathFullyQualified(folder) && folder is not (['\\', '\\', ..] or ['/', '/', ..]))];

    /// <summary>Returns the packages and projects that <paramref name="assets"/> hold for <paramref name="framework"/>, also what is only for some systems.</summary>
    public static IEnumerable<LockFileTargetLibrary> LibrariesOf(LockFile assets, NuGetFramework framework) =>
        assets.Targets.FirstOrDefault(target => string.IsNullOrEmpty(target.RuntimeIdentifier) && target.TargetFramework == framework)?.Libraries ?? [];

    /// <summary>Returns whether <paramref name="library"/> is a package, not a project.</summary>
    public static bool IsPackage(LockFileTargetLibrary library) => LibraryType.Package.Value.Equals(library.Type, StringComparison.OrdinalIgnoreCase);

    /// <summary>Returns the references of the project to packages for <paramref name="framework"/>.</summary>
    public static IEnumerable<LibraryDependency> ReferencesOf(TargetFrameworkInformation framework) =>
        framework.Dependencies.Where(dependency => dependency.LibraryRange.TypeConstraintAllows(LibraryDependencyTarget.Package));

    /// <summary>Returns the name that the project gives <paramref name="framework"/>, which is the short one of NuGet as a rule.</summary>
    public static string NameOf(TargetFrameworkInformation framework) => string.IsNullOrEmpty(framework.TargetAlias) ? framework.FrameworkName.GetShortFolderName() : framework.TargetAlias;

    /// <summary>Returns the folders in which the packages of the project lie.</summary>
    public string[] ListFolders() => FoldersOf(assets);

    /// <summary>Returns the packages and projects for <paramref name="framework"/>.</summary>
    public IEnumerable<LockFileTargetLibrary> LibrariesOf(NuGetFramework framework) => LibrariesOf(assets, framework);

    /// <summary>
    /// Returns why not everything can be done with the package of <paramref name="reference"/>, one of <see cref="PackageObstacle"/>, or <see langword="null"/>. One that
    /// cannot be uninstalled either comes before one that can only not be updated.
    /// </summary>
    public string? ObstacleOf(LibraryDependency reference)
    {
        if (reference.AutoReferenced)
        {
            return PackageObstacle.FromSdk;
        }
        if (reference.VersionCentrallyManaged || Project.RestoreMetadata.CentralPackageVersionsEnabled)
        {
            return PackageObstacle.CentralVersions;
        }
        if (!Project.TargetFrameworks.All(framework => framework.Dependencies.Any(other =>
                other.Name.Equals(reference.Name, StringComparison.OrdinalIgnoreCase) && Equals(other.LibraryRange.VersionRange, reference.LibraryRange.VersionRange))))
        {
            return PackageObstacle.SomeFrameworks;
        }
        return reference.LibraryRange.VersionRange is { IsFloating: false, HasUpperBound: false, HasLowerBound: true, IsMinInclusive: true } ? null : PackageObstacle.VersionRange;
    }
}
