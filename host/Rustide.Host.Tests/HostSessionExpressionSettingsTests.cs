using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>Tests for how <see cref="HostSession"/> has something set: to a value that was typed, or by an assignment (EXPREAD-022).</summary>
public sealed class HostSessionExpressionSettingsTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-013 and EXPREAD-022: variables, fields and elements of arrays are set, and the value is read as an expression.</summary>
    [Theory]
    [InlineData("total", "5", "total", "5")]
    [InlineData("total", "basket.Count + 1", "total", "basket.Count+1")]
    [InlineData("basket.Amount", "5", "basket.Amount", "5")]
    [InlineData("numbers[1]", "total", "numbers[1]", "total")]
    [InlineData("text", "\"a\"", "text", "\"a\"")]
    [InlineData("money", "4", "money", "4")]
    [InlineData("light", "2.5f", "light", "2.5")]
    public async Task RunAsync_WhenAValueIsGiven_ShouldSetTheTargetToIt(string expression, string value, string target, string held)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        AssertSets(read, target, held);
    }

    /// <summary>Covers EXPREAD-022: a property and an element of a collection are set by a call, which tells when it throws.</summary>
    [Theory]
    [InlineData("basket.Label", "\"x\"", "basket.set_Label(\"x\")")]
    [InlineData("basket.Next().Label", "\"x\"", "basket.Next().set_Label(\"x\")")]
    [InlineData("list[1]", "5", "list.set_Item(1,5)")]
    [InlineData("map[\"one\"]", "9", "map.set_Item(\"one\",9)")]
    public async Task RunAsync_WhenAPropertyOrAnElementIsSet_ShouldCallItsMethod(string expression, string value, string call)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        read.AssertAsks(call);
        Assert.Equal("ask", read.StepKinds[0]);
        Assert.DoesNotContain("set", read.StepKinds);
    }

    /// <summary>Covers EXPREAD-020 and EXPREAD-022: <c>null</c> and constants of enums get the forms that the debugger takes.</summary>
    [Fact]
    public async Task RunAsync_WhenTheValueIsNullOrAConstantOfAnEnum_ShouldGiveItItsForm()
    {
        // Act
        ReadExpression text = await solution.ReadAsync("text", "null");
        ReadExpression basket = await solution.ReadAsync("basket", "null");
        ReadExpression label = await solution.ReadAsync("basket.Label", "null");
        ReadExpression color = await solution.ReadAsync("color", "Color.Blue");

        // Assert
        AssertSets(text, "text", "System.Runtime.CompilerServices.Unsafe.As<");
        AssertSets(basket, "basket", "System.Runtime.CompilerServices.Unsafe.As<Shop.Basket>(null)");
        label.AssertAsks("basket.set_Label(System.Runtime.CompilerServices.Unsafe.As< ¦ >(null))", "set_Label(null)");
        color.AssertIs("readable");
        Assert.Equal("set", color.StepKinds[0]);
        Assert.StartsWith("color", color.Texts, StringComparison.Ordinal);
    }

    /// <summary>Covers EXPREAD-011 and EXPREAD-022: the value is converted as in an assignment, and an error in it says that it is there.</summary>
    [Theory]
    [InlineData("money", "2.5", "CS0664", 0u, 3u)]
    [InlineData("light", "2.5", "CS0664", 0u, 3u)]
    [InlineData("text", "12", "CS0029", 0u, 2u)]
    [InlineData("total", "abc", "CS0103", 0u, 3u)]
    [InlineData("total", "1 + abc", "CS0103", 4u, 7u)]
    [InlineData("basket.Label", "12", "CS0029", 0u, 2u)]
    [InlineData("total", "null", "CS0037", 0u, 4u)]
    public async Task RunAsync_WhenTheValueDoesNotFit_ShouldAnswerAnErrorInTheValue(string expression, string value, string code, uint start, uint end)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        read.AssertIs("wrong");
        Assert.Equal((code, (start, end)), (read.Code, read.Place));
        Assert.True(read.IsInValue, $"{read}");
    }

    /// <summary>Covers EXPREAD-011: an error in the expression is told as one there, also when a value comes with it.</summary>
    [Fact]
    public async Task RunAsync_WhenTheTargetIsWrong_ShouldAnswerAnErrorInTheExpression()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("abc", "5");

        // Assert
        read.AssertIs("wrong");
        Assert.Equal(("CS0103", (0u, 3u)), (read.Code, read.Place));
        Assert.False(read.IsInValue);
    }

    /// <summary>Covers EXPREAD-012 and EXPREAD-022: what cannot be set never gets a plan, since the debugger says that it set a constant.</summary>
    [Theory]
    [InlineData("Basket.Largest")]
    [InlineData("limit")]
    [InlineData("basket.Count")]
    [InlineData("basket.Size")]
    [InlineData("each")]
    [InlineData("total + 1")]
    [InlineData("basket.Add(1)")]
    public async Task RunAsync_WhenTheTargetCannotBeSet_ShouldNotPlanIt(string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, "5");

        // Assert
        Assert.Contains(read.Kind, new[] { "wrong", "notEvaluable" });
    }

    /// <summary>Covers EXPREAD-022: a value that closes what the host has put around it is no value.</summary>
    [Theory]
    [InlineData("5; basket.Add(1)")]
    [InlineData("5); basket.Add(1")]
    [InlineData("5 } void Steal() {")]
    [InlineData("")]
    public async Task RunAsync_WhenTheValueIsNoExpression_ShouldAnswerAnErrorInTheValue(string value)
    {
        // Act
        ReadExpression read = await solution.ReadAsync("total", value);

        // Assert
        read.AssertIs("wrong");
        Assert.True(read.IsInValue, $"{read}");
        Assert.True(read.Place.End <= (uint)value.Length, $"{read}");
    }

    /// <summary>Covers EXPREAD-022: an expression that is an assignment sets its target, with the calculation of a compound one written out.</summary>
    [Theory]
    [InlineData("total = 5", "total", "5")]
    [InlineData("total += 2", "total", "total+2")]
    [InlineData("total -= basket.Add(1)", "total", "basket.Add(1)")]
    [InlineData("total++", "total", "total+1")]
    [InlineData("--total", "total", "total-1")]
    [InlineData("basket.Amount += 2", "basket.Amount", "basket.Amount+2")]
    [InlineData("small += 1", "small", "CreateTruncating")]
    public async Task RunAsync_WhenAnExpressionIsAnAssignment_ShouldSetItsTarget(string expression, string target, string held)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        AssertSets(read, target, held);
        Assert.True(read.HasEffects);
    }

    /// <summary>Covers EXPREAD-022.</summary>
    [Fact]
    public async Task RunAsync_WhenAnAssignmentIsToAProperty_ShouldCallItsMethod()
    {
        // Act
        ReadExpression simple = await solution.ReadAsync("basket.Label = \"x\"");
        ReadExpression compound = await solution.ReadAsync("basket.Label += \"x\"");

        // Assert
        simple.AssertAsks("basket.set_Label(\"x\")");
        compound.AssertAsks("basket.set_Label(");
        Assert.DoesNotContain("set", simple.StepKinds.Concat(compound.StepKinds));
    }

    /// <summary>Covers EXPREAD-022: the target of a compound assignment is asked twice, so that a call in it would run twice.</summary>
    [Theory]
    [InlineData("basket.Get(1).Amount += 2")]
    [InlineData("numbers[basket.Add(0)]++")]
    public async Task RunAsync_WhenTheTargetOfACompoundAssignmentHasACall_ShouldSayThatItCannotBeDone(string expression)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("notEvaluable");
    }

    private static void AssertSets(ReadExpression read, string target, string held)
    {
        read.AssertIs("readable");
        Assert.True(read.StepKinds[0] == "set", $"{read} sets nothing");
        Assert.Equal(target, ReadExpression.WithoutSpaces(read.Plan["target"]!.GetValue<string>()));
        Assert.True((read.Texts + "\n" + read.Constants).Contains(held, StringComparison.Ordinal), $"{read} does not hold {held}");
    }
}
