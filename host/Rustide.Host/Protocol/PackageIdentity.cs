namespace Rustide.Host.Protocol;

/// <summary>One version of a package.</summary>
/// <param name="Name">The name of the package. Two names that differ only in the case of their letters are the same.</param>
/// <param name="Version">The version, such as <c>13.0.3</c> or <c>2.0.0-beta.1</c>, as NuGet writes it in full.</param>
internal sealed record PackageIdentity(string Name, string Version);
