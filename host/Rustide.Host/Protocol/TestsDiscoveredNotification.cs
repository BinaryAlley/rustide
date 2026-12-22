namespace Rustide.Host.Protocol;

/// <summary>Names tests of one project and target framework.</summary>
/// <param name="RequestId">The request the tests were found for.</param>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="TargetFramework">The target framework the tests were found for, such as <c>net10.0</c>.</param>
/// <param name="Tests">The tests, which may be none.</param>
/// <param name="IsLast">
/// Whether this is the last notification for the project and target framework: it has no tests but those named for it
/// since the request began.
/// </param>
internal sealed record TestsDiscoveredNotification(
    ulong RequestId,
    string ProjectPath,
    string TargetFramework,
    IReadOnlyList<DiscoveredTest> Tests,
    bool IsLast) : IMessageFromHost;
