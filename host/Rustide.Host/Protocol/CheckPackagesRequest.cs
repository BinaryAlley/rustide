namespace Rustide.Host.Protocol;

/// <summary>Asks a host for packages what one source knows to be new about installed packages (NUGET-051). The host answers with one <see cref="CheckPackagesResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="SourceName">The source to ask, as in <see cref="PackageSource"/>. It is told the names of the packages that are mapped to it.</param>
/// <param name="Packages">The packages with their installed versions, at most <see cref="PackageMessageLimits.CheckedCount"/>.</param>
/// <param name="MaximumWaitMilliseconds">How long the source may take for all of them; at least 1 and at most <see cref="PackageMessageLimits.WaitMilliseconds"/>.</param>
internal sealed record CheckPackagesRequest(ulong RequestId, string Folder, string SourceName, IReadOnlyList<PackageIdentity> Packages, uint MaximumWaitMilliseconds) : IMessageToHost;
