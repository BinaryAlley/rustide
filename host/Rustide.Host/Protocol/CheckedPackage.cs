namespace Rustide.Host.Protocol;

/// <summary>What a source said about an installed package.</summary>
/// <param name="Package">The package, as in the request.</param>
/// <param name="Result">What is known about it.</param>
internal sealed record CheckedPackage(PackageIdentity Package, PackageCheckResult Result);
