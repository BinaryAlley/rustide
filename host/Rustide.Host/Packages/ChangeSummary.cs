using NuGet.Packaging;
using NuGet.ProjectModel;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using PackageIdentity = Rustide.Host.Protocol.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>Tells what a change does that was tried out: the versions that change, the licenses to accept, and what stays because others need it (NUGET-063, NUGET-069).</summary>
internal static class ChangeSummary
{
    /// <summary>Compares the packages before and after <paramref name="changes"/>.</summary>
    /// <param name="changes">The changes.</param>
    /// <param name="before">The notes of the last restore.</param>
    /// <param name="after">The packages that NuGet found with the changes.</param>
    /// <param name="configuration">The configuration, for the folders in which the packages lie.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>What changes.</returns>
    /// <exception cref="PackageFailureException">Thrown when it is more than a message can hold, or something in it cannot be told.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static PreparePackageChangeOutcome.Prepared Of(
        IReadOnlyList<PackageChange> changes, ProjectNotes before, LockFile after, PackageConfiguration configuration, CancellationToken cancellationToken)
    {
        List<Effect> effects = Compare(before, after);
        if (effects.Count > PackageMessageLimits.InstalledCount)
        {
            throw new PackageFailureException(new PackageFailure.Failed($"The change affects {effects.Count} packages, which is more than Rustide can show."));
        }
        string[] folders = ProjectNotes.FoldersOf(after);
        List<PackageLicenseDemand> licenses = [];
        // One package can come from two versions in two frameworks.
        foreach ((string name, NuGetVersion version) in effects.Where(effect => effect.After is not null).Select(effect => (effect.Name, effect.After!)).DistinctBy(package => (package.Name.ToUpperInvariant(), package.Item2)))
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (DemandOf(name, version, configuration, folders) is { } demand)
            {
                licenses.Add(demand);
            }
        }
        return new PreparePackageChangeOutcome.Prepared([.. effects.Select(Tell)], licenses, StillNeeded(changes, before.Project, after));
    }

    // One entry for each package and pair of versions, in the order of the names.
    private static List<Effect> Compare(ProjectNotes before, LockFile after)
    {
        Dictionary<(string Name, NuGetVersion? Before, NuGetVersion? After), Effect> effects = [];
        foreach (TargetFrameworkInformation framework in before.Project.TargetFrameworks)
        {
            Dictionary<string, LockFileTargetLibrary> former = PackagesOf(before.LibrariesOf(framework.FrameworkName));
            Dictionary<string, LockFileTargetLibrary> present = PackagesOf(ProjectNotes.LibrariesOf(after, framework.FrameworkName));
            foreach (string name in present.Keys.Union(former.Keys, StringComparer.OrdinalIgnoreCase))
            {
                NuGetVersion? versionBefore = former.GetValueOrDefault(name)?.Version;
                NuGetVersion? versionAfter = present.GetValueOrDefault(name)?.Version;
                if (versionBefore == versionAfter)
                {
                    continue;
                }
                (string, NuGetVersion?, NuGetVersion?) key = (name.ToUpperInvariant(), versionBefore, versionAfter);
                if (!effects.TryGetValue(key, out Effect? effect))
                {
                    effect = new Effect(name, versionBefore, versionAfter, []);
                    effects.Add(key, effect);
                }
                effect.Frameworks.Add(ProjectNotes.NameOf(framework));
            }
        }
        return [.. effects.Values.OrderBy(effect => effect.Name, StringComparer.OrdinalIgnoreCase).ThenBy(effect => effect.After).ThenBy(effect => effect.Before)];
    }

    private static Dictionary<string, LockFileTargetLibrary> PackagesOf(IEnumerable<LockFileTargetLibrary> libraries)
    {
        Dictionary<string, LockFileTargetLibrary> packages = new(StringComparer.OrdinalIgnoreCase);
        foreach (LockFileTargetLibrary library in libraries.Where(library => library.Name is not null && ProjectNotes.IsPackage(library)))
        {
            packages.TryAdd(library.Name!, library);
        }
        return packages;
    }

    private static PackageEffect Tell(Effect effect)
    {
        string? before = PackageFields.VersionOf(effect.Before);
        string? after = PackageFields.VersionOf(effect.After);
        string[] frameworks = [.. effect.Frameworks.Where(PackageFields.IsName).Take(PackageMessageLimits.FrameworkCount)];
        // Leaving one out would hide a part of the change.
        return PackageFields.IsPackageName(effect.Name) && before is null == effect.Before is null && after is null == effect.After is null && frameworks.Length > 0
            ? new PackageEffect(effect.Name, before, after, frameworks)
            : throw new PackageFailureException(new PackageFailure.Failed("The change affects a package whose name, version or framework Rustide cannot show."));
    }

    // One whose description cannot be read counts as one that wants its license accepted, because nobody knows that it does not.
    private static PackageLicenseDemand? DemandOf(string name, NuGetVersion version, PackageConfiguration configuration, string[] folders)
    {
        PackageIdentity package = new(name, PackageFields.VersionOf(version) ?? "");
        try
        {
            using PackageFiles? files = configuration.OpenUnpacked(name, version, folders);
            if (files?.ReadDescription() is not { } description)
            {
                return new PackageLicenseDemand(package, null, null);
            }
            return description.GetRequireLicenseAcceptance()
                ? new PackageLicenseDemand(package, PackageFields.TextOf(description.GetAuthors(), PackageMessageLimits.SummaryLength), PackageDescriber.LicenseOf(description))
                : null;
        }
        catch (Exception exception) when (exception is not OutOfMemoryException)
        {
            return new PackageLicenseDemand(package, null, null);
        }
    }

    private static StillNeededPackage[] StillNeeded(IReadOnlyList<PackageChange> changes, PackageSpec project, LockFile after)
    {
        LockFileTargetLibrary[] left = [.. project.TargetFrameworks.SelectMany(framework => ProjectNotes.LibrariesOf(after, framework.FrameworkName))];
        return
        [
            .. from uninstall in changes.OfType<PackageChange.Uninstall>()
               let stays = left.FirstOrDefault(library => ProjectNotes.IsPackage(library) && IsNamed(library.Name, uninstall))
               where stays is not null
               let needers = left.Where(library => library.Dependencies.Any(dependency => IsNamed(dependency.Id, uninstall)))
                   .Select(library => library.Name).OfType<string>().Where(PackageFields.IsName)
                   .Distinct(StringComparer.OrdinalIgnoreCase).Order(StringComparer.OrdinalIgnoreCase).Take(PackageMessageLimits.OwnerCount).ToArray()
               where needers.Length > 0
               select new StillNeededPackage(stays.Name!, needers),
        ];

        static bool IsNamed(string? name, PackageChange.Uninstall uninstall) => uninstall.PackageName.Equals(name, StringComparison.OrdinalIgnoreCase);
    }

    private sealed record Effect(string Name, NuGetVersion? Before, NuGetVersion? After, List<string> Frameworks);
}
