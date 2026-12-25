namespace Rustide.Host.Protocol;

/// <summary>A symbol whose uses are found: the one that was asked about, or one that belongs together with it (FINDREF-025).</summary>
/// <param name="Number">Identifies the definition within its search. Counted from 0 in the order in which they are told.</param>
/// <param name="Code">Its label, such as <c>class Basket</c>, as the parts it is colored by, in reading order.</param>
/// <param name="Icon">What kind of symbol it is, one of <see cref="CompletionEntryKinds"/>.</param>
/// <param name="Path">The absolute path of the file that declares it, or <see langword="null"/> when no file of the solution does.</param>
/// <param name="Line">The line where its name begins there, counted from 1; <see langword="null"/> without a path.</param>
/// <param name="Column">The column where its name begins there, counted from 1 in UTF-16 code units; <see langword="null"/> without a path.</param>
internal sealed record ReferenceDefinition(uint Number, IReadOnlyList<DescriptionPart> Code, string Icon, string? Path, uint? Line, uint? Column);
