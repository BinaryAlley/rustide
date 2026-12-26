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
            {"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":"run"}}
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

    /// <summary>Covers RESTORE-046: the host of the language services restores nothing either, whatever the wish about restoring is.</summary>
    [Theory]
    [InlineData("run")]
    [InlineData("leaveOut")]
    [InlineData("only")]
    public async Task RunAsync_WhenTheHostOfTheLanguageServicesIsAskedToRestore_ShouldIgnoreTheRequest(string restore)
    {
        // Arrange
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new HostSession(new StringReader(RequestLine($"\"{restore}\"")), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Single(diagnostics.ToString().Split('\n'), said => said.StartsWith("Ignored", StringComparison.Ordinal));
    }

    /// <summary>Covers RESTORE-046: a request with a wish about restoring that the host does not know is refused as a whole.</summary>
    [Theory]
    [InlineData("null")]
    [InlineData("\"\"")]
    [InlineData("\"Only\"")]
    [InlineData("\"only \"")]
    [InlineData("\"sometimes\"")]
    [InlineData("true")]
    [InlineData("0")]
    [InlineData("[\"only\"]")]
    public async Task RunAsync_WhenTheWishAboutRestoringIsNotKnown_ShouldRefuseTheRequest(string restoreJson)
    {
        // Arrange
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new BuildSession(new StringReader(RequestLine(restoreJson)), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Single(diagnostics.ToString().Split('\n'), said => said.StartsWith("Ignored", StringComparison.Ordinal));
    }

    private static string RequestLine(string restoreJson) =>
        """{"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/Shop.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":1,"maximumPendingBatchCount":1,"restore":CHOICE}}"""
            .Replace("CHOICE", restoreJson, StringComparison.Ordinal);
}
