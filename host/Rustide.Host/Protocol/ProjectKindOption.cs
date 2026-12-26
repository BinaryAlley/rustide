namespace Rustide.Host.Protocol;

/// <summary>Something that can be chosen when a project of a kind is created, besides its framework (NEWPROJ-082).</summary>
/// <param name="Name">Names the option in a <see cref="CreateProjectRequest"/>.</param>
/// <param name="DisplayName">What the dialog shows, without the mark for an access key. It is never empty.</param>
/// <param name="Description">What the option does.</param>
/// <param name="Type">What values it can have.</param>
/// <param name="DefaultValue">Its value when a request does not name it: <c>true</c> or <c>false</c> for a yes or no.</param>
/// <param name="IsRequired">Whether the kind demands a value in the request, also when there is a default.</param>
/// <param name="UsableWith">With which values of other options it has an effect, or <see langword="null"/> when it always has.</param>
internal sealed record ProjectKindOption(
    string Name,
    string DisplayName,
    string? Description,
    ProjectKindOptionType Type,
    string? DefaultValue,
    bool IsRequired,
    ProjectKindOptionUse? UsableWith);
