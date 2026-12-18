namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the description of an entry of a document's latest completion list. The host answers with one
/// <see cref="CompletionDescriptionResponse"/>, cancelled when the entry is no longer in that list.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="EntryId">The entry's identifier.</param>
internal sealed record CompletionDescriptionRequest(ulong RequestId, string Path, uint EntryId) : IMessageToHost;
