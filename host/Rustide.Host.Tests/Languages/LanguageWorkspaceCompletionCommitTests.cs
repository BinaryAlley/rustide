using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for <see cref="LanguageWorkspace.CommitCompletionAsync"/> when the document has moved on since the list was asked
/// for (COMPLETION-183): an entry is committed for the text its list was made for, so every edit here is checked in that
/// text, never in the present one. Carrying the edits forward is the frontend's part.
/// </summary>
public sealed class LanguageWorkspaceCompletionCommitTests(CompletionSolution solution) : IClassFixture<CompletionSolution>
{
    private const string SystemTextUsing = "using System.Text;\n";
    private const string ThreadingUsing = "using System.Threading;\n";

    private static readonly CompletionTrigger Invoked = new CompletionTrigger.Invoked();

    /// <summary>What was done since the list, the statement the list was asked for in, the text of now, and the character that commits.</summary>
    public static TheoryData<string, string, string, string?> TextsSinceTheListOfAType => new()
    {
        { "nothing", "        StrBu$$", CompletionCode.InBody("        StrBu"), null },
        { "nothing, after the first letter", "        S$$", CompletionCode.InBody("        S"), null },
        { "nothing, with a character that commits", "        StrBu$$", CompletionCode.InBody("        StrBu"), "." },
        { "letters typed", "        StrBu$$", CompletionCode.InBody("        StrBuild"), null },
        { "letters typed after the first one, for which the list was asked", "        S$$", CompletionCode.InBody("        StrBu"), null },
        { "letters deleted", "        StrBu$$", CompletionCode.InBody("        Str"), null },
        { "the whole word deleted", "        StrBu$$", CompletionCode.InBody("        "), null },
        { "text typed in front of the word", "        StrBu$$", CompletionCode.InBody("        _ = StrBu"), null },
        { "a line put in above the word", "        StrBu$$", CompletionCode.InBody("        Water();\n        StrBu"), null },
        { "text typed behind the word", "        StrBu$$", CompletionCode.InBody("        StrBu value;"), null },
        { "the character that commits typed behind the word", "        StrBu$$", CompletionCode.InBody("        StrBu."), "." },
        { "the using that the entry needs added", "        StrBu$$", WithSystemText(CompletionCode.InBody("        StrBu")), null },
        { "another using added", "        StrBu$$", "using System.Linq;\n" + CompletionCode.InBody("        StrBu"), null },
        { "all text deleted", "        StrBu$$", "", null },
    };

    /// <summary>What was done since the list, the statement the list was asked for in, and the statement of now.</summary>
    public static TheoryData<string, string, string> StatementsSinceTheListOfASnippet => new()
    {
        { "nothing", "        cw$$", "        cw" },
        { "nothing, after the first letter", "        c$$", "        c" },
        { "a letter typed", "        c$$", "        cw" },
        { "a letter deleted", "        cw$$", "        c" },
        { "text typed in front of the word", "        cw$$", "        Water(); cw" },
        { "text typed behind the word", "        cw$$", "        cw\"a\"" },
    };

    /// <summary>What was done since the list, the member the list was asked for in, and the member of now.</summary>
    public static TheoryData<string, string, string> MembersSinceTheListOfAnOverride => new()
    {
        { "nothing", "    override ToS$$", "    override ToS" },
        { "letters typed", "    override ToS$$", "    override ToStri" },
        { "letters deleted", "    override ToS$$", "    override T" },
        { "a member put in above", "    override ToS$$", "    private int _added;\n\n    override ToS" },
    };

    /// <summary>Covers COMPLETION-023 and COMPLETION-183.</summary>
    [Theory]
    [MemberData(nameof(TextsSinceTheListOfAType))]
    public async Task CommitCompletionAsync_WhenTheTextChangedSinceTheListOfAType_ShouldMakeTheEditsForTheTextOfTheList(
        string since,
        string statement,
        string textOfNow,
        string? commitCharacter)
    {
        // Arrange (COMPLETION-023, COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody(statement));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened), "StringBuilder", "class");
        solution.ChangeTo(opened.Text, textOfNow);

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, builder, commitCharacter);

