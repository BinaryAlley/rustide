namespace Rustide.Host.Protocol;

/// <summary>The package to use instead of a deprecated one.</summary>
/// <param name="Name">The name of the package.</param>
/// <param name="VersionRange">The versions that are meant, such as <c>[2.0.0, )</c>, or <see langword="null"/> for any.</param>
internal sealed record PackageAlternative(string Name, string? VersionRange);
