using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>A source of the configuration files.</summary>
/// <param name="Name">The name by which the frontend knows it, which holds no secret and which no other source has.</param>
/// <param name="Place">What the frontend is told about where it is.</param>
/// <param name="Source">The source as NuGet knows it, with its address and its account.</param>
internal sealed record NamedSource(string Name, PackageSourcePlace Place, NuGet.Configuration.PackageSource Source)
{
    /// <summary>The folder with the packages, or <see langword="null"/> for a server.</summary>
    public string? Folder => (Place as PackageSourcePlace.Folder)?.Path;
}
