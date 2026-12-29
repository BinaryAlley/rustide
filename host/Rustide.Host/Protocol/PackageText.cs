namespace Rustide.Host.Protocol;

/// <summary>The names of the texts in a package, in a <see cref="ReadPackageTextRequest"/>.</summary>
internal static class PackageText
{
    /// <summary>What the author tells about the package, in Markdown.</summary>
    public const string Readme = "readme";

    /// <summary>The license, of a package with <see cref="PackageLicense.ByFile"/>.</summary>
    public const string License = "license";
}
