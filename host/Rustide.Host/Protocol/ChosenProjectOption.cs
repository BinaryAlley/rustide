namespace Rustide.Host.Protocol;

/// <summary>The value that a <see cref="CreateProjectRequest"/> gives to an option.</summary>
/// <param name="Name">The name of the option, as in <see cref="ProjectKindOption"/>.</param>
/// <param name="Value">The value: that of a choice, <c>true</c> or <c>false</c>, a text, or a number as text.</param>
internal sealed record ChosenProjectOption(string Name, string Value);
