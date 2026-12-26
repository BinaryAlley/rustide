using Rustide.Host.Building;
using Rustide.Host.Projects;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Projects;

/// <summary>
/// Tests for what keeps the modes of the host apart (NEWPROJ-080): <see cref="ProjectSession"/> only lists kinds of projects
/// and creates projects, and no other session ever does.
/// </summary>
public sealed class ProjectSessionTests
{
    private const string ProjectRequests = """
        {"type":"listProjectKindsRequest","body":{"requestId":1,"folder":"C:/Water","cacheFolder":"C:/Local","userSettingsFolder":null}}
        {"type":"createProjectRequest","body":{"requestId":2,"cacheFolder":"C:/Local","userSettingsFolder":null,"group":"g","language":null,"framework":null,"projectName":"a","projectFolder":"C:/a","options":[],"solution":null}}
        """;

    [Theory]
    [InlineData("language services")]
    [InlineData("build")]
    [InlineData("test")]
    public async Task RunAsync_WhenAHostOfAnotherModeIsAskedForProjects_ShouldIgnoreTheRequests(string mode)
    {
        // Arrange
        HostOutput output = new();
        StringWriter diagnostics = new();
        StringReader input = new(ProjectRequests);

        // Act
        await (mode switch
        {
            "build" => new BuildSession(input, output.Writer, diagnostics).RunAsync(),
            "test" => new TestSession(input, output.Writer, diagnostics).RunAsync(),
            _ => new HostSession(input, output.Writer, diagnostics).RunAsync(),
        });

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(2, CountIgnored(diagnostics));
    }

    [Fact]
    public async Task RunAsync_WhenAskedForSomethingElseThanProjects_ShouldIgnoreIt()
    {
        // Arrange
        const string Lines = """
            {"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1}}
            {"type":"cancelRequestNotification","body":{"requestId":1}}
            {"type":"discoverTestsRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"projectPaths":null}}
            {"type":"createProjectRequest","body":{"requestId":2}}
            not a message
            """;
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new ProjectSession(new StringReader(Lines), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal(5, CountIgnored(diagnostics));
    }

    [Fact]
    public async Task RunAsync_WhenTheInputEndsWithoutARequest_ShouldEnd()
    {
        // Arrange
        HostOutput output = new();

        // Act
        await new ProjectSession(new StringReader(""), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
    }

    private static int CountIgnored(StringWriter diagnostics) => diagnostics.ToString().Split('\n').Count(line => line.StartsWith("Ignored", StringComparison.Ordinal));
}
