namespace Rustide.Host.Protocol;

/// <summary>A part of a <see cref="SymbolDescription"/>, which begins on a line of its own.</summary>
/// <param name="Kind">What it tells, one of <see cref="DescriptionSectionKind"/>.</param>
/// <param name="Parts">The text, in order, with no line breaks at its beginning or end.</param>
internal sealed record DescriptionSection(string Kind, IReadOnlyList<DescriptionPart> Parts);
