namespace Rustide.Host.Protocol;

/// <summary>A piece of a document's text that does nothing.</summary>
/// <param name="Start">Where the piece starts, in UTF-16 code units.</param>
/// <param name="Length">The piece's length in UTF-16 code units.</param>
/// <param name="Kind">What the piece is, one of <see cref="UnnecessaryCodeKind"/>.</param>
internal readonly record struct UnnecessaryRange(uint Start, uint Length, string Kind);
