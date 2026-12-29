namespace Rustide.Host.Protocol;

/// <summary>Asks a host for packages which versions of a package one source has (NUGET-022). The host answers with one <see cref="ListPackageVersionsResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="SourceName">The source to ask, as in <see cref="PackageSource"/>.</param>
/// <param name="PackageName">The name of the package.</param>
/// <param name="ShouldIncludePrerelease">Whether versions before a release count.</param>
/// <param name="MaximumWaitMilliseconds">How long the source may take; at least 1 and at most <see cref="PackageMessageLimits.WaitMilliseconds"/>.</param>
internal sealed record ListPackageVersionsRequest(
    ulong RequestId, string Folder, string SourceName, string PackageName, bool ShouldIncludePrerelease, uint MaximumWaitMilliseconds) : IMessageToHost;
