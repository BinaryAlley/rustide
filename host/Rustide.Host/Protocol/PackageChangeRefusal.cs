using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Why the host refused to try a change out (NUGET-064). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(NotRestored), "notRestored")]
[JsonDerivedType(typeof(NotSupported), "notSupported")]
[JsonDerivedType(typeof(Obstacle), "obstacle")]
[JsonDerivedType(typeof(NotInstalled), "notInstalled")]
[JsonDerivedType(typeof(AlreadyInstalled), "alreadyInstalled")]
internal abstract record PackageChangeRefusal
{
    private PackageChangeRefusal()
    {
    }

    /// <summary>The packages of the project were never restored, or the notes about it cannot be read.</summary>
    public sealed record NotRestored : PackageChangeRefusal;

    /// <summary>The project has no package references, such as one with a <c>packages.config</c>.</summary>
    public sealed record NotSupported : PackageChangeRefusal;

    /// <summary>A package is no simple case (NUGET-057).</summary>
    /// <param name="PackageName">The name of the package.</param>
    /// <param name="Reason">Why, one of <see cref="PackageObstacle"/>.</param>
    public sealed record Obstacle(string PackageName, [property: JsonPropertyName("obstacle")] string Reason) : PackageChangeRefusal;

    /// <summary>A package to update or uninstall is no top-level package.</summary>
    /// <param name="PackageName">The name of the package.</param>
    public sealed record NotInstalled(string PackageName) : PackageChangeRefusal;

    /// <summary>A package to install is a top-level package already.</summary>
    /// <param name="PackageName">The name of the package.</param>
    public sealed record AlreadyInstalled(string PackageName) : PackageChangeRefusal;
}
