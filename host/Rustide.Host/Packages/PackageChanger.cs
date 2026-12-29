using NuGet.Commands;
using NuGet.Common;
using NuGet.LibraryModel;
using NuGet.ProjectModel;
using NuGet.Protocol.Core.Types;
using NuGet.Versioning;
using Rustide.Host.Building;
using Rustide.Host.Protocol;
using NuGetIdentity = NuGet.Packaging.Core.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>
/// Tries out a change to the packages of a project (NUGET-053, NUGET-069): NuGet restores the notes of the last restore with the change in them, and what it finds is told instead
/// of being written. New packages are downloaded to the package folder. Nothing is built.
/// </summary>
internal static class PackageChanger
{
    /// <summary>Tries out the change of <paramref name="request"/>.</summary>
    /// <param name="request">The request.</param>
    /// <param name="sender">Sends the output.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>What came of it. The first error of a failed one is in the output too.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<PreparePackageChangeOutcome> PrepareAsync(PreparePackageChangeRequest request, BuildMessageSender sender, CancellationToken cancellationToken)
    {
        ChangeOutput output = new(sender);
        RestoreSources? sources = null;
        try
        {
            Dictionary<string, NuGetVersion> wanted = VersionsOf(request.Changes);
            if (HasPackagesFile(request.ProjectPath))
            {
                return new PreparePackageChangeOutcome.Refused(new PackageChangeRefusal.NotSupported());
            }
            string planPath = Path.Combine(request.RestoreFolder, DependencyGraphSpec.GetDGSpecFileName(Path.GetFileName(request.ProjectPath)));
            if (ProjectNotes.Read(request.ProjectPath, request.RestoreFolder) is not { } notes || ReadPlan(planPath, request.ProjectPath) is not (var plan, var project))
            {
                return new PreparePackageChangeOutcome.Refused(new PackageChangeRefusal.NotRestored());
            }
            if (request.Changes.Select(change => RefusalOf(change, notes)).FirstOrDefault(reason => reason is not null) is { } refusal)
            {
                return new PreparePackageChangeOutcome.Refused(refusal);
            }
            cancellationToken.ThrowIfCancellationRequested();

            Apply(request.Changes, wanted, project);
            // The restore afterwards looks for configuration files from the project on, so this does too.
            output.Configuration = PackageConfiguration.Load(Path.GetDirectoryName(request.ProjectPath)!);
            sources = RestoreSources.Follow(output.Configuration, project.RestoreMetadata, File.GetLastWriteTimeUtc(planPath), cancellationToken);
            output.Configuration = sources.Configuration;
            RestoreResult result = await RestoreAsync(plan, project, sources, output, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            if (!result.Success)
            {
                return FailureOf(output, sources);
            }
            CheckVersions(result.LockFile, project, wanted);
            return ChangeSummary.Of(request.Changes, notes, result.LockFile, sources.Configuration, cancellationToken);
        }
        catch (Exception exception) when (!cancellationToken.IsCancellationRequested)
        {
            output.AddError(exception is PackageFailureException { Failure: PackageFailure.Failed known } ? known.Message : PlainWords.Join(exception));
            return FailureOf(output, sources);
        }
        finally
        {
            sources?.Dispose();
        }
    }

    // The versions to install or update to, by the names of the packages.
    private static Dictionary<string, NuGetVersion> VersionsOf(IReadOnlyList<PackageChange> changes)
    {
        Dictionary<string, NuGetVersion> versions = new(StringComparer.OrdinalIgnoreCase);
        foreach (PackageChange change in changes)
        {
            PackageIdentity? package = (change as PackageChange.Install)?.Package ?? (change as PackageChange.Update)?.Package;
            if (package is null)
            {
                continue;
            }
            if (!PackageFields.IsPackageName(package.Name))
            {
                throw Failed("NuGet does not allow the name of a package that was to be installed.");
            }
            versions[package.Name] = NuGetVersion.TryParse(package.Version, out NuGetVersion? version)
                ? version
                : throw Failed($"What was asked for {package.Name} is not one plain version.");
        }
        return versions;
    }

    // NuGet looks for both names, and then the package references of the project do not count.
    private static bool HasPackagesFile(string projectPath)
    {
        Evaluation.FolderSdk.CheckAbsolute(projectPath);
        string folder = Path.GetDirectoryName(projectPath)!;
        return File.Exists(Path.Combine(folder, "packages.config"))
            || File.Exists(Path.Combine(folder, $"packages.{Path.GetFileNameWithoutExtension(projectPath).Replace(' ', '_')}.config"));
    }

    // Returns nothing for a plan that is not there, is broken, or does not restore this project.
    private static (DependencyGraphSpec Plan, PackageSpec Project)? ReadPlan(string path, string projectPath)
    {
        if (!File.Exists(path))
        {
            return null;
        }
        try
        {
            DependencyGraphSpec plan = DependencyGraphSpec.Load(path);
            return plan.Restore.Select(plan.GetProjectSpec).FirstOrDefault(project => project is not null && ProjectNotes.IsAbout(project, projectPath)) is { } found ? (plan, found) : null;
        }
        catch (Exception exception) when (exception is not (OutOfMemoryException or FileNotFoundException { FileName: not null }))
        {
            return null;
        }
    }

    private static PackageChangeRefusal? RefusalOf(PackageChange change, ProjectNotes notes)
    {
        string name = NameOf(change);
        LibraryDependency? reference = notes.Project.TargetFrameworks.SelectMany(ProjectNotes.ReferencesOf)
            .FirstOrDefault(reference => reference.Name.Equals(name, StringComparison.OrdinalIgnoreCase));
        if (reference is null)
        {
            if (change is not PackageChange.Install)
            {
                return new PackageChangeRefusal.NotInstalled(name);
            }
            return notes.Project.RestoreMetadata.CentralPackageVersionsEnabled ? new PackageChangeRefusal.Obstacle(name, PackageObstacle.CentralVersions) : null;
        }
        string? obstacle = notes.ObstacleOf(reference);
        if (obstacle is not null && !(change is PackageChange.Uninstall && obstacle == PackageObstacle.VersionRange))
        {
            return new PackageChangeRefusal.Obstacle(name, obstacle);
        }
        return change is PackageChange.Install ? new PackageChangeRefusal.AlreadyInstalled(name) : null;
    }

    private static string NameOf(PackageChange change) => change switch
    {
        PackageChange.Install install => install.Package.Name,
        PackageChange.Update update => update.Package.Name,
        PackageChange.Uninstall uninstall => uninstall.PackageName,
        _ => throw new InvalidOperationException($"{change.GetType()} is no known change."),
    };

    private static void Apply(IReadOnlyList<PackageChange> changes, Dictionary<string, NuGetVersion> wanted, PackageSpec project)
    {
        foreach (PackageChange change in changes)
        {
            string name = NameOf(change);
            if (change is PackageChange.Uninstall)
            {
                PackageSpecOperations.RemoveDependency(project, name);
            }
            else
            {
                PackageSpecOperations.AddOrUpdateDependency(project, new NuGetIdentity(name, wanted[name]));
            }
        }
    }

    // As NuGet's own restore, up to where that writes its notes.
    private static async Task<RestoreResult> RestoreAsync(DependencyGraphSpec plan, PackageSpec project, RestoreSources sources, ChangeOutput output, CancellationToken cancellationToken)
    {
        // Sources are asked anew. What is downloaded lies in a folder of its own until it is unpacked.
        using SourceCacheContext cache = new() { NoCache = true };
        RestoreArgs arguments = new() { CacheContext = cache, Log = output, CachingSourceProvider = sources.Provider, AllowNoOp = false };
        DependencyGraphSpecRequestProvider provider = new(new RestoreCommandProvidersCache(), plan, sources.Configuration.Settings);
        IReadOnlyList<RestoreSummaryRequest> requests = await provider.CreateRequests(arguments).ConfigureAwait(false);
        RestoreRequest own = requests.Select(request => request.Request)
            .First(request => request.Project.RestoreMetadata.ProjectUniqueName == project.RestoreMetadata.ProjectUniqueName);
        return await new RestoreCommand(own).ExecuteAsync(cancellationToken).ConfigureAwait(false);
    }

    // NuGet takes the next higher version when there is none like that, but the project file would name one that is not used.
    private static void CheckVersions(LockFile assets, PackageSpec project, Dictionary<string, NuGetVersion> wanted)
    {
        foreach (LockFileTargetLibrary library in project.TargetFrameworks.SelectMany(framework => ProjectNotes.LibrariesOf(assets, framework.FrameworkName)).Where(ProjectNotes.IsPackage))
        {
            if (library.Name is { } name && wanted.TryGetValue(name, out NuGetVersion? version) && library.Version != version)
            {
                throw Failed($"There is no version {version.ToNormalizedString()} of {name}. NuGet would take {library.Version?.ToNormalizedString()} instead.");
            }
        }
    }

    private static PreparePackageChangeOutcome.Failed FailureOf(ChangeOutput output, RestoreSources? sources)
    {
        if (output.FirstError is null)
        {
            output.AddError("NuGet could not work out the packages, and gave no reason.");
        }
        string message = output.FirstError!;
        bool isUnasked = output.HasError(NuGetLogCode.NU1301);
        // A package that cannot be downloaded is an error without a code.
        string? trouble = isUnasked || output.HasError(NuGetLogCode.Undefined) ? sources?.FindTrouble() : null;
        return new PreparePackageChangeOutcome.Failed(
            isUnasked || trouble is not null ? new PackageFailure.Source(trouble ?? PackageSourceTrouble.InvalidAnswer, message) : new PackageFailure.Failed(message));
    }

    private static PackageFailureException Failed(string message) => new(new PackageFailure.Failed(message));
}
