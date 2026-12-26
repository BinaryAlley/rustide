namespace Rustide.Host.Protocol;

/// <summary>A kind of project that the .NET SDK can create, in one language (NEWPROJ-082).</summary>
/// <param name="Group">Names the kind together with <paramref name="Language"/>, in every version of the SDK.</param>
/// <param name="Language">The language, such as <c>C#</c>, or <see langword="null"/> when the kind says none.</param>
/// <param name="ShortNames">The names for <c>dotnet new</c>, the main one first. There is at least one.</param>
/// <param name="Name">The name, in English.</param>
/// <param name="Description">The author's description, in English.</param>
/// <param name="Labels">The types that the kind gives itself, in its order. The language is not among them.</param>
/// <param name="SuggestedName">The project name that the kind suggests, as it says it.</param>
/// <param name="Editions">The editions of the kind, the newest first. There is at least one.</param>
internal sealed record OfferedProjectKind(
    string Group,
    string? Language,
    IReadOnlyList<string> ShortNames,
    string Name,
    string? Description,
    IReadOnlyList<string> Labels,
    string? SuggestedName,
    IReadOnlyList<ProjectKindEdition> Editions);
