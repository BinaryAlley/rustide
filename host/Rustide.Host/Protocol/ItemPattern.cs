namespace Rustide.Host.Protocol;

/// <summary>Patterns by which a project includes files it does not name, as MSBuild evaluated them.</summary>
/// <param name="ItemType">The MSBuild item type that the files get, such as <c>Compile</c>.</param>
/// <param name="Includes">The patterns that take files in, relative to the project's folder.</param>
/// <param name="Excludes">The patterns and paths that are left out of them, also those a later entry of the project takes out again.</param>
internal sealed record ItemPattern(string ItemType, IReadOnlyList<string> Includes, IReadOnlyList<string> Excludes);
