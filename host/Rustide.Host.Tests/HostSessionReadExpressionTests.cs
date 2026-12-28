using System.Text.Json.Nodes;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for where <see cref="HostSession"/> reads an expression, and for how it answers: once each, only for the text it has, and also when the
/// text is hostile (EXPREAD-010, EXPREAD-011 and EXPREAD-026).
/// </summary>
public sealed class HostSessionReadExpressionTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>, IAsyncLifetime
{
    private const int MaximumLength = 4_096;

    public ValueTask InitializeAsync() => new(solution.CloseAllAsync());

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    /// <summary>Covers EXPREAD-010: the expression is read as if it stood directly before the current statement.</summary>
    [Theory]
    [InlineData("the second of two blocks", "{\n    int left = 1;\n    Water(left);\n}\n{\n    string left = \"\";\n    $$Water(left);\n}", "left", "string")]
    [InlineData("the first of two blocks", "{\n    int left = 1;\n    $$Water(left);\n}\n{\n    string left = \"\";\n    Water(left);\n}", "left", "int")]
    [InlineData("an inner block", "int outer = 1;\nif (outer > 0)\n{\n    int inner = 2;\n    $$Water(inner);\n}", "outer + inner", "int")]
    [InlineData("a statement without braces", "int outer = 1;\nif (outer > 0)\n    $$Water(outer);", "outer", "int")]
    [InlineData("a for loop", "for (long index = 0; index < 3; index++)\n{\n    $$Water(index);\n}", "index", "long")]
    [InlineData("a foreach loop", "foreach (int each in numbers)\n{\n    $$Water(each);\n}", "each", "int")]
    [InlineData("a catch clause", "try\n{\n    Water();\n}\ncatch (Exception problem)\n{\n    $$Water(problem);\n}", "problem", "Exception")]
    [InlineData("a pattern", "object thing = 1;\nif (thing is int number)\n{\n    $$Water(number);\n}", "number", "int")]
    [InlineData("a lambda", "int outer = 1;\nAction<string> act = seed =>\n{\n    $$Water(seed, outer);\n};", "seed + outer", "string")]
    [InlineData("a local function", "int outer = 1;\nvoid Inner(string seed)\n{\n    $$Water(seed, outer);\n}\nInner(\"\");", "seed + outer", "string")]
    public async Task RunAsync_WhenTheProgramIsPausedInAMethod_ShouldKnowTheVariablesThere(string testCase, string body, string expression, string type)
    {
        // Act
        ReadExpression read = await solution.ReadInAsync(ExpressionSolution.InMethod(body), expression);

        // Assert
        Assert.True(read.Kind == "readable" && read.Type == type, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-010: members of every kind can be paused in.</summary>
    [Theory]
    [InlineData("the end of a method", "private void Go()\n{\n    int last = 1;\n    Water(last);\n$$}", "last", "int")]
    [InlineData("an async method", "private async Task Go(int first)\n{\n    int before = 1;\n    await Task.Yield();\n    $$Water(before);\n}", "first + before", "int")]
    [InlineData("a generic method", "private void Go<T>(T value, List<T> values)\n{\n    $$Water(value);\n}", "value", "T")]
    [InlineData("a generic type", "private class Box<T>\n{\n    private T _held;\n    public void Go()\n    {\n        $$Water(_held);\n    }\n}", "_held", "T")]
    [InlineData("a structure", "private struct Walker\n{\n    public int Steps;\n    public void Go()\n    {\n        $$Water(Steps);\n    }\n}", "Steps + 1", "int")]
    [InlineData("a setter", "private int Width\n{\n    set\n    {\n        $$Water(value);\n    }\n}", "value", "int")]
    [InlineData("a constructor", "private int _width;\n\npublic Use(int width)\n{\n    $$_width = width;\n}", "_width + width", "int")]
    [InlineData("an iterator", "private IEnumerable<int> Go(int count)\n{\n    $$yield return count;\n}", "count", "int")]
    public async Task RunAsync_WhenTheProgramIsPausedInAMember_ShouldKnowTheVariablesThere(string testCase, string members, string expression, string type)
    {
        // Act
        ReadExpression read = await solution.ReadInAsync(ExpressionSolution.AmongMembers(members), expression);

        // Assert
        Assert.True(read.Kind == "readable" && read.Type == type, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-010: a variable of a block that has ended, or of another method, is not known.</summary>
    [Theory]
    [InlineData("{\n    int gone = 1;\n    Water(gone);\n}\n$$Water();", "gone")]
    [InlineData("void Inner(int seed) => Water(seed);\n$$Inner(1);", "seed")]
    public async Task RunAsync_WhenAVariableIsNotInScope_ShouldAnswerThatItsNameIsUnknown(string body, string expression)
    {
        // Act
        ReadExpression read = await solution.ReadInAsync(ExpressionSolution.InMethod(body), expression);

        // Assert
        read.AssertIs("wrong");
        Assert.Equal("CS0103", read.Code);
    }

    /// <summary>Covers EXPREAD-010: without a version the text on disk is meant, also when the file was open before.</summary>
    [Fact]
    public async Task RunAsync_WhenTheFileIsNotOpen_ShouldReadItFromDisk()
    {
        // Arrange
        (_, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);

        // Act
        ReadExpression neverOpen = await solution.AskAsync(solution.UsePath, null, line, column, "total");
        await solution.OpenAsync(solution.UsePath, "class Other;");
        await solution.CloseAllAsync();
        ReadExpression closed = await solution.AskAsync(solution.UsePath, null, line, column, "total");

        // Assert
        neverOpen.AssertAsks("total");
        closed.AssertAsks("total");
    }

    /// <summary>Covers EXPREAD-010: the open text counts, not the one on disk and not the one before.</summary>
    [Fact]
    public async Task RunAsync_WhenTheOpenTextChanges_ShouldReadTheNewOne()
    {
        // Act
        ReadExpression first = await solution.ReadInAsync(ExpressionSolution.InMethod("int fresh = 1;\n$$Water(fresh);"), "fresh");
        ReadExpression second = await solution.ReadInAsync(ExpressionSolution.InMethod("string fresh = \"\";\n$$Water(fresh);"), "fresh");

        // Assert
        Assert.Equal(("int", "string"), (first.Type, second.Type));
    }

    /// <summary>Covers EXPREAD-011: a version that the host does not have, older or newer.</summary>
    [Theory]
    [InlineData(-1)]
    [InlineData(1)]
    public async Task RunAsync_WhenTheVersionIsAnother_ShouldAnswerCancelled(int difference)
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        ulong version = await solution.OpenAsync(solution.UsePath, text);

        // Act
        ReadExpression read = await solution.AskAsync(solution.UsePath, difference < 0 ? version - 1 : version + 1, line, column, "total");

        // Assert
        read.AssertIs("cancelled");
    }

    /// <summary>Covers EXPREAD-011: a file that the host does not know, and lines that a file does not have.</summary>
    [Fact]
    public async Task RunAsync_WhenThePlaceIsNotKnown_ShouldAnswerUnknownPlaceAndGoOn()
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        uint lineCount = (uint)text.Split('\n').Length;
        ulong version = await solution.OpenAsync(solution.UsePath, text);

        // Act
        ReadExpression[] unknown =
        [
            await solution.AskAsync(solution.UsePath + ".missing.cs", null, line, column, "total"),
            await solution.AskAsync(solution.UsePath, version, lineCount, 0, "total"),
            await solution.AskAsync(solution.UsePath, version, uint.MaxValue, 0, "total"),
            await solution.AskAsync(solution.TypesPath, null, uint.MaxValue, uint.MaxValue, "total"),
        ];
        ReadExpression next = await solution.AskAsync(solution.UsePath, version, line, column, "total");

        // Assert
        Assert.All(unknown, read => read.AssertIs("unknownPlace"));
        next.AssertAsks("total");
    }

    /// <summary>Covers EXPREAD-011 and EXPREAD-026: a column that the line does not have is answered, and the host goes on.</summary>
    [Fact]
    public async Task RunAsync_WhenTheColumnIsOutsideOfItsLine_ShouldAnswerAndGoOn()
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        ulong version = await solution.OpenAsync(solution.UsePath, text);

        // Act
        ReadExpression outside = await solution.AskAsync(solution.UsePath, version, line, uint.MaxValue, "total");
        ReadExpression next = await solution.AskAsync(solution.UsePath, version, line, column, "total");

        // Assert
        Assert.NotEqual("cancelled", outside.Kind);
        next.AssertAsks("total");
    }

    /// <summary>Covers EXPREAD-011 and EXPREAD-026: a cancelled request is answered too, exactly once, and as cancelled unless it was already done.</summary>
    [Fact]
    public async Task RunAsync_WhenRequestsAreCancelled_ShouldAnswerEachOnce()
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        (ulong cancelled, ulong kept, ulong last) = (solution.NextNumber(), solution.NextNumber(), solution.NextNumber());
        string cancelLine = "{\"type\":\"cancelRequestNotification\",\"body\":{\"requestId\":" + cancelled + "}}";

        // Act
        await solution.Host.SendAsync(ExpressionSolution.RequestLine(cancelled, solution.UsePath, version, line, column, "total", null));
        await solution.Host.SendAsync(ExpressionSolution.RequestLine(kept, solution.UsePath, version, line, column, "total + 1", null));
        await solution.Host.SendAsync(cancelLine);
        await solution.Host.SendAsync(cancelLine);
        IReadOnlyList<(ulong RequestId, JsonNode Outcome)> answers = await solution.ReceiveUntilAnsweredAsync(cancelled, kept);
        await solution.Host.SendAsync(ExpressionSolution.RequestLine(last, solution.UsePath, version, line, column, "total", null));
        IReadOnlyList<(ulong RequestId, JsonNode Outcome)> after = await solution.ReceiveUntilAnsweredAsync(last);

        // Assert
        Assert.Equal([cancelled, kept], answers.Select(answer => answer.RequestId).Order());
        Assert.Equal([last], after.Select(answer => answer.RequestId));
        Assert.Contains(KindOf(answers, cancelled), new[] { "cancelled", "readable" });
        Assert.Equal("readable", KindOf(answers, kept));
    }

