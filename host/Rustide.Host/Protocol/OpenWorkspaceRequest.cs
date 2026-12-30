namespace Rustide.Host.Protocol;

/// <summary>
/// Asks the host to load a solution's projects for the language services. The host answers with one
/// <see cref="OpenWorkspaceResponse"/>. A workspace opened before is closed first.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file.</param>
/// <param name="Configuration">The solution configuration whose symbols the language services use, or <see langword="null"/> for the default.</param>
/// <param name="Platform">The solution platform whose symbols the language services use, or <see langword="null"/> for the default.</param>
/// <param name="UnloadedProjectPaths">
/// The absolute paths of the project files that the user has unloaded, or <see langword="null"/> for none. Their code is not known; what others use of them
/// comes from their built files (SECTX-048).
/// </param>
internal sealed record OpenWorkspaceRequest(
    ulong RequestId,
    string SolutionPath,
    string? Configuration = null,
    string? Platform = null,
    IReadOnlyList<string>? UnloadedProjectPaths = null) : IMessageToHost;
