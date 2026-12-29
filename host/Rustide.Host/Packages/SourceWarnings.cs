using NuGet.Protocol;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Turns what a source says against a version into messages (NUGET-013).</summary>
internal static class SourceWarnings
{
    /// <summary>Returns what its author says about a version, or <see langword="null"/> when it is not deprecated.</summary>
    public static PackageDeprecation? DeprecationOf(PackageDeprecationMetadata? deprecation)
    {
        if (deprecation is null)
        {
            return null;
        }
        string[] reasons = [.. (deprecation.Reasons ?? []).Select(ReasonOf).OfType<string>().Take(PackageMessageLimits.WarningCount)];
        return new PackageDeprecation(reasons, PackageFields.TextOf(deprecation.Message, PackageMessageLimits.DescriptionLength), AlternativeOf(deprecation.AlternatePackage));
    }

    /// <summary>Returns the known weaknesses of a version, the first ones of too many.</summary>
    public static IReadOnlyList<PackageVulnerability> VulnerabilitiesOf(IEnumerable<PackageVulnerabilityMetadata>? vulnerabilities) =>
    [
        .. (vulnerabilities ?? []).Take(PackageMessageLimits.WarningCount).Select(vulnerability => new PackageVulnerability(SeverityOf(vulnerability.Severity), PackageFields.LinkOf(vulnerability.AdvisoryUrl))),
    ];

    private static string? ReasonOf(string? reason) => reason?.ToUpperInvariant() switch
    {
        "LEGACY" => DeprecationReason.Legacy,
        "CRITICALBUGS" => DeprecationReason.CriticalBugs,
        "OTHER" => DeprecationReason.Other,
        _ => null,
    };

    private static string SeverityOf(int severity) => severity switch
    {
        0 => VulnerabilitySeverity.Low,
        1 => VulnerabilitySeverity.Moderate,
        2 => VulnerabilitySeverity.High,
        3 => VulnerabilitySeverity.Critical,
        _ => VulnerabilitySeverity.Unknown,
    };

    private static PackageAlternative? AlternativeOf(AlternatePackageMetadata? alternative)
    {
        if (alternative is null || !PackageFields.IsPackageName(alternative.PackageId))
        {
            return null;
        }
        string? range = PackageFields.RangeOf(alternative.Range, out bool isTooLong);
        return isTooLong ? null : new PackageAlternative(alternative.PackageId, range);
    }
}
