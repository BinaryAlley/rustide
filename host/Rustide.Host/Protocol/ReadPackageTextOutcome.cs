using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ReadPackageTextRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Read), "read")]
[JsonDerivedType(typeof(Missing), "missing")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ReadPackageTextOutcome
{
    private ReadPackageTextOutcome()
    {
    }

    /// <summary>The text is there.</summary>
    /// <param name="Text">The text as the author wrote it, at most <see cref="PackageMessageLimits.PackageTextLength"/> characters. It can hold anything.</param>
    /// <param name="IsCut">Whether the end is missing, because the text was longer.</param>
    public sealed record Read(string Text, bool IsCut) : ReadPackageTextOutcome;

    /// <summary>The package has no such text, or it is no text, or nobody has the package.</summary>
    public sealed record Missing : ReadPackageTextOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ReadPackageTextOutcome;

    /// <summary>The text could not be read.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : ReadPackageTextOutcome;
}
