using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Where a <see cref="PackageSource"/> is. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Server), "server")]
[JsonDerivedType(typeof(Folder), "folder")]
internal abstract record PackageSourcePlace
{
    private PackageSourcePlace()
    {
    }

    /// <summary>On a server.</summary>
    /// <param name="Address">
    /// The scheme, the host and the port if it is an unusual one, such as <c>https://api.nuget.org</c>. The rest of the address may hold a key and is not told.
    /// </param>
    public sealed record Server(string Address) : PackageSourcePlace;

    /// <summary>In a folder, on this computer or a shared one.</summary>
    /// <param name="Path">The absolute path of the folder, which need not exist.</param>
    public sealed record Folder(string Path) : PackageSourcePlace;
}
