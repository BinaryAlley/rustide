namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what each piece of a range of an open document is, for coloring. The host answers with one
/// <see cref="ClassifyResponse"/>; it is cancelled when the host no longer has that version.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the range refers to.</param>
/// <param name="Start">Where the range starts, in UTF-16 code units.</param>
/// <param name="End">Where the range ends, in UTF-16 code units.</param>
internal sealed record ClassifyRequest(ulong RequestId, string Path, ulong Version, uint Start, uint End) : IMessageToHost;
