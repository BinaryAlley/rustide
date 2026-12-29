using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListInstalledPackagesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(NotRestored), "notRestored")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListInstalledPackagesOutcome
{
    private ListInstalledPackagesOutcome()
    {
    }

    /// <summary>The packages are known.</summary>
    /// <param name="Frameworks">The project's target frameworks, such as <c>net11.0</c>, at most <see cref="PackageMessageLimits.FrameworkCount"/>.</param>
    /// <param name="Packages">
    /// The packages in the order of their names, at most <see cref="PackageMessageLimits.InstalledCount"/>. A package that frameworks have in different versions
    /// is there once for each version.
    /// </param>
    /// <param name="LeftOutCount">How many packages are missing, because they are past a limit.</param>
    public sealed record Listed(IReadOnlyList<string> Frameworks, IReadOnlyList<InstalledPackage> Packages, uint LeftOutCount) : ListInstalledPackagesOutcome;

    /// <summary>Nothing was ever restored for the project, or its notes cannot be read.</summary>
    public sealed record NotRestored : ListInstalledPackagesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ListInstalledPackagesOutcome;

    /// <summary>The packages could not be listed.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ListInstalledPackagesOutcome;
}
