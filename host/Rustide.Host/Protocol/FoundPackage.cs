namespace Rustide.Host.Protocol;

/// <summary>A package that a search found, with what its row shows (NUGET-010, NUGET-011).</summary>
/// <param name="Name">The name.</param>
/// <param name="Version">The latest version that counts for the search.</param>
/// <param name="Description">The beginning of the author's description.</param>
/// <param name="Authors">The authors, as the package names them. Anybody can write anything there.</param>
/// <param name="Owners">Who the package belongs to at the source, at most <see cref="PackageMessageLimits.OwnerCount"/>. None when the source does not say.</param>
/// <param name="DownloadCount">How often all versions together were downloaded, or <see langword="null"/> when the source does not say.</param>
/// <param name="IsNameReserved">Whether the source has reserved the name for its owner.</param>
internal sealed record FoundPackage(
    string Name, string Version, string? Description, string? Authors, IReadOnlyList<PackageOwner> Owners, ulong? DownloadCount, bool IsNameReserved);
