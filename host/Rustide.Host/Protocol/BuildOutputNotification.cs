namespace Rustide.Host.Protocol;

/// <summary>A batch of what a build says, in order.</summary>
/// <param name="RequestId">The request the output belongs to.</param>
/// <param name="OmittedOutputCount">
/// How many outputs without a diagnostic were left out since the batch before this one, directly before or among
/// <paramref name="Outputs"/>, because they came faster than the frontend took them.
/// </param>
/// <param name="Outputs">The outputs, none when there is nothing to say but how many were left out.</param>
internal sealed record BuildOutputNotification(ulong RequestId, ulong OmittedOutputCount, IReadOnlyList<BuildOutput> Outputs) : IMessageFromHost;
