namespace Rustide.Host.Protocol;

/// <summary>Asks for the edits that format code of an open document (FORMAT-019). The host answers with one <see cref="FormatResponse"/>.</summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text to format.</param>
/// <param name="Scope">Which code is formatted.</param>
/// <param name="Style">What the editor uses for this document.</param>
internal sealed record FormatRequest(ulong RequestId, string Path, ulong Version, FormatScope Scope, FormatStyle Style) : IMessageToHost;
