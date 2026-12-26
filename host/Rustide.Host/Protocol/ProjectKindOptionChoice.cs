namespace Rustide.Host.Protocol;

/// <summary>One value of a <see cref="ProjectKindOptionType.Choice"/>.</summary>
/// <param name="Value">What names it in a request.</param>
/// <param name="DisplayName">What the dialog shows. It is never empty.</param>
/// <param name="Description">What it means.</param>
internal sealed record ProjectKindOptionChoice(string Value, string DisplayName, string? Description);
