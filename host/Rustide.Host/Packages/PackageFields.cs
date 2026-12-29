using NuGet.Packaging;
using NuGet.Versioning;
using Rustide.Host.Protocol;
using PackageIdentity = NuGet.Packaging.Core.PackageIdentity;

namespace Rustide.Host.Packages;

/// <summary>Turns what a package or a source says into fields of messages (NUGET-061, NUGET-065, NUGET-068): texts are cut, and what names something is whole or not there.</summary>
internal static class PackageFields
{
    /// <summary>Returns whether <paramref name="name"/> can name something in a message: it is there, not too long, and shows itself as it is.</summary>
    public static bool IsName(string? name) =>
        !string.IsNullOrWhiteSpace(name) && !name.Any(PlainWords.IsHarmful) && ProjectText.Length(name) <= PackageMessageLimits.NameLength;

    /// <summary>Returns whether <paramref name="name"/> is one that NuGet allows for a package. Such a name is never a path.</summary>
    public static bool IsPackageName(string? name) => IsName(name) && PackageIdValidator.IsValidPackageId(name);

    /// <summary>Returns <paramref name="version"/> as NuGet writes it in full, or <see langword="null"/> when it is missing or too long.</summary>
    public static string? VersionOf(NuGetVersion? version) => version?.ToFullString() is { } text && IsName(text) ? text : null;

    /// <summary>Returns <paramref name="range"/> as NuGet writes it, or <see langword="null"/> when any version will do.</summary>
    /// <param name="range">The range.</param>
    /// <param name="isTooLong">Whether it cannot be told, because it is past the limit.</param>
    public static string? RangeOf(VersionRange? range, out bool isTooLong)
    {
        isTooLong = false;
        if (range is null || range is { HasLowerBound: false, HasUpperBound: false, IsFloating: false })
        {
            return null;
        }
        string text = range.ToNormalizedString();
        isTooLong = !IsName(text);
        return isTooLong ? null : text;
    }

    /// <summary>Returns <paramref name="text"/> cut to <paramref name="limit"/> characters, or <see langword="null"/> when there is none.</summary>
    public static string? TextOf(string? text, int limit) => string.IsNullOrWhiteSpace(text) ? null : ProjectText.Cut(text, limit);

    /// <summary>Returns <paramref name="link"/> if a person can follow it, and else <see langword="null"/>: it leads to a server by <c>http</c> or <c>https</c>, and names no account.</summary>
    public static string? LinkOf(Uri? link)
    {
        if (link is not { IsAbsoluteUri: true } || !IsWeb(link) || link.Host.Length == 0 || link.UserInfo.Length > 0)
        {
            return null;
        }
        string address = link.AbsoluteUri;
        return address.Length <= PackageMessageLimits.AddressLength ? address : null;
    }

    /// <summary>Returns the link that <paramref name="text"/> is, as <see cref="LinkOf(Uri)"/>.</summary>
    public static string? LinkOf(string? text) => Uri.TryCreate(text, UriKind.Absolute, out Uri? link) ? LinkOf(link) : null;

    /// <summary>Returns the address that <paramref name="pattern"/>, one from the index of a server, gives for <paramref name="package"/>, or <see langword="null"/> when that is none.</summary>
    public static Uri? FillIn(Uri pattern, PackageIdentity package)
    {
        // As it stands in the index: everywhere else the braces are written like other unusual characters.
        string version = package.Version.ToNormalizedString();
        string address = pattern.OriginalString
            .Replace("{id}", package.Id, StringComparison.OrdinalIgnoreCase)
            .Replace("{version}", version, StringComparison.OrdinalIgnoreCase)
            .Replace("{lower_id}", package.Id.ToLowerInvariant(), StringComparison.OrdinalIgnoreCase)
            .Replace("{lower_version}", version.ToLowerInvariant(), StringComparison.OrdinalIgnoreCase);
        return Uri.TryCreate(address, UriKind.Absolute, out Uri? filled) ? filled : null;
    }

    /// <summary>Returns whether <paramref name="address"/> leads to a server by <c>http</c> or <c>https</c>.</summary>
    public static bool IsWeb(Uri address) => address.Scheme == Uri.UriSchemeHttps || address.Scheme == Uri.UriSchemeHttp;

    /// <summary>Returns the scheme, the host and the port, if it is an unusual one, of <paramref name="address"/>.</summary>
    public static string ServerOf(Uri address) => $"{address.Scheme}://{address.Authority}";
}
