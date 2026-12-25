namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for every place in the solution that uses the symbol at a position of an open document (FINDREF-024). The host tells
/// them in <see cref="ReferencesFoundNotification"/>s and ends with one <see cref="FindReferencesResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">A place in the name or directly behind it, in UTF-16 code units.</param>
internal sealed record FindReferencesRequest(ulong RequestId, string Path, ulong Version, uint Position) : IMessageToHost;
