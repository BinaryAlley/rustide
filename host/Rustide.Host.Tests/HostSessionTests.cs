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
        Assert.Equal(["""{"type":"hostReadyNotification","body":{"protocolVersion":2}}"""], output.Lines);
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

    [Fact]
    public async Task RunAsync_WhenAnOpenDocumentIsClassified_ShouldAnswerWithItsClassifiedRanges()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            ClassifyLine(7, SampleCode.LoosePath, 1, 0, (uint)SampleCode.ShelfAndUse.Length),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "classifyResponse"], output.MessageTypes);
        ClassifyResponse response = Assert.Single(output.ClassifyResponses);
        Assert.Equal(7UL, response.RequestId);
        IReadOnlyList<ClassifiedRange> ranges = ClassifiedText.RangesOf(response.Outcome);
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ranges, SampleCode.ShelfAndUse, "Shelf s;", "Shelf"));
    }

    [Fact]
    public async Task RunAsync_WhenADocumentChangesBeforeItIsClassified_ShouldClassifyTheNewVersionAndCancelTheOldOne()
    {
        // Arrange
        const string After = "class Crate;\nclass Use { Crate c; }\n";
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, "class Shelf;\nclass Use { Crate c; }\n"),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = 6u, end = 11u, text = "Crate" } } },
            }),
            ClassifyLine(8, SampleCode.LoosePath, 2, 0, (uint)After.Length),
            ClassifyLine(9, SampleCode.LoosePath, 1, 0, 1),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Dictionary<ulong, ClassifyOutcome> outcomes = output.ClassifyResponses.ToDictionary(response => response.RequestId, response => response.Outcome);
        Assert.Equal([8UL, 9UL], outcomes.Keys.Order());
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(outcomes[8]), After, "Crate c;", "Crate"));
        Assert.IsType<ClassifyOutcome.Cancelled>(outcomes[9]);
    }

    [Fact]
    public async Task RunAsync_WhenADocumentIsClosedBeforeItIsClassified_ShouldAnswerCancelled()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = SampleCode.LoosePath } }),
            ClassifyLine(10, SampleCode.LoosePath, 1, 0, 1),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(new ClassifyResponse(10, new ClassifyOutcome.Cancelled()), Assert.Single(output.ClassifyResponses));
    }

    [Fact]
    public async Task RunAsync_WhenAChangeDoesNotFitTheDocument_ShouldAnswerLaterRequestsAboutItAsCancelled()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = 0u, end = 1_000u, text = "" } } },
            }),
            ClassifyLine(11, SampleCode.LoosePath, 2, 0, 0),
            ClassifyLine(12, SampleCode.LoosePath, 1, 0, 1),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(2, output.ClassifyResponses.Count);
        Assert.All(output.ClassifyResponses, response => Assert.IsType<ClassifyOutcome.Cancelled>(response.Outcome));
    }

    [Fact]
    public async Task RunAsync_WhenTheRangeDoesNotFitTheDocument_ShouldAnswerFailed()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            ClassifyLine(13, SampleCode.LoosePath, 1, 0, 1_000),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        ClassifyResponse response = Assert.Single(output.ClassifyResponses);
        Assert.Equal(13UL, response.RequestId);
        Assert.IsType<ClassifyOutcome.Failed>(response.Outcome);
    }

    [Fact]
    public async Task RunAsync_WhenAPendingClassifyIsCancelled_ShouldAnswerItOnceWithoutFailing()
    {
        // Arrange: a large document, so the request is very likely still running when its cancellation arrives. If it
        // has finished by then, it was rightly answered with its ranges.
        string text = SampleCode.Orchard + string.Concat(Enumerable.Range(0, 2_000).Select(index => $"public class Extra{index} {{ private Shelf _shelf{index}; }}\n"));
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, text),
            ClassifyLine(14, SampleCode.LoosePath, 1, 0, (uint)text.Length),
            """{"type":"cancelRequestNotification","body":{"requestId":14}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        ClassifyResponse response = Assert.Single(output.ClassifyResponses);
        Assert.Equal(14UL, response.RequestId);
        Assert.True(
            response.Outcome is ClassifyOutcome.Cancelled or ClassifyOutcome.Classified,
            $"a cancelled request should be answered as cancelled, or classified if it had finished, not {response.Outcome}");
    }

    [Fact]
    public async Task RunAsync_WhenAWorkspaceIsOpened_ShouldAnswerWithTheOpenWorkspaceResponse()
    {
        // Arrange
        using SampleSolution solution = new();
        HostOutput output = new();
        string requestLine = JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId = 3UL, solutionPath = solution.SolutionPath } });

        // Act
        await new HostSession(new StringReader(requestLine + "\n"), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "openWorkspaceResponse"], output.MessageTypes);
        Assert.Equal(new OpenWorkspaceResponse(3, new EvaluationCompletion.Completed()), Assert.Single(output.OpenWorkspaceResponses));
    }

    [Fact]
    public async Task RunAsync_WhenTheWorkspaceSolutionIsMissing_ShouldAnswerFailed()
    {
        // Arrange
        using SampleSolution solution = new();
        HostOutput output = new();
        string requestLine = JsonSerializer.Serialize(new
        {
            type = "openWorkspaceRequest",
            body = new { requestId = 4UL, solutionPath = solution.PathOf("Missing.slnx") },
        });

        // Act
        await new HostSession(new StringReader(requestLine), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        OpenWorkspaceResponse response = Assert.Single(output.OpenWorkspaceResponses);
        Assert.Equal(4UL, response.RequestId);
        EvaluationCompletion.Failed failed = Assert.IsType<EvaluationCompletion.Failed>(response.Completion);
        Assert.False(string.IsNullOrWhiteSpace(failed.Message));
    }

    [Fact]
    public async Task RunAsync_WhenNotificationsAboutDocumentsAndTheWorkspaceAreValid_ShouldHandleThemWithoutDiagnostics()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new
                {
                    path = SampleCode.LoosePath,
                    version = 2UL,
                    changes = new[] { new { start = 0u, end = 0u, text = "// é𝄞\n" }, new { start = 13u, end = 13u, text = "\n" } },
                },
            }),
            JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = SampleCode.LoosePath } }),
            """{"type":"workspaceClosedNotification","body":{}}""",
        ];
        HostOutput output = new();
        StringWriter diagnostics = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, diagnostics).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification"], output.MessageTypes);
        Assert.Equal("", diagnostics.ToString());
    }

    [Fact]
    public async Task RunAsync_WhenTheWorkspaceIsClosedWhileADocumentIsOpen_ShouldStillClassifyItAsALooseFile()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            """{"type":"workspaceClosedNotification","body":{}}""",
            ClassifyLine(15, SampleCode.LoosePath, 1, 0, (uint)SampleCode.ShelfAndUse.Length),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        ClassifyResponse response = Assert.Single(output.ClassifyResponses);
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(response.Outcome), SampleCode.ShelfAndUse, "Shelf s;", "Shelf"));
    }

    private static string DocumentOpenedLine(string path, ulong version, string text) =>
        JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path, version, text } });

    private static string ClassifyLine(ulong requestId, string path, ulong version, uint start, uint end) =>
        JsonSerializer.Serialize(new { type = "classifyRequest", body = new { requestId, path, version, start, end } });
}
