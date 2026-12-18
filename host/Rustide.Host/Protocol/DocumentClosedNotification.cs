namespace Rustide.Host.Protocol;

/// <summary>Tells the host that the frontend closed a document: the language services use the file's text again.</summary>
/// <param name="Path">The absolute path of the document's file.</param>
internal sealed record DocumentClosedNotification(string Path) : IMessageToHost;
