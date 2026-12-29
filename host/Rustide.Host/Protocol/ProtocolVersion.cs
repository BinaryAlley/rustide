namespace Rustide.Host.Protocol;

/// <summary>The protocol version, as <c>rustide-host-protocol</c> defines it.</summary>
internal static class ProtocolVersion
{
    /// <summary>The version this host speaks. The frontend refuses a host that reports another one.</summary>
    public const uint Current = 31;
}
