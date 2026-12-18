namespace Rustide.Host.Protocol;

/// <summary>A classified range of a document's text.</summary>
/// <param name="Start">Where the range starts, in UTF-16 code units.</param>
/// <param name="Length">The range's length in UTF-16 code units.</param>
/// <param name="Classification">The classification's name, one of the shared classification names.</param>
internal sealed record ClassifiedRange(uint Start, uint Length, string Classification);