        // Assert: the whole word of the list's text is replaced and one using is added, and nothing else.
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, since);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        Assert.Equal(WithSystemText(CompletionCode.InBody("        StringBuilder")), edited);
        AssertCaretAfter("        StringBuilder", edited, committed);
    }

    /// <summary>Covers COMPLETION-068 and COMPLETION-183.</summary>
    [Theory]
    [MemberData(nameof(StatementsSinceTheListOfASnippet))]
    public async Task CommitCompletionAsync_WhenTheTextChangedSinceTheListOfASnippet_ShouldExpandItInTheTextOfTheListWithTheCaretInside(
        string since,
        string statement,
        string statementOfNow)
    {
        // Arrange (COMPLETION-068, COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody(statement));
        CompletionEntry snippet = CompletionResults.EntryOf(await CompleteAsync(opened), "cw", "snippet");
        solution.ChangeTo(opened.Text, CompletionCode.InBody(statementOfNow));

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, snippet);

        // Assert
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, since);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        Assert.Equal(CompletionCode.InBody("        Console.WriteLine();"), edited);
        AssertCaretAfter("        Console.WriteLine(", edited, committed);
    }

    /// <summary>Covers COMPLETION-183.</summary>
    [Theory]
    [MemberData(nameof(MembersSinceTheListOfAnOverride))]
    public async Task CommitCompletionAsync_WhenTheTextChangedSinceTheListOfAnOverride_ShouldWriteTheMemberInTheTextOfTheList(
        string since,
        string member,
        string memberOfNow)
    {
        // Arrange (COMPLETION-183)
        const string Overridden = "    public override string ToString()\n    {\n        return base.ToString();";
        OpenedText opened = solution.Open(CompletionCode.AmongMembers(member));
        CompletionEntry toString = CompletionResults.EntryOf(await CompleteAsync(opened), "ToString()", "method");
        solution.ChangeTo(opened.Text, CompletionCode.AmongMembers(memberOfNow));

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, toString);

        // Assert: which line endings Roslyn writes into a new member is not what this test is about.
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, since);
        string edited = CompletionResults.Apply(opened.Text, committed.Edits);
        Assert.Equal(CompletionCode.AmongMembers(Overridden + "\n    }"), edited.ReplaceLineEndings("\n"));
        AssertCaretAfter(Overridden, edited, committed);
    }

    /// <summary>
    /// Covers COMPLETION-065 and COMPLETION-183: the word of a preprocessor directive begins behind its <c>#</c>, which is
    /// neither replaced nor put in again, by the edits and by the text that the frontend puts in itself.
    /// </summary>
    [Theory]
    [InlineData("#$$", "#", "#if")]
    [InlineData("#i$$", "i", "#if")]
    [InlineData("#i$$", null, "#if")]
    [InlineData("#if$$", null, "#if")]
    [InlineData("# i$$", null, "# if")]
    public async Task CommitCompletionAsync_WhenADirectiveWasBegun_ShouldCompleteItWithoutASecondSign(string begun, string? typed, string expected)
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody(begun));
        CompletionTrigger trigger = typed is null ? Invoked : new CompletionTrigger.Typed(typed);
        CompletionOutcome.Completed list = CompletionResults.Completed(await CompleteAsync(opened, trigger));
        CompletionEntry entry = CompletionResults.EntryOf(list, "if", "keyword");

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, entry);

        // Assert
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, "nothing");
        DocumentChange own = new(list.Start, list.End, entry.InsertionText ?? "");
        Assert.Equal(CompletionCode.InBody(expected), CompletionResults.Apply(opened.Text, committed.Edits));
        Assert.Equal(CompletionCode.InBody(expected), CompletionResults.Apply(opened.Text, [own]));
    }

    /// <summary>Covers COMPLETION-183: a list opens at the first letter, and each later one is a change of its own.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenAWordWasTypedLetterByLetterSinceTheList_ShouldCommitForTheVersionOfTheList()
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody("        S$$"));
        CompletionOutcome list = await CompleteAsync(opened, new CompletionTrigger.Typed("S"));
        CompletionEntry builder = CompletionResults.EntryOf(list, "StringBuilder", "class");
        uint end = opened.Position;
        foreach (string letter in new[] { "t", "r", "B", "u" })
        {
            solution.Change(new DocumentChange(end, end, letter));
            end++;
        }

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, builder);

        // Assert
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, "four letters typed");
        Assert.Equal(WithSystemText(CompletionCode.InBody("        StringBuilder")), CompletionResults.Apply(opened.Text, committed.Edits));
    }

    /// <summary>
    /// Covers COMPLETION-183: the frontend gives the whole text anew, without closing the document, when it cannot say what
    /// changed.
    /// </summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheWholeTextWasGivenAnewSinceTheList_ShouldCommitForTheVersionOfTheList()
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened), "StringBuilder", "class");
        solution.Open(CompletionCode.InBody("        StrBui$$"));

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, builder);

        // Assert
        CompletionCommitOutcome.Committed committed = CommittedOf(outcome, "the whole text given anew");
        Assert.Equal(WithSystemText(CompletionCode.InBody("        StringBuilder")), CompletionResults.Apply(opened.Text, committed.Edits));
    }

    /// <summary>Covers COMPLETION-183: a version other than the list's is refused, the present one too.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheVersionIsNotThatOfTheList_ShouldAnswerCancelled()
    {
        // Arrange (COMPLETION-183)
        ulong before = solution.Open(CompletionCode.InBody("        $$")).Version;
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened), "StringBuilder", "class");
        ulong between = solution.Change(new DocumentChange(opened.Position, opened.Position, "i"));
        ulong present = solution.Change(new DocumentChange(opened.Position + 1, opened.Position + 1, "l"));

        foreach ((string which, ulong version) in new[] { ("before the list", before), ("since the list", between), ("of now", present), ("not made yet", present + 1) })
        {
            // Act
            CompletionCommitOutcome outcome = await CommitAsync(version, builder);

            // Assert
            Assert.True(outcome is CompletionCommitOutcome.Cancelled, $"the version {which} should be refused, not {outcome}");
        }
    }

    /// <summary>Covers COMPLETION-183: only the latest list counts, with the version it was asked for.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenANewerListWasMadeSince_ShouldCommitOnlyItsEntriesAtItsVersion()
    {
        // Arrange (COMPLETION-183)
        OpenedText older = solution.Open(CompletionCode.InBody("        Str$$"));
        CompletionEntry replaced = CompletionResults.EntryOf(await CompleteAsync(older), "StringBuilder", "class");
        OpenedText newer = new(solution.Change(new DocumentChange(older.Position, older.Position, "Bu")), CompletionCode.InBody("        StrBu"), older.Position + 2);
        CompletionEntry latest = CompletionResults.EntryOf(await CompleteAsync(newer), "StringBuilder", "class");
        solution.Change(new DocumentChange(newer.Position, newer.Position, "i"));

        // Act
        CompletionCommitOutcome replacedAtItsVersion = await CommitAsync(older.Version, replaced);
        CompletionCommitOutcome replacedAtTheLatestVersion = await CommitAsync(newer.Version, replaced);
        CompletionCommitOutcome latestAtTheOlderVersion = await CommitAsync(older.Version, latest);
        CompletionCommitOutcome latestAtItsVersion = await CommitAsync(newer.Version, latest);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(replacedAtItsVersion);
        Assert.IsType<CompletionCommitOutcome.Cancelled>(replacedAtTheLatestVersion);
        Assert.IsType<CompletionCommitOutcome.Cancelled>(latestAtTheOlderVersion);
        CompletionCommitOutcome.Committed committed = CommittedOf(latestAtItsVersion, "a newer list and a letter");
        Assert.Equal(WithSystemText(CompletionCode.InBody("        StringBuilder")), CompletionResults.Apply(newer.Text, committed.Edits));
    }

    /// <summary>Covers COMPLETION-183.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheDocumentWasClosedSinceTheList_ShouldAnswerCancelled()
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened), "StringBuilder", "class");
        solution.Workspace.CloseDocument(solution.DocumentPath);

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, builder);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(outcome);
    }

    /// <summary>Covers COMPLETION-183: not even the same text at the same version brings a list back.</summary>
    [Fact]
    public async Task CommitCompletionAsync_WhenTheDocumentWasClosedAndOpenedAgainSinceTheList_ShouldAnswerCancelled()
    {
        // Arrange (COMPLETION-183)
        OpenedText opened = solution.Open(CompletionCode.InBody("        StrBu$$"));
        CompletionEntry builder = CompletionResults.EntryOf(await CompleteAsync(opened), "StringBuilder", "class");
        solution.Workspace.CloseDocument(solution.DocumentPath);
        solution.Workspace.OpenDocument(solution.DocumentPath, opened.Version, opened.Text);

        // Act
        CompletionCommitOutcome outcome = await CommitAsync(opened.Version, builder);

        // Assert
        Assert.IsType<CompletionCommitOutcome.Cancelled>(outcome);
    }

    private static string WithSystemText(string text)
    {
        Assert.Contains(ThreadingUsing, text, StringComparison.Ordinal);
        return text.Replace(ThreadingUsing, SystemTextUsing + ThreadingUsing, StringComparison.Ordinal);
    }

    private static CompletionCommitOutcome.Committed CommittedOf(CompletionCommitOutcome outcome, string since)
    {
        Assert.True(outcome is CompletionCommitOutcome.Committed, $"since the list: {since}; expected the edits for the text of the list, got {outcome}");
        return (CompletionCommitOutcome.Committed)outcome;
    }

    private static void AssertCaretAfter(string expected, string edited, CompletionCommitOutcome.Committed committed)
    {
        int caret = CompletionResults.CaretAfter(committed.Edits, committed.Caret);
        Assert.InRange(caret, 0, edited.Length);
        Assert.EndsWith(expected, edited[..caret].ReplaceLineEndings("\n"), StringComparison.Ordinal);
    }

    private Task<CompletionOutcome> CompleteAsync(OpenedText opened, CompletionTrigger? trigger = null) =>
        solution.Workspace.CompleteAsync(solution.DocumentPath, opened.Version, opened.Position, trigger ?? Invoked, TestContext.Current.CancellationToken);

    private Task<CompletionCommitOutcome> CommitAsync(ulong version, CompletionEntry entry, string? commitCharacter = null) =>
        solution.Workspace.CommitCompletionAsync(solution.DocumentPath, version, entry.Id, commitCharacter, TestContext.Current.CancellationToken);
}
