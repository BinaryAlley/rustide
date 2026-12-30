namespace Rustide.Host.Protocol;

/// <summary>Says what a <see cref="TestCollector"/> left when the tests of a project had run for one target framework.</summary>
/// <param name="RequestId">The request this notification belongs to.</param>
/// <param name="CollectorName">The name of the collector.</param>
/// <param name="ProjectPath">The absolute path of the project file.</param>
/// <param name="TargetFramework">The target framework, such as <c>net10.0</c>.</param>
/// <param name="FilePaths">The absolute paths of the files that it left, all in its folder for files.</param>
/// <param name="Messages">What it said, and what the host says about it.</param>
internal sealed record TestsCollectedNotification(
    ulong RequestId,
    string CollectorName,
    string ProjectPath,
    string TargetFramework,
    IReadOnlyList<string> FilePaths,
    IReadOnlyList<TestOutput> Messages) : IMessageFromHost;
