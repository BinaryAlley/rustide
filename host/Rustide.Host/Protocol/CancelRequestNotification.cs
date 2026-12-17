namespace Rustide.Host.Protocol;

/// <summary>Tells the host that the frontend no longer needs a request's results.</summary>
/// <param name="RequestId">The request to cancel.</param>
internal sealed record CancelRequestNotification(ulong RequestId) : IMessageToHost;
