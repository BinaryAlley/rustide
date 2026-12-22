namespace Rustide.Host.Protocol;

/// <summary>
/// Says that the tests of a <see cref="RunTestsRequest"/> have been found and the run begins. It is sent once, after the
/// last <see cref="TestsDiscoveredNotification"/> and before the first result, also when no test will run.
/// </summary>
/// <param name="RequestId">The request whose run begins.</param>
/// <param name="TestCount">The number of tests that will run.</param>
internal sealed record TestRunStartedNotification(ulong RequestId, uint TestCount) : IMessageFromHost;
