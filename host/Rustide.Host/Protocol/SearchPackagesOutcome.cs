using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="SearchPackagesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Found), "found")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record SearchPackagesOutcome
{
    private SearchPackagesOutcome()
    {
    }

    /// <summary>The source answered.</summary>
    /// <param name="Packages">The packages in the order of the source, at most as many as were asked for. None when nothing was found.</param>
    /// <param name="MayHaveMore">Whether the source may have more behind these.</param>
    public sealed record Found(IReadOnlyList<FoundPackage> Packages, bool MayHaveMore) : SearchPackagesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : SearchPackagesOutcome;

    /// <summary>The source could not be searched.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : SearchPackagesOutcome;
}
