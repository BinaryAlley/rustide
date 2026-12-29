using NuGet.Common;
using NuGet.Frameworks;
using NuGet.LibraryModel;
using NuGet.Packaging;
using NuGet.ProjectModel;
using NuGet.Versioning;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Lists the packages of a project by what the last restore wrote about it, and by the packages on this computer (NUGET-050, NUGET-057). No source is asked.</summary>
internal static class InstalledPackageReader
{
    /// <summary>Lists the packages of the project of <paramref name="request"/>.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The packages.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static ListInstalledPackagesOutcome List(PackageConfiguration configuration, ListInstalledPackagesRequest request, CancellationToken cancellationToken)
    {
        FolderChecks(request);
        if (ReadNotes(Path.Combine(request.RestoreFolder, LockFileFormat.AssetsFileName), request.ProjectPath) is not { } notes)
        {
            return new ListInstalledPackagesOutcome.NotRestored();
        }
        PackageSpec project = notes.PackageSpec;
        List<Installed> installed = Collect(notes, project);
        cancellationToken.ThrowIfCancellationRequested();
        // Those that lie elsewhere because a project says so. A place on another computer is not opened only because a file names it.
        string[] folders = [.. notes.PackageFolders.Select(folder => folder.Path).Where(folder => Path.IsPathFullyQualified(folder) && folder is not (['\\', '\\', ..] or ['/', '/', ..]))];
        InstalledPackage[] packages =
        [
            .. installed.Where(package => PackageFields.IsPackageName(package.Name) && (package.Version is null || PackageFields.VersionOf(package.Version) is not null))
                .OrderBy(package => package.Name, StringComparer.OrdinalIgnoreCase).ThenBy(package => package.Version)
                .Take(PackageMessageLimits.InstalledCount)
                .Select(package =>
                {
                    cancellationToken.ThrowIfCancellationRequested();
                    return Tell(package, project, configuration, folders);
                }),
        ];
        return new ListInstalledPackagesOutcome.Listed(
            [.. project.TargetFrameworks.Select(NameOf).Where(PackageFields.IsName).Take(PackageMessageLimits.FrameworkCount)], packages, (uint)(installed.Count - packages.Length));
    }

    private static void FolderChecks(ListInstalledPackagesRequest request)
    {
        Evaluation.FolderSdk.CheckAbsolute(request.ProjectPath);
        Evaluation.FolderSdk.CheckAbsolute(request.RestoreFolder);
    }

    // Returns nothing for notes that are not there, are broken, or are about another project or one without package references.
    private static LockFile? ReadNotes(string path, string projectPath)
    {
        if (!File.Exists(path))
        {
            return null;
        }
        LockFile notes;
        try
        {
            notes = new LockFileFormat().Read(path, NullLogger.Instance);
        }
        catch (Exception exception) when (exception is not (OutOfMemoryException or FileNotFoundException { FileName: not null }))
        {
            return null;
        }
        return notes?.PackageSpec is { RestoreMetadata: { ProjectStyle: ProjectStyle.PackageReference, ProjectPath: { Length: > 0 } notedPath } } && IsSamePath(notedPath, projectPath) ? notes : null;
    }

    private static bool IsSamePath(string noted, string asked) =>
        Path.IsPathFullyQualified(noted) && PathUtility.GetStringComparerBasedOnOS().Equals(Path.GetFullPath(noted), Path.GetFullPath(asked));

