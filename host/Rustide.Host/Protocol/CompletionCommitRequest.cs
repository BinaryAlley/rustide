namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the edits that commit an entry of a document's latest completion list, for an entry with no insertion
/// text. The host answers with one <see cref="CompletionCommitResponse"/>, cancelled when it no longer has the version
/// or the entry is no longer in that list.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the edits are to apply to.</param>
/// <param name="EntryId">The entry's identifier.</param>
/// <param name="CommitCharacter">The character the user typed to commit, a string of one character, or <see langword="null"/> for Tab, Enter or a double click.</param>
internal sealed record CompletionCommitRequest(ulong RequestId, string Path, ulong Version, uint EntryId, string? CommitCharacter) : IMessageToHost;
