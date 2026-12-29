namespace Rustide.Host.Protocol;

/// <summary>Asks a host for packages for the details of a version (NUGET-026). The host answers with one <see cref="DescribePackageResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="SourceName">The source to ask, as in <see cref="PackageSource"/>, or <see langword="null"/> to read only the package on this computer and ask nobody.</param>
/// <param name="Package">The version.</param>
/// <param name="MaximumWaitMilliseconds">How long the source may take; at least 1 and at most <see cref="PackageMessageLimits.WaitMilliseconds"/>.</param>
internal sealed record DescribePackageRequest(ulong RequestId, string Folder, string? SourceName, PackageIdentity Package, uint MaximumWaitMilliseconds) : IMessageToHost;
