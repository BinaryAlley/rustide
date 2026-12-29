namespace Rustide.Host.Protocol;

/// <summary>A package that a project has.</summary>
/// <param name="Name">The name.</param>
/// <param name="Version">The version that the last restore chose, or <see langword="null"/> when it found none.</param>
/// <param name="Level">How the project came to it.</param>
/// <param name="Frameworks">The target frameworks that have it, at most <see cref="PackageMessageLimits.FrameworkCount"/>. There is at least one.</param>
/// <param name="Description">The beginning of the author's description, or <see langword="null"/> when the package is not on this computer.</param>
/// <param name="Authors">The authors, as the package names them.</param>
internal sealed record InstalledPackage(string Name, string? Version, InstalledPackageLevel Level, IReadOnlyList<string> Frameworks, string? Description, string? Authors);
