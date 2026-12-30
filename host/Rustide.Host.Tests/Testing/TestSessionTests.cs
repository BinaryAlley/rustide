using System.IO.Pipelines;
using Rustide.Host.Building;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for what keeps the modes of the host apart (TESTEXP-120): <see cref="TestSession"/> only finds and runs tests,
/// and neither <see cref="HostSession"/> nor <see cref="BuildSession"/> ever does.
/// </summary>
public sealed class TestSessionTests
{
    private const string TestRequests = """
        {"type":"discoverTestsRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"projectPaths":null}}
        {"type":"runTestsRequest","body":{"requestId":2,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"projects":null}}
        """;

    [Fact]
    public async Task RunAsync_WhenTheHostOfTheLanguageServicesIsAskedForTests_ShouldIgnoreTheRequests()
    {
        // Arrange
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new HostSession(new StringReader(TestRequests), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(2, diagnostics.ToString().Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal)));
    }

    [Fact]
    public async Task RunAsync_WhenTheHostThatBuildsIsAskedForTests_ShouldIgnoreTheRequests()
    {
        // Arrange
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new BuildSession(new StringReader(TestRequests), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(2, diagnostics.ToString().Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal)));
    }

    [Fact]
    public async Task RunAsync_WhenAskedForSomethingElseThanTests_ShouldIgnoreIt()
    {
        // Arrange
        const string Lines = """
            {"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1}}
            {"type":"cancelRequestNotification","body":{"requestId":1}}
            {"type":"discoverTestsRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"projectPaths":[null]}}
            not a message
            """;
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new TestSession(new StringReader(Lines), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(4, diagnostics.ToString().Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal)));
    }

    /// <summary>TESTEXP-120: only the host itself, which does nothing but this run, ends every program that it has started.</summary>
    [Fact]
    public async Task RunAsync_WhenTheProcessDoesOtherWorkToo_ShouldNotEndTheProgramsOfThatWork()
    {
        // Arrange
        const string Line = """{"type":"runTestsRequest","body":{"requestId":2,"solutionPath":"C:/this-solution-does-not-exist/Shop.slnx","configuration":null,"platform":null,"projects":null}}""";
        List<BuildProgram> others = [];
        Pipe input = new();
        Pipe output = new();
        using StreamWriter toSession = new(input.Writer.AsStream()) { AutoFlush = true };
        using StreamReader fromSession = new(output.Reader.AsStream());

        // Act
        Task session = new TestSession(new StreamReader(input.Reader.AsStream()), new MessageWriter(output.Writer.AsStream()), TextWriter.Null).RunAsync();
        await toSession.WriteAsync((Line + "\n").AsMemory(), TestContext.Current.CancellationToken);
        // Which of them start while the session looks for the SDK is not known, so one follows the other until it has answered or there are many.
        Task answered = Task.Run(async () =>
        {
            while (await fromSession.ReadLineAsync() is { } line && !line.Contains("runTestsResponse", StringComparison.Ordinal))
            {
            }
        }, TestContext.Current.CancellationToken);
        do
        {
            others.Add(new BuildProgram());
        }
        while (!answered.IsCompleted && others.Count < 20);
        await answered;
        await input.Writer.CompleteAsync();
        await session;

        // Assert
        List<int> exitCodes = [];
        foreach (BuildProgram other in others)
        {
            using (other)
            {
                exitCodes.Add(await other.CloseAsync());
            }
        }
        Assert.All(exitCodes, exitCode => Assert.Equal(0, exitCode));
    }

    [Fact]
    public async Task RunAsync_WhenTheInputEndsWithoutARequest_ShouldEnd()
    {
        // Arrange
        HostOutput output = new();

        // Act
        await new TestSession(new StringReader(""), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
    }
}
