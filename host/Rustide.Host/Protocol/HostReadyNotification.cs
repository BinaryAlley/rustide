namespace Rustide.Host.Protocol;

/// <summary>Tells the frontend that the host has started, and which protocol version it speaks. Always the first message.</summary>
/// <param name="ProtocolVersion">The protocol version the host speaks.</param>
internal sealed record HostReadyNotification(uint ProtocolVersion) : IMessageFromHost;
