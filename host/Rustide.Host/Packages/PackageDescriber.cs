using System.Globalization;
using NuGet.Common;
using NuGet.Frameworks;
using NuGet.Packaging;
using NuGet.Protocol;
using NuGet.Protocol.Core.Types;
using NuGet.Protocol.Resources;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using NuGetIdentity = NuGet.Packaging.Core.PackageIdentity;
using PackageDependencyGroup = Rustide.Host.Protocol.PackageDependencyGroup;
using PackageIdentity = Rustide.Host.Protocol.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>Describes a version of a package, by what a server says or by what the package says about itself (NUGET-020, NUGET-026).</summary>
internal static class PackageDescriber
{
    /// <summary>Describes the version of <paramref name="request"/>.</summary>
    /// <param name="configuration">The configuration of the folder.</param>
    /// <param name="connections">The connections of the host.</param>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>The details.</returns>
    /// <exception cref="PackageFailureException">Thrown when the source cannot say it or may not be asked.</exception>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<DescribePackageOutcome> DescribeAsync(
        PackageConfiguration configuration, SourceConnections connections, DescribePackageRequest request, CancellationToken cancellationToken)
    {
        NamedSource? named = request.SourceName is { } sourceName ? configuration.Find(sourceName) : null;
        if (!PackageFields.IsPackageName(request.Package.Name) || !NuGetVersion.TryParse(request.Package.Version, out NuGetVersion? version))
        {
            return new DescribePackageOutcome.NotFound();
        }
        NuGetIdentity package = new(request.Package.Name, version);
        PackageDetails? details = null;
        if (named is not null)
        {
            configuration.CheckMapped(package.Id, named);
            using AskedSource source = new(configuration, connections, named, request.MaximumWaitMilliseconds, cancellationToken);
            details = named.Folder is null ? await AskServerAsync(source, package).ConfigureAwait(false) : await source.ReadPackedAsync(package, DetailsOf).ConfigureAwait(false);
        }
        if (details is null)
        {
            // A package can still be on this computer when its source does not have it any more.
            using PackageFiles? files = configuration.OpenUnpacked(package.Id, package.Version);
            details = files is null ? null : DetailsOf(files);
        }
        return details is null ? new DescribePackageOutcome.NotFound() : new DescribePackageOutcome.Described(details);
    }

    private static async Task<PackageDetails?> AskServerAsync(AskedSource source, NuGetIdentity package)
    {
        await source.RequireVersionsAsync().ConfigureAwait(false);
        return await source.AskAsync(async (repository, end) =>
        {
            PackageMetadataResource resource = await repository.GetResourceAsync<PackageMetadataResource>(end).ConfigureAwait(false)
                ?? throw PackageFailureException.OfSource(PackageSourceTrouble.NotOffered, $"The source {source.Source.Name} does not describe packages.");
            using SourceCacheContext context = new() { NoCache = true, DirectDownload = true };
            if (await resource.GetMetadataAsync(package, context, NullLogger.Instance, end).ConfigureAwait(false) is not { } found)
            {
                return null;
            }
            ServiceIndexResourceV3? index = await repository.GetResourceAsync<ServiceIndexResourceV3>(end).ConfigureAwait(false);
            OwnerDetailsUriTemplateResourceV3? owners = index is null ? null : await PackageOwners.FindPagesAsync(repository, end).ConfigureAwait(false);
            // NuGet names the page of nuget.org when the source has none, where nobody knows a package of another source.
            Uri? reportPage = index is null
                ? found.ReportAbuseUrl
                : index.Entries.FirstOrDefault(entry => entry.Type.StartsWith("ReportAbuseUriTemplate", StringComparison.Ordinal)) is { } pattern
                    ? PackageFields.FillIn(pattern.Uri, found.Identity)
                    : null;
            (IReadOnlyList<PackageDependencyGroup> groups, uint leftOutCount) = GroupsOf(found.DependencySets);
            return new PackageDetails(
                IdentityOf(found.Identity),
                PackageFields.TextOf(found.Description, PackageMessageLimits.DescriptionLength),
                PackageFields.TextOf(found.Authors, PackageMessageLimits.SummaryLength),
                PackageOwners.Of(found.Owners, owners),
                found.PrefixReserved,
                LicenseOf(found.LicenseMetadata, found.LicenseUrl, found.PackageDetailsUrl),
                found.RequireLicenseAcceptance,
                found.DownloadCount is >= 0 and var count ? (ulong)count : null,
                DayOf(found.Published),
                PackageFields.LinkOf(found.ProjectUrl),
                PackageFields.LinkOf(found.PackageDetailsUrl),
                PackageFields.LinkOf(reportPage),
                SourceWarnings.DeprecationOf(await found.GetDeprecationMetadataAsync().ConfigureAwait(false)),
                SourceWarnings.VulnerabilitiesOf(found.Vulnerabilities),
                groups,
                leftOutCount);
        }).ConfigureAwait(false);
    }

    /// <summary>Returns the license that <paramref name="description"/>, that of a package on this computer, names.</summary>
    public static PackageLicense? LicenseOf(NuspecReader description) =>
        LicenseOf(description.GetLicenseMetadata(), Uri.TryCreate(description.GetLicenseUrl(), UriKind.Absolute, out Uri? address) ? address : null, sourcePage: null);

    private static PackageDetails DetailsOf(PackageFiles files)
    {
        NuspecReader description = files.ReadDescription();
        (IReadOnlyList<PackageDependencyGroup> groups, uint leftOutCount) = GroupsOf(description.GetDependencyGroups());
        return new PackageDetails(
            IdentityOf(description.GetIdentity()),
            PackageFields.TextOf(description.GetDescription(), PackageMessageLimits.DescriptionLength),
            PackageFields.TextOf(description.GetAuthors(), PackageMessageLimits.SummaryLength),
            Owners: [],
            IsNameReserved: false,
            LicenseOf(description),
            description.GetRequireLicenseAcceptance(),
            DownloadCount: null,
            PublishedDate: null,
            PackageFields.LinkOf(description.GetProjectUrl()),
            SourcePageAddress: null,
            ReportAddress: null,
            Deprecation: null,
            Vulnerabilities: [],
            groups,
            leftOutCount);
    }

    // A hidden version is published in 1900, which means never.
    private static string? DayOf(DateTimeOffset? published) =>
        published is { Year: > 1900 } moment ? moment.UtcDateTime.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture) : null;

    private static PackageIdentity IdentityOf(NuGetIdentity package) =>
        PackageFields.IsPackageName(package.Id) && PackageFields.VersionOf(package.Version) is { } version
            ? new PackageIdentity(package.Id, version)
            : throw new InvalidDataException("The package has a name or a version that NuGet does not allow.");

    private static PackageLicense? LicenseOf(LicenseMetadata? license, Uri? address, Uri? sourcePage)
    {
        if (license is { Type: LicenseType.Expression })
        {
            return ProjectText.Length(license.License) <= PackageMessageLimits.AddressLength ? new PackageLicense.ByExpression(license.License, PackageFields.LinkOf(license.LicenseUrl)) : null;
        }
        if (license is { Type: LicenseType.File })
        {
            return new PackageLicense.ByFile(Address: null);
        }
        if (PackageFields.LinkOf(address) is not { } link)
        {
            return null;
        }
        // A server does not say that the text lies in the package, but gives an address among its own pages then.
        bool isOwnPage = sourcePage is not null && address!.Host == sourcePage.Host && address.AbsolutePath.StartsWith(sourcePage.AbsolutePath, StringComparison.OrdinalIgnoreCase)
            && address.AbsolutePath.EndsWith("/license", StringComparison.OrdinalIgnoreCase);
        return isOwnPage ? new PackageLicense.ByFile(link) : new PackageLicense.ByAddress(link);
    }

    // The first ones stay, up to the limits for groups and for dependencies in all groups together; one with a name or a range that cannot be told is left out.
    private static (IReadOnlyList<PackageDependencyGroup> Groups, uint LeftOutCount) GroupsOf(IEnumerable<NuGet.Packaging.PackageDependencyGroup>? sets)
    {
        List<PackageDependencyGroup> groups = [];
        int count = 0;
        uint leftOutCount = 0;
        foreach (NuGet.Packaging.PackageDependencyGroup set in sets ?? [])
        {
            string? framework = FrameworkOf(set.TargetFramework);
            bool isTold = groups.Count < PackageMessageLimits.FrameworkCount && (framework is null || PackageFields.IsName(framework));
            List<PackageDependency> dependencies = [];
            foreach (NuGet.Packaging.Core.PackageDependency dependency in set.Packages)
            {
                string? range = PackageFields.RangeOf(dependency.VersionRange, out bool isTooLong);
                if (isTold && !isTooLong && count < PackageMessageLimits.DependencyCount && PackageFields.IsPackageName(dependency.Id))
                {
                    dependencies.Add(new PackageDependency(dependency.Id, range));
                    count++;
                }
                else
                {
                    leftOutCount++;
                }
            }
            if (isTold)
            {
                groups.Add(new PackageDependencyGroup(framework, dependencies));
            }
        }
        return (groups, leftOutCount);
    }

    private static string? FrameworkOf(NuGetFramework framework) =>
        framework.IsAny || framework.IsAgnostic ? null : framework.IsUnsupported ? framework.DotNetFrameworkName : framework.GetShortFolderName();
}
