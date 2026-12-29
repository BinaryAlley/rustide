namespace Rustide.Host.Protocol;

/// <summary>A batch of what a <see cref="ListDeclarationsRequest"/> has found so far (GOTOALL-022).</summary>
/// <param name="RequestId">The request the batch belongs to.</param>
/// <param name="Files">The files, each told whole and once in a request.</param>
internal sealed record DeclarationsFoundNotification(ulong RequestId, IReadOnlyList<DeclaringFile> Files) : IMessageFromHost;
