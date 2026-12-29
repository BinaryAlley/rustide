namespace Rustide.Host.Protocol;

/// <summary>Tells the host that the frontend has taken batches of a list of declarations, so that the host may send as many more (GOTOALL-022).</summary>
/// <param name="RequestId">The request the batches belong to.</param>
/// <param name="BatchCount">How many batches were taken since the last time, at least one.</param>
internal sealed record DeclarationsTakenNotification(ulong RequestId, uint BatchCount) : IMessageToHost;
