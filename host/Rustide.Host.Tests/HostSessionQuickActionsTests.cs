using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> answers the requests for quick actions and for what they change: once each, only for the
/// text it has, and only for a list that still lives (QUICKACT-022 to QUICKACT-026). Which actions there are is not looked at here.
/// </summary>
public sealed class HostSessionQuickActionsTests(QuickActionsSolution solution) : IClassFixture<QuickActionsSolution>
{
    private const string Cancelled = """{"kind":"cancelled"}""";
    private const string Expired = """{"kind":"expired"}""";

    /// <summary>Covers QUICKACT-023: a version the language host does not have, older or newer, is answered as cancelled.</summary>
    [Theory]
    [InlineData("the version before", -1)]
    [InlineData("a version that is still to come", 1)]
    public async Task RunAsync_WhenTheVersionForActionsIsAnother_ShouldAnswerCancelled(string testCase, int difference)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1, 0, 0);

        // Assert
        Assert.True(outcome.ToJsonString() == Cancelled, $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers QUICKACT-023: a document that is not open, or no longer, is answered as cancelled.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentForActionsIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        await solution.CloseAsync(solution.UsePath);

        // Act
        JsonNode closed = await solution.AskAsync(solution.UsePath, version, 0, 0);
        JsonNode neverOpened = await solution.AskAsync(Path.ChangeExtension(solution.UsePath, ".missing.cs"), 1, 0, 0);

        // Assert
        Assert.Equal(Cancelled, closed.ToJsonString());
        Assert.Equal(Cancelled, neverOpened.ToJsonString());
    }

    /// <summary>
    /// Covers QUICKACT-023: a place outside the text, inside a character or with its end before its start is answered as failed with a
    /// reason, and the host goes on. The text has 8 code units, of which those at 3 and 4 are one character.
    /// </summary>
    [Theory]
    [InlineData("a caret behind the end", 9, 9)]
    [InlineData("an end behind the end", 0, 9)]
    [InlineData("the largest place", uint.MaxValue, uint.MaxValue)]
    [InlineData("a caret inside a character", 4, 4)]
    [InlineData("a start inside a character", 4, 6)]
    [InlineData("an end inside a character", 0, 4)]
    [InlineData("an end before its start", 6, 2)]
    public async Task RunAsync_WhenThePlaceForActionsIsWrong_ShouldAnswerFailedAndGoOn(string testCase, uint start, uint end)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, "// 𝄞 a\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, start, end);
        JsonNode next = await solution.AskAsync(solution.UsePath, version, 0, 0);

        // Assert
        Assert.True(QuickActionsSolution.KindOf(outcome) == "failed", $"{testCase}: {outcome.ToJsonString()}");
        Assert.Equal(["kind", "message"], outcome.AsObject().Select(property => property.Key));
        Assert.False(string.IsNullOrWhiteSpace(outcome["message"]?.GetValue<string>()), testCase);
        Assert.Equal("listed", QuickActionsSolution.KindOf(next));
    }

    /// <summary>Covers QUICKACT-022 and QUICKACT-023: every place that is in the text gets a list, which may have no actions.</summary>
    [Theory]
    [InlineData("the beginning", "// 𝄞 a\n", 0, 0)]
    [InlineData("the end", "// 𝄞 a\n", 8, 8)]
    [InlineData("the whole text", "// 𝄞 a\n", 0, 8)]
    [InlineData("before a character of two units", "// 𝄞 a\n", 3, 3)]
    [InlineData("a character of two units", "// 𝄞 a\n", 3, 5)]
    [InlineData("an empty text", "", 0, 0)]
    public async Task RunAsync_WhenThePlaceForActionsIsInTheText_ShouldAnswerWithAList(string testCase, string text, uint start, uint end)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, text);

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, start, end);

        // Assert
        Assert.True(QuickActionsSolution.KindOf(outcome) == "listed", $"{testCase}: {outcome.ToJsonString()}");
    }

    /// <summary>Covers QUICKACT-023: no two lists have the same number, whatever their document, version and place are.</summary>
    [Fact]
    public async Task RunAsync_WhenActionsAreAskedForAgain_ShouldNeverUseANumberOfAListTwice()
    {
        // Arrange
        List<ulong> lists = [];
        ulong useVersion = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        ulong otherVersion = await solution.OpenAsync(solution.OtherPath, "");

        // Act
        for (int round = 0; round < 3; round++)
        {
            lists.Add(QuickActionsSolution.ListOf(await solution.AskAsync(solution.UsePath, useVersion, QuickActionsSolution.MistakePlace, QuickActionsSolution.MistakePlace)));
            lists.Add(QuickActionsSolution.ListOf(await solution.AskAsync(solution.UsePath, useVersion, 0, 0)));
            lists.Add(QuickActionsSolution.ListOf(await solution.AskAsync(solution.OtherPath, otherVersion, 0, 0)));
            await solution.CloseAsync(solution.UsePath);
            useVersion = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        }

        // Assert
        Assert.Equal(lists.Distinct(), lists);
    }

    /// <summary>Covers QUICKACT-023: in a list every action, a child too, has a number of its own.</summary>
    [Fact]
    public async Task RunAsync_WhenActionsAreListed_ShouldGiveEachANumberOfItsOwn()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, QuickActionsSolution.MistakePlace, QuickActionsSolution.MistakePlace);

        // Assert
        IReadOnlyList<uint> numbers = [.. QuickActionsSolution.AllActionsOf(outcome).Select(action => action["action"]!.GetValue<uint>())];
        Assert.NotEmpty(numbers);
        Assert.Equal(numbers.Distinct(), numbers);
    }

    /// <summary>Covers QUICKACT-023: a line with more mistakes than a list may have actions gets a list within the limits.</summary>
    [Fact]
    public async Task RunAsync_WhenThereAreTooManyActions_ShouldLeaveOutTheOthers()
    {
        // Arrange
        string fields = string.Concat(Enumerable.Range(0, 201).Select(index => $"Missing{index} gone{index}; "));
        ulong version = await solution.OpenAsync(solution.UsePath, $"class Use {{ {fields}}}\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, 0, 0);

        // Assert
        int count = QuickActionsSolution.AllActionsOf(outcome).Count;
        Assert.InRange(count, 1, 200);
        Assert.InRange(QuickActionsSolution.LevelsOf(outcome["actions"]!), 1, 3);
    }

    /// <summary>Covers QUICKACT-023: a title and a message that repeat a very long name are cut, or their action is left out.</summary>
    [Theory]
    [InlineData("letters of one unit", "a", 20_000)]
    [InlineData("letters of two units", "𠀀", 10_000)]
    [InlineData("letters of two units, moved by one", "a𠀀", 7_000)]
    public async Task RunAsync_WhenANameIsVeryLong_ShouldKeepTitlesAndMessagesWithinTheirLimits(string testCase, string letters, int count)
    {
        // Arrange
        string name = string.Concat(Enumerable.Repeat(letters, count));
        ulong version = await solution.OpenAsync(solution.UsePath, $"class Use {{ {name} gone; }}\n");

        // Act
        JsonNode outcome = await solution.AskAsync(solution.UsePath, version, 0, 0);

        // Assert
        foreach (JsonNode action in QuickActionsSolution.AllActionsOf(outcome))
        {
            string title = action["title"]!.GetValue<string>();
            string message = action["diagnostic"]?["message"]?.GetValue<string>() ?? "";
            Assert.True(title.Length <= 1_000, $"{testCase}: a title has {title.Length} units");
            Assert.True(message.Length <= 10_000, $"{testCase}: a message has {message.Length} units");
            Assert.True(IsWhole(title) && IsWhole(message), $"{testCase}: a text is cut inside a character");
        }
    }

    /// <summary>Covers QUICKACT-025: a list that was never made, and an action that a list does not have, are answered as expired.</summary>
    [Fact]
    public async Task RunAsync_WhenTheListOrTheActionIsUnknown_ShouldAnswerExpired()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);

        // Act
        JsonNode unknownList = await solution.AskForChangesAsync(solution.UsePath, version, ulong.MaxValue, action);
        JsonNode unknownAction = await solution.AskForChangesAsync(solution.UsePath, version, list, uint.MaxValue);

        // Assert
        Assert.Equal(Expired, unknownList.ToJsonString());
        Assert.Equal(Expired, unknownAction.ToJsonString());
    }

    /// <summary>Covers QUICKACT-024 and QUICKACT-025: a list can be used more than once, for the preview and for applying, until the next one of its document.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherListOfTheDocumentWasMade_ShouldAnswerExpiredForTheOneBefore()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);

        // Act
        JsonNode first = await solution.AskForChangesAsync(solution.UsePath, version, list, action);
        JsonNode second = await solution.AskForChangesAsync(solution.UsePath, version, list, action);
        (ulong nextList, uint nextAction) = await solution.ListAsync(solution.UsePath, version);
        JsonNode before = await solution.AskForChangesAsync(solution.UsePath, version, list, action);
        JsonNode next = await solution.AskForChangesAsync(solution.UsePath, version, nextList, nextAction);

        // Assert
        AssertWorkedOut(first);
        Assert.Equal(first.ToJsonString(), second.ToJsonString());
        Assert.Equal(Expired, before.ToJsonString());
        AssertWorkedOut(next);
    }

    /// <summary>Covers QUICKACT-024: asking for the actions of another document leaves the list of the first alone.</summary>
    [Fact]
    public async Task RunAsync_WhenAListOfAnotherDocumentWasMade_ShouldKeepTheList()
    {
        // Arrange
        ulong otherVersion = await solution.OpenAsync(solution.OtherPath, "namespace App;\n\ninternal sealed class Other;\n");
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);
        await solution.AskAsync(solution.OtherPath, otherVersion, 0, 0);

        // Act
        JsonNode outcome = await solution.AskForChangesAsync(solution.UsePath, version, list, action);

        // Assert
        AssertWorkedOut(outcome);
    }

    /// <summary>Covers QUICKACT-024 and QUICKACT-025: the list goes when its document changes, also when it is closed and opened with the same text.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task RunAsync_WhenTheDocumentOfTheListChanged_ShouldAnswerExpired(bool isReopened)
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);
        ulong next;
        if (isReopened)
        {
            await solution.CloseAsync(solution.UsePath);
            next = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        }
        else
        {
            next = await solution.ChangeAsync(solution.UsePath);
        }

        // Act
        JsonNode outcome = await solution.AskForChangesAsync(solution.UsePath, next, list, action);

        // Assert
        Assert.Equal(Expired, outcome.ToJsonString());
    }

    /// <summary>Covers QUICKACT-025: an action is worked out for the solution of its list, so a change of another document ends it too.</summary>
    [Fact]
    public async Task RunAsync_WhenAnotherDocumentChangedSinceTheList_ShouldAnswerExpired()
    {
        // Arrange
        await solution.OpenAsync(solution.OtherPath, "namespace App;\n\ninternal sealed class Other;\n");
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);
        await solution.ChangeAsync(solution.OtherPath);

        // Act
        JsonNode outcome = await solution.AskForChangesAsync(solution.UsePath, version, list, action);

        // Assert
        Assert.Equal(Expired, outcome.ToJsonString());
    }

    /// <summary>Covers QUICKACT-024: a change right behind the request for actions leaves no list that could still be used.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentChangesRightAfterTheRequestForActions_ShouldNotKeepAList()
    {
        // Arrange: the lines go to the host together, so that it reads the change while it works on the request.
        solution.AssertRequestsAreKnown();
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        ulong requestId = solution.NextNumber();
        ulong next = solution.NextNumber();
        await solution.Host.SendAsync(QuickActionsSolution.ActionsLine(requestId, solution.UsePath, version, QuickActionsSolution.MistakePlace, QuickActionsSolution.MistakePlace)
            + "\n" + QuickActionsSolution.ChangedLine(solution.UsePath, next));
        JsonNode answer = await solution.ReceiveOutcomeAsync("quickActionsResponse", requestId);
        Assert.Contains(QuickActionsSolution.KindOf(answer), new[] { "cancelled", "listed" });

        // Act
        JsonNode outcome = await solution.AskForChangesAsync(solution.UsePath, next, answer["list"]?.GetValue<ulong>() ?? ulong.MaxValue, 0);

        // Assert
        Assert.Equal(Expired, outcome.ToJsonString());
    }

    /// <summary>Covers QUICKACT-025: what an action changes is told only for the version that the host has of an open document.</summary>
    [Fact]
    public async Task RunAsync_WhenTheVersionForChangesIsAnotherOrTheDocumentIsNotOpen_ShouldAnswerCancelled()
    {
        // Arrange
        ulong version = await solution.OpenAsync(solution.UsePath, QuickActionsSolution.Code);
        (ulong list, uint action) = await solution.ListAsync(solution.UsePath, version);

        // Act
        JsonNode older = await solution.AskForChangesAsync(solution.UsePath, version - 1, list, action);
        JsonNode newer = await solution.AskForChangesAsync(solution.UsePath, version + 1, list, action);
        await solution.CloseAsync(solution.UsePath);
        JsonNode closed = await solution.AskForChangesAsync(solution.UsePath, version, list, action);

        // Assert
        Assert.Equal(Cancelled, older.ToJsonString());
        Assert.Equal(Cancelled, newer.ToJsonString());
        Assert.Equal(Cancelled, closed.ToJsonString());
    }

    /// <summary>Covers QUICKACT-022 to QUICKACT-026: a cancelled request is answered too, exactly once, and as cancelled unless it was already done.</summary>
    [Fact]
    public async Task RunAsync_WhenRequestsAboutActionsAreCancelled_ShouldAnswerEachOnce()
    {
        // Arrange
        string[] lines =
        [
            DiagnosticsSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            QuickActionsSolution.ActionsLine(5, SampleCode.LoosePath, 1, 0, 0),
            QuickActionsSolution.ChangesLine(6, SampleCode.LoosePath, 1, ulong.MaxValue, 0),
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":6}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":5}}""",
            """{"type":"cancelRequestNotification","body":{"requestId":6}}""",
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        Assert.Equal(["hostReadyNotification", "quickActionChangesResponse", "quickActionsResponse"], output.MessageTypes.Order(StringComparer.Ordinal));
        Dictionary<ulong, string?> endings = output.Lines.Select(HostOutput.ParseEnvelope).Where(message => message.Type != "hostReadyNotification")
            .ToDictionary(message => message.Body["requestId"]!.GetValue<ulong>(), message => QuickActionsSolution.KindOf(message.Body["outcome"]!));
        Assert.Equal([5UL, 6UL], endings.Keys.Order());
        Assert.Contains(endings[5], new[] { "cancelled", "listed" });
        Assert.Contains(endings[6], new[] { "cancelled", "expired" });
    }

    /// <summary>
    /// Covers QUICKACT-022 to QUICKACT-026: requests that nobody cancelled are each answered once too, also when a newer one of the same
    /// document is there already, since only the frontend cancels.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenSeveralRequestsForActionsComeTogether_ShouldAnswerEachOnce()
    {
        // Arrange
        ulong[] requests = [2, 3, 4];
        string[] lines =
        [
            DiagnosticsSolution.OpenedLine(SampleCode.LoosePath, 1, SampleCode.ShelfAndUse),
            .. requests.Select(requestId => QuickActionsSolution.ActionsLine(requestId, SampleCode.LoosePath, 1, 0, 0)),
        ];
        HostOutput output = new();

        // Act
        await new HostSession(new StringReader(string.Join("\n", lines)), output.Writer, TextWriter.Null).RunAsync();

        // Assert
        IReadOnlyList<JsonNode> answers = [.. output.Lines.Select(HostOutput.ParseEnvelope).Where(message => message.Type == "quickActionsResponse").Select(message => message.Body)];
        Assert.Equal(requests, answers.Select(answer => answer["requestId"]!.GetValue<ulong>()).Order());
    }

    // Checks that the host worked the action out, whatever it found: that is only possible while the list lives.
    private static void AssertWorkedOut(JsonNode outcome) =>
        Assert.True(QuickActionsSolution.KindOf(outcome) is "changes" or "nothing" or "notPossible", $"the outcome is {outcome.ToJsonString()}");

    private static bool IsWhole(string text)
    {
        for (int index = 0; index < text.Length; index++)
        {
            if (char.IsHighSurrogate(text[index]) && index + 1 < text.Length && char.IsLowSurrogate(text[index + 1]))
            {
                index++;
            }
            else if (char.IsSurrogate(text[index]))
            {
                return false;
            }
        }
        return true;
    }
}
