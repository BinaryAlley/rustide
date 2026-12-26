namespace Rustide.Host.Protocol;

/// <summary>A framework that a <see cref="ProjectKindEdition"/> can create a project for.</summary>
/// <param name="Value">What names it in a <see cref="CreateProjectRequest"/>, such as <c>net11.0</c>.</param>
/// <param name="Name">What the dialog shows, such as <c>.NET 11.0</c>.</param>
internal sealed record ProjectKindFramework(string Value, string Name);
