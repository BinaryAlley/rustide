namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the edits that commit an entry of a document's latest completion list, for an entry with no insertion
/// text. An entry is committed for the text its list was made for: the host makes the change on the document it keeps with
/// the list, whatever was typed since. It answers with one <see cref="CompletionCommitResponse"/>, cancelled when the
/// document is not open, the entry is not in the document's latest list, or the version is not the one that list was asked
/// for. Closing the document drops its list, also when the document is opened again (COMPLETION-183).
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text that the entry's list was asked for, which is not always the present one.</param>
/// <param name="EntryId">The entry's identifier.</param>
/// <param name="CommitCharacter">The character the user typed to commit, a string of one character, or <see langword="null"/> for Tab, Enter or a double click.</param>
internal sealed record CompletionCommitRequest(ulong RequestId, string Path, ulong Version, uint EntryId, string? CommitCharacter) : IMessageToHost;
