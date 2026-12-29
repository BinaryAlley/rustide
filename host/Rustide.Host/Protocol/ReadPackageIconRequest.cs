namespace Rustide.Host.Protocol;

/// <summary>Asks a host for packages for the picture of a package (NUGET-052). The host answers with one <see cref="ReadPackageIconResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Folder">The folder whose configuration counts, as in <see cref="ListPackageSourcesRequest"/>.</param>
/// <param name="SourceName">The source to ask when the package is not on this computer, as in <see cref="PackageSource"/>, or <see langword="null"/> to ask nobody.</param>
/// <param name="Package">The version.</param>
/// <param name="MaximumWaitMilliseconds">How long the source may take; at least 1 and at most <see cref="PackageMessageLimits.WaitMilliseconds"/>.</param>
internal sealed record ReadPackageIconRequest(ulong RequestId, string Folder, string? SourceName, PackageIdentity Package, uint MaximumWaitMilliseconds) : IMessageToHost;
