namespace Rustide.Host.Protocol;

/// <summary>What a package needs for one framework.</summary>
/// <param name="Framework">The framework, such as <c>net8.0</c>, or <see langword="null"/> when the group is for any.</param>
/// <param name="Dependencies">The packages, at most <see cref="PackageMessageLimits.DependencyCount"/> in all groups together. None when it needs none.</param>
internal sealed record PackageDependencyGroup(string? Framework, IReadOnlyList<PackageDependency> Dependencies);
