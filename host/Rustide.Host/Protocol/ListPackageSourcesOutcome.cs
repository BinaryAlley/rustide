using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListPackageSourcesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListPackageSourcesOutcome
{
    private ListPackageSourcesOutcome()
    {
    }

    /// <summary>The sources are known.</summary>
    /// <param name="Sources">The sources in the order of the configuration files, at most <see cref="PackageMessageLimits.SourceCount"/>.</param>
    public sealed record Listed(IReadOnlyList<PackageSource> Sources) : ListPackageSourcesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ListPackageSourcesOutcome;

    /// <summary>The sources could not be listed.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ListPackageSourcesOutcome;
}
