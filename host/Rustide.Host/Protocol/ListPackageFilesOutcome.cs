using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListPackageFilesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListPackageFilesOutcome
{
    private ListPackageFilesOutcome()
    {
    }

    /// <summary>The files are known.</summary>
    /// <param name="Files">The files, the one with the highest priority first, at most <see cref="PackageMessageLimits.ConfigurationFileCount"/>.</param>
    public sealed record Listed(IReadOnlyList<PackageFile> Files) : ListPackageFilesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ListPackageFilesOutcome;

    /// <summary>The files could not be listed.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ListPackageFilesOutcome;
}
