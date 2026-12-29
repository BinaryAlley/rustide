using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What is known about a <see cref="CheckedPackage"/>. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Known), "known")]
[JsonDerivedType(typeof(Unknown), "unknown")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record PackageCheckResult
{
    private PackageCheckResult()
    {
    }

    /// <summary>The source has the package.</summary>
    /// <param name="LatestStableVersion">The highest version that is a release and not hidden, or <see langword="null"/> when there is none.</param>
    /// <param name="LatestVersion">The highest version of all that is not hidden, or <see langword="null"/> when there is none.</param>
    /// <param name="Deprecation">What the author says about the installed version, if it is deprecated.</param>
    /// <param name="Vulnerabilities">The known weaknesses of the installed version, at most <see cref="PackageMessageLimits.WarningCount"/>.</param>
    public sealed record Known(string? LatestStableVersion, string? LatestVersion, PackageDeprecation? Deprecation, IReadOnlyList<PackageVulnerability> Vulnerabilities) : PackageCheckResult;

    /// <summary>The source has no package of this name.</summary>
    public sealed record Unknown : PackageCheckResult;

    /// <summary>The source could not be asked about this package.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : PackageCheckResult;
}
