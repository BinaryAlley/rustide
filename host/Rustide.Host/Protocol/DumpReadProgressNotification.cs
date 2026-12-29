namespace Rustide.Host.Protocol;

/// <summary>Tells how far the host is with a <see cref="ReadDumpRequest"/> (MEMPROF-113).</summary>
/// <param name="RequestId">The request.</param>
/// <param name="ObjectCount">How many objects were read so far.</param>
internal sealed record DumpReadProgressNotification(ulong RequestId, ulong ObjectCount) : IMessageFromHost;
