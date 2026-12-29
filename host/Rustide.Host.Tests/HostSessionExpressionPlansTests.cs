using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how <see cref="HostSession"/> puts the text of a plan together: the order of its steps (EXPREAD-003), brackets, literals, and what it does
/// not send because the debugger would answer something else (EXPREAD-013, EXPREAD-020, EXPREAD-021, EXPREAD-025).
/// </summary>
public sealed class HostSessionExpressionPlansTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-003: steps run before the text around them, so that what C# runs first becomes a step in front of them.</summary>
    [Theory]
    [InlineData("a call in front of a length", "basket.Add(1) + numbers.Length", "basket.Add(1)\nnumbers\n5+4")]
    [InlineData("a length in front of a call", "numbers.Length + basket.Add(1)", "numbers\n4+basket.Add(1)")]
    [InlineData("a variable in front of a length", "total + numbers.Length", "numbers\ntotal+4")]
    [InlineData("a field in front of a length", "basket.Amount + numbers.Length", "numbers\nbasket.Amount+4")]
    public async Task RunAsync_WhenAPlanHasSteps_ShouldRunThemInTheOrderOfCSharp(string testCase, string expression, string asked)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        PlanRun run = new(read, "numbers => {int[4]}; basket.Add(1) => 5");
        Assert.True(run.Asked == asked, $"{testCase}: {read}\nasks\n{run.Asked}");
    }

    /// <summary>Covers EXPREAD-003: an object that a call returns is no literal, so that nothing can run behind the call and in front of the text.</summary>
    [Fact]
    public async Task RunAsync_WhenAStepWouldRunTooEarly_ShouldSayThatItCannotBeDone()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("basket.Next().Add(numbers.Length)");

        // Assert
        read.AssertCannotDo("other");
    }

    /// <summary>Covers EXPREAD-003: a text has the brackets that its meaning needs.</summary>
    [Theory]
    [InlineData("total + 1 + limit", "total+1+3")]
    [InlineData("(total + 1) * 2", "(total+1)*2")]
    [InlineData("total - (1 - total)", "total-(1-total)")]
    [InlineData("total * 2 + 1", "total*2+1")]
    [InlineData("-(-total)", "-(-total)")]
    [InlineData("total - -1", "total-(-1)")]
    [InlineData("!(total > 1)", "!(total>1)")]
    [InlineData("(text + total).Length", "(text+total).get_Length()")]
    public async Task RunAsync_WhenAnExpressionHasOperators_ShouldKeepTheirMeaning(string expression, string text)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal(text, read.Texts);
    }

    /// <summary>Covers EXPREAD-013 and EXPREAD-021: a literal has exactly the type that the compiler gives the value.</summary>
    [Theory]
    [InlineData("weight + 1", "weight+1.0")]
    [InlineData("big + 1", "big+1L")]
    [InlineData("money * 2", "money*2M")]
    [InlineData("light + 0.5f", "light+0.5F")]
    [InlineData("letter == 'a'", "letter=='a'")]
    [InlineData("Math.Sqrt(4)", "System.Math.Sqrt(4.0)")]
    public async Task RunAsync_WhenAConstantStandsInAText_ShouldGiveItItsType(string expression, string text)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        Assert.Equal(text, read.Texts);
    }

    /// <summary>Covers EXPREAD-003 and EXPREAD-014: what the debugger would do in another way than C# is not sent.</summary>
    [Theory]
    [InlineData("a calculation that is checked", "checked(total + 1)", "other")]
    [InlineData("a member of an array", "numbers.Rank", "other")]
    [InlineData("a number without an end", "double.PositiveInfinity", "other")]
    [InlineData("a method that is not called", "basket.Add", "other")]
    [InlineData("an element from the end", "list[^1]", "range")]
    [InlineData("a lambda inside of a call that cannot be done", "numbers.Any(number => number > 1)", "lambda")]
    public async Task RunAsync_WhenTheDebuggerWouldDoItInAnotherWay_ShouldSayThatItCannotBeDone(string testCase, string expression, string construct)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        Assert.True(read.Kind == "notEvaluable" && read.Construct == construct, $"{testCase}: {read}");
    }

    /// <summary>Covers EXPREAD-014: the name of a type alone.</summary>
    [Fact]
    public async Task RunAsync_WhenAnExpressionIsAType_ShouldTellItsSymbol()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("Basket");

        // Assert
        read.AssertIs("notEvaluable");
        Assert.Equal(("type", "Basket"), (read.Symbol, read.Type));
    }

    /// <summary>Covers EXPREAD-020: a method that extends a type is asked when it is called as the static method that it is.</summary>
    [Fact]
    public async Task RunAsync_WhenAnExtensionMethodIsCalledAsAStaticOne_ShouldAskForIt()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("Extensions.Doubled(total)");

        // Assert
        read.AssertAsks("Shop.Deep.Extensions.Doubled(total)");
    }

    /// <summary>Covers EXPREAD-025: the same member is hidden for a variable of one type and not for that of another.</summary>
    [Fact]
    public async Task RunAsync_WhenAMemberIsHiddenForOneOfTwoVariables_ShouldSayThatItCannotBeDone()
    {
        // Arrange
        string code = ExpressionSolution.AmongMembers("""
            private class First { public int Place; }
            private class Beside : First { }
            private class Hiding : First { public new int Place; }

            private void Go(First first, Beside beside)
            {
                $$Water();
            }
            """);

        // Act
        ReadExpression notHidden = await solution.ReadInAsync(code, "beside.Place");
        ReadExpression both = await solution.ReadInAsync(code, "beside.Place + first.Place");

        // Assert
        notHidden.AssertAsks("beside.Place");
        both.AssertCannotDo("hiddenMember");
    }

    /// <summary>Covers EXPREAD-010 and EXPREAD-011: a text past the limit fails, and a file that is open is not read without its version.</summary>
    [Fact]
    public async Task RunAsync_WhenARequestDoesNotFit_ShouldSayWhy()
    {
        // Arrange
        (string text, uint line, uint column) = ExpressionSolution.Paused(ExpressionSolution.Standard);
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        string tooLong = new(' ', 4_097);

        // Act
        ReadExpression longExpression = await solution.AskAsync(solution.UsePath, version, line, column, tooLong);
        ReadExpression longValue = await solution.AskAsync(solution.UsePath, version, line, column, "total", tooLong);
        ReadExpression noVersion = await solution.AskAsync(solution.UsePath, null, line, column, "total");
        ReadExpression outsideOfMembers = await solution.AskAsync(solution.UsePath, version, 0, 0, "1");
        ReadExpression unknownWithVersion = await solution.AskAsync(solution.UsePath + ".missing.cs", version, line, column, "total");

        // Assert
        longExpression.AssertIs("failed");
        longValue.AssertIs("failed");
        noVersion.AssertIs("cancelled");
        outsideOfMembers.AssertIs("unknownPlace");
        unknownWithVersion.AssertIs("unknownPlace");
    }
}
