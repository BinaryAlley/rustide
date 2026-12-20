namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the places in an open document that mean the same as the name at a position (SYMHIGH-030). The host answers
/// with one <see cref="HighlightSymbolResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">A place in the name or directly behind it, in UTF-16 code units.</param>
internal sealed record HighlightSymbolRequest(ulong RequestId, string Path, ulong Version, uint Position) : IMessageToHost;
