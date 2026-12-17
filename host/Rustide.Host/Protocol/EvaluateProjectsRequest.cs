namespace Rustide.Host.Protocol;

/// <summary>
/// Asks the host to evaluate projects with MSBuild. The host answers with one <see cref="ProjectEvaluatedNotification"/>
/// per project, in the order evaluations finish, then one <see cref="EvaluateProjectsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionFolder">The solution's folder. The .NET SDK is chosen from here, so a <c>global.json</c> above it applies.</param>
/// <param name="ProjectPaths">The absolute paths of the project files to evaluate.</param>
internal sealed record EvaluateProjectsRequest(ulong RequestId, string SolutionFolder, IReadOnlyList<string> ProjectPaths) : IMessageToHost;
