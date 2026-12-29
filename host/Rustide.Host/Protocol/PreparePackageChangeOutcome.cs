using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>
/// How a <see cref="PreparePackageChangeRequest"/> ended. Written as an object whose <c>kind</c> names the case. The host cannot try a change out yet, so
/// these are the only cases of the protocol that it sends.
/// </summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record PreparePackageChangeOutcome
{
    private PreparePackageChangeOutcome()
    {
    }

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : PreparePackageChangeOutcome;

    /// <summary>The change does not fit, or could not be tried out.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : PreparePackageChangeOutcome;
}