    /// <summary>
    /// Covers EXPREAD-010: an expression of the greatest length is read. A longer one, and one with half a character, never are, and the host goes on.
    /// The specification does not say what is answered then, if anything.
    /// </summary>
    [Fact]
    public async Task RunAsync_WhenAnExpressionBreaksTheRules_ShouldNotReadItAndGoOn()
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        string longest = "total" + new string(' ', MaximumLength - "total".Length);
        (ulong tooLong, ulong half, ulong last) = (solution.NextNumber(), solution.NextNumber(), solution.NextNumber());
        string halfLine = ExpressionSolution.RequestLine(half, solution.UsePath, version, line, column, "half", null).Replace("half", "\\uD834", StringComparison.Ordinal);

        // Act
        ReadExpression atTheLimit = await solution.AskAsync(solution.UsePath, version, line, column, longest);
        await solution.Host.SendAsync(ExpressionSolution.RequestLine(tooLong, solution.UsePath, version, line, column, longest + " ", null));
        await solution.Host.SendAsync(halfLine);
        await solution.Host.SendAsync(ExpressionSolution.RequestLine(last, solution.UsePath, version, line, column, "total", null));
        IReadOnlyList<(ulong RequestId, JsonNode Outcome)> answers = await solution.ReceiveUntilAnsweredAsync(last);

