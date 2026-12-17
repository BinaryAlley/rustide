namespace Rustide.Host.Protocol;

/// <summary>A NuGet package a project references.</summary>
/// <param name="Name">The package identifier.</param>
/// <param name="Version">The version or version range the project asks for, if it names one.</param>
internal sealed record PackageReference(string Name, string? Version);
