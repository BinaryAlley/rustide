namespace Rustide.Host.Protocol;

/// <summary>One declaration with inheritance relationships, or one group of global imports (INHERIT-015, INHERIT-031).</summary>
/// <param name="Line">The line the declaration's name begins on, counted from 1.</param>
/// <param name="Name">The declaration's name, or the name of a global imports group.</param>
/// <param name="Kind">What the declaration is: one of the names in <see cref="CompletionEntryKinds"/>; <c>namespace</c> for a global imports group.</param>
/// <param name="Title">The heading of a global imports group, or <see langword="null"/> for a declaration.</param>
/// <param name="Targets">What the declaration is related to, in the order in which the list shows them.</param>
internal sealed record InheritanceMarginItem(uint Line, string Name, string Kind, string? Title, IReadOnlyList<InheritanceTarget> Targets);