        // Assert
        atTheLimit.AssertAsks("total");
        Assert.Equal([last], answers.Where(answer => answer.Outcome["kind"]?.GetValue<string>() == "readable").Select(answer => answer.RequestId));
    }
    /// <summary>
    /// Covers EXPREAD-013 and EXPREAD-026: whatever is typed, there is one answer, a plan keeps its limits, which <see cref="ReadExpression"/> looks
    /// at, and the next expression is read as before.
    /// </summary>
    [Theory]
    [InlineData("brackets that open", "(", "", "")]
    [InlineData("brackets", "(", "total", ")")]
    [InlineData("signs", "- ", "total", "")]
    [InlineData("negations", "!", "isOpen", "")]
    [InlineData("types", "List<", "", "")]
    [InlineData("blocks", "{", "", "}")]
    [InlineData("sides that are skipped", "isOpen&&", "isOpen", "")]
    [InlineData("choices", "isOpen?1:", "2", "")]
    [InlineData("values that may be missing", "none??", "3", "")]
    [InlineData("texts with a sign", "$\"{", "1", "}\"")]
    [InlineData("numbers that are added", "total+", "1", "")]
    [InlineData("lengths of an array", "numbers.Length+", "1", "")]
    [InlineData("calls", "basket.Add(", "1", ")")]
    [InlineData("members", "", "basket", ".Inner")]
    public async Task RunAsync_WhenAnExpressionIsNestedDeeply_ShouldAnswerItAndGoOn(string testCase, string before, string inside, string behind)
    {
        // Arrange
        int count = (MaximumLength - inside.Length) / (before.Length + behind.Length);
        string expression = string.Concat(Enumerable.Repeat(before, count)) + inside + string.Concat(Enumerable.Repeat(behind, count));

        // Act
        ReadExpression read = await solution.ReadAsync(expression);
        ReadExpression next = await solution.ReadAsync("total");

        // Assert
        Assert.True(read.Kind is "readable" or "notEvaluable" or "wrong" or "failed", $"{testCase}: {read}");
        next.AssertAsks("total");
    }

    /// <summary>Covers EXPREAD-026: characters and lines that no one types leave the document and later answers as they were.</summary>
    [Theory]
    [InlineData("a character that is nothing", "total\0")]
    [InlineData("a character that turns the direction", "\u202Etotal")]
    [InlineData("separators of lines", "total\u2028+\u20291")]
    [InlineData("line breaks", "total\r\n+\r1")]
    [InlineData("a comment to the end of the line", "total // rest")]
    [InlineData("a comment", "total /* rest */ + 1")]
    [InlineData("a directive", "\n#if NEVER\ntotal")]
    [InlineData("a directive that ends", "total\n#endif\n#endregion\n")]
    [InlineData("a line of its own number", "\n#line 1 \"Other.cs\"\ntotal")]
    [InlineData("a using directive", "using System.Text; total")]
    [InlineData("braces that close everything", "}}}}}} class Use { int stolen; }")]
    [InlineData("a raw text without its end", "\"\"\"\"\"")]
    public async Task RunAsync_WhenAnExpressionIsHostile_ShouldAnswerItAndGoOn(string testCase, string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);
        ReadExpression known = await solution.ReadAsync("total");
        ReadExpression unknown = await solution.ReadAsync("stolen");

        // Assert
        Assert.True(read.Kind is "readable" or "notEvaluable" or "wrong", $"{testCase}: {read}");
        known.AssertAsks("total");
        Assert.Equal("CS0103", unknown.Code);
    }

    private static string? KindOf(IReadOnlyList<(ulong RequestId, JsonNode Outcome)> answers, ulong requestId) =>
        answers.Single(answer => answer.RequestId == requestId).Outcome["kind"]?.GetValue<string>();
}
