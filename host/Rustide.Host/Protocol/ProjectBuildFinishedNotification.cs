namespace Rustide.Host.Protocol;

/// <summary>Reports how one project ended. All its output was sent before.</summary>
/// <param name="RequestId">The request the project belongs to.</param>
/// <param name="Project">The project.</param>
/// <param name="Outcome">How it ended.</param>
/// <param name="DurationMilliseconds">How long it took, from its start to its end.</param>
/// <param name="IsCompiled">Whether its code was compiled in this build, with or without success.</param>
internal sealed record ProjectBuildFinishedNotification(
    ulong RequestId,
    BuildProject Project,
    ProjectBuildOutcome Outcome,
    ulong DurationMilliseconds,
    bool IsCompiled) : IMessageFromHost;
