namespace Rustide.Host.Protocol;

/// <summary>A global using that a project has.</summary>
/// <param name="Name">The namespace or type.</param>
/// <param name="Alias">The name that stands for it in the code, or null when it has none of its own.</param>
/// <param name="IsStatic">Whether it brings the static members of a type.</param>
/// <param name="SourcePath">The absolute path of the file that names it.</param>
internal sealed record EvaluatedUsing(string Name, string? Alias, bool IsStatic, string SourcePath);
