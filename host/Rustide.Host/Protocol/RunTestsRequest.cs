namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>test</c> to find the tests of the chosen projects again and then to
/// run the chosen ones, without building. The host answers with <see cref="TestOutputNotification"/>s at any time, first
/// with <see cref="TestsDiscoveredNotification"/>s for the chosen projects, then with one
/// <see cref="TestRunStartedNotification"/>, then with <see cref="TestResultsNotification"/>s, and last with one
/// <see cref="RunTestsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="SolutionPath">The absolute path of the solution file. The .NET SDK is chosen from its folder, as for a build.</param>
/// <param name="Configuration">The solution configuration whose built files are used, or <see langword="null"/> for the solution's default.</param>
/// <param name="Platform">The solution platform, or <see langword="null"/> for the solution's default.</param>
/// <param name="Projects">What to run, or <see langword="null"/> for all tests of every test project of the solution.</param>
internal sealed record RunTestsRequest(
    ulong RequestId,
    string SolutionPath,
    string? Configuration,
    string? Platform,
    IReadOnlyList<TestProjectSelection>? Projects) : IMessageToHost;
