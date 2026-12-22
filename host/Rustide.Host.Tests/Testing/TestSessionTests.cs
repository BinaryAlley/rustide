using Rustide.Host.Building;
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
