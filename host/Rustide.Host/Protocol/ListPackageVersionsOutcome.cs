using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListPackageVersionsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(NotFound), "notFound")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListPackageVersionsOutcome
{
    private ListPackageVersionsOutcome()
    {
    }

    /// <summary>The source has the package.</summary>
    /// <param name="Versions">The versions that are not hidden, the highest first, at most <see cref="PackageMessageLimits.VersionCount"/>.</param>
    /// <param name="LeftOutCount">How many versions are missing, because they are past a limit.</param>
    public sealed record Listed(IReadOnlyList<PackageVersion> Versions, uint LeftOutCount) : ListPackageVersionsOutcome;

    /// <summary>The source has no package of this name.</summary>
    public sealed record NotFound : ListPackageVersionsOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ListPackageVersionsOutcome;

    /// <summary>The versions could not be listed.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ListPackageVersionsOutcome;
}
