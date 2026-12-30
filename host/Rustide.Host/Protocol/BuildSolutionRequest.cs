namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>build</c> to build a solution with MSBuild. The host answers with one
/// <see cref="BuildStartedNotification"/>, then with the start, the output and the end of each project in the order they
/// happen, and last with one <see cref="BuildSolutionResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file. The .NET SDK is chosen from its folder.</param>
/// <param name="Configuration">The solution configuration, or <see langword="null"/> for the solution's default.</param>
/// <param name="Platform">The solution platform, or <see langword="null"/> for the solution's default.</param>
/// <param name="MaximumParallelProjectCount">How many projects may be built at the same time, at least one.</param>
/// <param name="MaximumPendingBatchCount">How many batches of output may be on their way without the frontend having taken them, at least one.</param>
/// <param name="Restore">What to do about the packages: one of <see cref="RestoreChoice"/>.</param>
/// <param name="Task">What to do with the projects: one of <see cref="BuildTask"/>.</param>
/// <param name="ProjectPaths">
/// The absolute paths of the project files that the task is for, at least one, or <see langword="null"/> for all projects
/// that take part. Those that a named project needs are built before it when the task builds.
/// </param>
/// <param name="UnloadedProjectPaths">
/// The absolute paths of the project files that the user has unloaded, or <see langword="null"/> for none. Nothing is done with them and nothing is said of
/// them; a project that needs one is built with what earlier builds left of it (SECTX-048).
/// </param>
internal sealed record BuildSolutionRequest(
    ulong RequestId,
    string SolutionPath,
    string? Configuration,
    string? Platform,
    uint MaximumParallelProjectCount,
    uint MaximumPendingBatchCount,
    string Restore,
    string Task,
    IReadOnlyList<string>? ProjectPaths,
    IReadOnlyList<string>? UnloadedProjectPaths = null) : IMessageToHost;
