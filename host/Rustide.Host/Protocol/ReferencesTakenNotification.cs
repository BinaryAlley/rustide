namespace Rustide.Host.Protocol;

/// <summary>Tells the host that the frontend has taken batches of a search for references, so that the host may send as many more (FINDREF-026).</summary>
/// <param name="RequestId">The request the batches belong to.</param>
/// <param name="BatchCount">How many batches were taken since the last time, at least one.</param>
internal sealed record ReferencesTakenNotification(ulong RequestId, uint BatchCount) : IMessageToHost;
