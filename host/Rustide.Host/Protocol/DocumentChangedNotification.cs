namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the host how an open document's text changed to make a new version. The changes refer to the previous version
/// the host was sent, are in order and do not overlap.
/// </summary>
/// <param name="Path">The absolute path of the document's file.</param>
/// <param name="Version">The version the changes make.</param>
/// <param name="Changes">The changes, in order.</param>
internal sealed record DocumentChangedNotification(string Path, ulong Version, IReadOnlyList<DocumentChange> Changes) : IMessageToHost;
