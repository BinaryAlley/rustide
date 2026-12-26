namespace Rustide.Host.Protocol;

/// <summary>
/// Asks the host to evaluate projects with MSBuild. The host answers with one <see cref="ProjectEvaluatedNotification"/>
/// per project, in the order evaluations finish, then one <see cref="EvaluateProjectsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">
/// The absolute path of the solution file, or of the project itself when a folder is open without a solution. The file says which configuration and platform
/// each project has in the pair of the solution (BUILDCONFIG-024). The .NET SDK is chosen from its folder, so a <c>global.json</c> above it applies.
/// </param>
/// <param name="ProjectPaths">The absolute paths of the project files to evaluate.</param>
/// <param name="Configuration">The solution configuration to evaluate in, or <see langword="null"/> for the solution's default.</param>
/// <param name="Platform">The solution platform to evaluate in, or <see langword="null"/> for the solution's default.</param>
internal sealed record EvaluateProjectsRequest(
    ulong RequestId,
    string SolutionPath,
    IReadOnlyList<string> ProjectPaths,
    string? Configuration = null,
    string? Platform = null) : IMessageToHost;
