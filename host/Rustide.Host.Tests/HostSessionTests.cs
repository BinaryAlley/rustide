using System.Text.Json;
using System.Text.Json.Nodes;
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
        Assert.Equal([$$$"""{"type":"hostReadyNotification","body":{"protocolVersion":{{{ProtocolVersion.Current}}}}}"""], output.Lines);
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
        Assert.Equal("hostReadyNotification", output.MessageTypes[0]);
        Assert.Equal(["languageKnowledgeChangedNotification", "openWorkspaceResponse"], output.MessageTypes.Skip(1).Order(StringComparer.Ordinal));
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

    [Fact]
    public async Task RunAsync_WhenACompletionListIsAskedFor_ShouldAnswerWithTheListForTheSameRequest()
    {
        // Arrange: in a loose file, the names it declares are offered.
        const string Text = "class Shelf;\nclass Use { void Fill() { S } }\n";
        uint position = (uint)Text.IndexOf("S }", StringComparison.Ordinal) + 1;
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, Text),
            CompletionLine(16, SampleCode.LoosePath, 1, position, new { kind = "typed", character = "S" }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "completionResponse"], output.MessageTypes);
        CompletionResponse response = Assert.Single(output.CompletionResponses);
        Assert.Equal(16UL, response.RequestId);
        CompletionOutcome.Completed completed = Assert.IsType<CompletionOutcome.Completed>(response.Outcome);
        Assert.Contains(completed.Entries, entry => entry.DisplayText == "Shelf" && entry.Kind == "class");
        Assert.Equal(position - 1, completed.Start);
        Assert.Equal(position, completed.End);
    }

    [Fact]
    public async Task RunAsync_WhenACompletionListIsAskedForAClosedDocument_ShouldAnswerCancelled()
    {
        // Arrange
        string[] lines = [CompletionLine(17, SampleCode.LoosePath, 1, 0, new { kind = "invoked" })];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(new CompletionResponse(17, new CompletionOutcome.Cancelled()), Assert.Single(output.CompletionResponses));
    }

    [Fact]
    public async Task RunAsync_WhenTheCompletionPositionIsAfterTheText_ShouldAnswerFailed()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            CompletionLine(18, SampleCode.LoosePath, 1, 1_000, new { kind = "invoked" }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CompletionResponse response = Assert.Single(output.CompletionResponses);
        Assert.Equal(18UL, response.RequestId);
        Assert.IsType<CompletionOutcome.Failed>(response.Outcome);
    }

    [Fact]
    public async Task RunAsync_WhenAnEntryIsDescribedBeforeAnyList_ShouldAnswerCancelledForTheSameRequest()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            JsonSerializer.Serialize(new { type = "completionDescriptionRequest", body = new { requestId = 19UL, path = SampleCode.LoosePath, entryId = 1u } }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "completionDescriptionResponse"], output.MessageTypes);
        Assert.Equal(new CompletionDescriptionResponse(19, new CompletionDescriptionOutcome.Cancelled()), Assert.Single(output.CompletionDescriptionResponses));
    }

    [Fact]
    public async Task RunAsync_WhenAnEntryIsCommittedBeforeAnyList_ShouldAnswerCancelledForTheSameRequest()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            JsonSerializer.Serialize(new
            {
                type = "completionCommitRequest",
                body = new { requestId = 20UL, path = SampleCode.LoosePath, version = 1UL, entryId = 1u, commitCharacter = "(" },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "completionCommitResponse"], output.MessageTypes);
        Assert.Equal(new CompletionCommitResponse(20, new CompletionCommitOutcome.Cancelled()), Assert.Single(output.CompletionCommitResponses));
    }

    /// <summary>Covers COMPLETION-183: the version that a commit names is that of its list, not the one the document has by then.</summary>
    [Fact]
    public async Task RunAsync_WhenAnEntryIsCommittedAfterMoreLetters_ShouldAnswerWithTheEditsForTheVersionOfTheList()
    {
        // Arrange (COMPLETION-183)
        const string Text = "class Shelf;\nclass Use { void Fill() { S } }\n";
        uint position = (uint)Text.IndexOf("S }", StringComparison.Ordinal) + 1;
        await using HostConversation host = new();
        await host.SendAsync(DocumentOpenedLine(SampleCode.LoosePath, 1, Text));
        await host.SendAsync(CompletionLine(31, SampleCode.LoosePath, 1, position, new { kind = "typed", character = "S" }));
        CompletionResponse list = await host.ReceiveAsync("completionResponse", ProtocolJsonContext.Default.CompletionResponse);
        uint entryId = CompletionResults.EntryOf(list.Outcome, "Shelf", "class").Id;
        await host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "documentChangedNotification",
            body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = position, end = position, text = "he" } } },
        }));

        // Act
        await host.SendAsync(CompletionCommitLine(32, SampleCode.LoosePath, 2, entryId));
        CompletionCommitResponse forThePresentVersion = await host.ReceiveAsync("completionCommitResponse", ProtocolJsonContext.Default.CompletionCommitResponse);
        await host.SendAsync(CompletionCommitLine(33, SampleCode.LoosePath, 1, entryId));
        CompletionCommitResponse forTheVersionOfTheList = await host.ReceiveAsync("completionCommitResponse", ProtocolJsonContext.Default.CompletionCommitResponse);

        // Assert
        Assert.Equal(new CompletionCommitResponse(32, new CompletionCommitOutcome.Cancelled()), forThePresentVersion);
        Assert.Equal(33UL, forTheVersionOfTheList.RequestId);
        CompletionCommitOutcome.Committed committed = Assert.IsType<CompletionCommitOutcome.Committed>(forTheVersionOfTheList.Outcome);
        Assert.Equal("class Shelf;\nclass Use { void Fill() { Shelf } }\n", CompletionResults.Apply(Text, committed.Edits));
    }

    [Fact]
    public async Task RunAsync_WhenAPendingCompletionIsCancelled_ShouldAnswerItOnceWithoutFailing()
    {
        // Arrange: a large document, so the request is very likely still running when its cancellation arrives. If it
        // has finished by then, it was rightly answered with its list.
        string text = SampleCode.Orchard + string.Concat(Enumerable.Range(0, 2_000).Select(index => $"public class Extra{index} {{ private Shelf _shelf{index}; }}\n"));
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, text),
            CompletionLine(21, SampleCode.LoosePath, 1, (uint)text.Length, new { kind = "invoked" }),
            """{"type":"cancelRequestNotification","body":{"requestId":21}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CompletionResponse response = Assert.Single(output.CompletionResponses);
        Assert.Equal(21UL, response.RequestId);
        Assert.True(
            response.Outcome is CompletionOutcome.Cancelled or CompletionOutcome.Completed,
            $"a cancelled request should be answered as cancelled, or completed if it had finished, not {response.Outcome}");
    }

    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterACompletionRequest_ShouldAnswerForTheVersionAsked()
    {
        // Arrange: the change is read before the request's work starts, as when a letter is typed right after another.
        const string Text = "class Shelf;\nclass Use { void Fill() { S } }\n";
        uint position = (uint)Text.IndexOf("S }", StringComparison.Ordinal) + 1;
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, Text),
            CompletionLine(30, SampleCode.LoosePath, 1, position, new { kind = "typed", character = "S" }),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = position, end = position, text = "h" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CompletionResponse response = Assert.Single(output.CompletionResponses);
        CompletionOutcome.Completed completed = Assert.IsType<CompletionOutcome.Completed>(response.Outcome);
        Assert.Contains(completed.Entries, entry => entry.DisplayText == "Shelf");
    }

    /// <summary>Covers SYMHIGH-005 and SYMHIGH-030: each answer belongs to the version asked about, though the document changes right after.</summary>
    [Fact]
    public async Task RunAsync_WhenSymbolsAreHighlighted_ShouldAnswerEachRequestWithItsOutcome()
    {
        // Arrange
        (string text, IReadOnlyList<HighlightedRange> expected) = HighlightedText.Parse("class «Shelf»;\nclass Use { ‹Shelf› s; }\n");
        uint end = (uint)text.Length;
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, text),
            HighlightSymbolLine(50, SampleCode.LoosePath, 1, expected[0].Start),
            HighlightSymbolLine(51, SampleCode.LoosePath, 1, 0),
            HighlightSymbolLine(52, SampleCode.LoosePath, 2, expected[0].Start),
            HighlightSymbolLine(53, SampleCode.LoosePath, 1, 1_000),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = end, end, text = "class More { Shelf t; }\n" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        HighlightSymbolResponse[] responses = [.. output.HighlightSymbolResponses.OrderBy(response => response.RequestId)];
        Assert.Equal([50UL, 51UL, 52UL, 53UL], responses.Select(response => response.RequestId));
        HighlightedText.AssertHighlights(expected, responses[0].Outcome, "a name");
        HighlightedText.AssertHighlights([], responses[1].Outcome, "a keyword");
        Assert.IsType<HighlightSymbolOutcome.Cancelled>(responses[2].Outcome);
        Assert.IsType<HighlightSymbolOutcome.Failed>(responses[3].Outcome);
    }

    /// <summary>Covers SYMHIGH-005 and SYMHIGH-030.</summary>
    [Fact]
    public async Task RunAsync_WhenAPendingHighlightIsCancelled_ShouldAnswerItOnceWithoutFailing()
    {
        // Arrange: a text with so many places that the request is very likely still running when its cancellation arrives.
        // If it has finished by then, it was rightly answered with its places.
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, ManyUses),
            HighlightSymbolLine(54, SampleCode.LoosePath, 1, ManyUsesPosition),
            """{"type":"cancelRequestNotification","body":{"requestId":54}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        HighlightSymbolResponse response = Assert.Single(output.HighlightSymbolResponses);
        Assert.Equal(54UL, response.RequestId);
        Assert.True(
            response.Outcome is HighlightSymbolOutcome.Cancelled or HighlightSymbolOutcome.Completed,
            $"a cancelled request should be answered as cancelled, or completed if it had finished, not {response.Outcome}");
    }

    /// <summary>Covers SYMINFO-004 and SYMINFO-040: each answer belongs to the version asked about, though the document changes right after.</summary>
    [Fact]
    public async Task RunAsync_WhenSymbolsAreDescribed_ShouldAnswerEachRequestWithItsOutcome()
    {
        // Arrange
        const string text = "// Tools\nclass Shelf;\n";
        uint start = (uint)ClassifiedText.OffsetOf(text, "class Shelf", "Shelf");
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, text),
            DescribeSymbolLine(60, SampleCode.LoosePath, 1, start),
            DescribeSymbolLine(61, SampleCode.LoosePath, 1, 4),
            DescribeSymbolLine(62, SampleCode.LoosePath, 2, start),
            DescribeSymbolLine(63, SampleCode.LoosePath, 1, 1_000),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = 0U, end = 0U, text = "class More;\n" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        DescribeSymbolResponse[] responses = [.. output.DescribeSymbolResponses.OrderBy(response => response.RequestId)];
        Assert.Equal([60UL, 61UL, 62UL, 63UL], responses.Select(response => response.RequestId));
        SymbolDescription? description = Assert.IsType<DescribeSymbolOutcome.Described>(responses[0].Outcome).Description;
        Assert.NotNull(description);
        Assert.Equal((start, start + (uint)"Shelf".Length), (description.Start, description.End));
        Assert.Null(Assert.IsType<DescribeSymbolOutcome.Described>(responses[1].Outcome).Description);
        Assert.IsType<DescribeSymbolOutcome.Cancelled>(responses[2].Outcome);
        Assert.IsType<DescribeSymbolOutcome.Failed>(responses[3].Outcome);
    }

    /// <summary>Covers SYMINFO-004 and SYMINFO-040.</summary>
    [Fact]
    public async Task RunAsync_WhenAPendingDescriptionIsCancelled_ShouldAnswerItOnceWithoutFailing()
    {
        // Arrange: the first request about a large text is very likely still running when its cancellation arrives.
        // If it has finished by then, it was rightly answered with its description.
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, ManyUses),
            DescribeSymbolLine(64, SampleCode.LoosePath, 1, ManyUsesPosition),
            """{"type":"cancelRequestNotification","body":{"requestId":64}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        DescribeSymbolResponse response = Assert.Single(output.DescribeSymbolResponses);
        Assert.Equal(64UL, response.RequestId);
        Assert.True(
            response.Outcome is DescribeSymbolOutcome.Cancelled or DescribeSymbolOutcome.Described,
            $"a cancelled request should be answered as cancelled, or described if it had finished, not {response.Outcome}");
    }

    /// <summary>Covers GODEF-002 to GODEF-004 and GODEF-010: each answer belongs to the version asked about, though the document changes right after.</summary>
    [Fact]
    public async Task RunAsync_WhenSymbolLocationsAreFound_ShouldAnswerEachRequestWithItsOutcome()
    {
        // Arrange
        const string text = "class Base;\nclass Derived : Base { }\n";
        uint baseDeclaration = (uint)ClassifiedText.OffsetOf(text, "class Base", "Base");
        uint derivedDeclaration = (uint)ClassifiedText.OffsetOf(text, "class Derived", "Derived");
        uint baseInBaseList = (uint)ClassifiedText.OffsetOf(text, "class Derived : Base", "Base");
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, text),
            SymbolLocationLine(70, SampleCode.LoosePath, 1, baseInBaseList, "definition"),
            SymbolLocationLine(71, SampleCode.LoosePath, 1, derivedDeclaration, "base"),
            SymbolLocationLine(72, SampleCode.LoosePath, 1, baseDeclaration, "implementation"),
            SymbolLocationLine(73, SampleCode.LoosePath, 1, 0, "definition"),
            SymbolLocationLine(74, SampleCode.LoosePath, 2, baseInBaseList, "definition"),
            SymbolLocationLine(75, SampleCode.LoosePath, 1, 1_000, "definition"),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        SymbolLocationResponse[] responses = [.. output.SymbolLocationResponses.OrderBy(response => response.RequestId)];
        Assert.Equal([70UL, 71UL, 72UL, 73UL, 74UL, 75UL], responses.Select(response => response.RequestId));
        AssertLocations([new SymbolLocation(SampleCode.LoosePath, 1, 7, 1, 11, ClassCode("Base"))], responses[0].Outcome, "definition");
        AssertLocations([new SymbolLocation(SampleCode.LoosePath, 1, 7, 1, 11, ClassCode("Base"))], responses[1].Outcome, "base");
        AssertLocations([new SymbolLocation(SampleCode.LoosePath, 2, 7, 2, 14, ClassCode("Derived"))], responses[2].Outcome, "implementation");
        AssertLocations([], responses[3].Outcome, "no symbol");
        Assert.IsType<SymbolLocationOutcome.Cancelled>(responses[4].Outcome);
        Assert.IsType<SymbolLocationOutcome.Failed>(responses[5].Outcome);
        Assert.Equal("Base", Assert.IsType<SymbolLocationOutcome.Completed>(responses[2].Outcome).Symbol);
    }

    /// <summary>Returns the parts of the code label of the class <paramref name="name"/>, as GODEF-015 writes them.</summary>
    private static DescriptionPart[] ClassCode(string name) => [new("class", "keyword"), new(" ", null), new(name, "type.class")];

    private static void AssertLocations(IReadOnlyList<SymbolLocation> expected, SymbolLocationOutcome outcome, string testCase)
    {
        Assert.True(outcome is SymbolLocationOutcome.Completed, $"{testCase}: got {outcome}");
        IReadOnlyList<SymbolLocation> actual = ((SymbolLocationOutcome.Completed)outcome).Locations;
        Assert.True(expected.SequenceEqual(actual), $"{testCase}: expected [{string.Join(", ", expected)}], got [{string.Join(", ", actual)}]");
    }

    /// <summary>Covers REFHINT-030 and REFHINT-031.</summary>
    [Fact]
    public async Task RunAsync_WhenReferencesAreCounted_ShouldAnswerEachRequestWithItsOutcome()
    {
        // Arrange
        uint position = (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf");
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            CountReferencesLine(40, SampleCode.LoosePath, 1, position, 99),
            CountReferencesLine(41, SampleCode.LoosePath, 1, position, 0),
            CountReferencesLine(42, SampleCode.LoosePath, 2, position, 99),
            CountReferencesLine(43, SampleCode.LoosePath, 1, 1_000, 99),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CountReferencesResponse[] responses = [.. output.CountReferencesResponses.OrderBy(response => response.RequestId)];
        Assert.Equal([40UL, 41UL, 42UL, 43UL], responses.Select(response => response.RequestId));
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), responses[0].Outcome);
        Assert.Equal(new CountReferencesOutcome.Completed(0, true), responses[1].Outcome);
        Assert.IsType<CountReferencesOutcome.Cancelled>(responses[2].Outcome);
        Assert.IsType<CountReferencesOutcome.Failed>(responses[3].Outcome);
    }

    /// <summary>Covers REFHINT-014 and REFHINT-030: an answer belongs to the version asked about.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterACountReferencesRequest_ShouldCountInTheVersionAsked()
    {
        // Arrange
        uint end = (uint)SampleCode.ShelfAndUse.Length;
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            CountReferencesLine(44, SampleCode.LoosePath, 1, (uint)ClassifiedText.OffsetOf(SampleCode.ShelfAndUse, "class Shelf", "Shelf"), 99),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = end, end, text = "class More { Shelf t; }\n" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CountReferencesResponse response = Assert.Single(output.CountReferencesResponses);
        Assert.Equal(new CountReferencesOutcome.Completed(1, false), response.Outcome);
    }

    /// <summary>Covers REFHINT-014 and REFHINT-030.</summary>
    [Fact]
    public async Task RunAsync_WhenAPendingCountIsCancelled_ShouldAnswerItOnceWithoutFailing()
    {
        // Arrange: so many uses that the request is very likely still running when its cancellation arrives. If it has
        // finished by then, it was rightly answered with its number.
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, ManyUses),
            CountReferencesLine(45, SampleCode.LoosePath, 1, ManyUsesPosition, uint.MaxValue),
            """{"type":"cancelRequestNotification","body":{"requestId":45}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        CountReferencesResponse response = Assert.Single(output.CountReferencesResponses);
        Assert.Equal(45UL, response.RequestId);
        Assert.True(
            response.Outcome is CountReferencesOutcome.Cancelled or CountReferencesOutcome.Completed,
            $"a cancelled request should be answered as cancelled, or completed if it had finished, not {response.Outcome}");
    }

    /// <summary>Covers REFHINT-032, SYMHIGH-030 and SYMINFO-042.</summary>
    [Theory]
    [InlineData("classifyResponse")]
    [InlineData("completionResponse")]
    [InlineData("highlightSymbolResponse")]
    [InlineData("describeSymbolResponse")]
    public async Task RunAsync_WhenAnotherRequestComesWhileReferencesAreCounted_ShouldAnswerItBeforeTheCountEnds(string responseType)
    {
        // Arrange: the other request was answered once before, so that its first, slow run is over, and the count has many
        // thousand uses to go through.
        string largePath = Path.ChangeExtension(SampleCode.LoosePath, ".large.cs");
        string OtherLine(ulong requestId) => responseType switch
        {
            "classifyResponse" => ClassifyLine(requestId, SampleCode.LoosePath, 1, 0, (uint)SampleCode.ShelfAndUse.Length),
            "highlightSymbolResponse" => HighlightSymbolLine(requestId, SampleCode.LoosePath, 1, (uint)"class ".Length),
            "describeSymbolResponse" => DescribeSymbolLine(requestId, SampleCode.LoosePath, 1, (uint)"class ".Length),
            _ => CompletionLine(requestId, SampleCode.LoosePath, 1, (uint)SampleCode.ShelfAndUse.Length, new { kind = "invoked" }),
        };
        await using HostConversation host = new();
        await host.SendAsync(DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse));
        await host.SendAsync(DocumentOpenedLine(largePath, 1, ManyUses));
        await host.SendAsync(OtherLine(1));
        await host.ReceiveUntilAsync(responseType);

        // Act
        await host.SendAsync(CountReferencesLine(2, largePath, 1, ManyUsesPosition, uint.MaxValue));
        await host.SendAsync(OtherLine(3));

        // Assert: waiting for the other answer skips what comes before it, so the count's answer is found only after it.
        JsonNode other = await host.ReceiveUntilAsync(responseType);
        Assert.Equal(3UL, other["requestId"]?.GetValue<ulong>());
        await host.SendAsync("""{"type":"cancelRequestNotification","body":{"requestId":2}}""");
        JsonNode count = await host.ReceiveUntilAsync("countReferencesResponse");
        Assert.Equal(2UL, count["requestId"]?.GetValue<ulong>());
    }

    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterAClassifyRequest_ShouldClassifyTheVersionAsked()
    {
        // Arrange
        string[] lines =
        [
            DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            ClassifyLine(31, SampleCode.LoosePath, 1, 0, (uint)SampleCode.ShelfAndUse.Length),
            JsonSerializer.Serialize(new
            {
                type = "documentChangedNotification",
                body = new { path = SampleCode.LoosePath, version = 2UL, changes = new[] { new { start = 0u, end = 0u, text = "// note\n" } } },
            }),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        ClassifyResponse response = Assert.Single(output.ClassifyResponses);
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(response.Outcome), SampleCode.ShelfAndUse, "Shelf s;", "Shelf"));
    }

    /// <summary>
    /// Covers SYNTAX-083: the notification comes once the open documents are in their projects, so what is asked right after
    /// it is answered with the solution's types. Before it, the document is a loose file.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenASolutionIsLoaded_ShouldSayThatMoreIsKnownOnceItAnswersFromIt()
    {
        // Arrange
        using SampleSolution solution = new();
        await using HostConversation host = new();
        await host.SendAsync(DocumentOpenedLine(solution.UseDocumentPath, 1, SampleSolution.UseDocumentText));
        string? before = await ClassificationOfStoredAsync(host, solution, 1);

        // Act
        await host.SendAsync(OpenWorkspaceLine(2, solution.SolutionPath));

        // Assert
        await host.ReceiveUntilAsync("languageKnowledgeChangedNotification");
        Assert.Null(before);
        Assert.Equal("type.class", await ClassificationOfStoredAsync(host, solution, 3));
    }

    /// <summary>Covers SYNTAX-083: a closed solution is something else than before too.</summary>
    [Fact]
    public async Task RunAsync_WhenTheSolutionIsClosed_ShouldSayThatSomethingElseIsKnownOnceItAnswersWithoutIt()
    {
        // Arrange
        using SampleSolution solution = new();
        await using HostConversation host = new();
        await host.SendAsync(DocumentOpenedLine(solution.UseDocumentPath, 1, SampleSolution.UseDocumentText));
        await host.SendAsync(OpenWorkspaceLine(1, solution.SolutionPath));
        await host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");

        // Act
        await host.SendAsync("""{"type":"workspaceClosedNotification","body":{}}""");

        // Assert
        await host.ReceiveUntilAsync("languageKnowledgeChangedNotification");
        Assert.Null(await ClassificationOfStoredAsync(host, solution, 2));
    }

    /// <summary>Covers SYNTAX-083: code in other files can use the types of a new one.</summary>
    [Fact]
    public async Task RunAsync_WhenSourceFilesAreAdded_ShouldSayThatMoreIsKnownOnceItKnowsThem()
    {
        // Arrange
        const string UseOfLamp = "using Models;\n\nnamespace App;\n\ninternal sealed class Use\n{\n    public Lamp Stored { get; } = new Lamp();\n}\n";
        using SampleSolution solution = new();
        await using HostConversation host = new();
        await host.SendAsync(DocumentOpenedLine(solution.UseDocumentPath, 1, UseOfLamp));
        await host.SendAsync(OpenWorkspaceLine(1, solution.SolutionPath));
        await host.ReceiveAllAsync("languageKnowledgeChangedNotification", "openWorkspaceResponse");
        string lampPath = solution.PathOf("Models/Lamp.cs");
        await File.WriteAllTextAsync(lampPath, "namespace Models;\n\npublic class Lamp;\n", TestContext.Current.CancellationToken);

        // Act
        await host.SendAsync(JsonSerializer.Serialize(new
        {
            type = "sourceFilesAddedNotification",
            body = new { projectPath = solution.PathOf("Models/Models.csproj"), paths = new[] { lampPath } },
        }));

        // Assert
        await host.ReceiveUntilAsync("languageKnowledgeChangedNotification");
        await host.SendAsync(ClassifyLine(2, solution.UseDocumentPath, 1, 0, (uint)UseOfLamp.Length));
        ClassifyResponse response = await host.ReceiveAsync("classifyResponse", ProtocolJsonContext.Default.ClassifyResponse);
        Assert.Equal("type.class", ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(response.Outcome), UseOfLamp, "public Lamp Stored", "Lamp"));
    }

    /// <summary>Covers SYNTAX-083: a load that brought nothing makes nobody ask again.</summary>
    [Fact]
    public async Task RunAsync_WhenTheSolutionCannotBeLoaded_ShouldNotSayThatMoreIsKnown()
    {
        // Arrange
        using SampleSolution solution = new();
        HostOutput output = new();
        string[] lines = [DocumentOpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse), OpenWorkspaceLine(2, solution.PathOf("Missing.slnx"))];

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "openWorkspaceResponse"], output.MessageTypes);
    }

    /// <summary>Covers SYNTAX-083: a cancelled load says nothing either, unless it had ended before the cancellation came.</summary>
    [Fact]
    public async Task RunAsync_WhenTheLoadIsCancelled_ShouldSayThatMoreIsKnownOnlyIfItWasLoaded()
    {
        // Arrange
        using SampleSolution solution = new();
        HostOutput output = new();
        string[] lines = [OpenWorkspaceLine(2, solution.SolutionPath), """{"type":"cancelRequestNotification","body":{"requestId":2}}"""];

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        bool isLoaded = Assert.Single(output.OpenWorkspaceResponses).Completion is EvaluationCompletion.Completed;
        Assert.Equal(isLoaded, output.MessageTypes.Contains("languageKnowledgeChangedNotification"));
    }

    // Asks for the classification of the type of the property `Stored`, a class of the project that the document's project references.
    private static async Task<string?> ClassificationOfStoredAsync(HostConversation host, SampleSolution solution, ulong requestId)
    {
        string text = SampleSolution.UseDocumentText;
        await host.SendAsync(ClassifyLine(requestId, solution.UseDocumentPath, 1, 0, (uint)text.Length));
        ClassifyResponse response = await host.ReceiveAsync("classifyResponse", ProtocolJsonContext.Default.ClassifyResponse);
        return ClassifiedText.ClassificationOf(ClassifiedText.RangesOf(response.Outcome), text, "public Shelf Stored", "Shelf");
    }

    // A class that is used in tens of thousands of places.
    private static string ManyUses =>
        "class Shelf;\n" + string.Concat(Enumerable.Range(0, 20_000).Select(index => $"class Use{index} {{ Shelf Make() {{ var shelf = new Shelf(); return shelf; }} }}\n"));

    private static uint ManyUsesPosition => (uint)"class ".Length;

    private static string HighlightSymbolLine(ulong requestId, string path, ulong version, uint position) =>
        JsonSerializer.Serialize(new { type = "highlightSymbolRequest", body = new { requestId, path, version, position } });

    private static string DescribeSymbolLine(ulong requestId, string path, ulong version, uint position) =>
        JsonSerializer.Serialize(new { type = "describeSymbolRequest", body = new { requestId, path, version, position } });

    private static string SymbolLocationLine(ulong requestId, string path, ulong version, uint position, string relation) =>
        JsonSerializer.Serialize(new { type = "symbolLocationRequest", body = new { requestId, path, version, position, relation } });

    private static string CountReferencesLine(ulong requestId, string path, ulong version, uint position, uint limit) =>
        JsonSerializer.Serialize(new { type = "countReferencesRequest", body = new { requestId, path, version, position, limit } });

    private static string OpenWorkspaceLine(ulong requestId, string solutionPath) =>
        JsonSerializer.Serialize(new { type = "openWorkspaceRequest", body = new { requestId, solutionPath } });

    private static string DocumentOpenedLine(string path, ulong version, string text) =>
        JsonSerializer.Serialize(new { type = "documentOpenedNotification", body = new { path, version, text } });

    private static string ClassifyLine(ulong requestId, string path, ulong version, uint start, uint end) =>
        JsonSerializer.Serialize(new { type = "classifyRequest", body = new { requestId, path, version, start, end, colorizeRegularExpressions = true, colorizeJson = true } });

    private static string CompletionLine(ulong requestId, string path, ulong version, uint position, object trigger) =>
        JsonSerializer.Serialize(new { type = "completionRequest", body = new { requestId, path, version, position, trigger } });

    private static string CompletionCommitLine(ulong requestId, string path, ulong version, uint entryId) =>
        JsonSerializer.Serialize(new { type = "completionCommitRequest", body = new { requestId, path, version, entryId, commitCharacter = (string?)null } });
}
