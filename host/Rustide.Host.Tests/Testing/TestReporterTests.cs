using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;
using TestResult = Rustide.Host.Protocol.TestResult;

namespace Rustide.Host.Tests.Testing;

/// <summary>Tests for <see cref="TestReporter"/>: the batches of TESTEXP-125, and what is no longer sent after a cancellation (TESTEXP-129).</summary>
public sealed class TestReporterTests
{
    private const ulong RequestId = 7;

    private static readonly TestTarget Target = new("C:/Shop/Shop.Tests/Shop.Tests.csproj", "net11.0", "C:/Shop/Shop.Tests/bin/Shop.Tests.dll", IsTestingPlatformApplication: false, IsForDotNetFramework: false);

    private static TestResult[] Results(int count) => [.. Enumerable.Range(0, count).Select(number => new TestResult($"test-{number}", "passed", 0, null, null, null, false))];

    /// <summary>TESTEXP-125: a notification holds at most 1,000 results; the starts go with the first one.</summary>
    [Theory]
    [InlineData(0, new[] { 0 })]
    [InlineData(1, new[] { 1 })]
    [InlineData(1_000, new[] { 1_000 })]
    [InlineData(1_001, new[] { 1_000, 1 })]
    [InlineData(2_500, new[] { 1_000, 1_000, 500 })]
    public void AddResults_WhenThereAreManyResults_ShouldSendThemInBatchesInOrder(int count, int[] batchSizes)
    {
        // Arrange
        HostOutput output = new();
        TestReporter reporter = new(output.Writer, RequestId);
        TestResult[] results = Results(count);

        // Act
        reporter.AddResults(["started-1", "started-2"], results);

        // Assert
        IReadOnlyList<TestResultsNotification> notifications = output.BodiesOf<TestResultsNotification>("testResultsNotification");
        Assert.Equal(batchSizes, notifications.Select(notification => notification.Results.Count));
        Assert.Equal(results, notifications.SelectMany(notification => notification.Results));
        Assert.Equal(["started-1", "started-2"], notifications.SelectMany(notification => notification.StartedTestIdentifiers));
        Assert.Equal(2, notifications[0].StartedTestIdentifiers.Count);
        Assert.All(notifications, notification => Assert.Equal(RequestId, notification.RequestId));
    }

    [Fact]
    public void AddResults_WhenNothingStartedAndNothingEnded_ShouldSendNothing()
    {
        // Arrange
        HostOutput output = new();
        TestReporter reporter = new(output.Writer, RequestId);

        // Act
        reporter.AddResults([], []);

        // Assert
        Assert.Empty(output.Lines);
    }

    /// <summary>TESTEXP-129: after a cancellation the host sends no further result, but still what it has to say and its response.</summary>
    [Fact]
    public void AddResults_WhenTheRequestWasCancelled_ShouldSendNoFurtherResult()
    {
        // Arrange
        HostOutput output = new();
        TestReporter reporter = new(output.Writer, RequestId);
        reporter.AddResults(["test-0"], []);

        // Act
        reporter.Cancel();
        reporter.AddResults(["test-1"], Results(1));
        reporter.AddOutput(TestOutputSeverity.Information, "stopped");
        reporter.Respond(new RunTestsResponse(RequestId, TestRequestOutcome.Cancelled, 0, [], 12));

        // Assert
        Assert.Equal(["testResultsNotification", "testOutputNotification", "runTestsResponse"], output.MessageTypes);
        Assert.Equal(["test-0"], Assert.Single(output.BodiesOf<TestResultsNotification>("testResultsNotification")).StartedTestIdentifiers);
    }

    /// <summary>TESTEXP-123, TESTEXP-124 and TESTEXP-126: each message carries the request it belongs to and what it was given.</summary>
    [Fact]
    public void Add_WhenTestsAreFoundARunStartsAndSomethingIsSaid_ShouldSendEachAsItsMessage()
    {
        // Arrange
        HostOutput output = new();
        TestReporter reporter = new(output.Writer, RequestId);
        DiscoveredTest test = new("one", "Shop.Tests.CartTests.Takes", "Takes", "Shop.Tests", "CartTests", "Takes", null, null, []);

        // Act
        reporter.AddDiscovered(Target, [test], isLast: false);
        reporter.AddDiscovered(Target, [], isLast: true);
        reporter.StartRun(1);
        reporter.AddOutput(TestOutputSeverity.Warning, "careful\r\n\u0001");

        // Assert
        IReadOnlyList<TestsDiscoveredNotification> discovered = output.BodiesOf<TestsDiscoveredNotification>("testsDiscoveredNotification");
        Assert.Equal([(Target.ProjectPath, "net11.0", 1, false), (Target.ProjectPath, "net11.0", 0, true)], discovered.Select(each => (each.ProjectPath, each.TargetFramework, each.Tests.Count, each.IsLast)));
        DiscoveredTest named = Assert.Single(discovered[0].Tests);
        Assert.Equal((test.Identifier, test.FullyQualifiedName, test.Name, test.ClassName), (named.Identifier, named.FullyQualifiedName, named.Name, named.ClassName));
        Assert.Equal(new TestRunStartedNotification(RequestId, 1), Assert.Single(output.BodiesOf<TestRunStartedNotification>("testRunStartedNotification")));
        TestOutputNotification said = Assert.Single(output.BodiesOf<TestOutputNotification>("testOutputNotification"));
        Assert.Equal(RequestId, said.RequestId);
        Assert.Equal([new TestOutput("warning", "careful\r\n\u0001")], said.Outputs);
    }

    /// <summary>Nobody reads the output once the frontend has closed its end, and nothing may fail or wait because of that.</summary>
    [Fact]
    public void Respond_WhenTheOutputWasAbandonedOrIsClosed_ShouldWriteNothingAndNotFail()
    {
        // Arrange
        HostOutput output = new();
        TestReporter abandoned = new(output.Writer, RequestId);
        using MemoryStream closedStream = new();
        closedStream.Dispose();
        TestReporter closed = new(new MessageWriter(closedStream), RequestId);

        // Act
        abandoned.Abandon();
        abandoned.AddResults(["test-0"], Results(1));
        abandoned.Respond(new RunTestsResponse(RequestId, TestRequestOutcome.Completed, 0, [], 12));
        closed.AddOutput(TestOutputSeverity.Information, "nobody hears this");
        closed.Respond(new RunTestsResponse(RequestId, TestRequestOutcome.Completed, 0, [], 12));

        // Assert
        Assert.Empty(output.Lines);
        Assert.Equal(RequestId, closed.RequestId);
    }
}
