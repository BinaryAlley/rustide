using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for what <see cref="HostSession"/> tells about an expression beside its plan (EXPREAD-012 and <c>mayBeException</c> of EXPREAD-013), and
/// for the compiler's errors (EXPREAD-011).
/// </summary>
public sealed class HostSessionExpressionFactsTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-012: the outermost operation gives the symbol, and the type is written as in C#, in short.</summary>
    [Theory]
    [InlineData("total", "variable", "int")]
    [InlineData("some", "variable", "int?")]
    [InlineData("list", "variable", "List<int>")]
    [InlineData("map", "variable", "Dictionary<string, int>")]
    [InlineData("numbers", "variable", "int[]")]
    [InlineData("basket.Label", "property", "string")]
    [InlineData("basket.Next().Count", "property", "int")]
    [InlineData("basket.Place", "property", "Point")]
    [InlineData("basket.Amount", "field", "int")]
    [InlineData("Basket.Made", "field", "int")]
    [InlineData("_width", "field", "int")]
    [InlineData("basket.Add(1)", "method", "int")]
    [InlineData("basket.Next()", "method", "Basket")]
    [InlineData("total * 2", "calculation", "int")]
    [InlineData("basket.Add(1) + 1", "calculation", "int")]
    [InlineData("isOpen ? total : 1", "calculation", "int")]
    public async Task RunAsync_WhenAnExpressionIsRead_ShouldTellItsSymbolAndType(string expression, string symbol, string type)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal((symbol, type), (read.Symbol, read.Type));
    }

    /// <summary>Covers EXPREAD-012 and VARIABLES-115: a call, an assignment or a creation counts wherever it stands; a property and an index do not.</summary>
    [Theory]
    [InlineData("total", false)]
    [InlineData("total * 2 + limit", false)]
    [InlineData("basket.Label", false)]
    [InlineData("basket.Label == text", false)]
    [InlineData("text.Length", false)]
    [InlineData("numbers[0]", false)]
    [InlineData("list[0]", false)]
    [InlineData("some + 1", false)]
    [InlineData("$\"total {total:D4}\"", false)]
    [InlineData("basket.Add(1)", true)]
    [InlineData("basket.Add(1) + 1", true)]
    [InlineData("numbers[basket.Add(0)]", true)]
    [InlineData("basket.Next().Label", true)]
    [InlineData("isOpen && basket.Ask(1)", true)]
    [InlineData("$\"{basket.Add(1)}\"", true)]
    [InlineData("total = 5", true)]
    [InlineData("total += 5", true)]
    [InlineData("total++", true)]
    [InlineData("--total", true)]
    [InlineData("new Item(\"a\")", true)]
    [InlineData("new Item(\"a\").Amount", true)]
    [InlineData("list.Exists(count => count > 1)", true)]
    public async Task RunAsync_WhenAnExpressionIsRead_ShouldTellWhetherItHasEffects(string expression, bool hasEffects)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.HasEffects == hasEffects, $"{read}");
    }

    /// <summary>Covers EXPREAD-012.</summary>
    [Theory]
    [InlineData("a variable", "total", true)]
    [InlineData("a field", "basket.Amount", true)]
    [InlineData("a static field", "Basket.Made", true)]
    [InlineData("a private field", "basket._secret", true)]
    [InlineData("a property", "basket.Label", true)]
    [InlineData("an element of an array", "numbers[0]", true)]
    [InlineData("an element of a list", "list[0]", true)]
    [InlineData("an element of a dictionary", "map[\"one\"]", true)]
    [InlineData("a property without a setter", "basket.Count", false)]
    [InlineData("a property whose setter is private", "basket.Locked", false)]
    [InlineData("an element that has no setter", "fixedOnes[0]", false)]
    [InlineData("a character of a text", "text[0]", false)]
    [InlineData("a field of a value that a property returns", "basket.Place.X", false)]
    [InlineData("a constant", "Basket.Largest", false)]
    [InlineData("a constant of the method", "limit", false)]
    [InlineData("a readonly field", "basket.Size", false)]
    [InlineData("the variable of foreach", "each", false)]
    [InlineData("the variable of using", "stream", false)]
    [InlineData("a calculation", "total + 1", false)]
    [InlineData("a call", "basket.Add(1)", false)]
    public async Task RunAsync_WhenAnExpressionIsRead_ShouldTellWhetherItCanBeSet(string testCase, string expression, bool canBeSet)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.CanBeSet == canBeSet, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-013: only by the type does the frontend know an exception that is a value from one that was thrown.</summary>
    [Theory]
    [InlineData("problem", true)]
    [InlineData("basket.Failure()", true)]
    [InlineData("thing", true)]
    [InlineData("total", false)]
    [InlineData("basket.Label", false)]
    [InlineData("basket.Next()", false)]
    [InlineData("problem.Message", false)]
    [InlineData("basket.Touch()", false)]
    public async Task RunAsync_WhenTheDebuggerIsAsked_ShouldTellWhetherTheValueMayBeAnException(string expression, bool mayBeException)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertAsks(expression);
        Assert.True(Assert.Single(read.MayBeException) == mayBeException, $"{read}");
    }

    /// <summary>Covers EXPREAD-011: the first error of the compiler, with its number and its place in what was typed.</summary>
    [Theory]
    [InlineData("abc", "CS0103", 0u, 3u, "abc")]
    [InlineData("total + abc", "CS0103", 8u, 11u, "abc")]
    [InlineData("abc + def", "CS0103", 0u, 3u, "abc")]
    [InlineData("\"𝄞\" + abc", "CS0103", 7u, 10u, "abc")]
    [InlineData("  \n abc", "CS0103", 4u, 7u, "abc")]
    [InlineData("basket.Nope", "CS1061", 7u, 11u, "Nope")]
    [InlineData("total + basket", "CS0019", 0u, 14u, "+")]
    [InlineData("basket.Rename(5)", "CS1503", 14u, 15u, "int")]
    public async Task RunAsync_WhenAnExpressionIsWrong_ShouldAnswerTheErrorOfTheCompiler(string expression, string code, uint start, uint end, string named)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("wrong");
        Assert.Equal((code, (start, end)), (read.Code, read.Place));
        Assert.Contains(named, read.Message, StringComparison.Ordinal);
        Assert.False(read.IsInValue);
    }

    /// <summary>
    /// Covers EXPREAD-010 and EXPREAD-011: what is no expression, or more than one, is an error with a number and a place inside the text. The text
    /// is read as an expression, so that it cannot close what the host has put around it.
    /// </summary>
    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("total +")]
    [InlineData("(total")]
    [InlineData("\"open")]
    [InlineData("'ab'")]
    [InlineData("basket.")]
    [InlineData("if (isOpen) { }")]
    [InlineData("int fresh = 5")]
    [InlineData("total; basket")]
    [InlineData("total) + (1")]
    [InlineData("total); basket.Add(1")]
    [InlineData("total; } void Steal() { int stolen = 1")]
    [InlineData("} class Thief { ")]
    [InlineData("total /* open")]
    [InlineData("total + 😀")]
    [InlineData("€")]
    public async Task RunAsync_WhenATextIsNoExpression_ShouldAnswerAnErrorInsideIt(string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("wrong");
        Assert.Matches("^CS[0-9]{4}$", read.Code);
        Assert.False(string.IsNullOrWhiteSpace(read.Message));
        Assert.True(read.Place.Start <= read.Place.End && read.Place.End <= (uint)expression.Length, $"{read}");
    }
}
