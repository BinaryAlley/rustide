using NuGet.Common;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using PackageIdentity = Rustide.Host.Protocol.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>Asks a source which versions packages have (NUGET-022), and what is new about installed ones (NUGET-051).</summary>
internal static class PackageChecker
{
    // So that a hundred packages do not take the whole time of a request, and no server is asked for all of them at once.
    private const int MaximumParallelCount = 8;

    /// <summary>Asks the source of <paramref name="request"/> what is new about its packages.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>What is known about each package, or why nothing could be asked.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source is in trouble.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<CheckPackagesOutcome> CheckAsync(
        PackageConfiguration configuration, SourceConnections connections, CheckPackagesRequest request, CancellationToken cancellationToken)
    {
        using AskedSource source = new(configuration, connections, configuration.Find(request.SourceName), request.MaximumWaitMilliseconds, cancellationToken);
        IGrouping<string, PackageIdentity>[] packages = [.. request.Packages.GroupBy(package => package.Name, StringComparer.OrdinalIgnoreCase)];
        if (packages.Any(package => PackageFields.IsPackageName(package.Key) && configuration.IsMapped(package.Key, source.Source)))
        {
            // Otherwise each package would find out by itself that the source is in trouble.
            await source.RequireVersionsAsync().ConfigureAwait(false);
        }
        using SemaphoreSlim places = new(MaximumParallelCount);
        // Each package that is asked about once, with the results for its versions.
        Dictionary<PackageIdentity, PackageCheckResult>[] results = await Task.WhenAll(packages.Select(async versions =>
        {
            await places.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                return await CheckAsync(configuration, source, versions.Key, [.. versions.Distinct()]).ConfigureAwait(false);
            }
            finally
            {
                places.Release();
            }
        })).ConfigureAwait(false);
        Dictionary<PackageIdentity, PackageCheckResult> known = results.SelectMany(result => result).ToDictionary();
        CheckedPackage[] answers = [.. request.Packages.Select(package => new CheckedPackage(package, known[package]))];
        return answers is [{ Result: PackageCheckResult.Failed first }, ..] && answers.All(answer => answer.Result is PackageCheckResult.Failed)
            ? new CheckPackagesOutcome.Failed(first.Failure)
            : new CheckPackagesOutcome.Checked(answers);
    }

    /// <summary>Asks the source of <paramref name="request"/> for the versions of a package.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The versions.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source cannot say it or may not be asked.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<ListPackageVersionsOutcome> ListVersionsAsync(
        PackageConfiguration configuration, SourceConnections connections, ListPackageVersionsRequest request, CancellationToken cancellationToken)
    {
        NamedSource named = configuration.Find(request.SourceName);
        if (!PackageFields.IsPackageName(request.PackageName))
        {
            return new ListPackageVersionsOutcome.NotFound();
        }
        configuration.CheckMapped(request.PackageName, named);
        using AskedSource source = new(configuration, connections, named, request.MaximumWaitMilliseconds, cancellationToken);
        await source.RequireVersionsAsync().ConfigureAwait(false);
        return await source.AskAsync<PackageMetadataResource, ListPackageVersionsOutcome>(async (resource, context, end) =>
        {
            IPackageSearchMetadata[] all = await FindAsync(resource, request.PackageName, context, end).ConfigureAwait(false);
            if (all.Length == 0)
            {
                return new ListPackageVersionsOutcome.NotFound();
            }
            NuGetVersion[] offered =
            [
                .. all.Where(package => package.IsListed && (request.ShouldIncludePrerelease || !package.Identity.Version.IsPrerelease))
                    .Select(package => package.Identity.Version).Distinct().OrderDescending(),
            ];
            PackageVersion[] told =
            [
                .. offered.Select(version => PackageFields.VersionOf(version) is { } text ? new PackageVersion(text, version.IsPrerelease) : null).OfType<PackageVersion>()
                    .Take(PackageMessageLimits.VersionCount),
            ];
            return new ListPackageVersionsOutcome.Listed(told, (uint)(offered.Length - told.Length));
        }).ConfigureAwait(false);
    }

    private static async Task<Dictionary<PackageIdentity, PackageCheckResult>> CheckAsync(PackageConfiguration configuration, AskedSource source, string name, IReadOnlyList<PackageIdentity> packages)
    {
        if (!PackageFields.IsPackageName(name))
        {
            return packages.ToDictionary(package => package, PackageCheckResult (_) => new PackageCheckResult.Unknown());
        }
        try
        {
            configuration.CheckMapped(name, source.Source);
            return await source.AskAsync<PackageMetadataResource, Dictionary<PackageIdentity, PackageCheckResult>>(async (resource, context, end) =>
            {
                IPackageSearchMetadata[] all = await FindAsync(resource, name, context, end).ConfigureAwait(false);
                Dictionary<PackageIdentity, PackageCheckResult> results = [];
                foreach (PackageIdentity package in packages)
                {
                    results[package] = all.Length == 0 ? new PackageCheckResult.Unknown() : await ResultOfAsync(package, all).ConfigureAwait(false);
                }
                return results;
            }).ConfigureAwait(false);
        }
        catch (PackageFailureException exception)
        {
            // It takes nothing away from the others.
            return packages.ToDictionary(package => package, PackageCheckResult (_) => new PackageCheckResult.Failed(exception.Failure));
        }
    }

    private static async Task<PackageCheckResult> ResultOfAsync(PackageIdentity package, IPackageSearchMetadata[] all)
    {
        NuGetVersion[] offered = [.. all.Where(version => version.IsListed).Select(version => version.Identity.Version)];
        IPackageSearchMetadata? installed = NuGetVersion.TryParse(package.Version, out NuGetVersion? own) ? all.FirstOrDefault(version => version.Identity.Version == own) : null;
        return new PackageCheckResult.Known(
            PackageFields.VersionOf(offered.Where(version => !version.IsPrerelease).Max()),
            PackageFields.VersionOf(offered.Max()),
            installed is null ? null : SourceWarnings.DeprecationOf(await installed.GetDeprecationMetadataAsync().ConfigureAwait(false)),
            SourceWarnings.VulnerabilitiesOf(installed?.Vulnerabilities));
    }

    // Returns every version, also the hidden ones, since an installed one may be hidden by now.
    private static async Task<IPackageSearchMetadata[]> FindAsync(PackageMetadataResource resource, string name, SourceCacheContext context, CancellationToken cancellationToken) =>
        [.. await resource.GetMetadataAsync(name, includePrerelease: true, includeUnlisted: true, context, NullLogger.Instance, cancellationToken).ConfigureAwait(false)];
}
