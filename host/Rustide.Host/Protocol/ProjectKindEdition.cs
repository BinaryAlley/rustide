namespace Rustide.Host.Protocol;

/// <summary>The edition of an <see cref="OfferedProjectKind"/> that one version of the .NET SDK brought.</summary>
/// <param name="Frameworks">The frameworks to choose from, in the kind's order. None when the kind lets nobody choose.</param>
/// <param name="Options">The other options, in the kind's order.</param>
internal sealed record ProjectKindEdition(IReadOnlyList<ProjectKindFramework> Frameworks, IReadOnlyList<ProjectKindOption> Options);
