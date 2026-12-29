namespace Rustide.Host.Protocol;

/// <summary>A package that another one needs.</summary>
/// <param name="Name">The name.</param>
/// <param name="VersionRange">The versions that will do, such as <c>[6.0.0, )</c>, or <see langword="null"/> for any.</param>
internal sealed record PackageDependency(string Name, string? VersionRange);
