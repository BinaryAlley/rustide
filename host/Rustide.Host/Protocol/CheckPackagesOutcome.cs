using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CheckPackagesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Checked), "checked")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CheckPackagesOutcome
{
    private CheckPackagesOutcome()
    {
    }

    /// <summary>At least one package could be asked about, or there was none to ask about.</summary>
    /// <param name="Packages">One entry for each package of the request, in its order.</param>
    public sealed record Checked(IReadOnlyList<CheckedPackage> Packages) : CheckPackagesOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : CheckPackagesOutcome;

    /// <summary>Nothing could be asked.</summary>
    /// <param name="Failure">Why.</param>
    public sealed record Failed(PackageFailure Failure) : CheckPackagesOutcome;
}
