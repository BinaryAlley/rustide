namespace Rustide.Host.Protocol;

/// <summary>Ends a <see cref="ReadDumpRequest"/> (MEMPROF-113). The host has closed the dump and its three files.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Outcome">How the request ended.</param>
internal sealed record ReadDumpResponse(ulong RequestId, ReadDumpOutcome Outcome) : IMessageFromHost;
