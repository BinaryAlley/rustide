using NuGet.Common;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;
using NuGet.Protocol.Resources;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Searches a source (NUGET-010, NUGET-011, NUGET-063).</summary>
internal static class PackageSearcher
{
    /// <summary>Searches the source of <paramref name="request"/>.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>What was found.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source cannot be searched.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<SearchPackagesOutcome> SearchAsync(
        PackageConfiguration configuration, SourceConnections connections, SearchPackagesRequest request, CancellationToken cancellationToken)
    {
        using AskedSource source = new(configuration, connections, configuration.Find(request.SourceName), request.MaximumWaitMilliseconds, cancellationToken);
        await source.RequireSearchAsync().ConfigureAwait(false);
        return await source.AskAsync(async (repository, end) =>
        {
            PackageSearchResource search = await repository.GetResourceAsync<PackageSearchResource>(end).ConfigureAwait(false)
                ?? throw PackageFailureException.OfSource(PackageSourceTrouble.NotOffered, $"The source {source.Source.Name} cannot be searched.");
            // NuGet puts the text into the address as it is when the server has an index, and writes it as it has to be only for the others.
            bool hasIndex = source.Source.Folder is null && await repository.GetResourceAsync<ServiceIndexResourceV3>(end).ConfigureAwait(false) is not null;
            string text = hasIndex ? Uri.EscapeDataString(request.Text) : request.Text;
            int maximumCount = (int)request.MaximumCount;
            IPackageSearchMetadata[] found =
            [
                .. await search.SearchAsync(text, new SearchFilter(request.ShouldIncludePrerelease), (int)request.SkippedCount, maximumCount, NullLogger.Instance, end).ConfigureAwait(false),
            ];
            if (found.Length > 0 && found.All(package => package.Identity is not { Id: not null, Version: not null }))
            {
                throw PackageFailureException.OfSource(PackageSourceTrouble.InvalidAnswer, $"The source {source.Source.Name} answered with packages without a name or a version.");
            }
            OwnerDetailsUriTemplateResourceV3? owners = hasIndex ? await PackageOwners.FindPagesAsync(repository, end).ConfigureAwait(false) : null;
            // Whether there is more is what the source said, also when some of it cannot be told.
            return (SearchPackagesOutcome)new SearchPackagesOutcome.Found(
                [.. found.Take(maximumCount).Select(package => RowOf(package, configuration, source.Source, owners)).OfType<FoundPackage>()], found.Length >= maximumCount);
        }).ConfigureAwait(false);
    }

    // Returns nothing for a package whose name cannot be told, or that could not be installed from this source (NUGET-068).
    private static FoundPackage? RowOf(IPackageSearchMetadata package, PackageConfiguration configuration, NamedSource source, OwnerDetailsUriTemplateResourceV3? owners)
    {
        if (package.Identity is not { Id: { } name } identity || PackageFields.VersionOf(identity.Version) is not { } version || !PackageFields.IsPackageName(name) || !configuration.IsMapped(name, source))
        {
            return null;
        }
        return new FoundPackage(
            name,
            version,
            PackageFields.TextOf(package.Description, PackageMessageLimits.SummaryLength),
            PackageFields.TextOf(package.Authors, PackageMessageLimits.SummaryLength),
            source.Folder is null ? PackageOwners.Of(package.Owners, owners) : [],
            source.Folder is null && package.DownloadCount is >= 0 and var count ? (ulong)count : null,
            package.PrefixReserved);
    }
}
