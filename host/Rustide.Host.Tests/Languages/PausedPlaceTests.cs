using Rustide.Host.Languages;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Languages;

/// <summary>
/// Tests for the places of <see cref="PausedPlace"/> that a debugger stops at inside a statement or an expression (IMMEDIATE-031),
/// asked through a host. The place is marked in the code with <see cref="CompletionCode.Caret"/>.
/// </summary>
public sealed class PausedPlaceTests(InputCompletionSolution solution) : IClassFixture<InputCompletionSolution>
{
    [Theory]
    [InlineData("the variable of a foreach loop, in its head", "foreach ($$int count in counts)\n            Water(count);", "count counts", "")]
    [InlineData("the beginning of a foreach loop", "$$foreach (int count in counts)\n        {\n        }", "counts", "count")]
    [InlineData("the first variable of a for loop", "for ($$int index = 0; index < 3; index++)\n        {\n        }", "amount", "index")]
    [InlineData("the second variable of a for loop", "for (int index = 0, $$other = 1; index < 3; index++)\n        {\n        }", "index", "")]
    [InlineData("the end of a round of a for loop", "for (int index = 0; index < 3; $$index++)\n            Water(index);", "index", "")]
    [InlineData("the condition behind a do loop", "int depth = 4;\n        do\n        {\n            int inner = 1;\n        }\n        while $$(depth < 3);", "depth", "inner")]
    [InlineData("the second variable of a declaration", "int first = 1, $$second = first;", "first amount", "second")]
    [InlineData("a statement without braces", "int depth = 4;\n        if (depth > 3)\n            $$Water(depth);\n        else\n            Water();", "depth", "")]
    [InlineData("a filter of a catch clause", "try\n        {\n            int inner = 1;\n        }\n        catch (Exception problem) $$when (problem.Message == \"\")\n        {\n        }", "problem", "inner")]
    [InlineData("a filter of a case", "switch ((object)amount)\n        {\n            case int number when $$number > 3:\n                break;\n        }", "number amount", "")]
    [InlineData("a statement of a case", "switch (amount)\n        {\n            case 1:\n                int inner = 1;\n                $$Water(inner);\n                break;\n        }", "inner amount", "")]
    [InlineData("an arm of a switch expression", "int size = (object)amount switch\n        {\n            int number => $$number + 1,\n            _ => 0,\n        };", "number amount", "size")]
    [InlineData("a clause of a query", "var few = from count in new List<int>(counts) where $$count > 3 select count;", "count amount", "")]
    [InlineData("a lambda whose type depends on what it returns", "var twice = new List<int>(counts).ConvertAll(seed => $$seed * 2);", "seed amount", "")]
    [InlineData("a local function that is an expression", "int outer = 1;\n        int Twice(int seed) => $$seed + outer;", "seed outer", "")]
    [InlineData("white space in front of a statement", "int depth = 4;\n   $$     Water(depth);", "depth", "")]
    public async Task WithInput_WhenThePlaceIsInsideAStatement_ShouldKnowWhatHasAValueThere(string testCase, string body, string offered, string withheld)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        " + body));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "x$$");

        // Assert
        AssertNames(testCase, outcome, offered, withheld);
    }

    [Theory]
    [InlineData("a property that is an expression", "    public int Height => $$_width + 1;", "_width")]
    [InlineData("an accessor that is an expression", "    public int Height\n    {\n        set => $$_width = value;\n    }", "_width value")]
    [InlineData("the value of a property", "    public static int Height { get; } = $$Secret();", "Secret")]
    [InlineData("the beginning of a field", "    $$private static readonly int Size = Secret();", "Secret")]
    [InlineData("the second of two fields", "    private static readonly int Size = 1, $$Other = Secret();", "Secret Size")]
    [InlineData("what a constructor hands on", "    public Bed(int start) : $$this()\n    {\n    }\n\n    private Bed()\n    {\n    }", "start")]
    [InlineData("what a constructor that is an expression hands on", "    public Bed(int start) : $$this() => _width = start;\n\n    private Bed()\n    {\n    }", "start")]
    public async Task WithInput_WhenThePlaceIsInAnotherMember_ShouldKnowItsNames(string testCase, string members, string offered)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.AmongMembers(members));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "x$$");

        // Assert
        AssertNames(testCase, outcome, offered, "");
    }

    [Theory]
    [InlineData("a property without a value", "    $$public int Height { get; }")]
    [InlineData("a field without a value", "    $$private int _height;")]
    [InlineData("a constant", "    $$private const int Size = 4;")]
    public async Task WithInput_WhenNothingRunsAtThePlace_ShouldAnswerAListWithoutEntries(string testCase, string members)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.AmongMembers(members));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, "x$$");

        // Assert
        int count = CompletionResults.Completed(outcome).Entries.Count;
        Assert.True(count == 0, $"{testCase}: {count} entries");
    }

    /// <summary>Covers IMMEDIATE-033 for more ways of nesting: each is answered, and the host goes on.</summary>
    [Theory]
    [InlineData("texts in texts", "$\"{")]
    [InlineData("conversions", "(int)")]
    [InlineData("conditions", "if (a) ")]
    [InlineData("choices", "a ? b : ")]
    [InlineData("lambdas", "a => ")]
    [InlineData("sums", "a + ")]
    [InlineData("members", "a.")]
    [InlineData("indexes", "a[")]
    public async Task ReasonAgainst_WhenAnInputIsNestedDeeply_ShouldLetTheHostGoOn(string testCase, string nested)
    {
        // Arrange
        OpenedText opened = await solution.OpenAsync(CompletionCode.InBody("        int depth = 4;\n        $$Water(depth);"));
        string input = string.Concat(Enumerable.Repeat(nested, 65_000 / nested.Length));

        // Act
        CompletionOutcome outcome = await solution.AskAsync(opened, input + "$$");

        // Assert
        Assert.True(outcome is CompletionOutcome.Failed, $"{testCase}: {outcome}");
        AssertNames(testCase, await solution.AskAsync(opened, "dep$$"), "depth", "");
    }

    private static void AssertNames(string testCase, CompletionOutcome outcome, string offered, string withheld)
    {
        HashSet<string> names = [.. CompletionResults.Completed(outcome).Entries.Select(entry => entry.DisplayText)];
        string[] missing = [.. offered.Split(' ', StringSplitOptions.RemoveEmptyEntries).Where(name => !names.Contains(name))];
        string[] tooMany = [.. withheld.Split(' ', StringSplitOptions.RemoveEmptyEntries).Where(names.Contains)];
        Assert.True(missing.Length == 0 && tooMany.Length == 0, $"{testCase}: missing [{string.Join(' ', missing)}], too many [{string.Join(' ', tooMany)}] of {names.Count}");
    }
}
