using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What happens to one package of a project. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Install), "install")]
[JsonDerivedType(typeof(Update), "update")]
[JsonDerivedType(typeof(Uninstall), "uninstall")]
internal abstract record PackageChange
{
    private PackageChange()
    {
    }

    /// <summary>The project references it from now on. It may be there already as a transitive one.</summary>
    /// <param name="Package">The version.</param>
    public sealed record Install(PackageIdentity Package) : PackageChange;

    /// <summary>The project references another version, a higher or a lower one.</summary>
    /// <param name="Package">The new version.</param>
    public sealed record Update(PackageIdentity Package) : PackageChange;

    /// <summary>The project does not reference it any more.</summary>
    /// <param name="PackageName">The name of the package.</param>
    public sealed record Uninstall(string PackageName) : PackageChange;
}
