namespace Rustide.Host.Protocol;

/// <summary>Reports that the host has read the solution and its projects and starts to build them.</summary>
/// <param name="RequestId">The request the build belongs to.</param>
/// <param name="Configuration">The solution configuration that is built.</param>
/// <param name="Platform">The solution platform that is built.</param>
/// <param name="ProjectCount">The number of projects the build covers: those of the solution, and those outside it that others need.</param>
/// <param name="StartedAt">When the build started, as local time in ISO 8601 with the offset from UTC.</param>
internal sealed record BuildStartedNotification(ulong RequestId, string Configuration, string Platform, uint ProjectCount, string StartedAt) : IMessageFromHost;
