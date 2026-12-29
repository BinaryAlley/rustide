using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ReadPackageIconRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Read), "read")]
[JsonDerivedType(typeof(Missing), "missing")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ReadPackageIconOutcome
{
    private ReadPackageIconOutcome()
    {
    }

    /// <summary>The picture is there.</summary>
    /// <param name="Format">What the first bytes say that it is, one of <see cref="PackageIconFormat"/>.</param>
    /// <param name="Content">
    /// The file in Base64 with the usual letters and <c>=</c> at the end, at most <see cref="PackageMessageLimits.IconBytes"/> before that. The host does not
    /// draw it, so it may be damaged.
    /// </param>
    public sealed record Read(string Format, string Content) : ReadPackageIconOutcome;

    /// <summary>The package has no picture, or one of another format or that is too large, or nobody has the package.</summary>
    public sealed record Missing : ReadPackageIconOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ReadPackageIconOutcome;

    /// <summary>The picture could not be read.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ReadPackageIconOutcome;
}
