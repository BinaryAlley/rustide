namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>test</c> for the tests of test projects, without building and
/// without running a test. The host answers with <see cref="TestOutputNotification"/>s and
/// <see cref="TestsDiscoveredNotification"/>s in the order things happened, and last with one
/// <see cref="DiscoverTestsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file. The .NET SDK is chosen from its folder, as for a build.</param>
/// <param name="Configuration">The solution configuration whose built files are used, or <see langword="null"/> for the solution's default.</param>
/// <param name="Platform">The solution platform, or <see langword="null"/> for the solution's default.</param>
/// <param name="ProjectPaths">The absolute paths of the project files to look in, or <see langword="null"/> for every test project of the solution.</param>
internal sealed record DiscoverTestsRequest(
    ulong RequestId,
    string SolutionPath,
    string? Configuration,
    string? Platform,
    IReadOnlyList<string>? ProjectPaths) : IMessageToHost;
