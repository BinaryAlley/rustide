namespace Rustide.Host.Protocol;

/// <summary>A place in a document that means the same as the name a <see cref="HighlightSymbolRequest"/> asks about.</summary>
/// <param name="Start">Where it begins, in UTF-16 code units.</param>
/// <param name="End">Where it ends, in UTF-16 code units.</param>
/// <param name="Kind">What the name does there, one of <see cref="HighlightKind"/>.</param>
internal readonly record struct HighlightedRange(uint Start, uint End, string Kind);
