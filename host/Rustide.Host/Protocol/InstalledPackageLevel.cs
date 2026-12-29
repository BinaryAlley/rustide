using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a project came to an <see cref="InstalledPackage"/>. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(TopLevel), "topLevel")]
[JsonDerivedType(typeof(Transitive), "transitive")]
internal abstract record InstalledPackageLevel
{
    private InstalledPackageLevel()
    {
    }

    /// <summary>The project references it.</summary>
    /// <param name="VersionRange">
    /// The versions that the project asks for, as NuGet writes them, such as <c>[13.0.1, )</c> for the plain version <c>13.0.1</c>, or <see langword="null"/>
    /// when it names none.
    /// </param>
    /// <param name="Obstacle">Why not everything can be done with it, one of <see cref="PackageObstacle"/>, or <see langword="null"/> for a simple case.</param>
    public sealed record TopLevel(string? VersionRange, string? Obstacle) : InstalledPackageLevel;

    /// <summary>It came with another package or project.</summary>
    public sealed record Transitive : InstalledPackageLevel;
}
