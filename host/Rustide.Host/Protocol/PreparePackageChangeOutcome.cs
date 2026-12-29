using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="PreparePackageChangeRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Prepared), "prepared")]
[JsonDerivedType(typeof(Refused), "refused")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record PreparePackageChangeOutcome
{
    private PreparePackageChangeOutcome()
    {
    }

    /// <summary>The change fits, and the packages are on this computer.</summary>
    /// <param name="Effects">What changes for the project, the transitive packages included, at most <see cref="PackageMessageLimits.InstalledCount"/>.</param>
    /// <param name="Licenses">The packages that come new or in another version and want their license accepted (NUGET-033), at most as many.</param>
    /// <param name="StillNeeded">The packages to uninstall that others still need, so that they stay as transitive ones (NUGET-035).</param>
    public sealed record Prepared(IReadOnlyList<PackageEffect> Effects, IReadOnlyList<PackageLicenseDemand> Licenses, IReadOnlyList<StillNeededPackage> StillNeeded) : PreparePackageChangeOutcome;

    /// <summary>Nothing was tried out (NUGET-064).</summary>
    /// <param name="Reason">Why.</param>
    public sealed record Refused(PackageChangeRefusal Reason) : PreparePackageChangeOutcome;

    /// <summary>The frontend cancelled the request. Packages may have been downloaded.</summary>
    public sealed record Cancelled : PreparePackageChangeOutcome;

    /// <summary>The change does not fit, or could not be tried out. The errors are in the output too.</summary>
    /// <param name="Failure">Why. What does not fit is a <see cref="PackageFailure.Failed"/> with NuGet's first error.</param>
    public sealed record Failed(PackageFailure Failure) : PreparePackageChangeOutcome;
}
