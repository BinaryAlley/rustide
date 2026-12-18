using Rustide.Host.Building;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for what keeps the two modes of the host apart: <see cref="BuildSession"/> only builds, and <see cref="HostSession"/> never does.</summary>
public sealed class BuildSessionTests
{
    [Fact]
    public async Task RunAsync_WhenTheHostOfTheLanguageServicesIsAskedToBuild_ShouldIgnoreTheRequest()
    {
        // Arrange
        const string Lines = """
            {"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1}}
            {"type":"buildOutputTakenNotification","body":{"requestId":1,"batchCount":1}}
            """;
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new HostSession(new StringReader(Lines), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(2, diagnostics.ToString().Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal)));
    }

    [Fact]
    public async Task RunAsync_WhenTheInputEndsWithoutARequest_ShouldEnd()
    {
        // Arrange
        HostOutput output = new();

        // Act
        await new BuildSession(new StringReader(""), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
    }
}
