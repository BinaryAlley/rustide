namespace Rustide.Host.Protocol;

/// <summary>Tells the host that the frontend has taken batches of a build's output, so that the host may send as many more.</summary>
/// <param name="RequestId">The request the output belongs to.</param>
/// <param name="BatchCount">How many batches were taken since the last time, at least one.</param>
internal sealed record BuildOutputTakenNotification(ulong RequestId, uint BatchCount) : IMessageToHost;
