namespace Rustide.Host.Protocol;

/// <summary>Ends an <see cref="OpenWorkspaceRequest"/>.</summary>
/// <param name="RequestId">The request this response ends.</param>
/// <param name="Completion">How the request ended: the workspace is loaded, the request was cancelled, or loading failed.</param>
internal sealed record OpenWorkspaceResponse(ulong RequestId, EvaluationCompletion Completion) : IMessageFromHost;
