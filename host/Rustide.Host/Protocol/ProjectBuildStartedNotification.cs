namespace Rustide.Host.Protocol;

/// <summary>Reports that the host starts to build one project. A project that is skipped never starts.</summary>
/// <param name="RequestId">The request the project belongs to.</param>
/// <param name="Project">The project.</param>
internal sealed record ProjectBuildStartedNotification(ulong RequestId, BuildProject Project) : IMessageFromHost;
