using System.Text.Json;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for which names <see cref="HostSession"/> offers for an input that is completed at the place where a program is paused
/// (IMMEDIATE-030, IMMEDIATE-031). The place is marked in the code, and the caret in the input, with <see cref="CompletionCode.Caret"/>.
/// </summary>
public sealed class HostSessionInputCompletionTests(InputCompletionSolution solution) : IClassFixture<InputCompletionSolution>
{
    /// <summary>Covers IMMEDIATE-031: the names of the body of <c>Tend(int amount, Season season, int[] counts)</c> at a statement in it.</summary>
    [Theory]
    [InlineData("a local", "int depth = 4;\n        $$Water(depth);", "dep$$", "depth", "")]
    [InlineData("the parameters", "$$Water();", "a$$", "amount season counts", "")]
    [InlineData("a local declared below", "int depth = 4;\n        $$Water();\n        int later = 5;", "l$$", "depth", "later")]
    [InlineData("a local that the statement declares", "int depth = 4;\n        $$int extra = Secret();", "e$$", "depth", "extra")]
    [InlineData("a local of a block that is over", "{\n            int inner = 1;\n        }\n        $$Water();", "i$$", "amount", "inner")]
    [InlineData("the variable of a loop, in its head", "for (int index = 0; $$index < 3; index++)\n        {\n            int inner = index;\n        }", "in$$", "index amount", "inner")]
    [InlineData("the variable of a loop, in its body", "foreach (int count in counts)\n        {\n            $$Water(count);\n        }", "co$$", "count counts", "")]
    [InlineData("a caught exception", "try\n        {\n        }\n        catch (Exception problem)\n        {\n            $$Water();\n        }", "p$$", "problem", "")]
    [InlineData("a lambda with a body", "Func<int, int> twice = seed =>\n        {\n            int inner = seed;\n            $$return inner * amount;\n        };", "s$$", "seed inner amount _width", "")]
    [InlineData("a lambda that is an expression", "Func<int, int> twice = seed => $$seed * amount;", "s$$", "seed amount _width", "")]
    [InlineData("a local function", "int outer = 1;\n        int Twice(int seed)\n        {\n            $$return seed + outer;\n        }", "s$$", "seed outer amount", "")]
    [InlineData("characters of several units in front", "string text = \"é𝄞\"; // 𝄞\n        $$Water();", "t$$", "text", "")]
    public async Task RunAsync_WhenPausedInAMethod_ShouldOfferTheNamesThatAnExpressionThereCanUse(string testCase, string body, string input, string offered, string withheld)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        " + body));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input);

