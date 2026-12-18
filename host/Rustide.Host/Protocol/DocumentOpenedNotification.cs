namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the host that the frontend opened a document: from now on the frontend owns its text, and the language
/// services use this text instead of the file's.
/// </summary>
/// <param name="Path">The absolute path of the document's file.</param>
/// <param name="Version">The version of the text.</param>
/// <param name="Text">The whole text.</param>
internal sealed record DocumentOpenedNotification(string Path, ulong Version, string Text) : IMessageToHost;
