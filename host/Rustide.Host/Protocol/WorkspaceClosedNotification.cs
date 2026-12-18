namespace Rustide.Host.Protocol;

/// <summary>
/// Tells the host that the frontend closed its solution: from now on every document is treated as a loose file.
/// </summary>
internal sealed record WorkspaceClosedNotification : IMessageToHost;
