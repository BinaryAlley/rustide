namespace Rustide.Host.Protocol;

/// <summary>A version of a package at a source.</summary>
/// <param name="Version">The version.</param>
/// <param name="IsPrerelease">Whether it is one before a release.</param>
internal sealed record PackageVersion(string Version, bool IsPrerelease);
