namespace Rustide.Host.Protocol;

/// <summary>What a property of a project comes to.</summary>
/// <param name="Name">The name, as the request has it.</param>
/// <param name="Value">What MSBuild makes of it.</param>
/// <param name="Written">The value as the file that decides writes it, such as <c>$(MSBuildProjectName)</c>.</param>
/// <param name="SourcePath">The absolute path of that file, or <see langword="null"/> when no file sets the property, as with one of MSBuild's own.</param>
internal sealed record EvaluatedProperty(string Name, string Value, string Written, string? SourcePath);
