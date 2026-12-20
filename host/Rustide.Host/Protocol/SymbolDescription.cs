namespace Rustide.Host.Protocol;

/// <summary>What is known about a name (SYMINFO-041).</summary>
/// <param name="Start">Where the name begins, in UTF-16 code units.</param>
/// <param name="End">Where it ends, in UTF-16 code units.</param>
/// <param name="EntryKind">What the symbol is: one of the names in <see cref="CompletionEntryKinds"/>, or <see langword="null"/> when that is not known.</param>
/// <param name="Accessibility">Who may use it, as in <see cref="CompletionEntry"/>; <see langword="null"/> for what has no accessibility, such as a local.</param>
/// <param name="Sections">The parts of the description, in the order in which they are shown.</param>
internal sealed record SymbolDescription(uint Start, uint End, string? EntryKind, string? Accessibility, IReadOnlyList<DescriptionSection> Sections);
