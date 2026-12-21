namespace Rustide.Host.Protocol;

/// <summary>Something a declaration is related to (INHERIT-031).</summary>
/// <param name="Relationship">How the target relates to the declaration: one of the names in <see cref="InheritanceRelationships"/>.</param>
/// <param name="Name">The target's name, written without a namespace.</param>
/// <param name="Kind">What the target is: one of the names in <see cref="CompletionEntryKinds"/>.</param>
/// <param name="Path">The absolute path of the file the target is declared in, or <see langword="null"/> when its declaration is not in the source files.</param>
/// <param name="Line">The line the target's declaration begins on, counted from 1, or <see langword="null"/> when it has no source declaration.</param>
/// <param name="Column">The column the target's declaration begins at, counted from 1 in UTF-16 code units, or <see langword="null"/> when it has no source declaration.</param>
internal sealed record InheritanceTarget(string Relationship, string Name, string Kind, string? Path, uint? Line, uint? Column);
