using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>Tests for <see cref="HostSession.RunAsync"/>: the whole conversation with the frontend.</summary>
public sealed class HostSessionTests
{
    [Fact]
    public async Task RunAsync_WhenInputIsEmpty_ShouldSendOnlyTheReadyNotification()
    {
        // Arrange
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(""), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["""{"type":"hostReadyNotification","body":{"protocolVersion":1}}"""], output.Lines);
    }

    [Fact]
    public async Task RunAsync_WhenInputEndsAfterARequest_ShouldAnswerItBeforeReturning()
    {
        // Arrange
        using SampleProjects projects = new();
        HostOutput output = new();
        string requestLine = JsonSerializer.Serialize(new
        {
            type = "evaluateProjectsRequest",
            body = new { requestId = 1UL, solutionFolder = projects.SolutionFolder, projectPaths = new[] { projects.WebProjectPath } },
        });

        // Act
        await new HostSession(new StringReader(requestLine + "\n"), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "projectEvaluatedNotification", "evaluateProjectsResponse"], output.MessageTypes);
        Assert.Equal(new EvaluateProjectsResponse(1, new EvaluationCompletion.Completed()), Assert.Single(output.Responses));
    }

    [Fact]
    public async Task RunAsync_WhenLinesAreHostile_ShouldIgnoreEachWithADiagnosticAndKeepRunning()
    {
        // Arrange
        string[] lines =
        [
            "",
            "   ",
            "not json",
            "{}",
            "null",
            "\0",
            """{"type":"cancelRequestNotification","body":{"requestId":2},"extra":1}""",
            """{"type":"evaluateProjectsRequest","body":{"requestId":3,"solutionFolder":"C:/","projectPaths":[],"extra":1}}""",
            """{"type":"extraNotification","body":{}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":" """ + new string('a', 1_048_576) + "\"}}",
            new string('[', 1_000) + new string(']', 1_000),
            """{"type":"cancelRequestNotification","body":{"requestId":404}}""",
        ];
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        string[] diagnosticLines = diagnostics.ToString().Split(Environment.NewLine, StringSplitOptions.RemoveEmptyEntries);
        Assert.Equal(lines.Length, diagnosticLines.Length);
        Assert.Contains("404", diagnosticLines[^1], StringComparison.Ordinal);
    }

    [Fact]
    public async Task RunAsync_WhenAHostileLineComesBeforeARequest_ShouldStillAnswerTheRequest()
    {
        // Arrange
        using SampleProjects projects = new();
        HostOutput output = new();
        string requestLine = JsonSerializer.Serialize(new
        {
            type = "evaluateProjectsRequest",
            body = new { requestId = 2UL, solutionFolder = projects.SolutionFolder, projectPaths = new[] { projects.BrokenProjectPath } },
        });

        // Act
        await new HostSession(new StringReader("not json\n" + requestLine), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(new EvaluateProjectsResponse(2, new EvaluationCompletion.Completed()), Assert.Single(output.Responses));
    }
}
