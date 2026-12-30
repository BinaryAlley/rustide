namespace Rustide.Host.Protocol;

/// <summary>What the same change of the solution does to another project than the one that a <see cref="PreparePackageChangeRequest"/> is about.</summary>
/// <param name="ProjectPath">The absolute path of its project file.</param>
/// <param name="Changes">What changes there, with the rules of <see cref="PreparePackageChangeRequest.Changes"/>.</param>
internal sealed record OtherProjectChange(string ProjectPath, IReadOnlyList<PackageChange> Changes);