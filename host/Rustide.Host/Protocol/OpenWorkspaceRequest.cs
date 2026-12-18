namespace Rustide.Host.Protocol;

/// <summary>
/// Asks the host to load a solution's projects for the language services. The host answers with one
/// <see cref="OpenWorkspaceResponse"/>. A workspace opened before is closed first.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file.</param>
internal sealed record OpenWorkspaceRequest(ulong RequestId, string SolutionPath) : IMessageToHost;
