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
        if (ProjectNotes.Read(request.ProjectPath, request.RestoreFolder) is not { } notes)
        {
            return new ListInstalledPackagesOutcome.NotRestored();
        }
        List<Installed> installed = Collect(notes);
        cancellationToken.ThrowIfCancellationRequested();
        string[] folders = notes.ListFolders();
        InstalledPackage[] packages =
        [
            .. installed.Where(package => PackageFields.IsPackageName(package.Name) && (package.Version is null || PackageFields.VersionOf(package.Version) is not null))
                .OrderBy(package => package.Name, StringComparer.OrdinalIgnoreCase).ThenBy(package => package.Version)
                .Take(PackageMessageLimits.InstalledCount)
                .Select(package =>
                {
                    cancellationToken.ThrowIfCancellationRequested();
                    return Tell(package, notes, configuration, folders);
                }),
        ];
        return new ListInstalledPackagesOutcome.Listed(
            [.. notes.Project.TargetFrameworks.Select(ProjectNotes.NameOf).Where(PackageFields.IsName).Take(PackageMessageLimits.FrameworkCount)], packages, (uint)(installed.Count - packages.Length));
    }

    // Finds each version of each package once, with the frameworks that have it.
    private static List<Installed> Collect(ProjectNotes notes)
    {
        Dictionary<(string Name, NuGetVersion? Version), Installed> found = [];
        foreach (TargetFrameworkInformation framework in notes.Project.TargetFrameworks)
        {
            Dictionary<string, LibraryDependency> references = new(StringComparer.OrdinalIgnoreCase);
            foreach (LibraryDependency reference in ProjectNotes.ReferencesOf(framework))
            {
                references.TryAdd(reference.Name, reference);
            }
            foreach (LockFileTargetLibrary library in notes.LibrariesOf(framework.FrameworkName))
            {
                if (ProjectNotes.IsPackage(library) && library.Name is { } name)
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
            package.Frameworks.Add(ProjectNotes.NameOf(framework));
            package.Reference ??= reference;
        }
    }

    private static InstalledPackage Tell(Installed package, ProjectNotes notes, PackageConfiguration configuration, string[] folders)
    {
        InstalledPackageLevel level = package.Reference is { } reference
            ? new InstalledPackageLevel.TopLevel(PackageFields.RangeOf(reference.LibraryRange.VersionRange, out _), notes.ObstacleOf(reference))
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

    private sealed class Installed(string name, NuGetVersion? version)
    {
        public string Name { get; } = name;

        public NuGetVersion? Version { get; } = version;

        public List<string> Frameworks { get; } = [];

        // The first reference to it, or none when it is transitive in every framework.
        public LibraryDependency? Reference { get; set; }
    }
}
