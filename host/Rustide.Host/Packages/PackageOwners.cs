using NuGet.Protocol.Core.Types;
using NuGet.Protocol.Resources;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Turns the owners that a source names into messages.</summary>
internal static class PackageOwners
{
    /// <summary>Returns the owners in <paramref name="names"/>, the first ones of too many, without those that no name in a message can tell (NUGET-065, NUGET-068).</summary>
    /// <param name="names">The names with commas between them, as NuGet gives them.</param>
    /// <param name="pages">Knows the pages of owners, or <see langword="null"/> when the source has none.</param>
    public static IReadOnlyList<PackageOwner> Of(string? names, OwnerDetailsUriTemplateResourceV3? pages) =>
    [
        .. (names ?? "").Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Where(PackageFields.IsName)
            .Take(PackageMessageLimits.OwnerCount)
            .Select(name => new PackageOwner(name, PackageFields.LinkOf(pages?.GetUri(name)))),
    ];

    /// <summary>Asks <paramref name="repository"/>, a server, where the pages of owners are.</summary>
    public static Task<OwnerDetailsUriTemplateResourceV3?> FindPagesAsync(SourceRepository repository, CancellationToken cancellationToken) =>
        repository.GetResourceAsync<OwnerDetailsUriTemplateResourceV3?>(cancellationToken);
}
