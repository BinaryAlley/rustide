namespace Rustide.Host.Protocol;

/// <summary>Reports progress of a run, in batches.</summary>
/// <param name="RequestId">The request whose run it is.</param>
/// <param name="StartedTestIdentifiers">The tests that began to run since the notification before.</param>
/// <param name="Results">The tests that ended since the notification before.</param>
internal sealed record TestResultsNotification(
    ulong RequestId,
    IReadOnlyList<string> StartedTestIdentifiers,
    IReadOnlyList<TestResult> Results) : IMessageFromHost;
