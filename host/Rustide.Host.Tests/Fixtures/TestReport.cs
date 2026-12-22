using Rustide.Host.Protocol;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Everything the host said about one request to find or to run tests, in the order it said it.</summary>
/// <param name="messages">The messages, from the first to the response.</param>
internal sealed class TestReport(IReadOnlyList<IMessageFromHost> messages)
{
    public IReadOnlyList<IMessageFromHost> Messages { get; } = messages;

    public DiscoverTestsResponse DiscoverResponse => Assert.IsType<DiscoverTestsResponse>(Messages[^1]);

    public RunTestsResponse RunResponse => Assert.IsType<RunTestsResponse>(Messages[^1]);

    public IReadOnlyList<TestsDiscoveredNotification> Discovered => [.. Messages.OfType<TestsDiscoveredNotification>()];

    /// <summary>The tests that were named, whatever project they are in.</summary>
    public IReadOnlyList<DiscoveredTest> Tests => [.. Discovered.SelectMany(notification => notification.Tests)];

    public IReadOnlyList<TestOutput> Outputs => [.. Messages.OfType<TestOutputNotification>().SelectMany(notification => notification.Outputs)];

    public IReadOnlyList<TestResult> Results => [.. Messages.OfType<TestResultsNotification>().SelectMany(notification => notification.Results)];

    /// <summary>Returns the tests that were named for the project whose file is called <paramref name="fileName"/>.</summary>
    public IReadOnlyList<DiscoveredTest> TestsOf(string fileName) =>
        [.. Discovered.Where(notification => Path.GetFileName(notification.ProjectPath) == fileName).SelectMany(notification => notification.Tests)];

    /// <summary>Returns the one test that the list shows as <paramref name="name"/>.</summary>
    public DiscoveredTest Test(string name) => Assert.Single(Tests, test => test.Name == name);

    /// <summary>Returns the one result of the test that the list shows as <paramref name="name"/>.</summary>
    public TestResult ResultOf(string name) => Assert.Single(Results, result => result.TestIdentifier == Test(name).Identifier);

    /// <summary>Returns the position among the messages of the first one for which <paramref name="isWanted"/> holds.</summary>
    public int PositionOf(Func<IMessageFromHost, bool> isWanted)
    {
        int position = Messages.TakeWhile(message => !isWanted(message)).Count();
        Assert.True(position < Messages.Count, "the host never sent the message looked for");
        return position;
    }
}
