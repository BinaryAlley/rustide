namespace Rustide.Host.Protocol;

/// <summary>A package that a change uninstalls and that others still need.</summary>
/// <param name="Name">The name.</param>
/// <param name="NeededBy">The names of the packages and projects that need it, at most <see cref="PackageMessageLimits.OwnerCount"/>. There is at least one.</param>
internal sealed record StillNeededPackage(string Name, IReadOnlyList<string> NeededBy);
