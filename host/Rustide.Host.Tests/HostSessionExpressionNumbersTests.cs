using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>
/// Tests for how a plan of <see cref="HostSession"/> puts the result of a step into a text when no literal has exactly its value and its type (EXPREAD-003 and
/// EXPREAD-020): as its bits or as a wider number, which the text turns back.
/// </summary>
public sealed class HostSessionExpressionNumbersTests(ExpressionSolution solution) : IClassFixture<ExpressionSolution>
{
    /// <summary>Covers EXPREAD-003 and EXPREAD-020: what the debugger shows rounded goes as its bits, and what has no literal as a number that has one.</summary>
    [Theory]
    [InlineData("a rounded number", "(isOpen ? weight : 0.1) * 2", "System.BitConverter.Int64BitsToDouble(7) ¦ System.BitConverter.DoubleToInt64Bits(weight)")]
    [InlineData("a short rounded number", "(isOpen ? light : 0.5F) * 2F", "System.BitConverter.UInt32BitsToSingle(7) ¦ System.BitConverter.SingleToUInt32Bits(light)")]
    [InlineData("a small number", "(isOpen ? small : small) + 1", "System.Byte.CreateTruncating<int>(7) ¦ (small)+0")]
    [InlineData("an enum", "(isOpen ? color : Color.Blue) == Color.Red", "BitCast<int,Shop.Color>(7) ¦ (color).value__")]
    [InlineData("the member of an enum", "(isOpen ? color : Color.Blue).ToString()", "BitCast<int,Shop.Color>(7).ToString()")]
    [InlineData("an operand in front of a call", "basket.Add(1) * weight + (isOpen ? basket.Add(2) : 3)", "System.BitConverter.DoubleToInt64Bits(basket.Add(1)")]
    [InlineData("an argument", "Math.Sqrt(isOpen ? weight : 0.1)", "System.Math.Sqrt(System.BitConverter.Int64BitsToDouble(7))")]
    public async Task RunAsync_WhenAStepHasNoExactLiteral_ShouldWriteItInAFormThatKeepsIt(string testCase, string expression, string asked)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression);

        // Assert
        read.AssertIs("readable");
        PlanRun run = new(read, "isOpen => true; *ToInt64Bits( => 7; *ToUInt32Bits( => 7; (small)+0 => 7; (color).value__ => 7; *basket.Add(2) => 12");
        Assert.All(ReadExpression.FragmentsOf(asked), fragment => Assert.True(run.CountOf(fragment) > 0, $"{testCase}: {read}\ndoes not ask {fragment}, only\n{run.Asked}"));
    }

    /// <summary>Covers EXPREAD-020: the compiler knows the bits of a constant, and nothing is asked for them.</summary>
    [Fact]
    public async Task RunAsync_WhenTheChosenSideIsAConstant_ShouldWriteItsBits()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("(isOpen ? weight : 0.5) * 2");

        // Assert
        read.AssertIs("readable");
        string bits = BitConverter.DoubleToInt64Bits(0.5).ToString(System.Globalization.CultureInfo.InvariantCulture);
        Assert.Contains($"Int64BitsToDouble({bits}L)", new PlanRun(read, "isOpen => false").Asked, StringComparison.Ordinal);
    }

    /// <summary>Covers EXPREAD-020: the literals of constants are exact as they are.</summary>
    [Fact]
    public async Task RunAsync_WhenBothSidesAreConstants_ShouldWriteThemAsTheyAre()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("(isOpen ? 1.5 : 0.1) * weight");

        // Assert
        read.AssertIs("readable");
        Assert.Contains("0.1*weight", new PlanRun(read, "isOpen => false").Asked, StringComparison.Ordinal);
    }

    /// <summary>Covers EXPREAD-021: an enum that is made of its number does not arrive as an argument, so it is not given as one.</summary>
    [Fact]
    public async Task RunAsync_WhenAChosenEnumIsAnArgument_ShouldSayThatItCannotBeDone()
    {
        // Act
        ReadExpression read = await solution.ReadAsync("basket.Paint(isOpen ? color : Color.Blue)");

        // Assert
        read.AssertIs("notEvaluable");
    }

    /// <summary>Covers EXPREAD-022: what is set is exact too.</summary>
    [Theory]
    [InlineData("weight", "isOpen ? weight : 0.1", "System.BitConverter.Int64BitsToDouble(")]
    [InlineData("small", "isOpen ? small : (byte)3", "System.Byte.CreateTruncating<int>(")]
    [InlineData("color", "isOpen ? color : Color.Blue", "BitCast<int, Shop.Color>(")]
    public async Task RunAsync_WhenAChosenNumberIsSet_ShouldSetItExactly(string expression, string value, string written)
    {
        // Act
        ReadExpression read = await solution.ReadAsync(expression, value);

        // Assert
        read.AssertIs("readable");
        Assert.Equal("set", read.Plan["kind"]!.GetValue<string>());
        Assert.Equal("ask", read.Plan["value"]!["kind"]!.GetValue<string>());
        Assert.Contains(written, read.Plan["value"]!["parts"]![0]!["text"]!.GetValue<string>(), StringComparison.Ordinal);
    }
}
