using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for what <see cref="HostSession"/> does with an input that it cannot complete or that wants to do harm, and for what an
/// input leaves as it was (IMMEDIATE-032, IMMEDIATE-033).
/// </summary>
public sealed class HostSessionInputLimitsTests(InputCompletionSolution solution) : IClassFixture<InputCompletionSolution>
{
    /// <summary>The most characters that an input can have.</summary>
    private const int MaximumCharacters = 65_536;

    /// <summary>A word in inputs that no message may repeat.</summary>
    private const string Secret = "quokka";

    /// <summary>A body of a method that is paused at its second statement.</summary>
    private static readonly string Paused = CompletionCode.InBody("        int depth = 4;\n        $$Water(depth);");

    /// <summary>Covers IMMEDIATE-033: the program cannot be paused there, so nothing is known.</summary>
    [Theory]
    [InlineData("an empty line between members", "namespace App;\n\ninternal sealed class Use\n{\n    private int _own;\n$$\n    private int _other;\n}\n")]
    [InlineData("the directives at the top", "using $$System;\n\nnamespace App;\n\ninternal sealed class Use;\n")]
    [InlineData("the end of the file", "namespace App;\n\ninternal sealed class Use;\n$$")]
    [InlineData("an enum", "namespace App;\n\ninternal enum Use\n{\n    $$First,\n}\n")]
    [InlineData("the parameters of a method", "namespace App;\n\ninternal sealed class Use\n{\n    void Read($$int value)\n    {\n    }\n}\n")]
    [InlineData("a comment between members", "namespace App;\n\ninternal sealed class Use\n{\n    // a $$comment\n    private int _own;\n}\n")]
    public async Task RunAsync_WhenThePlaceIsInNoBody_ShouldAnswerAListWithoutEntries(string testCase, string code)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(code);

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "S$$");

        // Assert
        int count = CompletionResults.Completed(outcome).Entries.Count;
        Assert.True(count == 0, $"{testCase}: {count} entries");
    }

    /// <summary>Covers IMMEDIATE-033.</summary>
    [Theory]
    [InlineData("a string", "\"dep$$\"", null)]
    [InlineData("a string without its end", "\"dep$$", "p")]
    [InlineData("a comment", "1 // dep$$", null)]
    [InlineData("a comment without its end", "/* dep$$", null)]
    [InlineData("a number", "12$$", "2")]
    public async Task RunAsync_WhenTheCaretIsWhereNoNameCanStand_ShouldAnswerAListWithoutEntries(string testCase, string input, string? typed)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input, typed is null ? null : InputCompletionSolution.Typed(typed));

        // Assert
        int count = CompletionResults.Completed(outcome).Entries.Count;
        Assert.True(count == 0, $"{testCase}: {count} entries");
    }

    /// <summary>Covers IMMEDIATE-033: what does not fit fails, without a word of the input, and the host goes on.</summary>
    [Theory]
    [InlineData("a caret behind the end", "quokka", 7u, 0u)]
    [InlineData("the largest caret", "quokka", uint.MaxValue, 0u)]
    [InlineData("a caret in an empty input", "", 1u, 0u)]
    [InlineData("a caret between two halves of a character", "\"𝄞quokka\"", 2u, 0u)]
    [InlineData("a place behind the end of the document", "quokka", 6u, 1u)]
    [InlineData("the largest place", "quokka", 6u, uint.MaxValue)]
    public async Task RunAsync_WhenAPositionDoesNotFit_ShouldFailWithoutRepeatingTheInput(string testCase, string text, uint caret, uint behindTheEnd)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        uint place = behindTheEnd switch
        {
            0 => opened.Position,
            uint.MaxValue => uint.MaxValue,
            _ => (uint)opened.Text.Length + behindTheEnd,
        };

        // Act
        CompletionOutcome outcome = await solution.AskAsync(solution.UsePath, opened.Version, place, new { text, caret });
        CompletionOutcome next = await solution.AskAsync(opened, "dep$$");

        // Assert
        AssertFailed(testCase, outcome);
        AssertCompletesDepth(next);
    }

    /// <summary>Covers IMMEDIATE-033: the limit counts characters, not the units they have on the wire.</summary>
    [Theory]
    [InlineData("the most", 0, " ", true)]
    [InlineData("one more", 1, " ", false)]
    [InlineData("the most, of two units each", 0, "𝄞", true)]
    [InlineData("one more, of two units each", 1, "𝄞", false)]
    public async Task RunAsync_WhenTheInputIsLong_ShouldCompleteItUpToTheLimit(string testCase, int more, string filler, bool isCompleted)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        const string Around = "/**/quokka";
        string text = $"/*{string.Concat(Enumerable.Repeat(filler, MaximumCharacters + more - Around.Length))}*/{Secret}";

        // Act
        CompletionOutcome outcome = await solution.AskAsync(solution.UsePath, opened.Version, opened.Position, new { text, caret = text.Length });

        // Assert
        if (!isCompleted)
        {
            AssertFailed(testCase, outcome);
            return;
        }
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal(((uint)(text.Length - Secret.Length), (uint)text.Length), (completed.Start, completed.End));
        Assert.Contains(completed.Entries, entry => entry.DisplayText == "depth");
    }

    /// <summary>Covers IMMEDIATE-033.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentIsNotOpenAtThatVersion_ShouldAnswerCancelled()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        var input = new { text = "dep", caret = 3 };

        // Act
        CompletionOutcome otherVersion = await solution.AskAsync(solution.UsePath, opened.Version + 1_000_000, opened.Position, input);
        CompletionOutcome notOpen = await solution.AskAsync(solution.UsePath + ".none.cs", opened.Version, opened.Position, input);

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(otherVersion);
        Assert.IsType<CompletionOutcome.Cancelled>(notOpen);
    }

    /// <summary>Covers IMMEDIATE-032: whatever an input holds, the document and later answers are the same.</summary>
    [Theory]
    [InlineData("a brace that closes the method", "} dep$$")]
    [InlineData("braces that close everything", "}}}}}} class Bed { int stolen; } dep$$")]
    [InlineData("a method behind the end", "} void Steal() { int stolen = 1; sto$$")]
    [InlineData("braces that open", "{{{{ dep$$")]
    [InlineData("a comment without its end", "dep$$ /* ")]
    [InlineData("a string without its end", "dep$$ + \"")]
    [InlineData("a raw string without its end", "dep$$ + \"\"\"\"\"")]
    [InlineData("directives", "\n#if NEVER\ndep$$")]
    [InlineData("a directive that ends a region", "\n#endregion\n#endif\ndep$$")]
    [InlineData("a using directive", "using System.Text; dep$$")]
    [InlineData("a character that is nothing", "\0dep$$")]
    [InlineData("a character that turns the direction", "\u202Edep$$")]
    [InlineData("separators of lines", "1\u2028dep$$\u2029")]
    public async Task RunAsync_WhenAnInputIsHostile_ShouldLeaveTheDocumentAndLaterAnswersAsTheyWere(string testCase, string input)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        string[] before = NamesOf(await solution.AskAsync(solution.UsePath, opened.Version, opened.Position, null));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input);

        // Assert
        Assert.True(outcome is CompletionOutcome.Completed, $"{testCase}: {outcome}");
        string[] after = NamesOf(await solution.AskAsync(solution.UsePath, opened.Version, opened.Position, null));
        Assert.Equal(before, after);
        AssertCompletesDepth(await solution.AskAsync(opened, "dep$$"));
    }

    /// <summary>Covers IMMEDIATE-033: an input that is nested as deep as it can be is answered, and does not end the host.</summary>
    [Theory]
    [InlineData("brackets", "(")]
    [InlineData("blocks", "{")]
    [InlineData("signs", "-")]
    [InlineData("types", "List<")]
    public async Task RunAsync_WhenAnInputIsNestedDeeply_ShouldAnswerItAndGoOn(string testCase, string nested)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        string text = string.Concat(Enumerable.Repeat(nested, 12_000));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(solution.UsePath, opened.Version, opened.Position, new { text, caret = text.Length });

        // Assert
        Assert.False(outcome is CompletionOutcome.Cancelled, testCase);
        AssertCompletesDepth(await solution.AskAsync(opened, "dep$$"));
    }

    /// <summary>Covers IMMEDIATE-030 and IMMEDIATE-032: the lists of the document and of an input stand beside each other.</summary>
    [Fact]
    public async Task RunAsync_WhenAnInputIsCompleted_ShouldKeepTheLastListOfTheDocument()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        CompletionOutcome ofDocument = await solution.AskAsync(solution.UsePath, opened.Version, opened.Position, null);
        CompletionEntry documentEntry = CompletionResults.EntryOf(ofDocument, "depth", "localOrParameter");

        // Act
        CompletionOutcome ofInput = await solution.AskAsync(opened, "Wat$$");

        // Assert
        AssertSpan(ofInput, 0, 3);
        CompletionEntry inputEntry = CompletionResults.EntryOf(ofInput, "Water", "method");
        Assert.Empty(CompletionResults.Completed(ofInput).Entries.Select(entry => entry.Id).Intersect(CompletionResults.Completed(ofDocument).Entries.Select(entry => entry.Id)));
        Assert.Contains("depth", CompletionResults.TextOf(await solution.DescribeAsync(documentEntry.Id)), StringComparison.Ordinal);
        Assert.Contains("Water", CompletionResults.TextOf(await solution.DescribeAsync(inputEntry.Id)), StringComparison.Ordinal);
        Assert.IsType<CompletionCommitOutcome.Committed>(await solution.CommitAsync(opened.Version, documentEntry.Id));
        Assert.IsType<CompletionCommitOutcome.Cancelled>(await solution.CommitAsync(opened.Version, inputEntry.Id));
    }

    /// <summary>Covers IMMEDIATE-032: only the last list of an input is kept, and none of a document that is closed.</summary>
    [Fact]
    public async Task RunAsync_WhenAListOfAnInputIsNotTheLastOne_ShouldNotDescribeItsEntries()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(Paused);
        CompletionOutcome first = await solution.AskAsync(opened, "dep$$");
        CompletionOutcome second = await solution.AskAsync(opened, "dept$$");

        // Act
        CompletionDescriptionOutcome ofFirst = await solution.DescribeAsync(CompletionResults.EntryOf(first, "depth", "localOrParameter").Id);
        CompletionDescriptionOutcome ofSecond = await solution.DescribeAsync(CompletionResults.EntryOf(second, "depth", "localOrParameter").Id);
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "documentClosedNotification", body = new { path = solution.UsePath } }));
        CompletionDescriptionOutcome ofClosed = await solution.DescribeAsync(CompletionResults.EntryOf(second, "depth", "localOrParameter").Id);

        // Assert
        AssertSpan(second, 0, 4);
        Assert.IsType<CompletionDescriptionOutcome.Cancelled>(ofFirst);
        Assert.IsType<CompletionDescriptionOutcome.Described>(ofSecond);
        Assert.IsType<CompletionDescriptionOutcome.Cancelled>(ofClosed);
    }

    private static string[] NamesOf(CompletionOutcome outcome) => [.. CompletionResults.Completed(outcome).Entries.Select(entry => entry.DisplayText).Order(StringComparer.Ordinal)];

    private static void AssertFailed(string testCase, CompletionOutcome outcome)
    {
        Assert.True(outcome is CompletionOutcome.Failed, $"{testCase}: {outcome}");
        Assert.DoesNotContain(Secret, ((CompletionOutcome.Failed)outcome).Message, StringComparison.Ordinal);
    }

    private static void AssertCompletesDepth(CompletionOutcome outcome)
    {
        AssertSpan(outcome, 0, 3);
        CompletionResults.EntryOf(outcome, "depth", "localOrParameter");
    }

    private static void AssertSpan(CompletionOutcome outcome, uint start, uint end)
    {
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal((start, end), (completed.Start, completed.End));
    }
}