    // Finds each version of each package once, with the frameworks that have it.
    private static List<Installed> Collect(LockFile notes, PackageSpec project)
    {
        Dictionary<(string Name, NuGetVersion? Version), Installed> found = [];
        foreach (TargetFrameworkInformation framework in project.TargetFrameworks)
        {
            Dictionary<string, LibraryDependency> references = new(StringComparer.OrdinalIgnoreCase);
            foreach (LibraryDependency reference in framework.Dependencies.Where(dependency => dependency.LibraryRange.TypeConstraintAllows(LibraryDependencyTarget.Package)))
            {
                references.TryAdd(reference.Name, reference);
            }
            // What is only for some systems is among the packages of the framework too.
            LockFileTarget? target = notes.Targets.FirstOrDefault(target => string.IsNullOrEmpty(target.RuntimeIdentifier) && target.TargetFramework == framework.FrameworkName);
            foreach (LockFileTargetLibrary library in target?.Libraries ?? [])
            {
                if (LibraryType.Package.Value.Equals(library.Type, StringComparison.OrdinalIgnoreCase) && library.Name is { } name)
                {
                    references.Remove(name, out LibraryDependency? reference);
                    Add(name, library.Version, framework, reference);
                }
                else if (library.Name is { } other)
                {
                    // A project of the solution can stand where a package was asked for.
                    references.Remove(other);
                }
            }
            foreach ((string name, LibraryDependency reference) in references)
            {
                Add(name, version: null, framework, reference);
            }
        }
        return [.. found.Values];

        void Add(string name, NuGetVersion? version, TargetFrameworkInformation framework, LibraryDependency? reference)
        {
            (string, NuGetVersion?) key = (name.ToUpperInvariant(), version);
            if (!found.TryGetValue(key, out Installed? package))
            {
                package = new Installed(name, version);
                found.Add(key, package);
            }
            package.Frameworks.Add(NameOf(framework));
            package.Reference ??= reference;
        }
    }

    private static InstalledPackage Tell(Installed package, PackageSpec project, PackageConfiguration configuration, string[] folders)
    {
        InstalledPackageLevel level = package.Reference is { } reference
            ? new InstalledPackageLevel.TopLevel(PackageFields.RangeOf(reference.LibraryRange.VersionRange, out _), ObstacleOf(reference, project))
            : new InstalledPackageLevel.Transitive();
        (string? description, string? authors) = package.Version is null ? (null, null) : DescriptionOf(package.Name, package.Version, configuration, folders);
        return new InstalledPackage(
            package.Name,
            PackageFields.VersionOf(package.Version),
            level,
            [.. package.Frameworks.Take(PackageMessageLimits.FrameworkCount)],
            PackageFields.TextOf(description, PackageMessageLimits.SummaryLength),
            PackageFields.TextOf(authors, PackageMessageLimits.SummaryLength));
    }

    // One that cannot be uninstalled either comes before one that can only not be updated.
    private static string? ObstacleOf(LibraryDependency reference, PackageSpec project)
    {
        if (reference.AutoReferenced)
        {
            return PackageObstacle.FromSdk;
        }
        if (reference.VersionCentrallyManaged || project.RestoreMetadata.CentralPackageVersionsEnabled)
        {
            return PackageObstacle.CentralVersions;
        }
        if (!project.TargetFrameworks.All(framework => framework.Dependencies.Any(other =>
                other.Name.Equals(reference.Name, StringComparison.OrdinalIgnoreCase) && Equals(other.LibraryRange.VersionRange, reference.LibraryRange.VersionRange))))
        {
            return PackageObstacle.SomeFrameworks;
        }
        return reference.LibraryRange.VersionRange is { IsFloating: false, HasUpperBound: false, HasLowerBound: true, IsMinInclusive: true } ? null : PackageObstacle.VersionRange;
    }

    private static (string? Description, string? Authors) DescriptionOf(string name, NuGetVersion version, PackageConfiguration configuration, string[] folders)
    {
        try
        {
            using PackageFiles? files = configuration.OpenUnpacked(name, version, folders);
            return files?.ReadDescription() is { } description ? (description.GetDescription(), description.GetAuthors()) : (null, null);
        }
        catch (Exception exception) when (exception is not OutOfMemoryException)
        {
            // It is installed, whatever its description looks like.
            return (null, null);
        }
    }

    // The name that the project gives the framework, which is the short one of NuGet as a rule.
    private static string NameOf(TargetFrameworkInformation framework) => string.IsNullOrEmpty(framework.TargetAlias) ? framework.FrameworkName.GetShortFolderName() : framework.TargetAlias;

    private sealed class Installed(string name, NuGetVersion? version)
    {
        public string Name { get; } = name;

        public NuGetVersion? Version { get; } = version;

        public List<string> Frameworks { get; } = [];

        // The first reference to it, or none when it is transitive in every framework.
        public LibraryDependency? Reference { get; set; }
    }
}
