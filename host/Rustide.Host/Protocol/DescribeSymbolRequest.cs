namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what is known about the name at a position of an open document (SYMINFO-040). The host answers with one
/// <see cref="DescribeSymbolResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">A place in the name or directly behind it, in UTF-16 code units.</param>
internal sealed record DescribeSymbolRequest(ulong RequestId, string Path, ulong Version, uint Position) : IMessageToHost;