        // Assert
        AssertNames(testCase, outcome, offered, withheld);
        AssertSpan(outcome, 0, (uint)(input.Length - CompletionCode.Caret.Length));
    }

    /// <summary>Covers IMMEDIATE-031: the bodies of other members, and their braces.</summary>
    [Theory]
    [InlineData("the brace that begins a body", "    public void Rest(int pause)\n    $${\n        int depth = 4;\n    }", "pause _width", "depth")]
    [InlineData("the brace that ends a body", "    public void Rest(int pause)\n    {\n        int depth = 4;\n    $$}", "pause depth _width", "")]
    [InlineData("a method that is an expression", "    public int Rest(int pause) => $$pause * 2;", "pause _width", "")]
    [InlineData("a static method", "    public static int Rest(int pause)\n    {\n        $$return pause;\n    }", "pause Secret", "_width Guard Width")]
    [InlineData("an accessor", "    public int Height\n    {\n        set\n        {\n            $$_width = value;\n        }\n    }", "value _width", "")]
    [InlineData("a constructor", "    public Bed(int start)\n    {\n        $$_width = start;\n    }", "start _width", "")]
    [InlineData("the value of a field", "    private static readonly int Size = $$Secret();", "Secret Depth", "")]
    [InlineData("a call further up", "    public void Rest(int pause)\n    {\n        int depth = 4;\n        $$Doze(depth);\n    }\n\n    private void Doze(int deep)\n    {\n        int asleep = deep;\n    }", "pause depth Doze", "deep asleep")]
    public async Task RunAsync_WhenPausedInAnotherMember_ShouldOfferTheNamesOfItsBody(string testCase, string members, string offered, string withheld)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.AmongMembers(members));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "x$$");

        // Assert
        AssertNames(testCase, outcome, offered, withheld);
        AssertSpan(outcome, 0, 1);
    }

    /// <summary>Covers IMMEDIATE-031: a program of statements without a class.</summary>
    [Fact]
    public async Task RunAsync_WhenPausedInStatementsWithoutAClass_ShouldOfferTheirLocals()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync("int depth = 4;\n$$System.Console.WriteLine(depth);\nint later = 5;\n");

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "de$$");

        // Assert
        AssertNames("statements", outcome, "depth", "later");
        AssertSpan(outcome, 0, 2);
    }

    /// <summary>Covers IMMEDIATE-030 and IMMEDIATE-031: the list belongs to the word at the caret, and its place is that in the input.</summary>
    [Theory]
    [InlineData("private members", "_w$$", null, "_width", 0, 2)]
    [InlineData("members behind this", "this.$$", ".", "_width Guard Row Width Water", 5, 5)]
    [InlineData("members of a local", "bed.$$", ".", "Width Water Area _width", 4, 4)]
    [InlineData("static members of a class", "Bed.$$", ".", "Plant Secret Depth", 4, 4)]
    [InlineData("members of an enum", "Season.Wi$$", null, "Winter", 7, 9)]
    [InlineData("a word that goes on behind the caret", "de$$pth + 1", null, "depth", 0, 5)]
    [InlineData("an argument", "Math.Max(dep$$, 3)", null, "depth", 9, 12)]
    [InlineData("a letter that was typed", "d$$", "d", "depth", 0, 1)]
    [InlineData("nothing yet", "$$", null, "depth amount _width", 0, 0)]
    [InlineData("the value of an assignment", "depth = am$$", null, "amount", 8, 10)]
    [InlineData("characters of several units in front", "\"é𝄞\" + dep$$", null, "depth", 8, 11)]
    [InlineData("members of a text with such characters", "\"𝄞\".$$", ".", "Length", 5, 5)]
    [InlineData("a keyword", "tr$$", null, "true", 0, 2)]
    [InlineData("white space in front", "   dep$$", null, "depth", 3, 6)]
    [InlineData("a semicolon behind", "dep$$;", null, "depth", 0, 3)]
    public async Task RunAsync_WhenTheCaretIsInAWordOfTheInput_ShouldOfferWhatCanStandThere(
        string testCase, string input, string? typed, string offered, int start, int end)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        int depth = 4;\n        Bed bed = this;\n        $$Water(depth);"));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input, typed is null ? null : InputCompletionSolution.Typed(typed));

        // Assert
        AssertNames(testCase, outcome, offered, "");
        AssertSpan(outcome, (uint)start, (uint)end);
    }

    /// <summary>Covers IMMEDIATE-031: the lines of an input are statements that follow each other.</summary>
    [Theory]
    [InlineData("a name of a line before", "var total = depth + 1;\ntot$$", "total depth", "", 23, 26)]
    [InlineData("other line ends", "var total = depth + 1;\r\ntot$$", "total depth", "", 24, 27)]
    [InlineData("members of a name of a line before", "var other = new Bed();\nother.$$", "Water Width", "depth", 29, 29)]
    [InlineData("a name of a line behind", "to$$\nvar total = 1;", "depth", "total", 0, 2)]
    public async Task RunAsync_WhenTheInputHasSeveralLines_ShouldOfferWhatTheLinesBeforeDeclare(
        string testCase, string input, string offered, string withheld, int start, int end)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        int depth = 4;\n        $$Water(depth);"));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input);

        // Assert
        AssertNames(testCase, outcome, offered, withheld);
        AssertSpan(outcome, (uint)start, (uint)end);
    }

    /// <summary>Covers IMMEDIATE-030: after an edit, the place and the names are those of the text as it is now.</summary>
    [Fact]
    public async Task RunAsync_WhenTheDocumentWasChangedSinceThePause_ShouldGoByItsNewText()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        int depth = 4;\n        $$Water(depth);"));
        const string Inserted = "int height = 5;\n        ";
        ulong version = solution.NextNumber();
        object[] changes = [new { start = opened.Position, end = opened.Position, text = Inserted }];
        await solution.Host.SendAsync(JsonSerializer.Serialize(new { type = "documentChangedNotification", body = new { path = solution.UsePath, version, changes } }));
        OpenedText changed = opened with { Version = version, Position = opened.Position + (uint)Inserted.Length };

        // Act
        CompletionOutcome before = await solution.AskAsync(opened, "he$$");
        CompletionOutcome after = await solution.AskAsync(changed, "he$$");

        // Assert
        Assert.IsType<CompletionOutcome.Cancelled>(before);
        AssertNames("the new text", after, "height depth", "");
        AssertSpan(after, 0, 2);
    }

    /// <summary>Covers IMMEDIATE-031: no snippets, and nothing that needs the host to make edits.</summary>
    [Fact]
    public async Task RunAsync_WhenAnInputIsCompleted_ShouldGiveEachEntryItsTextAndNoSnippets()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        int depth = 4;\n        $$Water(depth);"));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "c$$");

        // Assert
        AssertSpan(outcome, 0, 1);
        IReadOnlyList<CompletionEntry> entries = CompletionResults.Completed(outcome).Entries;
        Assert.NotEmpty(entries);
        Assert.DoesNotContain(entries, entry => entry.Kind == "snippet");
        Assert.DoesNotContain(entries, entry => string.IsNullOrEmpty(entry.InsertionText));
    }

    /// <summary>Covers IMMEDIATE-031: a type of a namespace that is not imported is put in with its namespace.</summary>
    [Fact]
    public async Task RunAsync_WhenATypeIsNotImported_ShouldPutItInWithItsNamespace()
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        $$Water();"));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "Shel$$");

        // Assert
        AssertSpan(outcome, 0, 4);
        CompletionEntry entry = CompletionResults.EntryOf(outcome, "Shelf", "class");
        Assert.True(entry.IsFromUnimportedNamespace, entry.ToString());
        Assert.Equal("Models", entry.SecondaryText);
        Assert.Equal("Models.Shelf", entry.InsertionText);
    }

    /// <summary>Asserts that the list has each of the names in <paramref name="offered"/> and none of those in <paramref name="withheld"/>, separated by spaces.</summary>
    private static void AssertNames(string testCase, CompletionOutcome outcome, string offered, string withheld)
    {
        HashSet<string> names = [.. CompletionResults.Completed(outcome).Entries.Select(entry => entry.DisplayText)];
        string[] missing = [.. offered.Split(' ', StringSplitOptions.RemoveEmptyEntries).Where(name => !names.Contains(name))];
        string[] tooMany = [.. withheld.Split(' ', StringSplitOptions.RemoveEmptyEntries).Where(names.Contains)];
        Assert.True(missing.Length == 0 && tooMany.Length == 0, $"{testCase}: missing [{string.Join(' ', missing)}], too many [{string.Join(' ', tooMany)}] of {names.Count}");
    }

    /// <summary>Asserts that the word of the list is that of the input, in the offsets of the input.</summary>
    private static void AssertSpan(CompletionOutcome outcome, uint start, uint end)
    {
        CompletionOutcome.Completed completed = CompletionResults.Completed(outcome);
        Assert.Equal((start, end), (completed.Start, completed.End));
    }
}
